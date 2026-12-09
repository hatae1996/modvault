//! Status detection (hash comparison) and the copy + backup apply engine.

use crate::model::*;
use crate::state::{now, AppliedFile, AppliedMod, GameApplied};
use crate::vault::{mod_files, SourceFile, VaultGame, VaultMod};
use crate::{Error, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

// ---------------------------------------------------------------- roots

/// Where each [`Root`] lives on this PC.
#[derive(Debug, Clone, Default)]
pub struct Roots {
    pub game: Option<PathBuf>,
    pub local_low: Option<PathBuf>,
    pub roaming: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub documents: Option<PathBuf>,
}

impl Roots {
    pub fn system(game: Option<PathBuf>) -> Roots {
        Roots {
            game,
            local_low: dirs::home_dir().map(|h| h.join("AppData").join("LocalLow")),
            roaming: dirs::data_dir(),
            local_app_data: dirs::data_local_dir(),
            documents: dirs::document_dir(),
        }
    }

    pub fn base(&self, r: Root) -> Result<&Path> {
        let p = match r {
            Root::Game => &self.game,
            Root::LocalLow => &self.local_low,
            Root::Roaming => &self.roaming,
            Root::LocalAppData => &self.local_app_data,
            Root::Documents => &self.documents,
        };
        p.as_deref().ok_or_else(|| match r {
            Root::Game => Error::Invalid("게임 설치 폴더를 찾지 못했어요. 게임 경로를 지정해 주세요".into()),
            other => Error::Invalid(format!("'{other}' 폴더를 찾지 못했어요")),
        })
    }

    pub fn resolve(&self, t: &TargetPath) -> Result<PathBuf> {
        let mut p = self.base(t.root)?.to_path_buf();
        for part in t.rel.split('/').filter(|s| !s.is_empty()) {
            p.push(part);
        }
        Ok(p)
    }
}

// ---------------------------------------------------------------- hashing

/// blake3 hashes, cached by (size, mtime). The cache can be saved to disk so the next app start
/// doesn't have to read every mod and game file again (big files on a USB drive are slow).
#[derive(Default)]
pub struct HashCache {
    map: Mutex<HashMap<PathBuf, (u64, u64, String)>>,
    dirty: std::sync::atomic::AtomicBool,
}

fn mtime_ns(meta: &fs::Metadata) -> Option<u64> {
    meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_nanos() as u64)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CacheEntry {
    p: PathBuf,
    l: u64,
    m: u64,
    h: String,
}

impl HashCache {
    pub fn hash(&self, p: &Path) -> Result<String> {
        let meta = fs::metadata(p).map_err(|e| Error::io(p, e))?;
        let (len, mtime) = (meta.len(), mtime_ns(&meta));
        if let Some(m) = mtime {
            if let Some((l, cm, h)) = self.map.lock().unwrap().get(p) {
                if *l == len && *cm == m {
                    return Ok(h.clone());
                }
            }
        }
        let mut f = fs::File::open(p).map_err(|e| Error::io(p, e))?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = io::Read::read(&mut f, &mut buf).map_err(|e| Error::io(p, e))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let h = hasher.finalize().to_hex().to_string();
        if let Some(m) = mtime {
            self.map.lock().unwrap().insert(p.to_path_buf(), (len, m, h.clone()));
            self.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(h)
    }

    pub fn forget(&self, p: &Path) {
        if self.map.lock().unwrap().remove(p).is_some() {
            self.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Loads a cache saved by [`HashCache::save`]; a missing or broken file gives an empty cache.
    pub fn load(file: &Path) -> HashCache {
        let entries: Vec<CacheEntry> = fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        HashCache {
            map: Mutex::new(entries.into_iter().map(|e| (e.p, (e.l, e.m, e.h))).collect()),
            dirty: Default::default(),
        }
    }

    /// Writes the cache when something changed, dropping files that no longer exist.
    pub fn save(&self, file: &Path) -> Result<()> {
        if !self.dirty.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        let entries: Vec<CacheEntry> = {
            let mut map = self.map.lock().unwrap();
            map.retain(|p, _| p.exists());
            map.iter().map(|(p, (l, m, h))| CacheEntry { p: p.clone(), l: *l, m: *m, h: h.clone() }).collect()
        };
        let text = serde_json::to_vec(&entries).map_err(|e| Error::Json(file.to_path_buf(), e.to_string()))?;
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, text).map_err(|e| Error::io(&tmp, e))?;
        fs::rename(&tmp, file).map_err(|e| Error::io(file, e))
    }

    pub fn len(&self) -> usize {
        self.map.lock().unwrap().len()
    }
}

/// Status without reading any file contents: only what this PC's records say. Used to show the
/// library instantly; the full check follows in the background.
pub fn quick_status(m: &VaultMod, record: Option<&AppliedMod>) -> ModStatus {
    let files = mod_files(m).ok();
    ModStatus {
        state: if record.is_some() { ApplyState::Applied } else { ApplyState::NotApplied },
        outdated: record.is_some_and(|r| r.version != m.manifest.version),
        damaged: false,
        damaged_files: vec![],
        applied_version: record.map(|r| r.version.clone()),
        applied_at: record.map(|r| r.applied_at),
        applied_game_build: record.and_then(|r| r.game_build.clone()),
        file_count: files.as_ref().map_or(0, |f| f.len()),
        total_size: files.as_ref().map_or(0, |f| f.iter().map(|x| x.size).sum()),
        files: vec![],
        error: None,
    }
}

// ---------------------------------------------------------------- status

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ApplyState {
    NotApplied,
    /// Applied by this app on this PC (backups exist).
    Applied,
    /// Files are in place but this PC has no record (applied by hand, or before using the app).
    AppliedUntracked,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModStatus {
    pub state: ApplyState,
    /// The vault copy differs from what is applied (new version or changed files).
    pub outdated: bool,
    /// Applied files were changed or removed (usually a game update or file verification).
    pub damaged: bool,
    pub damaged_files: Vec<String>,
    pub applied_version: Option<String>,
    pub applied_at: Option<i64>,
    pub applied_game_build: Option<String>,
    pub file_count: usize,
    pub total_size: u64,
    pub files: Vec<String>,
    pub error: Option<String>,
}

impl ModStatus {
    pub fn is_on(&self) -> bool {
        self.state != ApplyState::NotApplied
    }
}

fn file_set(files: &[SourceFile], cache: &HashCache) -> Result<HashMap<String, String>> {
    files.iter().map(|f| Ok((f.target.key(), cache.hash(&f.src)?))).collect()
}

pub fn mod_status(m: &VaultMod, roots: &Roots, record: Option<&AppliedMod>, cache: &HashCache) -> ModStatus {
    let mut st = ModStatus {
        state: ApplyState::NotApplied,
        outdated: false,
        damaged: false,
        damaged_files: vec![],
        applied_version: record.map(|r| r.version.clone()),
        applied_at: record.map(|r| r.applied_at),
        applied_game_build: record.and_then(|r| r.game_build.clone()),
        file_count: 0,
        total_size: 0,
        files: vec![],
        error: None,
    };
    let files = match mod_files(m) {
        Ok(f) => f,
        Err(e) => {
            st.error = Some(e.to_string());
            if record.is_some() {
                st.state = ApplyState::Applied;
            }
            return st;
        }
    };
    st.file_count = files.len();
    st.total_size = files.iter().map(|f| f.size).sum();
    st.files = files.iter().take(200).map(|f| f.target.display()).collect();

    if let Some(rec) = record {
        st.state = ApplyState::Applied;
        for f in &rec.files {
            let t = TargetPath { root: f.root, rel: f.rel.clone() };
            let ok = roots.resolve(&t).ok().filter(|p| p.is_file()).and_then(|p| cache.hash(&p).ok()).is_some_and(|h| h == f.hash);
            if !ok {
                st.damaged_files.push(t.display());
            }
        }
        st.damaged = !st.damaged_files.is_empty();
        match file_set(&files, cache) {
            Ok(src) => {
                let applied: HashMap<String, String> =
                    rec.files.iter().map(|f| (TargetPath { root: f.root, rel: f.rel.clone() }.key(), f.hash.clone())).collect();
                st.outdated = rec.version != m.manifest.version || src != applied;
            }
            Err(e) => st.error = Some(e.to_string()),
        }
        return st;
    }

    // No record on this PC: are the mod's files already sitting in the game folder?
    if roots.base(Root::Game).is_err() || files.is_empty() {
        return st;
    }
    let all_present = files.iter().all(|f| {
        let Ok(t) = roots.resolve(&f.target) else { return false };
        let Ok(meta) = fs::metadata(&t) else { return false };
        meta.is_file() && meta.len() == f.size && cache.hash(&t).ok() == cache.hash(&f.src).ok()
    });
    if all_present {
        st.state = ApplyState::AppliedUntracked;
    }
    st
}

// ---------------------------------------------------------------- apply

pub struct Ctx<'a> {
    pub game: &'a VaultGame,
    pub roots: &'a Roots,
    pub cache: &'a HashCache,
    /// `<app data>/backups/<game id>`
    pub backup_dir: PathBuf,
    /// Current Steam build, recorded with each apply.
    pub game_build: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRequest {
    /// Mods to turn on, or to re-apply (update / repair) when already on.
    #[serde(default)]
    pub enable: Vec<String>,
    #[serde(default)]
    pub disable: Vec<String>,
    /// Allow removing mods that have no record on this PC (no backup of originals).
    #[serde(default)]
    pub allow_untracked_removal: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub log: Vec<String>,
    pub errors: Vec<String>,
}

fn mod_name(game: &VaultGame, id: &str) -> String {
    game.get_mod(id).map(|m| m.manifest.name.clone()).unwrap_or_else(|| id.to_string())
}

/// Runs a set of changes for one game. Disables first, then enables (dependencies first).
/// `persist` is called after every finished mod so a crash never loses track of backups.
pub fn apply_changes(
    ctx: &Ctx,
    applied: &mut GameApplied,
    req: &ChangeRequest,
    persist: &mut dyn FnMut(&GameApplied) -> Result<()>,
) -> Result<ApplyReport> {
    let game = ctx.game;
    let disable: HashSet<&str> = req.disable.iter().map(String::as_str).collect();
    let enable_set: HashSet<&str> = req.enable.iter().map(String::as_str).collect();
    if let Some(x) = disable.intersection(&enable_set).next() {
        return Err(Error::Invalid(format!("'{}'를 동시에 켜고 끌 수 없어요", mod_name(game, x))));
    }
    for id in &req.enable {
        if game.get_mod(id).is_none() {
            return Err(Error::Invalid(format!("금고에 '{id}' 모드가 없어요")));
        }
    }

    // What will be on afterwards (records + untracked-but-present + enabled - disabled).
    let is_on_now = |id: &str| -> bool {
        applied.contains_key(id) || game.get_mod(id).is_some_and(|m| mod_status(m, ctx.roots, None, ctx.cache).is_on())
    };
    let mut on_after: HashSet<String> = game.mods.iter().map(|m| m.manifest.id.clone()).filter(|id| is_on_now(id)).collect();
    on_after.extend(applied.keys().cloned());
    for d in &disable {
        on_after.remove(*d);
    }
    on_after.extend(req.enable.iter().cloned());

    for id in &req.enable {
        let m = game.get_mod(id).unwrap();
        for r in &m.manifest.requires {
            if !on_after.contains(r) {
                return Err(Error::Invalid(format!("'{}'는 '{}' 모드가 먼저 적용돼 있어야 해요", m.manifest.name, mod_name(game, r))));
            }
        }
    }
    for d in &disable {
        for m in &game.mods {
            if on_after.contains(&m.manifest.id) && m.manifest.requires.iter().any(|r| r == d) {
                return Err(Error::Invalid(format!("'{}'가 '{}'를 필요로 해서 해제할 수 없어요", m.manifest.name, mod_name(game, d))));
            }
        }
    }

    let mut report = ApplyReport::default();

    for id in &req.disable {
        let name = mod_name(game, id);
        let res = if let Some(mut rec) = applied.remove(id) {
            match uninstall_record(ctx, id, &mut rec) {
                Ok(()) => Ok(()),
                Err(e) => {
                    applied.insert(id.clone(), rec);
                    Err(e)
                }
            }
        } else if let Some(m) = game.get_mod(id) {
            if req.allow_untracked_removal {
                remove_untracked(ctx, m)
            } else {
                Err(Error::Invalid(format!("'{name}'는 이 PC에 적용 기록이 없어요 (원본 백업 없음)")))
            }
        } else {
            Ok(())
        };
        persist(applied)?;
        match res {
            Ok(()) => report.log.push(format!("껐어요: {name}")),
            Err(e) => {
                report.errors.push(format!("{name} 끄기 실패: {e}"));
                return Ok(report);
            }
        }
    }

    for id in order_by_requires(game, &req.enable) {
        let m = game.get_mod(&id).unwrap();
        let name = &m.manifest.name;
        let reapply = applied.contains_key(&id);
        if let Some(mut old) = applied.remove(&id) {
            if let Err(e) = uninstall_record(ctx, &id, &mut old) {
                applied.insert(id.clone(), old);
                persist(applied)?;
                report.errors.push(format!("{name} 업데이트 실패 (기존 파일 정리 중): {e}"));
                return Ok(report);
            }
            persist(applied)?;
        }
        match install(ctx, m, applied) {
            Ok(rec) => {
                let v = rec.version.clone();
                applied.insert(id.clone(), rec);
                persist(applied)?;
                report.log.push(if reapply { format!("업데이트했어요: {name} v{v}") } else { format!("켰어요: {name} v{v}") });
            }
            Err(e) => {
                persist(applied)?;
                report.errors.push(format!("{name} 켜기 실패: {e}"));
                return Ok(report);
            }
        }
    }
    Ok(report)
}

fn order_by_requires(game: &VaultGame, ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut pending: Vec<String> = ids.to_vec();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|id| {
            let deps_ready = game
                .get_mod(id)
                .map(|m| m.manifest.requires.iter().all(|r| !ids.contains(r) || out.contains(r)))
                .unwrap_or(true);
            if deps_ready {
                out.push(id.clone());
            }
            !deps_ready
        });
        if pending.len() == before {
            out.append(&mut pending); // cycle: keep given order
        }
    }
    out
}

fn make_writable(p: &Path) {
    if let Ok(meta) = fs::metadata(p) {
        let mut perm = meta.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
        }
    }
}

fn copy_file(ctx: &Ctx, from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    make_writable(to);
    fs::copy(from, to).map_err(|e| Error::io(to, e))?;
    ctx.cache.forget(to);
    Ok(())
}

fn install(ctx: &Ctx, m: &VaultMod, applied: &GameApplied) -> Result<AppliedMod> {
    let files = mod_files(m)?;
    if files.is_empty() {
        return Err(Error::Invalid("설치할 파일이 없어요 (files 폴더가 비어 있음)".into()));
    }

    // Two mods may not own the same file.
    let mine: HashMap<String, &SourceFile> = files.iter().map(|f| (f.target.key(), f)).collect();
    for (other_id, rec) in applied {
        if other_id == &m.manifest.id {
            continue;
        }
        let clash: Vec<String> = rec
            .files
            .iter()
            .map(|f| TargetPath { root: f.root, rel: f.rel.clone() })
            .filter(|t| mine.contains_key(&t.key()))
            .map(|t| t.display())
            .take(5)
            .collect();
        if !clash.is_empty() {
            return Err(Error::Invalid(format!("'{}' 모드와 같은 파일을 덮어써요: {}", mod_name(ctx.game, other_id), clash.join(", "))));
        }
    }

    let mut rec = AppliedMod {
        version: m.manifest.version.clone(),
        applied_at: now(),
        game_build: ctx.game_build.clone(),
        files: vec![],
        created_dirs: vec![],
    };
    for f in &files {
        match install_one(ctx, &m.manifest.id, f, &mut rec) {
            Ok(af) => rec.files.push(af),
            Err(e) => {
                let _ = uninstall_record(ctx, &m.manifest.id, &mut rec);
                return Err(e);
            }
        }
    }
    Ok(rec)
}

fn install_one(ctx: &Ctx, mod_id: &str, f: &SourceFile, rec: &mut AppliedMod) -> Result<AppliedFile> {
    let target = ctx.roots.resolve(&f.target)?;
    if target.is_dir() {
        return Err(Error::Invalid(format!("파일 자리에 폴더가 있어요: {}", f.target.display())));
    }
    let hash = ctx.cache.hash(&f.src)?;
    let mut backup = None;
    let mut created = false;
    if target.exists() {
        let rel = format!("{}/{}", f.target.root, f.target.rel);
        let dest = ctx.backup_dir.join(mod_id).join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        fs::copy(&target, &dest).map_err(|e| Error::io(&dest, e))?;
        backup = Some(rel);
    } else {
        created = true;
        ensure_dirs(ctx.roots, &f.target, &mut rec.created_dirs)?;
    }
    let result = AppliedFile { root: f.target.root, rel: f.target.rel.clone(), hash, backup, created };
    if let Err(e) = copy_file(ctx, &f.src, &target) {
        // keep the record consistent: nothing was written, drop the fresh backup
        if let Some(b) = &result.backup {
            let _ = fs::remove_file(ctx.backup_dir.join(mod_id).join(b));
        }
        return Err(e);
    }
    Ok(result)
}

fn ensure_dirs(roots: &Roots, t: &TargetPath, created: &mut Vec<(Root, String)>) -> Result<()> {
    let base = roots.base(t.root)?;
    if !base.exists() {
        fs::create_dir_all(base).map_err(|e| Error::io(base, e))?;
    }
    let parts: Vec<&str> = t.rel.split('/').filter(|s| !s.is_empty()).collect();
    let mut cur = base.to_path_buf();
    let mut rel = String::new();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        cur.push(part);
        rel = if rel.is_empty() { part.to_string() } else { format!("{rel}/{part}") };
        if !cur.exists() {
            fs::create_dir(&cur).map_err(|e| Error::io(&cur, e))?;
            created.push((t.root, rel.clone()));
        }
    }
    Ok(())
}

