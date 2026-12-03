//! ModVault core library. Has no UI or Tauri dependency so it can be tested on its own.

pub mod achievements;
pub mod engine;
pub mod git;
pub mod model;
pub mod state;
pub mod steam;
pub mod vault;
pub mod vdf;
pub mod workspace;

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{1} ({0})")]
    Io(PathBuf, String),
    #[error("{0} 파일 형식이 잘못되었습니다: {1}")]
    Json(PathBuf, String),
    #[error("{0}")]
    Invalid(String),
}

impl Error {
    pub fn io(p: &Path, e: std::io::Error) -> Error {
        let msg = match (e.kind(), e.raw_os_error()) {
            (_, Some(32)) | (_, Some(33)) => "다른 프로그램이 파일을 사용 중이에요. 게임을 종료하고 다시 시도하세요".to_string(),
            (std::io::ErrorKind::PermissionDenied, _) => "접근이 거부됐어요. 게임이 실행 중이거나 관리자 권한이 필요할 수 있어요".to_string(),
            (std::io::ErrorKind::NotFound, _) => "파일이나 폴더를 찾을 수 없어요".to_string(),
            _ => e.to_string(),
        };
        Error::Io(p.to_path_buf(), msg)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
