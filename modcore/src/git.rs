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

fn git(dir: &Path, args: &[&str]) -> std::io::Result<(bool, String, String)> {
    let mut cmd = Command::new("git");
    cmd.arg("-c").arg("core.quotepath=false").arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    // never hang the app on a stuck drive or a git prompt: give up after 30 seconds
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
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "git이 30초 안에 끝나지 않았어요"));
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    };
    let stdout = out_t.join().unwrap_or_default();
    let stderr = err_t.join().unwrap_or_default();
    Ok((status.success(), stdout.trim().to_string(), stderr.trim().to_string()))
}

fn run(dir: &Path, args: &[&str]) -> Result<String> {
    match git(dir, args) {
        Ok((true, out, err)) => Ok(if out.is_empty() { err } else { out }),
        Ok((false, out, err)) => Err(Error::Invalid(format!("git {} 실패: {}", args[0], if err.is_empty() { out } else { err }))),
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
    if let Ok((true, out, _)) = git(dir, &["log", "-1", "--format=%s%x1f%ct"]) {
        let mut p = out.split('\u{1f}');
        s.last_commit_message = p.next().map(str::to_string).filter(|x| !x.is_empty());
        s.last_commit_time = p.next().and_then(|t| t.parse().ok());
    }
    s
}

/// `git init` + optional remote, for a vault that isn't a repository yet.
pub fn init(dir: &Path, remote: Option<&str>) -> Result<String> {
    run(dir, &["init", "-b", "main"])?;
    if let Some(url) = remote.filter(|u| !u.trim().is_empty()) {
        let _ = run(dir, &["remote", "remove", "origin"]);
        run(dir, &["remote", "add", "origin", url.trim()])?;
    }
    Ok("Git 저장소를 만들었어요".into())
}

/// add -A, commit (when something changed), push.
pub fn backup(dir: &Path, message: &str) -> Result<String> {
    let st = status(dir);
    if !st.is_repo {
        return Err(Error::Invalid("모드 금고가 아직 Git 저장소가 아니에요. 설정에서 GitHub 연결을 먼저 해 주세요".into()));
    }
    let mut log = Vec::new();
    if st.changes > 0 {
        run(dir, &["add", "-A"])?;
        run(dir, &["commit", "-m", message])?;
        log.push(format!("변경 {}개 커밋", st.changes));
    }
    if st.has_remote {
        match run(dir, &["push"]) {
            Ok(_) => {}
            Err(_) => {
                run(dir, &["push", "-u", "origin", "HEAD"])?;
            }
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
    run(dir, &["pull", "--ff-only"]).map(|o| if o.contains("Already up to date") { "이미 최신 상태예요".into() } else { "GitHub에서 최신 모드를 받았어요".into() })
}
