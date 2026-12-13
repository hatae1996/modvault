//! The mod vault: a folder (on the external drive, mirrored to GitHub) holding every game and mod.
//!
//! ```text
//! ModVault/
//!   vault.json
//!   games/
//!     repo/
//!       game.json
//!       cover.jpg            (optional)
//!       mods/
//!         bepinex/
//!           mod.json
//!           files/...        (mirrors the game folder)
//! ```

use crate::model::*;
use crate::{Error, Result};
use std::fs;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

pub const VAULT_FILE: &str = "vault.json";
pub const GAME_FILE: &str = "game.json";
pub const MOD_FILE: &str = "mod.json";

#[derive(Debug, Clone)]
pub struct Vault {
    pub root: PathBuf,
    pub info: VaultInfo,
    pub games: Vec<VaultGame>,
}

#[derive(Debug, Clone)]
pub struct VaultGame {
    pub def: GameDef,
    pub dir: PathBuf,
    pub cover: Option<PathBuf>,
    pub mods: Vec<VaultMod>,
    /// Problems found while reading (bad mod.json etc.), shown in the UI.
    pub errors: Vec<String>,
    /// The folder didn't answer in time (see [`load_resilient`]); mods are unknown.
    pub unreadable: bool,
}

#[derive(Debug, Clone)]
pub struct VaultMod {
    pub manifest: ModManifest,
    pub dir: PathBuf,
}

/// One file a mod will install.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub src: PathBuf,
    pub target: TargetPath,
    pub size: u64,
}

impl Vault {
    pub fn game(&self, id: &str) -> Option<&VaultGame> {
        self.games.iter().find(|g| g.def.id == id)
    }
}

impl VaultGame {
    pub fn get_mod(&self, id: &str) -> Option<&VaultMod> {
        self.mods.iter().find(|m| m.manifest.id == id)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    let text = fs::read_to_string(p).map_err(|e| Error::io(p, e))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Error::Json(p.to_path_buf(), e.to_string()))
}

pub fn write_json<T: serde::Serialize>(p: &Path, v: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(v).map_err(|e| Error::Json(p.to_path_buf(), e.to_string()))?;
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, text + "\n").map_err(|e| Error::io(&tmp, e))?;
    fs::rename(&tmp, p).map_err(|e| Error::io(p, e))
}

pub fn is_vault(root: &Path) -> bool {
    root.join(VAULT_FILE).is_file()
}

/// Makes `root` a new, empty vault.
pub fn create(root: &Path, name: &str) -> Result<VaultInfo> {
    if is_vault(root) {
        return read_json(&root.join(VAULT_FILE));
    }
    fs::create_dir_all(root.join("games")).map_err(|e| Error::io(root, e))?;
    let info = VaultInfo { id: uuid::Uuid::new_v4().to_string(), name: name.to_string(), format: 1 };
    write_json(&root.join(VAULT_FILE), &info)?;
    Ok(info)
}

pub fn load(root: &Path) -> Result<Vault> {
    let info: VaultInfo = read_json(&root.join(VAULT_FILE))?;
    let mut games: Vec<VaultGame> = game_dirs(root).iter().filter_map(|d| load_game(d)).collect();
    sort_games(&mut games);
    Ok(Vault { root: root.to_path_buf(), info, games })
}

fn sort_games(games: &mut [VaultGame]) {
    games.sort_by(|a, b| a.def.name.to_lowercase().cmp(&b.def.name.to_lowercase()));
}

pub fn game_dirs(root: &Path) -> Vec<PathBuf> {
    sorted_subdirs(&root.join("games")).into_iter().filter(|d| d.join(GAME_FILE).is_file()).collect()
}

