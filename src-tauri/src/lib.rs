//! Tauri layer: turns modcore into commands the UI can call.

use base64::Engine as _;
use modcore::engine::{self, ApplyReport, ChangeRequest, Ctx, HashCache, ModStatus, Roots};
use modcore::git::{self, GitStatus};
use modcore::model::{ChangelogEntry, GameDef};
use modcore::state::Store;
use modcore::steam::{self, SteamApp};
use modcore::vault::{self, Vault, VaultGame};
use modcore::workspace::{self, Workspace};
use modcore::achievements::{self, Achievement, GuideFile};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Manager, State};

struct AppState {
    store: Mutex<Store>,
    cache: std::sync::Arc<HashCache>,
    cache_file: PathBuf,
    /// Game folders that didn't answer this session (failing/stuck drive): not read again
    /// until the user asks to retry, so the app never freezes on them twice.
    stuck: Mutex<std::collections::HashSet<PathBuf>>,
    /// Games whose full file check timed out this session: shown with quick status only.
    slow: Mutex<std::collections::HashSet<String>>,
}

const VAULT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

impl AppState {
    /// Keeps file hashes for the next start, so unchanged files are never read twice.
    fn save_cache(&self) {
        let _ = self.cache.save(&self.cache_file);
    }
}

type CmdResult<T> = Result<T, String>;

fn err<E: ToString>(e: E) -> String {
    e.to_string()
}

