use modcore::engine::*;
use modcore::state::GameApplied;
use modcore::vault;
use modcore::workspace::{self, GameInfo, WsState};
use std::fs;
use std::path::Path;

fn w(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}
fn r(p: &Path) -> String {
    fs::read_to_string(p).unwrap()
}

/// Full Claude round trip: prepare -> Claude edits game + working copy -> upload -> adopt -> uninstall.
#[test]
fn claude_round_trip() {
    let t = tempfile::tempdir().unwrap();
    let vroot = t.path().join("ModVault");
    let game_dir = t.path().join("REPO");
    let backups = t.path().join("backups/repo");
    vault::create(&vroot, "금고").unwrap();
    w(&vroot.join("games/repo/game.json"), r#"{ "name": "R.E.P.O.", "steamAppId": 3241660 }"#);
    w(&vroot.join("games/repo/mods/hud/mod.json"), r#"{ "name": "팀 HUD", "version": "1.0.0" }"#);
    w(&vroot.join("games/repo/mods/hud/files/BepInEx/plugins/Hud/Hud.dll"), "hud v1");
    w(&vroot.join("games/repo/mods/hud/work/notes.md"), "메모");
    w(&game_dir.join("REPO_Data/Managed/Assembly-CSharp.dll"), "ORIGINAL");
    w(&game_dir.join("REPO.exe"), "exe");

    let cache = HashCache::default();
    let v = vault::load(&vroot).unwrap();
    let g = v.game("repo").unwrap();
    let info = GameInfo { name: "R.E.P.O.", game_dir: &game_dir, build: Some("100"), mods: vec![("hud".into(), "팀 HUD".into(), "1.0.0".into(), "꺼짐".into())] };
    let ws = workspace::prepare(&game_dir, g, &info, &cache).unwrap();
    assert!(r(&ws.join("CLAUDE.md")).contains("`hud`"));
    assert_eq!(r(&ws.join("mods/hud/work/notes.md")), "메모");
    let sc = workspace::scan(&game_dir, g, &cache).unwrap();
    assert_eq!(sc.mods[0].state, WsState::Same);

    // --- Claude: new mod that patches a game file (saves the original first) + adds a file
    w(&ws.join("originals/REPO_Data/Managed/Assembly-CSharp.dll"), "ORIGINAL");
    w(&game_dir.join("REPO_Data/Managed/Assembly-CSharp.dll"), "PATCHED");
    w(&game_dir.join("REPO_Data/lang_ko.txt"), "한국어");
    w(&ws.join("mods/korean/mod.json"), r#"{ "name": "한글 패치", "version": "0.1.0", "changelog": [{"version":"0.1.0","notes":"첫 버전"}] }"#);
    w(&ws.join("mods/korean/files/REPO_Data/Managed/Assembly-CSharp.dll"), "PATCHED");
    w(&ws.join("mods/korean/files/REPO_Data/lang_ko.txt"), "한국어");
    // --- Claude: edits the existing hud mod's working copy
    w(&ws.join("mods/hud/files/BepInEx/plugins/Hud/Hud.dll"), "hud v2");
    w(&ws.join("mods/hud/mod.json"), r#"{ "name": "팀 HUD", "version": "1.1.0" }"#);

    let sc = workspace::scan(&game_dir, g, &cache).unwrap();
    let st = |id: &str| sc.mods.iter().find(|m| m.id == id).unwrap().state;
    assert_eq!(st("korean"), WsState::New);
    assert_eq!(st("hud"), WsState::Changed);
    assert_eq!(sc.originals, 1);

    // upload both
    assert_eq!(workspace::upload(&game_dir, g, "korean", &cache).unwrap(), "0.1.0");
    workspace::upload(&game_dir, g, "hud", &cache).unwrap();
    let v = vault::load(&vroot).unwrap();
    let g = v.game("repo").unwrap();
    assert_eq!(g.get_mod("hud").unwrap().manifest.version, "1.1.0");
    assert_eq!(r(&vroot.join("games/repo/mods/hud/files/BepInEx/plugins/Hud/Hud.dll")), "hud v2");
    assert!(vroot.join("games/repo/mods/hud/work/notes.md").exists());
    assert!(!vroot.join("games/repo/mods/korean/.modvault-base.json").exists());
    let sc = workspace::scan(&game_dir, g, &cache).unwrap();
    assert!(sc.mods.iter().all(|m| m.state == WsState::Same), "{:?}", sc.mods);

    // adopt the korean mod that Claude already put into the game
    let roots = Roots { game: Some(game_dir.clone()), ..Default::default() };
    let ctx = Ctx { game: g, roots: &roots, cache: &cache, backup_dir: backups.clone(), game_build: Some("100".into()) };
    let mut applied = GameApplied::new();
    assert!(adopt(&ctx, &mut applied, g.get_mod("korean").unwrap(), &ws.join("originals")).unwrap());
    assert!(!adopt(&ctx, &mut applied, g.get_mod("hud").unwrap(), &ws.join("originals")).unwrap(), "hud is not in the game");
    assert!(!ws.join("originals/REPO_Data/Managed/Assembly-CSharp.dll").exists(), "original moved into app backups");
    let st = mod_status(g.get_mod("korean").unwrap(), &roots, applied.get("korean"), &cache);
    assert_eq!(st.state, ApplyState::Applied);
    assert!(!st.damaged && !st.outdated);

    // removing it through the app restores the real original
    let req = ChangeRequest { disable: vec!["korean".into()], ..Default::default() };
    let rep = apply_changes(&ctx, &mut applied, &req, &mut |_| Ok(())).unwrap();
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(r(&game_dir.join("REPO_Data/Managed/Assembly-CSharp.dll")), "ORIGINAL");
    assert!(!game_dir.join("REPO_Data/lang_ko.txt").exists());
}

#[test]
fn stale_and_conflict() {
    let t = tempfile::tempdir().unwrap();
    let vroot = t.path().join("ModVault");
    let game_dir = t.path().join("Game");
    fs::create_dir_all(&game_dir).unwrap();
    vault::create(&vroot, "금고").unwrap();
    w(&vroot.join("games/g/game.json"), r#"{ "name": "G" }"#);
    w(&vroot.join("games/g/mods/m/mod.json"), r#"{ "name": "M", "version": "1.0.0" }"#);
    w(&vroot.join("games/g/mods/m/files/a.txt"), "1");
    let cache = HashCache::default();
    let v = vault::load(&vroot).unwrap();
    let info = GameInfo { name: "G", game_dir: &game_dir, build: None, mods: vec![] };
    workspace::prepare(&game_dir, v.game("g").unwrap(), &info, &cache).unwrap();

    // the other PC pushed a newer version into the vault
    w(&vroot.join("games/g/mods/m/files/a.txt"), "2");
    let v = vault::load(&vroot).unwrap();
    let g = v.game("g").unwrap();
    assert_eq!(workspace::scan(&game_dir, g, &cache).unwrap().mods[0].state, WsState::Stale);
    // prepare refreshes stale copies
    workspace::prepare(&game_dir, g, &info, &cache).unwrap();
    let wdir = game_dir.join("_ModVault/mods/m");
    assert_eq!(r(&wdir.join("files/a.txt")), "2");
    assert_eq!(workspace::scan(&game_dir, g, &cache).unwrap().mods[0].state, WsState::Same);

    // both sides edit -> conflict, and prepare leaves the local edit alone
    w(&wdir.join("files/a.txt"), "local");
    w(&vroot.join("games/g/mods/m/files/a.txt"), "3");
    assert_eq!(workspace::scan(&game_dir, g, &cache).unwrap().mods[0].state, WsState::Conflict);
    workspace::prepare(&game_dir, g, &info, &cache).unwrap();
    assert_eq!(r(&wdir.join("files/a.txt")), "local");
}

#[test]
fn rejects_bad_packages() {
    let t = tempfile::tempdir().unwrap();
    let vroot = t.path().join("ModVault");
    let game_dir = t.path().join("Game");
    vault::create(&vroot, "금고").unwrap();
    w(&vroot.join("games/g/game.json"), r#"{ "name": "G" }"#);
    let ws = game_dir.join("_ModVault/mods");
    w(&ws.join("empty/mod.json"), r#"{ "name": "E" }"#);
    fs::create_dir_all(ws.join("empty/files")).unwrap();
    w(&ws.join("wrongid/mod.json"), r#"{ "id": "other", "name": "W" }"#);
    w(&ws.join("wrongid/files/a.txt"), "a");
    let cache = HashCache::default();
    let v = vault::load(&vroot).unwrap();
    let g = v.game("g").unwrap();
    assert!(workspace::upload(&game_dir, g, "empty", &cache).is_err());
    assert!(workspace::upload(&game_dir, g, "wrongid", &cache).is_err());
    let sc = workspace::scan(&game_dir, g, &cache).unwrap();
    assert!(sc.mods.iter().find(|m| m.id == "wrongid").unwrap().error.is_some());
}

#[test]
fn trash_and_removed_state() {
    let t = tempfile::tempdir().unwrap();
    let vroot = t.path().join("ModVault");
    let game_dir = t.path().join("Game");
    fs::create_dir_all(&game_dir).unwrap();
    vault::create(&vroot, "금고").unwrap();
    w(&vroot.join("games/g/game.json"), r#"{ "name": "G" }"#);
    w(&vroot.join("games/g/mods/a/mod.json"), r#"{ "name": "A" }"#);
    w(&vroot.join("games/g/mods/a/files/a.txt"), "a");
    w(&vroot.join("games/g/mods/b/mod.json"), r#"{ "name": "B", "requires": ["a"] }"#);
    w(&vroot.join("games/g/mods/b/files/b.txt"), "b");
    w(&vroot.join("games/g/mods/ab/mod.json"), r#"{ "name": "AB", "replaces": ["a", "b"] }"#);
    w(&vroot.join("games/g/mods/ab/files/ab.txt"), "ab");
    let cache = HashCache::default();
    let v = vault::load(&vroot).unwrap();
    let g = v.game("g").unwrap();
    assert_eq!(g.get_mod("ab").unwrap().manifest.replaces, vec!["a", "b"]);
    assert_eq!(vault::dependents_of(g, "a").len(), 1);
    let info = GameInfo { name: "G", game_dir: &game_dir, build: None, mods: vec![] };
    workspace::prepare(&game_dir, g, &info, &cache).unwrap();

    // delete b from the vault: moved to the trash, restorable
    let dest = vault::trash_mod(&vroot, g, "b").unwrap();
    assert!(dest.starts_with(vroot.join("_삭제한 모드").join("g")));
    assert_eq!(r(&dest.join("files/b.txt")), "b");
    let v = vault::load(&vroot).unwrap();
    let g = v.game("g").unwrap();
    assert!(g.get_mod("b").is_none());
    assert_eq!(g.mods.len(), 2);
    // the other PC's working copy of b now shows as removed, not as a new mod to upload
    let sc = workspace::scan(&game_dir, g, &cache).unwrap();
    assert_eq!(sc.mods.iter().find(|m| m.id == "b").unwrap().state, WsState::Removed);
    workspace::remove_working_copy(&game_dir, "b").unwrap();
    assert!(workspace::scan(&game_dir, g, &cache).unwrap().mods.iter().all(|m| m.id != "b"));
    // deleting twice in the same minute still works
    vault::trash_mod(&vroot, g, "a").unwrap();
    assert!(vault::stamp(1_796_268_720).starts_with("2026-12-03_"));
}

#[test]
fn resilient_load_marks_skipped_games() {
    let t = tempfile::tempdir().unwrap();
    let vroot = t.path().join("ModVault");
    vault::create(&vroot, "금고").unwrap();
    w(&vroot.join("games/a/game.json"), r#"{ "name": "A" }"#);
    w(&vroot.join("games/a/mods/m/mod.json"), r#"{ "name": "M" }"#);
    w(&vroot.join("games/b/game.json"), r#"{ "name": "B" }"#);
    let skip: std::collections::HashSet<_> = [vroot.join("games").join("b")].into_iter().collect();
    let (v, stuck) = vault::load_resilient(&vroot, std::time::Duration::from_secs(5), &skip).unwrap();
    assert_eq!(v.games.len(), 2);
    assert_eq!(stuck, vec![vroot.join("games").join("b")]);
    assert!(v.game("b").unwrap().unreadable);
    assert_eq!(v.game("a").unwrap().mods.len(), 1);
    let (v, stuck) = vault::load_resilient(&vroot, std::time::Duration::from_secs(5), &Default::default()).unwrap();
    assert!(stuck.is_empty() && v.games.iter().all(|g| !g.unreadable));
}