/// Reads one game folder (game.json + every mods/*/mod.json). None when it has no game.json.
pub fn load_game(dir: &Path) -> Option<VaultGame> {
    let gf = dir.join(GAME_FILE);
    if !gf.is_file() {
        return None;
    }
    let folder = dir_name(dir);
    let mut errors = Vec::new();
    let mut def: GameDef = match read_json(&gf) {
        Ok(d) => d,
        Err(e) => {
            errors.push(e.to_string());
            placeholder_def(&folder)
        }
    };
    if def.id.trim().is_empty() {
        def.id = folder.clone();
    }
    let cover = ["cover.jpg", "cover.png", "cover.webp", "cover.jpeg"].iter().map(|n| dir.join(n)).find(|p| p.is_file());
    let mut mods = Vec::new();
    for mdir in sorted_subdirs(&dir.join("mods")) {
        if dir_name(&mdir).starts_with('.') {
            continue; // temp folders from an upload in progress
        }
        let mf = mdir.join(MOD_FILE);
        if !mf.is_file() {
            continue;
        }
        match read_json::<ModManifest>(&mf) {
            Ok(mut m) => {
                if m.id.trim().is_empty() {
                    m.id = dir_name(&mdir);
                }
                if mods.iter().any(|x: &VaultMod| x.manifest.id == m.id) {
                    errors.push(format!("모드 id '{}'가 중복됩니다 ({})", m.id, mdir.display()));
                    continue;
                }
                mods.push(VaultMod { manifest: m, dir: mdir });
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    Some(VaultGame { def, dir: dir.to_path_buf(), cover, mods, errors, unreadable: false })
}

fn placeholder_def(folder: &str) -> GameDef {
    GameDef { id: folder.into(), name: folder.into(), steam_app_id: None, install_dir: None, exe: None, accent: None, short: None, notes: None }
}

/// Message shown for a game folder Windows doesn't answer for.
pub const UNREADABLE: &str = "금고에서 이 게임 폴더를 읽는 동안 드라이브가 응답하지 않아요. 드라이브 오류일 수 있어요. 탐색기에서 이 폴더가 열리는지 확인해 주세요";

/// Like [`load`], but every game is read on its own thread, and a game folder that doesn't answer
/// within `timeout` (a failing disk, a stuck network drive) is listed as unreadable instead of
/// freezing everything. `skip`: folders already known to hang this session (not tried again).
/// Returns the vault and the game folders that timed out.
pub fn load_resilient(root: &Path, timeout: std::time::Duration, skip: &std::collections::HashSet<PathBuf>) -> Result<(Vault, Vec<PathBuf>)> {
    use std::sync::mpsc;
    let deadline = std::time::Instant::now() + timeout;
    let (tx, rx) = mpsc::channel();
    {
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let r = read_json::<VaultInfo>(&root.join(VAULT_FILE)).map(|i| (i, game_dirs(&root)));
            let _ = tx.send(r);
        });
    }
    let (info, dirs) = rx
        .recv_timeout(timeout)
        .map_err(|_| Error::Invalid("금고 폴더가 응답하지 않아요. 드라이브 연결이나 오류를 확인해 주세요".into()))??;

    let (tx, rx) = mpsc::channel();
    let mut pending: Vec<PathBuf> = Vec::new();
    for d in &dirs {
        if skip.contains(d) {
            continue;
        }
        pending.push(d.clone());
        let tx = tx.clone();
        let d = d.clone();
        std::thread::spawn(move || {
            let g = load_game(&d);
            let _ = tx.send((d, g));
        });
    }
    drop(tx);
    let mut games = Vec::new();
    while !pending.is_empty() {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok((d, g)) => {
                pending.retain(|p| p != &d);
                games.extend(g);
            }
            Err(_) => break,
        }
    }
    let mut stuck: Vec<PathBuf> = dirs.iter().filter(|d| skip.contains(*d)).cloned().collect();
    stuck.extend(pending);
    for d in &stuck {
        let folder = dir_name(d);
        games.push(VaultGame {
            def: placeholder_def(&folder),
            dir: d.clone(),
            cover: None,
            mods: vec![],
            errors: vec![UNREADABLE.into()],
            unreadable: true,
        });
    }
    sort_games(&mut games);
    Ok((Vault { root: root.to_path_buf(), info, games }, stuck))
}

fn sorted_subdirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(p)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn dir_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Rejects absolute paths and `..` so a mod can never write outside its root.
pub fn clean_rel(s: &str) -> Result<String> {
    let s = s.replace('\\', "/");
    let mut parts = Vec::new();
    for c in Path::new(&s).components() {
        match c {
            Component::Normal(p) => parts.push(p.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => return Err(Error::Invalid(format!("허용되지 않는 경로: {s}"))),
        }
    }
    Ok(parts.join("/"))
}

fn join_rel(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a}/{b}"),
    }
}

