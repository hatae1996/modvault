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
    let out = cmd.output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
        String::from_utf8_lossy(&out.stderr).trim().to_string(),
    ))
}

fn run(dir: &Path, args: &[&str]) -> Result<String> {
    match git(dir, args) {
        Ok((true, out, err)) => Ok(if out.is_empty() { err } else { out }),
        Ok((false, out, err)) => Err(Error::Invalid(format!("git {} 실패: {}", args[0], if err.is_empty() { out } else { err }))),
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
