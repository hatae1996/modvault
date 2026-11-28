//! Finds Steam, its library folders, and installed games (with build id).

use crate::vdf;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamApp {
    pub path: PathBuf,
    pub install_dir: String,
    pub build_id: Option<String>,
    /// Unix seconds of the last update Steam applied.
    pub last_updated: Option<i64>,
    pub size_on_disk: Option<u64>,
    /// false while Steam is still downloading / updating.
    pub fully_installed: bool,
}

/// Steam install folder: registry on Windows, common paths elsewhere.
pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(k) = hkcu.open_subkey(r"Software\Valve\Steam") {
            if let Ok(p) = k.get_value::<String, _>("SteamPath") {
                let p = PathBuf::from(p.replace('/', "\\"));
                if p.exists() {
                    return Some(p);
                }
            }
        }
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        for sub in [r"SOFTWARE\WOW6432Node\Valve\Steam", r"SOFTWARE\Valve\Steam"] {
            if let Ok(k) = hklm.open_subkey(sub) {
                if let Ok(p) = k.get_value::<String, _>("InstallPath") {
                    let p = PathBuf::from(p);
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
        for p in [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"] {
            let p = PathBuf::from(p);
            if p.exists() {
                return Some(p);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let home = dirs::home_dir()?;
        [".steam/steam", ".local/share/Steam", "Library/Application Support/Steam"]
            .iter()
            .map(|s| home.join(s))
            .find(|p| p.exists())
    }
}

/// All library folders (each containing a `steamapps` folder).
pub fn library_folders(steam_root: &Path) -> Vec<PathBuf> {
    let mut out = vec![steam_root.to_path_buf()];
    let file = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = fs::read_to_string(&file) {
        let doc = vdf::parse(&text);
        if let Some(lf) = doc.get("libraryfolders") {
            for (key, val) in lf.entries() {
                let path = match val {
                    vdf::Vdf::Obj(_) => val.str("path").map(str::to_string),
                    // old format: "1" "D:\\SteamLibrary"
                    vdf::Vdf::Str(s) if key.chars().all(|c| c.is_ascii_digit()) => Some(s.clone()),
                    _ => None,
                };
                if let Some(p) = path {
                    let p = PathBuf::from(p);
                    if !out.iter().any(|o| same_path(o, &p)) {
                        out.push(p);
                    }
                }
            }
        }
    }
    out.retain(|p| p.join("steamapps").is_dir());
    out
}

fn same_path(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    n(a) == n(b)
}

/// Looks up an installed app by id; falls back to a bare folder name under `steamapps/common`.
pub fn find_app(libraries: &[PathBuf], app_id: Option<u32>, install_dir_hint: Option<&str>) -> Option<SteamApp> {
    if let Some(id) = app_id {
        for lib in libraries {
            let acf = lib.join("steamapps").join(format!("appmanifest_{id}.acf"));
            let Ok(text) = fs::read_to_string(&acf) else { continue };
            let doc = vdf::parse(&text);
            let Some(st) = doc.get("AppState") else { continue };
            let Some(dir) = st.str("installdir") else { continue };
            let path = lib.join("steamapps").join("common").join(dir);
            if !path.is_dir() {
                continue;
            }
            let flags: u32 = st.str("StateFlags").and_then(|s| s.parse().ok()).unwrap_or(4);
            return Some(SteamApp {
                path,
                install_dir: dir.to_string(),
                build_id: st.str("buildid").map(str::to_string),
                last_updated: st.str("LastUpdated").and_then(|s| s.parse().ok()),
                size_on_disk: st.str("SizeOnDisk").and_then(|s| s.parse().ok()),
                fully_installed: flags & 4 != 0 && flags & 2 == 0,
            });
        }
    }
    if let Some(dir) = install_dir_hint {
        for lib in libraries {
            let path = lib.join("steamapps").join("common").join(dir);
            if path.is_dir() {
                return Some(SteamApp {
                    path,
                    install_dir: dir.to_string(),
                    build_id: None,
                    last_updated: None,
                    size_on_disk: None,
                    fully_installed: true,
                });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_app_in_second_library() {
        let t = tempfile::tempdir().unwrap();
        let steam = t.path().join("Steam");
        let lib2 = t.path().join("Lib2");
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::create_dir_all(lib2.join("steamapps/common/REPO")).unwrap();
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n \"0\" {{ \"path\" \"{}\" }}\n \"1\" {{ \"path\" \"{}\" }}\n}}",
                steam.display().to_string().replace('\\', "\\\\"),
                lib2.display().to_string().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        fs::write(
            lib2.join("steamapps/appmanifest_3241660.acf"),
            "\"AppState\" { \"installdir\" \"REPO\" \"buildid\" \"777\" \"StateFlags\" \"4\" \"LastUpdated\" \"1700000000\" }",
        )
        .unwrap();
        let libs = library_folders(&steam);
        assert_eq!(libs.len(), 2);
        let app = find_app(&libs, Some(3241660), None).unwrap();
        assert_eq!(app.build_id.as_deref(), Some("777"));
        assert!(app.fully_installed);
        assert!(app.path.ends_with("REPO"));
        assert!(find_app(&libs, Some(1), None).is_none());
        assert!(find_app(&libs, None, Some("REPO")).is_some());
    }
}