/// Every file the mod would install, in a stable order.
pub fn mod_files(m: &VaultMod) -> Result<Vec<SourceFile>> {
    let mut out: Vec<SourceFile> = Vec::new();
    for rule in m.manifest.rules() {
        let from = clean_rel(&rule.from)?;
        let to = clean_rel(&rule.to)?;
        let base = if from.is_empty() { m.dir.clone() } else { m.dir.join(&from) };
        if !base.exists() {
            return Err(Error::Invalid(format!("'{}' 모드에 '{}' 폴더가 없습니다", m.manifest.name, rule.from)));
        }
        if base.is_file() {
            // A single file rule: { "from": "files/x.pak", "to": "Content/Paks/~mods/x.pak" }
            let size = base.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(SourceFile { src: base, target: TargetPath { root: rule.root, rel: to }, size });
            continue;
        }
        for e in WalkDir::new(&base).follow_links(true).sort_by_file_name() {
            let e = e.map_err(|e| Error::Invalid(e.to_string()))?;
            if !e.file_type().is_file() {
                continue;
            }
            let rel = e.path().strip_prefix(&base).unwrap().to_string_lossy().replace('\\', "/");
            if from.is_empty() && (rel == MOD_FILE || rel.starts_with('.')) {
                continue;
            }
            let name = e.file_name().to_string_lossy();
            if name == ".DS_Store" || name == "Thumbs.db" || name == ".gitkeep" {
                continue;
            }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(SourceFile { src: e.path().to_path_buf(), target: TargetPath { root: rule.root, rel: join_rel(&to, &rel) }, size });
        }
    }
    // a later rule overrides an earlier one for the same target
    let mut seen = std::collections::HashMap::new();
    for (i, f) in out.iter().enumerate() {
        seen.insert(f.target.key(), i);
    }
    let mut keep: Vec<usize> = seen.into_values().collect();
    keep.sort();
    Ok(keep.into_iter().map(|i| out[i].clone()).collect())
}

/// Looks for vault folders on every drive (Windows) so a changed drive letter doesn't matter.
pub fn find_vaults() -> Vec<(PathBuf, VaultInfo)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let drive = PathBuf::from(format!("{}:\\", letter as char));
            if !drive.exists() {
                continue;
            }
            candidates.push(drive.clone());
            for d in sorted_subdirs(&drive) {
                candidates.push(d);
            }
        }
    }
    #[cfg(not(windows))]
    {
        for base in ["/media", "/mnt", "/Volumes"] {
            for d in sorted_subdirs(Path::new(base)) {
                candidates.push(d.clone());
                candidates.extend(sorted_subdirs(&d));
            }
        }
    }
    if let Some(h) = dirs::home_dir() {
        candidates.push(h.join("ModVault"));
        if let Some(d) = dirs::document_dir() {
            candidates.push(d.join("ModVault"));
        }
    }
    let mut out = Vec::new();
    for c in candidates {
        if is_vault(&c) {
            if let Ok(info) = read_json::<VaultInfo>(&c.join(VAULT_FILE)) {
                out.push((c, info));
            }
        }
    }
    out
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn unique_id(parent: &Path, wanted: &str, fallback: &str) -> String {
    let base = if wanted.is_empty() { fallback.to_string() } else { wanted.to_string() };
    let mut id = base.clone();
    let mut n = 2;
    while parent.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Where a new vault goes when the user picks `folder`: the folder itself when it is empty,
/// otherwise a `ModVault` folder inside it (so a drive root never becomes the vault).
pub fn new_vault_location(folder: &Path) -> PathBuf {
    let empty = fs::read_dir(folder)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .all(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    n.starts_with('$') || n == "System Volume Information" || n == "desktop.ini" || n == "Thumbs.db"
                })
        })
        .unwrap_or(true);
    let is_root = folder.parent().is_none();
    if empty && !is_root {
        folder.to_path_buf()
    } else {
        folder.join("ModVault")
    }
}

/// A vault directly in `folder` or one level below it.
pub fn find_vault_near(folder: &Path) -> Option<PathBuf> {
    if is_vault(folder) {
        return Some(folder.to_path_buf());
    }
    sorted_subdirs(folder).into_iter().find(|d| is_vault(d))
}

/// Game profiles for the games this vault was made for.
pub fn add_starter_games(vault_root: &Path) -> Result<()> {
    let games = [
        ("repo", "R.E.P.O.", "RP", 3241660u32, "REPO", Some("REPO.exe"), "#ff8a3d", None),
        ("phasmophobia", "Phasmophobia", "PH", 739630, "Phasmophobia", Some("Phasmophobia.exe"), "#8b5cf6",
            Some("공식 모드 지원이 없는 게임이에요. 모드를 켠 채 다른 사람의 공개 방에 들어가지 않도록 주의하세요.")),
        ("reka", "REKA", "RK", 1737870, "REKA", None, "#2ee6a0", None),
    ];
    for (id, name, short, app, dir, exe, accent, notes) in games {
        let gdir = vault_root.join("games").join(id);
        if gdir.join(GAME_FILE).exists() {
            continue;
        }
        fs::create_dir_all(gdir.join("mods")).map_err(|e| Error::io(&gdir, e))?;
        let def = GameDef {
            id: id.into(),
            name: name.into(),
            steam_app_id: Some(app),
            install_dir: Some(dir.into()),
            exe: exe.map(String::from),
            accent: Some(accent.into()),
            short: Some(short.into()),
            notes: notes.map(String::from),
        };
        write_json(&gdir.join(GAME_FILE), &def)?;
    }
    Ok(())
}

