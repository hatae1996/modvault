//! Per-PC state, kept in the app's data folder (never synced): settings, what is applied, backups.

use crate::model::Root;
use crate::vault::write_json;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub vault_path: Option<PathBuf>,
    /// Remembered so the same vault is found again under a new drive letter.
    pub vault_id: Option<String>,
    /// Manually chosen install folders, by game id.
    #[serde(default)]
    pub game_paths: BTreeMap<String, PathBuf>,
    pub steam_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppliedFile {
    pub root: Root,
    pub rel: String,
    /// Hash of the file we wrote.
    pub hash: String,
    /// Path (inside this mod's backup folder) of the original we replaced.
    pub backup: Option<String>,
    /// We created this file (nothing was there before).
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedMod {
    pub version: String,
    pub applied_at: i64,
    pub game_build: Option<String>,
    pub files: Vec<AppliedFile>,
    /// Folders we created, so they can be removed again when empty.
    #[serde(default)]
    pub created_dirs: Vec<(Root, String)>,
}

/// game id -> mod id -> record
pub type GameApplied = BTreeMap<String, AppliedMod>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalState {
    #[serde(default)]
    pub config: Config,
    #[serde(default)]
    pub applied: BTreeMap<String, GameApplied>,
}

pub struct Store {
    pub dir: PathBuf,
    pub state: LocalState,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        let p = dir.join("state.json");
        let state = if p.is_file() {
            let text = fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
            serde_json::from_str(&text).map_err(|e| Error::Json(p.clone(), e.to_string()))?
        } else {
            LocalState::default()
        };
        Ok(Store { dir: dir.to_path_buf(), state })
    }

    pub fn save(&self) -> Result<()> {
        write_json(&self.dir.join("state.json"), &self.state)
    }

    pub fn backup_root(&self) -> PathBuf {
        self.dir.join("backups")
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
