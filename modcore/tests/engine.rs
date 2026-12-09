use modcore::engine::*;
use modcore::model::*;
use modcore::state::GameApplied;
use modcore::vault;
use std::fs;
use std::path::{Path, PathBuf};

struct Env {
    _t: tempfile::TempDir,
    vault: PathBuf,
    game: PathBuf,
    local_low: PathBuf,
    backups: PathBuf,
}

fn w(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}
fn r(p: &Path) -> String {
    fs::read_to_string(p).unwrap()
}

fn env() -> Env {
    let t = tempfile::tempdir().unwrap();
    let vault = t.path().join("ModVault");
    let game = t.path().join("steamapps/common/REKA");
    let local_low = t.path().join("LocalLow");
    let backups = t.path().join("backups/reka");
    vault::create(&vault, "테스트 금고").unwrap();
    w(&vault.join("games/reka/game.json"), r#"{ "name": "REKA", "steamAppId": 1737870 }"#);
    // translation mod: replaces a game file and adds a new one in a new folder
    w(
        &vault.join("games/reka/mods/korean/mod.json"),
        r#"{ "name": "REKA 한글 번역", "version": "1.0.0", "gameBuild": 111,
             "install": [ {"from": "files", "root": "game", "to": ""},
                          {"from": "save", "root": "localLow", "to": "Emberstorm/REKA"} ] }"#,
    );
    w(&vault.join("games/reka/mods/korean/files/Data/lang.txt"), "한국어 v1");
    w(&vault.join("games/reka/mods/korean/files/Data/Fonts/ko/font.ttf"), "FONT");
    w(&vault.join("games/reka/mods/korean/save/settings.cfg"), "lang=ko");
    // game original
    w(&game.join("Data/lang.txt"), "english original");
    w(&game.join("REKA.exe"), "exe");
    fs::create_dir_all(&local_low).unwrap();
    Env { _t: t, vault, game, local_low, backups }
}

fn roots(e: &Env) -> Roots {
    Roots { game: Some(e.game.clone()), local_low: Some(e.local_low.clone()), ..Default::default() }
}

fn run(e: &Env, applied: &mut GameApplied, enable: &[&str], disable: &[&str]) -> ApplyReport {
    let v = vault::load(&e.vault).unwrap();
    let g = v.game("reka").unwrap();
    let roots = roots(e);
    let cache = HashCache::default();
    let ctx = Ctx { game: g, roots: &roots, cache: &cache, backup_dir: e.backups.clone(), game_build: Some("111".into()) };
    let req = ChangeRequest {
        enable: enable.iter().map(|s| s.to_string()).collect(),
        disable: disable.iter().map(|s| s.to_string()).collect(),
        allow_untracked_removal: false,
    };
    apply_changes(&ctx, applied, &req, &mut |_| Ok(())).unwrap()
}

fn status(e: &Env, applied: &GameApplied, id: &str) -> ModStatus {
    let v = vault::load(&e.vault).unwrap();
    let g = v.game("reka").unwrap();
    mod_status(g.get_mod(id).unwrap(), &roots(e), applied.get(id), &HashCache::default())
}

#[test]
fn loads_vault_and_files() {
    let e = env();
    let v = vault::load(&e.vault).unwrap();
    let g = v.game("reka").unwrap();
    assert_eq!(g.def.steam_app_id, Some(1737870));
    let m = g.get_mod("korean").unwrap();
    assert_eq!(m.manifest.game_build.as_deref(), Some("111"));
    let files = vault::mod_files(m).unwrap();
    let names: Vec<String> = files.iter().map(|f| f.target.display()).collect();
    assert!(names.contains(&"Data/lang.txt".to_string()));
    assert!(names.contains(&"[localLow] Emberstorm/REKA/settings.cfg".to_string()));
    assert!(!names.iter().any(|n| n.contains("mod.json")));
}

