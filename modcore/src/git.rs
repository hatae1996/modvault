//! GitHub backup of the vault, using the git installed on the PC.

use crate::{Error, Result};
use serde::Serialize;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub installed: bool,
    pub is_repo: bool,
    pub branch: Option<String>,
    pub has_remote: bool,
    pub remote_url: Option<String>,
    /// Files changed since the last backup.
    pub changes: usize,
    pub ahead: u32,
    pub behind: u32,
    pub last_commit_message: Option<String>,
    pub last_commit_time: Option<i64>,
}

const QUICK: u64 = 30;
/// Uploading a whole vault, or the browser sign-in window of Git for Windows, takes a while.
const SLOW: u64 = 15 * 60;
/// GitHub refuses files over 100 MB, and one such file would block the whole backup.
const MAX_FILE: u64 = 95 * 1024 * 1024;

fn git(dir: &Path, args: &[&str]) -> std::io::Result<(bool, String, String)> {
    git_for(dir, args, QUICK)
}

fn git_for(dir: &Path, args: &[&str], secs: u64) -> std::io::Result<(bool, String, String)> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false"]);
    // keep files byte for byte (mods are compared by hash), and allow a drive that was set up on another PC
    cmd.args(["-c", "core.autocrlf=false", "-c", "core.longpaths=true", "-c", "safe.directory=*"]);
    cmd.arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    // never hang the app on a stuck drive or a git prompt: give up after `secs`
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let mut child = cmd.spawn()?;
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let read = |p: Option<std::process::ChildStdout>| std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut p) = p {
            let _ = std::io::Read::read_to_string(&mut p, &mut s);
        }
        s
    });
    let out_t = read(out_pipe);
    let err_t = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut p) = err_pipe {
            let _ = std::io::Read::read_to_string(&mut p, &mut s);
        }
        s
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "git이 제때 끝나지 않았어요"));
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    };
    let stdout = out_t.join().unwrap_or_default();
    let stderr = err_t.join().unwrap_or_default();
    Ok((status.success(), stdout.trim().to_string(), stderr.trim().to_string()))
}

/// The git command in `args`, past any leading `-c key=value`.
fn verb<'a>(args: &[&'a str]) -> &'a str {
    let mut i = 0;
    while args.get(i) == Some(&"-c") {
        i += 2;
    }
    args.get(i).copied().unwrap_or("")
}

fn run(dir: &Path, args: &[&str]) -> Result<String> {
    run_for(dir, args, QUICK)
}

fn run_for(dir: &Path, args: &[&str], secs: u64) -> Result<String> {
    match git_for(dir, args, secs) {
        Ok((true, out, err)) => Ok(if out.is_empty() { err } else { out }),
        Ok((false, out, err)) => Err(Error::Invalid(format!("git {} 실패: {}", verb(args), if err.is_empty() { out } else { err }))),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(Error::Invalid(format!("git {}: 시간이 너무 오래 걸려서 멈췄어요", args[0]))),
        Err(_) => Err(Error::Invalid("git이 설치되어 있지 않아요 (https://git-scm.com)".into())),
    }
}

pub fn status(dir: &Path) -> GitStatus {
    let mut s = GitStatus::default();
    let Ok((ok, out, _)) = git(dir, &["rev-parse", "--is-inside-work-tree"]) else { return s };
    s.installed = true;
    if !ok || out != "true" {
        return s;
    }
    s.is_repo = true;
    if let Ok((true, out, _)) = git(dir, &["status", "--porcelain=v1", "-b"]) {
        let mut lines = out.lines();
        if let Some(head) = lines.next().and_then(|l| l.strip_prefix("## ")) {
            let branch = head.split("...").next().unwrap_or(head).split(' ').next().unwrap_or("");
            s.branch = Some(branch.trim_start_matches("No commits yet on ").to_string());
            if let Some(i) = head.find('[') {
                for part in head[i + 1..].trim_end_matches(']').split(", ") {
                    if let Some(n) = part.strip_prefix("ahead ") {
                        s.ahead = n.parse().unwrap_or(0);
                    }
                    if let Some(n) = part.strip_prefix("behind ") {
                        s.behind = n.parse().unwrap_or(0);
                    }
                }
            }
        }
        s.changes = lines.filter(|l| !l.trim().is_empty()).count();
    }
    if let Ok((true, out, _)) = git(dir, &["remote", "get-url", "origin"]) {
        s.has_remote = !out.is_empty();
        s.remote_url = Some(out);
    }
    if s.has_remote && !has_upstream(dir) {
        // never uploaded: every commit still has to go up (git itself reports nothing here)
        if let Ok((true, out, _)) = git(dir, &["rev-list", "--count", "HEAD"]) {
            s.ahead = out.parse().unwrap_or(0);
        }
    }
    if let Ok((true, out, _)) = git(dir, &["log", "-1", "--format=%s%x1f%ct"]) {
        let mut p = out.split('\u{1f}');
        s.last_commit_message = p.next().map(str::to_string).filter(|x| !x.is_empty());
        s.last_commit_time = p.next().and_then(|t| t.parse().ok());
    }
    s
}

fn has_upstream(dir: &Path) -> bool {
    matches!(git(dir, &["rev-parse", "--abbrev-ref", "@{u}"]), Ok((true, _, _)))
}

/// `git init` + optional remote, for a vault that isn't a repository yet.
pub fn init(dir: &Path, remote: Option<&str>) -> Result<String> {
    if !status(dir).is_repo {
        run(dir, &["init", "-b", "main"])?;
    }
    if let Some(url) = remote.filter(|u| !u.trim().is_empty()) {
        let _ = run(dir, &["remote", "remove", "origin"]);
        run(dir, &["remote", "add", "origin", url.trim()])?;
    }
    Ok("Git 저장소를 만들었어요".into())
}