/// Puts originals back. A file that no longer matches what we wrote was changed by a game
/// update (or by the user) and is left alone — it is the newer original now.
fn uninstall_record(ctx: &Ctx, mod_id: &str, rec: &mut AppliedMod) -> Result<()> {
    rec.files = uninstall_files(ctx, mod_id, std::mem::take(&mut rec.files))?;
    let mut dirs = std::mem::take(&mut rec.created_dirs);
    dirs.sort_by_key(|(_, r)| std::cmp::Reverse(r.matches('/').count()));
    for (root, rel) in dirs {
        if let Ok(p) = ctx.roots.resolve(&TargetPath { root, rel }) {
            let _ = fs::remove_dir(p); // only succeeds when empty
        }
    }
    let _ = fs::remove_dir_all(ctx.backup_dir.join(mod_id));
    Ok(())
}

/// Restores/removes the given files. On error, returns the files that are still in place.
fn uninstall_files(ctx: &Ctx, mod_id: &str, files: Vec<AppliedFile>) -> std::result::Result<Vec<AppliedFile>, Error> {
    let backup_base = ctx.backup_dir.join(mod_id);
    let mut remaining = Vec::new();
    let mut errors = Vec::new();
    for f in files {
        let t = TargetPath { root: f.root, rel: f.rel.clone() };
        let res = (|| -> Result<()> {
            let target = ctx.roots.resolve(&t)?;
            let current = if target.is_file() { Some(ctx.cache.hash(&target)?) } else { None };
            let ours = current.as_deref() == Some(f.hash.as_str());
            let backup = f.backup.as_ref().map(|b| backup_base.join(b));
            if ours || current.is_none() {
                if let Some(b) = backup.as_ref().filter(|b| b.is_file()) {
                    copy_file(ctx, b, &target)?;
                } else if ours && f.created {
                    make_writable(&target);
                    fs::remove_file(&target).map_err(|e| Error::io(&target, e))?;
                    ctx.cache.forget(&target);
                }
            }
            if let Some(b) = backup {
                let _ = fs::remove_file(b);
            }
            Ok(())
        })();
        if let Err(e) = res {
            errors.push(format!("{}: {e}", t.display()));
            remaining.push(f);
        }
    }
    if errors.is_empty() {
        Ok(remaining)
    } else {
        Err(Error::Invalid(errors.join(" / ")))
    }
}