#[test]
fn install_backup_and_restore() {
    let e = env();
    let mut applied = GameApplied::new();
    assert_eq!(status(&e, &applied, "korean").state, ApplyState::NotApplied);

    let rep = run(&e, &mut applied, &["korean"], &[]);
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(r(&e.game.join("Data/lang.txt")), "한국어 v1");
    assert_eq!(r(&e.game.join("Data/Fonts/ko/font.ttf")), "FONT");
    assert_eq!(r(&e.local_low.join("Emberstorm/REKA/settings.cfg")), "lang=ko");
    assert_eq!(r(&e.backups.join("korean/game/Data/lang.txt")), "english original");
    let st = status(&e, &applied, "korean");
    assert_eq!(st.state, ApplyState::Applied);
    assert!(!st.outdated && !st.damaged);

    let rep = run(&e, &mut applied, &[], &["korean"]);
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(r(&e.game.join("Data/lang.txt")), "english original");
    assert!(!e.game.join("Data/Fonts").exists(), "created folders are removed");
    assert!(!e.local_low.join("Emberstorm").exists());
    assert!(!e.backups.join("korean").exists());
    assert!(applied.is_empty());
}

#[test]
fn detects_update_and_damage_then_repairs() {
    let e = env();
    let mut applied = GameApplied::new();
    run(&e, &mut applied, &["korean"], &[]);

    // new version in the vault
    w(&e.vault.join("games/reka/mods/korean/files/Data/lang.txt"), "한국어 v2");
    let st = status(&e, &applied, "korean");
    assert!(st.outdated);

    // game update overwrites the translated file with a new original
    w(&e.game.join("Data/lang.txt"), "english original (patch 2)");
    let st = status(&e, &applied, "korean");
    assert!(st.damaged);
    assert_eq!(st.damaged_files, vec!["Data/lang.txt".to_string()]);

    // re-apply: the patched original becomes the new backup
    let rep = run(&e, &mut applied, &["korean"], &[]);
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(r(&e.game.join("Data/lang.txt")), "한국어 v2");
    let st = status(&e, &applied, "korean");
    assert!(!st.outdated && !st.damaged);

    run(&e, &mut applied, &[], &["korean"]);
    assert_eq!(r(&e.game.join("Data/lang.txt")), "english original (patch 2)");
}