/// Files too big for GitHub, as vault-relative paths. They are listed in `.git/info/exclude`
/// (rewritten every time, only our own block) so the rest of the vault still gets backed up.
fn exclude_big_files(dir: &Path) -> Result<Vec<String>> {
    let mut big = Vec::new();
    let walk = walkdir::WalkDir::new(dir).into_iter().filter_entry(|e| e.file_name() != ".git");
    for e in walk {
        // an unreadable folder must stop the backup, not look like deleted files
        let e = e.map_err(|e| Error::Invalid(format!("금고에 읽히지 않는 곳이 있어서 백업을 멈췄어요. 드라이브를 확인해 주세요: {e}")))?;
        if e.file_type().is_file() && e.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE {
            big.push(e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
    big.sort();
    const START: &str = "# modvault: too big for GitHub";
    const END: &str = "# modvault end";
    let git_dir = run(dir, &["rev-parse", "--absolute-git-dir"])?;
    let p = Path::new(&git_dir).join("info").join("exclude");
    let old = std::fs::read_to_string(&p).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut ours = false;
    for l in old.lines() {
        match l {
            START => ours = true,
            END => ours = false,
            _ if !ours => lines.push(l.to_string()),
            _ => {}
        }
    }
    if !big.is_empty() {
        lines.push(START.into());
        for b in &big {
            let esc: String = b.chars().flat_map(|c| if "\\*?[]".contains(c) { vec!['\\', c] } else { vec![c] }).collect();
            lines.push(format!("/{esc}"));
        }
        lines.push(END.into());
    }
    let new = lines.join("\n") + "\n";
    if new != old {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        std::fs::write(&p, new).map_err(|e| Error::io(&p, e))?;
    }
    Ok(big)
}

/// A failing drive looks like "most files were deleted". Don't save that as the newest backup.
fn check_mass_loss(dir: &Path) -> Result<()> {
    let count = |args: &[&str]| run_ok_lines(dir, args);
    let gone = count(&["ls-files", "--deleted"])?;
    let tracked = count(&["ls-files"])?;
    if gone >= 10 && gone * 2 > tracked {
        return Err(Error::Invalid(format!(
            "금고 파일 {tracked}개 중 {gone}개가 사라져서 백업을 멈췄어요. GitHub에 있는 백업은 그대로예요. 드라이브를 먼저 확인해 주세요"
        )));
    }
    Ok(())
}

fn run_ok_lines(dir: &Path, args: &[&str]) -> Result<usize> {
    match git(dir, args) {
        Ok((true, out, _)) => Ok(out.lines().filter(|l| !l.is_empty()).count()),
        Ok((false, _, err)) => Err(Error::Invalid(format!("git {} 실패: {err}", args[0]))),
        Err(e) => Err(Error::Invalid(format!("git {}: {e}", args[0]))),
    }
}

/// add -A, commit (when something changed), push.
pub fn backup(dir: &Path, message: &str) -> Result<String> {
    let st = status(dir);
    if !st.is_repo {
        return Err(Error::Invalid("모드 금고가 아직 Git 저장소가 아니에요. 설정에서 GitHub 연결을 먼저 해 주세요".into()));
    }
    let mut log = Vec::new();
    let big = exclude_big_files(dir)?;
    check_mass_loss(dir)?;
    run_for(dir, &["add", "-A"], SLOW)?;
    let staged = run_ok_lines(dir, &["diff", "--cached", "--name-only"])?;
    // a PC where git was never set up has no name/e-mail, and commit refuses without them
    let has = |k: &str| matches!(git(dir, &["config", k]), Ok((true, v, _)) if !v.is_empty());
    let mut who: Vec<&str> = Vec::new();
    if !has("user.name") {
        who.extend(["-c", "user.name=ModVault"]);
    }
    if !has("user.email") {
        who.extend(["-c", "user.email=modvault@localhost"]);
    }
    if staged > 0 {
        let mut args = who.clone();
        args.extend(["commit", "-m", message]);
        run_for(dir, &args, SLOW)?;
        log.push(format!("파일 {staged}개 커밋"));
    }
    if !big.is_empty() {
        log.push(format!("100MB가 넘어서 뺀 파일: {}", big.join(", ")));
    }
    if st.has_remote {
        let push = ["push", "-u", "origin", "HEAD"];
        if let Err(e) = run_for(dir, &push, SLOW) {
            if !has_upstream(dir) {
                return Err(e);
            }
            // the other PC backed up in between: put our changes on top of its, or leave both alone
            let mut args = who.clone();
            args.extend(["pull", "--rebase"]);
            if run_for(dir, &args, SLOW).is_err() {
                let _ = run(dir, &["rebase", "--abort"]);
                return Err(e);
            }
            run_for(dir, &push, SLOW)?;
        }
        log.push("GitHub에 올림".into());
    } else {
        log.push("원격 저장소(GitHub)가 연결되지 않아 이 PC에만 커밋했어요".into());
    }
    if log.is_empty() {
        log.push("이미 최신 상태예요".into());
    }
    Ok(log.join(" · "))
}

pub fn pull(dir: &Path) -> Result<String> {
    run_for(dir, &["pull", "--ff-only"], SLOW).map(|o| if o.contains("Already up to date") { "이미 최신 상태예요".into() } else { "GitHub에서 최신 모드를 받았어요".into() })
}