/// Creates `games/<id>/game.json`.
pub fn create_game(vault_root: &Path, mut def: GameDef) -> Result<GameDef> {
    let games = vault_root.join("games");
    let wanted = slug(if def.id.is_empty() { &def.name } else { &def.id });
    def.id = unique_id(&games, &wanted, &format!("game-{}", def.steam_app_id.unwrap_or(0)));
    let dir = games.join(&def.id);
    fs::create_dir_all(dir.join("mods")).map_err(|e| Error::io(&dir, e))?;
    write_json(&dir.join(GAME_FILE), &def)?;
    Ok(def)
}

/// Creates a mod skeleton: `mods/<id>/mod.json` + empty `files/`.
pub fn create_mod(game: &VaultGame, name: &str, id: &str) -> Result<VaultMod> {
    let mods = game.dir.join("mods");
    let wanted = slug(if id.is_empty() { name } else { id });
    let id = unique_id(&mods, &wanted, "new-mod");
    let dir = mods.join(&id);
    fs::create_dir_all(dir.join("files")).map_err(|e| Error::io(&dir, e))?;
    fs::write(dir.join("files").join(".gitkeep"), "").map_err(|e| Error::io(&dir, e))?;
    let manifest = ModManifest {
        id: id.clone(),
        name: name.to_string(),
        version: "0.1.0".into(),
        author: None,
        description: Some(String::new()),
        game_version: None,
        game_build: None,
        requires: vec![],
        replaces: vec![],
        category: None,
        install: vec![InstallRule::default()],
        changelog: vec![ChangelogEntry { version: "0.1.0".into(), date: None, notes: "처음 만듦".into() }],
    };
    write_json(&dir.join(MOD_FILE), &manifest)?;
    Ok(VaultMod { manifest, dir })
}

/// Sets one top-level field of a mod.json, keeping every other field and their order.
pub fn set_manifest_field(m: &VaultMod, key: &str, value: serde_json::Value) -> Result<()> {
    let p = m.dir.join(MOD_FILE);
    let mut v: serde_json::Value = read_json(&p)?;
    if let Some(obj) = v.as_object_mut() {
        obj.insert(key.to_string(), value);
    }
    write_json(&p, &v)
}

pub const TRASH_DIR: &str = "_삭제한 모드";

/// "2026-12-03_1152" (UTC+9, the user's clock) for folder names.
pub fn stamp(unix: i64) -> String {
    let t = unix + 9 * 3600;
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}_{:02}{:02}", secs / 3600, secs % 3600 / 60)
}

/// Mods in this game that list `mod_id` in `requires` (they'd break without it).
pub fn dependents_of<'a>(game: &'a VaultGame, mod_id: &str) -> Vec<&'a VaultMod> {
    game.mods.iter().filter(|m| m.manifest.id != mod_id && m.manifest.requires.iter().any(|r| r == mod_id)).collect()
}

/// Moves a mod out of the vault into `_삭제한 모드/<game>/<mod>_<date>/` (restorable by moving it back).
pub fn trash_mod(vault_root: &Path, game: &VaultGame, mod_id: &str) -> Result<PathBuf> {
    let m = game.get_mod(mod_id).ok_or_else(|| Error::Invalid(format!("금고에 '{mod_id}' 모드가 없어요")))?;
    let dir_name = m.dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| mod_id.to_string());
    let parent = vault_root.join(TRASH_DIR).join(&game.def.id);
    fs::create_dir_all(&parent).map_err(|e| Error::io(&parent, e))?;
    let base = format!("{dir_name}_{}", stamp(crate::state::now()));
    let mut dest = parent.join(&base);
    let mut n = 2;
    while dest.exists() {
        dest = parent.join(format!("{base}_{n}"));
        n += 1;
    }
    fs::rename(&m.dir, &dest).map_err(|e| Error::io(&m.dir, e))?;
    Ok(dest)
}