/// Where Claude keeps the untouched original of a game file it changed:
/// `_ModVault/originals/<rel>` for the game folder, `_ModVault/originals/@<root>/<rel>` otherwise.
pub fn original_path(originals: &Path, t: &TargetPath) -> PathBuf {
    let mut p = originals.to_path_buf();
    if t.root != Root::Game {
        p.push(format!("@{}", t.root));
    }
    for part in t.rel.split('/').filter(|s| !s.is_empty()) {
        p.push(part);
    }
    p
}

/// Registers a mod whose files are already in the game folder (Claude edited them in place)
/// as applied, so it can later be removed cleanly. Originals come from the existing record
/// (true originals) or from `originals/`. Returns false when the game files don't match the mod.
pub fn adopt(ctx: &Ctx, applied: &mut GameApplied, m: &VaultMod, originals: &Path) -> Result<bool> {
    let files = mod_files(m)?;
    for f in &files {
        let t = ctx.roots.resolve(&f.target)?;
        if !t.is_file() || ctx.cache.hash(&t)? != ctx.cache.hash(&f.src)? {
            return Ok(false);
        }
    }
    let id = &m.manifest.id;
    let old = applied.remove(id);
    let mut old_files: HashMap<String, AppliedFile> = old
        .as_ref()
        .map(|o| o.files.iter().map(|f| (TargetPath { root: f.root, rel: f.rel.clone() }.key(), f.clone())).collect())
        .unwrap_or_default();
    let backup_base = ctx.backup_dir.join(id);
    let mut rec = AppliedMod {
        version: m.manifest.version.clone(),
        applied_at: now(),
        game_build: ctx.game_build.clone(),
        files: vec![],
        created_dirs: old.as_ref().map(|o| o.created_dirs.clone()).unwrap_or_default(),
    };
    for f in &files {
        let hash = ctx.cache.hash(&f.src)?;
        if let Some(of) = old_files.remove(&f.target.key()) {
            rec.files.push(AppliedFile { hash, ..of });
            continue;
        }
        let orig = original_path(originals, &f.target);
        if orig.is_file() {
            let rel = format!("{}/{}", f.target.root, f.target.rel);
            let dest = backup_base.join(&rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
            }
            fs::copy(&orig, &dest).map_err(|e| Error::io(&dest, e))?;
            let _ = fs::remove_file(&orig);
            rec.files.push(AppliedFile { root: f.target.root, rel: f.target.rel.clone(), hash, backup: Some(rel), created: false });
        } else {
            rec.files.push(AppliedFile { root: f.target.root, rel: f.target.rel.clone(), hash, backup: None, created: true });
        }
    }
    // files the new version no longer ships: put their originals back
    let leftovers: Vec<AppliedFile> = old_files.into_values().collect();
    if !leftovers.is_empty() {
        if let Err(e) = uninstall_files(ctx, id, leftovers) {
            applied.insert(id.clone(), rec);
            return Err(e);
        }
    }
    applied.insert(id.clone(), rec);
    Ok(true)
}

/// For mods applied without this app: deletes files that still match the vault copy.
fn remove_untracked(ctx: &Ctx, m: &VaultMod) -> Result<()> {
    for f in mod_files(m)? {
        let target = ctx.roots.resolve(&f.target)?;
        if target.is_file() && ctx.cache.hash(&target)? == ctx.cache.hash(&f.src)? {
            make_writable(&target);
            fs::remove_file(&target).map_err(|e| Error::io(&target, e))?;
            ctx.cache.forget(&target);
        }
    }
    Ok(())
}
