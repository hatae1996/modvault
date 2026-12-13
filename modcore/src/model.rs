//! Data formats stored in the vault (external drive / GitHub) and shared with the UI.

use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

/// `vault.json` at the root of the mod vault.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    #[serde(default = "one")]
    pub format: u32,
}

fn one() -> u32 {
    1
}

/// `games/<id>/game.json`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDef {
    /// Filled from the folder name when omitted.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u32>,
    /// Folder name under `steamapps/common` (used when the app manifest can't be read).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_dir: Option<String>,
    /// Executable name, used to sanity-check a manually chosen folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    /// Theme colour for the game's page, e.g. "#e0a030".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// Up to 3 letters shown on the game's tile, e.g. "RP".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Base folder an install rule writes into.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[serde(rename_all = "camelCase")]
pub enum Root {
    /// The game's install folder (default).
    #[default]
    Game,
    /// `%USERPROFILE%\AppData\LocalLow` (Unity save/config data).
    LocalLow,
    /// `%APPDATA%` (AppData\Roaming).
    Roaming,
    /// `%LOCALAPPDATA%` (AppData\Local; Unreal saves/config live here).
    LocalAppData,
    /// The user's Documents folder.
    Documents,
}

impl Root {
    pub fn as_str(&self) -> &'static str {
        match self {
            Root::Game => "game",
            Root::LocalLow => "localLow",
            Root::Roaming => "roaming",
            Root::LocalAppData => "localAppData",
            Root::Documents => "documents",
        }
    }
}

impl fmt::Display for Root {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Copy everything under `<mod>/<from>/` into `<root>/<to>/`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstallRule {
    #[serde(default = "default_from")]
    pub from: String,
    #[serde(default)]
    pub root: Root,
    #[serde(default)]
    pub to: String,
}

fn default_from() -> String {
    "files".into()
}

impl Default for InstallRule {
    fn default() -> Self {
        InstallRule { from: default_from(), root: Root::Game, to: String::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogEntry {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default)]
    pub notes: String,
}

/// `games/<game>/mods/<mod>/mod.json`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModManifest {
    /// Filled from the folder name when omitted.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Human-readable game version this mod was made for, e.g. "v0.3.1".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_version: Option<String>,
    /// Steam build id the mod was last confirmed to work on.
    #[serde(default, deserialize_with = "opt_string_or_number", skip_serializing_if = "Option::is_none")]
    pub game_build: Option<String>,
    /// Ids of other mods (same game) that must be applied first, e.g. ["bepinex"].
    #[serde(default)]
    pub requires: Vec<String>,
    /// Ids of mods this one was merged from. Turning this on turns those off, and the app
    /// offers to remove them from the vault.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    /// Group shown in the app's mod grid, e.g. "화면 표시". Mods without one go under "기타".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Empty = `[{ "from": "files", "root": "game", "to": "" }]`.
    #[serde(default)]
    pub install: Vec<InstallRule>,
    #[serde(default)]
    pub changelog: Vec<ChangelogEntry>,
}

fn default_version() -> String {
    "0.0.0".into()
}

impl ModManifest {
    pub fn rules(&self) -> Vec<InstallRule> {
        if self.install.is_empty() {
            vec![InstallRule::default()]
        } else {
            self.install.clone()
        }
    }
}

fn opt_string_or_number<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v: Option<serde_json::Value> = Option::deserialize(d)?;
    Ok(match v {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) if s.trim().is_empty() => None,
        Some(serde_json::Value::String(s)) => Some(s),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        Some(other) => Some(other.to_string()),
    })
}

/// A file location relative to one of the [`Root`]s, always with `/` separators.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct TargetPath {
    pub root: Root,
    pub rel: String,
}

impl TargetPath {
    /// Case-insensitive key (Windows file systems are case-insensitive).
    pub fn key(&self) -> String {
        format!("{}:{}", self.root, self.rel.to_lowercase())
    }
    pub fn display(&self) -> String {
        match self.root {
            Root::Game => self.rel.clone(),
            r => format!("[{}] {}", r, self.rel),
        }
    }
}
