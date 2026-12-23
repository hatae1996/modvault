use modcore::git;
use std::fs;
use std::path::Path;
use std::process::Command;

fn w(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}
fn out(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").arg("-c").arg("core.quotepath=false").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}
fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (vault, remote) = (t.path().join("금고 v"), t.path().join("remote.git"));
    fs::create_dir_all(&vault).unwrap();
    assert!(Command::new("git").args(["init", "-q", "--bare", "-b", "main"]).arg(&remote).status().unwrap().success());
    w(&vault.join("vault.json"), "{}");
    for i in 0..20 {
        w(&vault.join(format!("games/g/mods/모드{i}/mod.json")), "{}");
    }
    (t, vault, remote)
}

#[test]
fn first_backup_reaches_the_remote_and_later_ones_too() {
    let (_t, vault, remote) = setup();
    // the state the old app could leave behind: .git, but no address and no commit
    git::init(&vault, None).unwrap();
    assert!(!git::status(&vault).has_remote);
    git::init(&vault, Some(remote.to_str().unwrap())).unwrap();
    git::backup(&vault, "첫 백업").unwrap();
    assert_eq!(out(&remote, &["ls-tree", "-r", "--name-only", "main"]).lines().count(), 21);
    let s = git::status(&vault);
    assert_eq!((s.changes, s.ahead), (0, 0));

    w(&vault.join("games/g/mods/모드1/mod.json"), "{\"v\":2}");
    assert!(git::status(&vault).changes > 0);
    git::backup(&vault, "둘째").unwrap();
    assert_eq!(out(&remote, &["log", "-1", "--format=%s", "main"]), "둘째");
    // nothing new: still fine, no empty commit
    git::backup(&vault, "셋째").unwrap();
    assert_eq!(out(&remote, &["rev-list", "--count", "main"]), "2");
}

#[test]
fn failed_upload_is_not_reported_as_backed_up() {
    let (t, vault, remote) = setup();
    git::init(&vault, Some(t.path().join("nowhere.git").to_str().unwrap())).unwrap();
    assert!(git::backup(&vault, "x").is_err());
    assert_eq!(git::status(&vault).ahead, 1);
    git::init(&vault, Some(remote.to_str().unwrap())).unwrap();
    git::backup(&vault, "y").unwrap();
    assert_eq!(git::status(&vault).ahead, 0);
}

#[test]
fn files_too_big_for_github_are_left_out() {
    let (_t, vault, remote) = setup();
    let big = vault.join("games/g/mods/밝기 [1]/files/big.assets");
    w(&big, "");
    fs::File::options().write(true).open(&big).unwrap().set_len(120 * 1024 * 1024).unwrap();
    git::init(&vault, Some(remote.to_str().unwrap())).unwrap();
    let log = git::backup(&vault, "x").unwrap();
    assert!(log.contains("big.assets"), "{log}");
    assert_eq!(out(&remote, &["ls-tree", "-r", "--name-only", "main"]).lines().count(), 21);
    assert_eq!(git::status(&vault).changes, 0);
    // shrunk below the limit: backed up from then on
    fs::write(&big, "small").unwrap();
    git::backup(&vault, "y").unwrap();
    assert_eq!(out(&remote, &["ls-tree", "-r", "--name-only", "main"]).lines().count(), 22);
}

#[test]
fn a_vault_that_suddenly_lost_its_files_is_not_saved_over_the_backup() {
    let (_t, vault, remote) = setup();
    git::init(&vault, Some(remote.to_str().unwrap())).unwrap();
    git::backup(&vault, "x").unwrap();
    fs::remove_dir_all(vault.join("games")).unwrap();
    assert!(git::backup(&vault, "y").is_err());
    assert_eq!(out(&remote, &["ls-tree", "-r", "--name-only", "main"]).lines().count(), 21);
    assert_eq!(out(&vault, &["rev-list", "--count", "HEAD"]), "1");
}

#[test]
fn two_pcs_take_turns() {
    let (t, a, remote) = setup();
    git::init(&a, Some(remote.to_str().unwrap())).unwrap();
    git::backup(&a, "a1").unwrap();
    let b = t.path().join("b");
    assert!(Command::new("git").args(["clone", "-q"]).arg(&remote).arg(&b).status().unwrap().success());
    w(&b.join("games/g/mods/b/mod.json"), "{}");
    git::backup(&b, "b1").unwrap();
    w(&a.join("games/g/mods/a/mod.json"), "{}");
    git::backup(&a, "a2").unwrap();
    assert!(a.join("games/g/mods/b/mod.json").is_file());
    assert_eq!(out(&remote, &["rev-list", "--count", "main"]), "3");
}