// ------------------------------------------------------------------ views sent to the UI

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Library {
    vault: Option<VaultView>,
    vault_error: Option<String>,
    steam_root: Option<PathBuf>,
    data_dir: PathBuf,
    games: Vec<GameView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultView {
    id: String,
    name: String,
    path: PathBuf,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct InstallView {
    path: PathBuf,
    /// "steam" or "manual"
    source: &'static str,
    build_id: Option<String>,
    last_updated: Option<i64>,
    fully_installed: bool,
    exe_found: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GameView {
    id: String,
    name: String,
    steam_app_id: Option<u32>,
    accent: Option<String>,
    short: Option<String>,
    notes: Option<String>,
    dir: PathBuf,
    /// Steam's own library icon, read from the local Steam cache.
    icon: Option<String>,
    /// true while only the quick status is known (full check still running, or it timed out)
    checking: bool,
    /// the game's vault folder didn't answer (failing/stuck drive)
    unreadable: bool,
    errors: Vec<String>,
    install: Option<InstallView>,
    mods: Vec<ModView>,
    workspace: Option<Workspace>,
    /// Applied on this PC but no longer in the vault (deleted, e.g. on the other PC).
    orphans: Vec<OrphanView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrphanView {
    id: String,
    version: String,
    applied_at: i64,
    file_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModView {
    id: String,
    name: String,
    version: String,
    author: Option<String>,
    description: Option<String>,
    game_version: Option<String>,
    game_build: Option<String>,
    requires: Vec<String>,
    replaces: Vec<String>,
    changelog: Vec<ChangelogEntry>,
    category: Option<String>,
    /// `icon.svg` / `icon.png` / `icon.webp` / `icon.jpg` next to mod.json, as a data URL.
    icon: Option<String>,
    dir: PathBuf,
    status: ModStatus,
}

// ------------------------------------------------------------------ helpers

/// Finds the vault: saved path first, then (drive letter changed?) a drive scan by vault id.
/// Game folders that don't answer in time are listed as unreadable instead of freezing the app.
fn resolve_vault(st: &AppState, store: &mut Store) -> Result<Option<Vault>, String> {
    let open = |p: &std::path::Path| -> Result<Option<Vault>, String> {
        let skip = st.stuck.lock().unwrap().clone();
        let (v, stuck) = vault::load_resilient(p, VAULT_TIMEOUT, &skip).map_err(err)?;
        st.stuck.lock().unwrap().extend(stuck);
        Ok(Some(v))
    };
    let cfg = &store.state.config;
    if let Some(p) = cfg.vault_path.clone().filter(|p| vault::is_vault(p)) {
        return open(&p);
    }
    if let Some(id) = cfg.vault_id.clone() {
        if let Some((p, _)) = vault::find_vaults().into_iter().find(|(_, info)| info.id == id) {
            store.state.config.vault_path = Some(p.clone());
            store.save().map_err(err)?;
            return open(&p);
        }
    }
    Ok(None)
}

fn current_vault(st: &AppState, store: &mut Store) -> Result<Vault, String> {
    resolve_vault(st, store)?.ok_or_else(|| "모드 금고(외장하드)가 연결되어 있지 않아요".to_string())
}

fn steam_libraries(store: &Store) -> (Option<PathBuf>, Vec<PathBuf>) {
    let root = store.state.config.steam_path.clone().filter(|p| p.exists()).or_else(steam::steam_root);
    let libs = root.as_deref().map(steam::library_folders).unwrap_or_default();
    (root, libs)
}

fn locate_game(store: &Store, def: &GameDef, libs: &[PathBuf]) -> Option<InstallView> {
    let steam_app: Option<SteamApp> = steam::find_app(libs, def.steam_app_id, def.install_dir.as_deref());
    let exe_check = |p: &Path| def.exe.as_ref().map(|exe| p.join(exe).is_file());
    if let Some(manual) = store.state.config.game_paths.get(&def.id).filter(|p| p.is_dir()) {
        return Some(InstallView {
            path: manual.clone(),
            source: "manual",
            build_id: steam_app.as_ref().and_then(|a| a.build_id.clone()),
            last_updated: steam_app.as_ref().and_then(|a| a.last_updated),
            fully_installed: true,
            exe_found: exe_check(manual),
        });
    }
    steam_app.map(|a| InstallView {
        exe_found: exe_check(&a.path),
        path: a.path,
        source: "steam",
        build_id: a.build_id,
        last_updated: a.last_updated,
        fully_installed: a.fully_installed,
    })
}

fn cover_data_url(p: &Path) -> Option<String> {
    let bytes = std::fs::read(p).ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mime = match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// A mod's own icon file, if it has one. Small files only: it is sent to the screen on every refresh.
fn mod_icon(dir: &Path) -> Option<String> {
    for (name, mime) in [("icon.svg", "image/svg+xml"), ("icon.png", "image/png"), ("icon.webp", "image/webp"), ("icon.jpg", "image/jpeg")] {
        let p = dir.join(name);
        let Ok(meta) = std::fs::metadata(&p) else { continue };
        if !meta.is_file() || meta.len() > 512 * 1024 {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&p) {
            return Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)));
        }
    }
    None
}

// ------------------------------------------------------------------ commands

#[tauri::command]
async fn load_library(state: State<'_, AppState>, quick: Option<bool>) -> CmdResult<Library> {
    let quick = quick.unwrap_or(false);
    let mut store = state.store.lock().unwrap();
    let (vault, vault_error) = match resolve_vault(&state, &mut store) {
        Ok(v) => (v, None),
        Err(e) => (None, Some(e)),
    };
    let (steam_root, libs) = steam_libraries(&store);
    let mut games = Vec::new();
    if let Some(v) = &vault {
        let installs: Vec<Option<InstallView>> = v.games.iter().map(|g| locate_game(&store, &g.def, &libs)).collect();

        // Full check: every game on its own thread with a time limit, so one slow or failing
        // folder can't hold up the rest. Games that run out of time show the quick status.
        let mut full: Vec<Option<(Vec<ModStatus>, Option<Workspace>)>> = vec![None; v.games.len()];
        if !quick {
            let slow = state.slow.lock().unwrap().clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let mut pending = 0;
            for (i, g) in v.games.iter().enumerate() {
                if g.unreadable || slow.contains(&g.def.id) {
                    continue;
                }
                pending += 1;
                let (g, tx, cache) = (g.clone(), tx.clone(), state.cache.clone());
                let install_path = installs[i].as_ref().map(|x| x.path.clone());
                let applied = store.state.applied.get(&g.def.id).cloned();
                std::thread::spawn(move || {
                    let roots = Roots::system(install_path.clone());
                    let statuses = g
                        .mods
                        .iter()
                        .map(|m| engine::mod_status(m, &roots, applied.as_ref().and_then(|a| a.get(&m.manifest.id)), &cache))
                        .collect();
                    let ws = install_path.and_then(|p| workspace::scan(&p, &g, &cache));
                    let _ = tx.send((i, statuses, ws));
                });
            }
            drop(tx);
            let deadline = std::time::Instant::now() + CHECK_TIMEOUT;
            while pending > 0 {
                match rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                    Ok((i, st, ws)) => {
                        full[i] = Some((st, ws));
                        pending -= 1;
                    }
                    Err(_) => break,
                }
            }
            let mut slow = state.slow.lock().unwrap();
            for (i, g) in v.games.iter().enumerate() {
                if full[i].is_none() && !g.unreadable {
                    slow.insert(g.def.id.clone());
                }
            }
        }
        let slow = state.slow.lock().unwrap().clone();

        for (i, g) in v.games.iter().enumerate() {
            let install = installs[i].clone();
            let art = match (&steam_root, g.def.steam_app_id) {
                (Some(root), Some(id)) => steam::local_art(root, id),
                _ => steam::SteamArt::default(),
            };
            let applied = store.state.applied.get(&g.def.id);
            let (statuses, ws) = match full[i].take() {
                Some((st, ws)) => (Some(st), ws),
                None => (None, None),
            };
            let mut errors = g.errors.clone();
            if !quick && statuses.is_none() && slow.contains(&g.def.id) {
                errors.push("이 게임의 모드 파일을 확인하는 데 너무 오래 걸려서 건너뛰었어요. 드라이브가 느리거나 응답하지 않는 파일이 있을 수 있어요".into());
            }
            let mods = g
                .mods
                .iter()
                .enumerate()
                .map(|(mi, m)| {
                    let rec = applied.and_then(|a| a.get(&m.manifest.id));
                    let mf = &m.manifest;
                    ModView {
                        id: mf.id.clone(),
                        name: mf.name.clone(),
                        version: mf.version.clone(),
                        author: mf.author.clone(),
                        description: mf.description.clone(),
                        game_version: mf.game_version.clone(),
                        game_build: mf.game_build.clone(),
                        requires: mf.requires.clone(),
                        replaces: mf.replaces.clone(),
                        changelog: mf.changelog.clone(),
                        category: mf.category.clone().filter(|c| !c.trim().is_empty()),
                        icon: mod_icon(&m.dir),
                        dir: m.dir.clone(),
                        status: statuses.as_ref().and_then(|s| s.get(mi).cloned()).unwrap_or_else(|| engine::quick_status(m, rec)),
                    }
                })
                .collect();
            games.push(GameView {
                id: g.def.id.clone(),
                name: g.def.name.clone(),
                steam_app_id: g.def.steam_app_id,
                accent: g.def.accent.clone(),
                short: g.def.short.clone(),
                notes: g.def.notes.clone(),
                dir: g.dir.clone(),
                icon: art.icon.as_deref().and_then(cover_data_url),
                checking: quick || statuses.is_none(),
                unreadable: g.unreadable,
                errors,
                workspace: ws,
                orphans: if g.unreadable {
                    vec![]
                } else {
                    applied
                        .map(|a| {
                            a.iter()
                                .filter(|(id, _)| g.get_mod(id).is_none())
                                .map(|(id, r)| OrphanView { id: id.clone(), version: r.version.clone(), applied_at: r.applied_at, file_count: r.files.len() })
                                .collect()
                        })
                        .unwrap_or_default()
                },
                install,
                mods,
            });
        }
    }
    if !quick {
        state.save_cache();
    }
    Ok(Library {
        vault: vault.map(|v| VaultView { id: v.info.id, name: v.info.name, path: v.root }),
        vault_error,
        steam_root,
        data_dir: store.dir.clone(),
        games,
    })
}

/// Forgets which folders/games timed out this session so the next load tries them again.
#[tauri::command]
async fn retry_stuck(state: State<'_, AppState>) -> CmdResult<()> {
    state.stuck.lock().unwrap().clear();
    state.slow.lock().unwrap().clear();
    Ok(())
}

/// Big background art for one game (vault cover.jpg, else Steam's library hero), loaded only
/// for the game on screen.
#[tauri::command]
async fn game_art(state: State<'_, AppState>, game_id: String) -> CmdResult<Option<String>> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    if let Some(c) = game.cover.as_deref().and_then(cover_data_url) {
        return Ok(Some(c));
    }
    let (root, _) = steam_libraries(&store);
    Ok(match (root, game.def.steam_app_id) {
        (Some(r), Some(id)) => {
            let art = steam::local_art(&r, id);
            art.hero.as_deref().or(art.header.as_deref()).and_then(cover_data_url)
        }
        _ => None,
    })
}

#[tauri::command]
async fn apply_changes(state: State<'_, AppState>, game_id: String, request: ChangeRequest) -> CmdResult<ApplyReport> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs).ok_or("이 PC에서 게임 설치 폴더를 찾지 못했어요")?;
    let roots = Roots::system(Some(install.path.clone()));
    let ctx = Ctx {
        game,
        roots: &roots,
        cache: &state.cache,
        backup_dir: store.backup_root().join(&game_id),
        game_build: install.build_id.clone(),
    };
    let mut applied = store.state.applied.get(&game_id).cloned().unwrap_or_default();
    let mut persist = |a: &modcore::state::GameApplied| -> modcore::Result<()> {
        store.state.applied.insert(game_id.clone(), a.clone());
        store.save()
    };
    let report = engine::apply_changes(&ctx, &mut applied, &request, &mut persist).map_err(err);
    state.save_cache();
    let report = report?;
    // keep the status table in the Claude workspace current
    if workspace::ws_dir(&install.path).is_dir() {
        let _ = write_workspace(&store, game, &install, &state.cache);
    }
    Ok(report)
}

/// Status of each vault mod on this PC, in words, for CLAUDE.md.
fn status_words(store: &Store, game: &VaultGame, install: &InstallView, cache: &HashCache) -> Vec<(String, String, String, String)> {
    let roots = Roots::system(Some(install.path.clone()));
    let applied = store.state.applied.get(&game.def.id);
    game.mods
        .iter()
        .map(|m| {
            let st = engine::mod_status(m, &roots, applied.and_then(|a| a.get(&m.manifest.id)), cache);
            let word = match st.state {
                engine::ApplyState::Applied if st.damaged => "적용됨 (게임 업데이트로 일부 파일이 바뀜)".to_string(),
                engine::ApplyState::Applied => format!("적용됨 (v{})", st.applied_version.unwrap_or_default()),
                engine::ApplyState::AppliedUntracked => "파일은 있지만 앱 기록 없음".to_string(),
                engine::ApplyState::NotApplied => "꺼짐".to_string(),
            };
            (m.manifest.id.clone(), m.manifest.name.clone(), m.manifest.version.clone(), word)
        })
        .collect()
}

fn write_workspace(store: &Store, game: &VaultGame, install: &InstallView, cache: &HashCache) -> Result<PathBuf, String> {
    let info = workspace::GameInfo {
        name: &game.def.name,
        game_dir: &install.path,
        build: install.build_id.as_deref(),
        mods: status_words(store, game, install, cache),
    };
    workspace::prepare(&install.path, game, &info, cache).map_err(err)
}

/// Creates `_ModVault` in the game folder (rules for Claude + working copies of the mods).
#[tauri::command]
async fn prepare_workspace(state: State<'_, AppState>, game_id: String) -> CmdResult<PathBuf> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs).ok_or("이 PC에서 게임 설치 폴더를 찾지 못했어요")?;
    write_workspace(&store, game, &install, &state.cache)
}

/// Saves a mod Claude finished into the vault, and registers it as applied when the game
/// folder already holds exactly those files.
#[tauri::command]
async fn upload_workspace_mod(state: State<'_, AppState>, game_id: String, mod_id: String) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs).ok_or("이 PC에서 게임 설치 폴더를 찾지 못했어요")?;
    let version = workspace::upload(&install.path, game, &mod_id, &state.cache).map_err(err)?;

    let skip = state.stuck.lock().unwrap().clone();
    let (vault, _) = vault::load_resilient(&vault.root, VAULT_TIMEOUT, &skip).map_err(err)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let m = game.get_mod(&mod_id).ok_or("저장한 모드를 다시 읽지 못했어요")?;
    let roots = Roots::system(Some(install.path.clone()));
    let ctx = Ctx {
        game,
        roots: &roots,
        cache: &state.cache,
        backup_dir: store.backup_root().join(&game_id),
        game_build: install.build_id.clone(),
    };
    let mut applied = store.state.applied.get(&game_id).cloned().unwrap_or_default();
    let originals = workspace::ws_dir(&install.path).join("originals");
    let adopted = engine::adopt(&ctx, &mut applied, m, &originals);
    store.state.applied.insert(game_id.clone(), applied);
    store.save().map_err(err)?;
    let _ = write_workspace(&store, game, &install, &state.cache);
    Ok(match adopted {
        Ok(true) => format!("v{version}을 금고에 저장하고, 게임에 들어 있는 파일을 이 PC의 적용 기록으로 등록했어요"),
        Ok(false) => format!("v{version}을 금고에 저장했어요. 게임 폴더의 파일과 달라서 적용은 하지 않았어요. 체크하고 적용을 누르면 들어가요"),
        Err(e) => format!("v{version}을 금고에 저장했어요. 적용 기록 등록은 실패했어요: {e}"),
    })
}

/// Throws away edits in a working copy and replaces it with the vault version.
#[tauri::command]
async fn reset_workspace_mod(state: State<'_, AppState>, game_id: String, mod_id: String) -> CmdResult<()> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let m = game.get_mod(&mod_id).ok_or("금고에 이 모드가 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs).ok_or("이 PC에서 게임 설치 폴더를 찾지 못했어요")?;
    let wdir = workspace::ws_dir(&install.path).join("mods").join(&mod_id);
    workspace::refresh_from_vault(&wdir, m, &state.cache).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FoundVault {
    path: PathBuf,
    name: String,
    id: String,
}

#[tauri::command]
async fn find_vaults() -> CmdResult<Vec<FoundVault>> {
    Ok(vault::find_vaults().into_iter().map(|(path, i)| FoundVault { path, name: i.name, id: i.id }).collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultPick {
    /// false: no vault there, the UI offers to create one
    connected: bool,
    path: PathBuf,
}

#[tauri::command]
async fn set_vault_path(state: State<'_, AppState>, path: String) -> CmdResult<VaultPick> {
    let picked = PathBuf::from(&path);
    let Some(p) = vault::find_vault_near(&picked) else {
        return Ok(VaultPick { connected: false, path: vault::new_vault_location(&picked) });
    };
    let (v, _) = vault::load_resilient(&p, VAULT_TIMEOUT, &Default::default()).map_err(err)?;
    let mut store = state.store.lock().unwrap();
    store.state.config.vault_path = Some(p.clone());
    store.state.config.vault_id = Some(v.info.id);
    store.save().map_err(err)?;
    Ok(VaultPick { connected: true, path: p })
}

/// Makes a new vault in (or under) the picked folder. Returns where it was made.
#[tauri::command]
async fn create_vault(state: State<'_, AppState>, path: String, name: String, starter: bool) -> CmdResult<PathBuf> {
    let picked = PathBuf::from(&path);
    let p = if vault::is_vault(&picked) { picked } else { vault::new_vault_location(&picked) };
    let info = vault::create(&p, &name).map_err(err)?;
    if starter {
        vault::add_starter_games(&p).map_err(err)?;
    }
    let mut store = state.store.lock().unwrap();
    store.state.config.vault_path = Some(p.clone());
    store.state.config.vault_id = Some(info.id);
    store.save().map_err(err)?;
    Ok(p)
}

#[tauri::command]
async fn set_game_path(state: State<'_, AppState>, game_id: String, path: Option<String>) -> CmdResult<()> {
    let mut store = state.store.lock().unwrap();
    match path {
        Some(p) => {
            let p = PathBuf::from(p);
            if !p.is_dir() {
                return Err("폴더가 존재하지 않아요".into());
            }
            store.state.config.game_paths.insert(game_id, p);
        }
        None => {
            store.state.config.game_paths.remove(&game_id);
        }
    }
    store.save().map_err(err)
}

/// Records the current Steam build in mod.json: "this mod works on this game version".
#[tauri::command]
async fn mark_verified(state: State<'_, AppState>, game_id: String, mod_id: String) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let m = game.get_mod(&mod_id).ok_or("모드를 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let build = locate_game(&store, &game.def, &libs)
        .and_then(|i| i.build_id)
        .ok_or("현재 게임 빌드를 알 수 없어요 (Steam 게임만 지원)")?;
    vault::set_manifest_field(m, "gameBuild", serde_json::Value::String(build.clone())).map_err(err)?;
    Ok(build)
}

#[tauri::command]
async fn create_mod(state: State<'_, AppState>, game_id: String, name: String, id: String) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let m = vault::create_mod(game, &name, &id).map_err(err)?;
    let _ = tauri_plugin_opener::open_path(m.dir.to_string_lossy().to_string(), None::<&str>);
    Ok(m.manifest.id)
}

#[tauri::command]
async fn create_game(state: State<'_, AppState>, def: GameDef) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    vault::create_game(&vault.root, def).map(|d| d.id).map_err(err)
}

#[tauri::command]
async fn open_path(path: String) -> CmdResult<()> {
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(err)
}

#[tauri::command]
async fn open_url(url: String) -> CmdResult<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("웹 주소만 열 수 있어요".into());
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(err)
}

#[tauri::command]
async fn launch_game(app_id: u32) -> CmdResult<()> {
    tauri_plugin_opener::open_url(format!("steam://rungameid/{app_id}"), None::<&str>).map_err(err)
}

#[tauri::command]
async fn git_status(state: State<'_, AppState>) -> CmdResult<GitStatus> {
    let mut store = state.store.lock().unwrap();
    Ok(match resolve_vault(&state, &mut store)? {
        Some(v) => git::status(&v.root),
        None => GitStatus::default(),
    })
}

#[tauri::command]
async fn git_backup(state: State<'_, AppState>, message: String) -> CmdResult<String> {
    // the upload can take minutes: don't hold the store (and the whole app) meanwhile
    let root = {
        let mut store = state.store.lock().unwrap();
        current_vault(&state, &mut store)?.root
    };
    tauri::async_runtime::spawn_blocking(move || git::backup(&root, &message)).await.map_err(|e| e.to_string())?.map_err(err)
}

#[tauri::command]
async fn git_pull(state: State<'_, AppState>) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let v = current_vault(&state, &mut store)?;
    git::pull(&v.root).map_err(err)
}

#[tauri::command]
async fn git_init(state: State<'_, AppState>, remote: Option<String>) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let v = current_vault(&state, &mut store)?;
    git::init(&v.root, remote.as_deref()).map_err(err)
}

/// Removes a mod from the vault: turns it off on this PC first (originals restored), then moves
/// its folder to the vault's `_삭제한 모드` folder, and drops the Claude working copy.
#[tauri::command]
async fn delete_mod(state: State<'_, AppState>, game_id: String, mod_id: String) -> CmdResult<String> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let m = game.get_mod(&mod_id).ok_or("금고에 이 모드가 없어요")?;
    let deps: Vec<String> = vault::dependents_of(game, &mod_id).iter().map(|d| d.manifest.name.clone()).collect();
    if !deps.is_empty() {
        return Err(format!("{}가 이 모드를 필요로 해서 지울 수 없어요. 그 모드를 먼저 지우거나 mod.json의 requires를 고쳐 주세요", deps.join(", ")));
    }
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs);
    if let Some(inst) = &install {
        let roots = Roots::system(Some(inst.path.clone()));
        let rec = store.state.applied.get(&game_id).and_then(|a| a.get(&mod_id));
        let on = engine::mod_status(m, &roots, rec, &state.cache).is_on();
        if on {
            let ctx = Ctx { game, roots: &roots, cache: &state.cache, backup_dir: store.backup_root().join(&game_id), game_build: inst.build_id.clone() };
            let mut applied = store.state.applied.get(&game_id).cloned().unwrap_or_default();
            let req = ChangeRequest { enable: vec![], disable: vec![mod_id.clone()], allow_untracked_removal: true };
            let mut persist = |a: &modcore::state::GameApplied| -> modcore::Result<()> {
                store.state.applied.insert(game_id.clone(), a.clone());
                store.save()
            };
            let rep = engine::apply_changes(&ctx, &mut applied, &req, &mut persist).map_err(err)?;
            if !rep.errors.is_empty() {
                return Err(format!("게임에서 먼저 끄지 못해서 지우지 않았어요: {}", rep.errors.join(" / ")));
            }
        }
    } else if store.state.applied.get(&game_id).is_some_and(|a| a.contains_key(&mod_id)) {
        return Err("이 PC에 켜져 있는데 게임 폴더를 찾지 못했어요. 게임 경로를 먼저 지정해 주세요".into());
    }
    let dest = vault::trash_mod(&vault.root, game, &mod_id).map_err(err)?;
    if let Some(inst) = &install {
        let _ = workspace::remove_working_copy(&inst.path, &mod_id);
        let skip = state.stuck.lock().unwrap().clone();
    let (vault, _) = vault::load_resilient(&vault.root, VAULT_TIMEOUT, &skip).map_err(err)?;
        if let Some(g) = vault.game(&game_id) {
            if workspace::ws_dir(&inst.path).is_dir() {
                let _ = write_workspace(&store, g, inst, &state.cache);
            }
        }
    }
    Ok(dest.to_string_lossy().to_string())
}

/// Drops a Claude working copy (used for mods that were deleted from the vault).
#[tauri::command]
async fn discard_working_copy(state: State<'_, AppState>, game_id: String, mod_id: String) -> CmdResult<()> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs).ok_or("이 PC에서 게임 설치 폴더를 찾지 못했어요")?;
    workspace::remove_working_copy(&install.path, &mod_id).map_err(err)
}

/// Takes a mod that was deleted from the vault out of this PC's game folder (restores originals).
#[tauri::command]
async fn remove_orphan(state: State<'_, AppState>, game_id: String, mod_id: String) -> CmdResult<ApplyReport> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let install = locate_game(&store, &game.def, &libs).ok_or("이 PC에서 게임 설치 폴더를 찾지 못했어요")?;
    let roots = Roots::system(Some(install.path.clone()));
    let ctx = Ctx { game, roots: &roots, cache: &state.cache, backup_dir: store.backup_root().join(&game_id), game_build: install.build_id.clone() };
    let mut applied = store.state.applied.get(&game_id).cloned().unwrap_or_default();
    let req = ChangeRequest { enable: vec![], disable: vec![mod_id], allow_untracked_removal: false };
    let mut persist = |a: &modcore::state::GameApplied| -> modcore::Result<()> {
        store.state.applied.insert(game_id.clone(), a.clone());
        store.save()
    };
    engine::apply_changes(&ctx, &mut applied, &req, &mut persist).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AchievementsView {
    /// false: no achievements to show; `reason` says why
    available: bool,
    steam_unlocked: Option<u32>,
    steam_total: Option<u32>,
    reason: Option<String>,
    progress_known: bool,
    items: Vec<Achievement>,
    guides: Option<GuideFile>,
    guide_error: Option<String>,
    /// guides Claude wrote in the game folder's _ModVault that differ from the vault's
    incoming: usize,
    workspace: bool,
}

fn guide_paths(store: &Store, game: &VaultGame, libs: &[PathBuf]) -> (PathBuf, Option<PathBuf>) {
    let vault_file = game.dir.join(achievements::GUIDE_FILE);
    let ws_file = locate_game(store, &game.def, libs)
        .map(|i| workspace::ws_dir(&i.path))
        .filter(|d| d.is_dir())
        .map(|d| d.join(achievements::GUIDE_FILE));
    (vault_file, ws_file)
}

/// Remaining/unlocked achievements from the local Steam cache, plus saved guides.
#[tauri::command]
async fn get_achievements(state: State<'_, AppState>, game_id: String) -> CmdResult<AchievementsView> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (steam_root, libs) = steam_libraries(&store);
    let (vault_file, ws_file) = guide_paths(&store, game, &libs);
    let mut view = AchievementsView {
        available: false,
        steam_unlocked: None,
        steam_total: None,
        reason: None,
        progress_known: false,
        items: vec![],
        guides: None,
        guide_error: None,
        incoming: 0,
        workspace: ws_file.is_some(),
    };
    match achievements::read_guides(&vault_file) {
        Ok(g) => view.guides = g,
        Err(e) => view.guide_error = Some(e.to_string()),
    }
    if let Some(wf) = &ws_file {
        match achievements::read_guides(wf) {
            Ok(Some(inc)) => view.incoming = achievements::incoming_changes(view.guides.as_ref(), &inc),
            Ok(None) => {}
            Err(e) => view.guide_error = Some(format!("Claude가 쓴 공략 파일을 읽지 못했어요: {e}")),
        }
    }
    let (Some(root), Some(app_id)) = (steam_root, game.def.steam_app_id) else {
        view.reason = Some(if game.def.steam_app_id.is_none() {
            "이 게임 프로필에 Steam 앱 ID가 없어요. game.json에 steamAppId를 적으면 도전과제를 읽을 수 있어요".into()
        } else {
            "이 PC에서 Steam을 찾지 못했어요".into()
        });
        return Ok(view);
    };
    let owned_dlc: std::collections::HashSet<u32> = steam::find_app(&libs, Some(app_id), game.def.install_dir.as_deref())
        .map(|a| a.installed_dlc.into_iter().collect())
        .unwrap_or_default();
    match achievements::read(&root, app_id, &owned_dlc) {
        Ok(list) if list.items.is_empty() => view.reason = Some("이 게임에는 Steam 도전과제가 없어요".into()),
        Ok(list) => {
            view.available = true;
            view.progress_known = list.progress_known;
            view.steam_unlocked = list.steam_unlocked;
            view.steam_total = list.steam_total;
            view.items = list.items;
        }
        Err(_) => {
            view.reason = Some(
                "Steam에 이 게임의 도전과제 정보가 아직 없어요. Steam 라이브러리에서 이 게임의 도전과제 화면을 한 번 열거나 게임을 한 번 실행하면 생겨요".into(),
            )
        }
    }
    Ok(view)
}

/// Copies the guides Claude wrote (game folder `_ModVault/achievements.json`) into the vault.
#[tauri::command]
async fn save_incoming_guides(state: State<'_, AppState>, game_id: String) -> CmdResult<usize> {
    let mut store = state.store.lock().unwrap();
    let vault = current_vault(&state, &mut store)?;
    let game = vault.game(&game_id).ok_or("게임을 찾을 수 없어요")?;
    let (_, libs) = steam_libraries(&store);
    let (vault_file, ws_file) = guide_paths(&store, game, &libs);
    let ws_file = ws_file.ok_or("Claude 작업 폴더가 없어요")?;
    let inc = achievements::read_guides(&ws_file).map_err(err)?.ok_or("Claude가 쓴 공략 파일이 없어요")?;
    achievements::merge_guides(&vault_file, &inc).map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let store = Store::open(&dir).map_err(|e| e.to_string())?;
            let cache_file = dir.join("hash-cache.json");
            app.manage(AppState {
                store: Mutex::new(store),
                cache: std::sync::Arc::new(HashCache::load(&cache_file)),
                cache_file,
                stuck: Default::default(),
                slow: Default::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_library,
            game_art,
            retry_stuck,
            apply_changes,
            find_vaults,
            set_vault_path,
            create_vault,
            set_game_path,
            mark_verified,
            create_mod,
            create_game,
            open_path,
            launch_game,
            open_url,
            git_status,
            git_backup,
            git_pull,
            git_init,
            prepare_workspace,
            upload_workspace_mod,
            reset_workspace_mod,
            get_achievements,
            delete_mod,
            remove_orphan,
            discard_working_copy,
            save_incoming_guides
        ])
        .run(tauri::generate_context!())
        .expect("ModVault 실행 중 오류");
}