#[test]
fn conflicts_and_requirements() {
    let e = env();
    w(&e.vault.join("games/reka/mods/other/mod.json"), r#"{ "name": "다른 번역", "requires": [] }"#);
    w(&e.vault.join("games/reka/mods/other/files/Data/lang.txt"), "other");
    w(&e.vault.join("games/reka/mods/addon/mod.json"), r#"{ "name": "추가 기능", "requires": ["korean"] }"#);
    w(&e.vault.join("games/reka/mods/addon/files/addon.txt"), "addon");

    let mut applied = GameApplied::new();
    // addon needs korean
    let v = vault::load(&e.vault).unwrap();
    let g = v.game("reka").unwrap();
    let roots = roots(&e);
    let cache = HashCache::default();
    let ctx = Ctx { game: g, roots: &roots, cache: &cache, backup_dir: e.backups.clone(), game_build: None };
    let req = ChangeRequest { enable: vec!["addon".into()], ..Default::default() };
    assert!(apply_changes(&ctx, &mut applied, &req, &mut |_| Ok(())).is_err());

    // enabling both at once orders korean first
    let rep = run(&e, &mut applied, &["addon", "korean"], &[]);
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(rep.log[0], "켰어요: REKA 한글 번역 v1.0.0");

    // can't remove korean while addon is on
    let req = ChangeRequest { disable: vec!["korean".into()], ..Default::default() };
    let v = vault::load(&e.vault).unwrap();
    let ctx = Ctx { game: v.game("reka").unwrap(), roots: &roots, cache: &cache, backup_dir: e.backups.clone(), game_build: None };
    assert!(apply_changes(&ctx, &mut applied, &req, &mut |_| Ok(())).is_err());

    // other touches the same file as korean
    let rep = run(&e, &mut applied, &["other"], &[]);
    assert_eq!(rep.errors.len(), 1);
    assert!(rep.errors[0].contains("같은 파일"), "{}", rep.errors[0]);
    assert_eq!(r(&e.game.join("Data/lang.txt")), "한국어 v1");
}

#[test]
fn untracked_detection() {
    let e = env();
    // user copied the mod by hand earlier
    w(&e.game.join("Data/lang.txt"), "한국어 v1");
    w(&e.game.join("Data/Fonts/ko/font.ttf"), "FONT");
    w(&e.local_low.join("Emberstorm/REKA/settings.cfg"), "lang=ko");
    let applied = GameApplied::new();
    assert_eq!(status(&e, &applied, "korean").state, ApplyState::AppliedUntracked);
}

#[test]
fn rejects_path_traversal() {
    assert!(vault::clean_rel("../../Windows").is_err());
    assert!(vault::clean_rel("C:/Windows").is_err() || cfg!(not(windows)));
    assert_eq!(vault::clean_rel("BepInEx\\plugins/").unwrap(), "BepInEx/plugins");
}

#[test]
fn single_file_rule() {
    let e = env();
    w(
        &e.vault.join("games/reka/mods/pak/mod.json"),
        r#"{ "name": "Pak", "install": [ {"from": "build/ko.pak", "to": "Content/Paks/~mods/ko_P.pak"} ] }"#,
    );
    w(&e.vault.join("games/reka/mods/pak/build/ko.pak"), "PAK");
    let mut applied = GameApplied::new();
    let rep = run(&e, &mut applied, &["pak"], &[]);
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(r(&e.game.join("Content/Paks/~mods/ko_P.pak")), "PAK");
}

#[test]
fn create_and_mark() {
    let e = env();
    let v = vault::load(&e.vault).unwrap();
    let m = vault::create_mod(v.game("reka").unwrap(), "새 한글 패치", "").unwrap();
    assert_eq!(m.manifest.id, "new-mod");
    vault::set_manifest_field(&m, "gameBuild", serde_json::json!("999")).unwrap();
    let v = vault::load(&e.vault).unwrap();
    let m = v.game("reka").unwrap().get_mod("new-mod").unwrap();
    assert_eq!(m.manifest.game_build.as_deref(), Some("999"));
    assert_eq!(m.manifest.name, "새 한글 패치");
    let g = vault::create_game(&e.vault, GameDef { id: String::new(), name: "R.E.P.O.".into(), steam_app_id: Some(3241660), install_dir: None, exe: None, accent: None, short: None, notes: None }).unwrap();
    assert_eq!(g.id, "r-e-p-o");
}

#[test]
fn new_vault_placement() {
    let t = tempfile::tempdir().unwrap();
    let empty = t.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert_eq!(vault::new_vault_location(&empty), empty);
    let busy = t.path().join("busy");
    w(&busy.join("photo.jpg"), "x");
    assert_eq!(vault::new_vault_location(&busy), busy.join("ModVault"));
    let root = vault::new_vault_location(&busy.join("ModVault"));
    vault::create(&root, "v").unwrap();
    vault::add_starter_games(&root).unwrap();
    assert_eq!(vault::find_vault_near(&busy), Some(busy.join("ModVault")));
    let v = vault::load(&root).unwrap();
    assert_eq!(v.games.len(), 3);
    assert_eq!(v.game("repo").unwrap().def.steam_app_id, Some(3241660));
}

#[test]
fn hash_cache_survives_restart() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("big.pak");
    w(&f, "contents");
    let file = t.path().join("hash-cache.json");
    let c = HashCache::default();
    let h = c.hash(&f).unwrap();
    c.save(&file).unwrap();
    let c2 = HashCache::load(&file);
    assert_eq!(c2.len(), 1);
    assert_eq!(c2.hash(&f).unwrap(), h);
    // a changed file is hashed again
    std::thread::sleep(std::time::Duration::from_millis(20));
    w(&f, "other contents");
    assert_ne!(c2.hash(&f).unwrap(), h);
    // deleted files are dropped on save
    fs::remove_file(&f).unwrap();
    c2.save(&file).unwrap();
    assert_eq!(HashCache::load(&file).len(), 0);
    assert_eq!(HashCache::load(&t.path().join("missing.json")).len(), 0);
}
