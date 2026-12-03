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
    /// DLC app ids whose content is installed (so the account owns them).
    pub installed_dlc: Vec<u32>,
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
            let installed_dlc = st
                .get("InstalledDepots")
                .map(|d| d.entries().iter().filter_map(|(_, dep)| dep.str("dlcappid")?.parse().ok()).collect())
                .unwrap_or_default();
            return Some(SteamApp {
                path,
                install_dir: dir.to_string(),
                build_id: st.str("buildid").map(str::to_string),
                last_updated: st.str("LastUpdated").and_then(|s| s.parse().ok()),
                size_on_disk: st.str("SizeOnDisk").and_then(|s| s.parse().ok()),
                fully_installed: flags & 4 != 0 && flags & 2 == 0,
                installed_dlc,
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
                    installed_dlc: vec![],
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
            "\"AppState\" { \"installdir\" \"REPO\" \"buildid\" \"777\" \"StateFlags\" \"4\" \"LastUpdated\" \"1700000000\" \"InstalledDepots\" { \"3241661\" { \"manifest\" \"1\" } \"3241662\" { \"manifest\" \"2\" \"dlcappid\" \"3241670\" } } }",
        )
        .unwrap();
        let libs = library_folders(&steam);
        assert_eq!(libs.len(), 2);
        let app = find_app(&libs, Some(3241660), None).unwrap();
        assert_eq!(app.build_id.as_deref(), Some("777"));
        assert!(app.fully_installed);
        assert_eq!(app.installed_dlc, vec![3241670]);
        assert!(app.path.ends_with("REPO"));
        assert!(find_app(&libs, Some(1), None).is_none());
        assert!(find_app(&libs, None, Some("REPO")).is_some());
    }
}

/// Artwork Steam already downloaded for the library (`appcache/librarycache`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SteamArt {
    /// The small square icon shown in the Steam library list.
    pub icon: Option<PathBuf>,
    /// Wide background art of the game page.
    pub hero: Option<PathBuf>,
    pub header: Option<PathBuf>,
}

fn is_hash_name(stem: &str) -> bool {
    stem.len() == 40 && stem.chars().all(|c| c.is_ascii_hexdigit())
}

/// Finds an app's icon/hero/header in Steam's library cache. Handles both the old flat layout
/// (`<appid>_icon.jpg`, `<appid>_library_hero.jpg`) and the newer per-app folders
/// (`<appid>/<hash>.jpg` for the icon, `library_hero.jpg` and `header.jpg` possibly in subfolders).
pub fn local_art(steam_root: &Path, app_id: u32) -> SteamArt {
    let cache = steam_root.join("appcache").join("librarycache");
    let mut art = SteamArt::default();
    let pick = |name: &str| Some(cache.join(name)).filter(|p| p.is_file());
    art.icon = pick(&format!("{app_id}_icon.jpg"));
    art.hero = pick(&format!("{app_id}_library_hero.jpg"));
    art.header = pick(&format!("{app_id}_header.jpg")).or_else(|| pick(&format!("{app_id}_library_header.jpg")));

    let dir = cache.join(app_id.to_string());
    if !dir.is_dir() {
        return art;
    }
    // (depth, size, path) of hash-named small images: the icon
    let mut icons: Vec<(usize, u64, PathBuf)> = Vec::new();
    let mut heroes: Vec<(u64, PathBuf)> = Vec::new();
    let mut headers: Vec<(u64, PathBuf)> = Vec::new();
    for e in walkdir::WalkDir::new(&dir).max_depth(3).into_iter().filter_map(|e| e.ok()) {
        if !e.file_type().is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        let p = e.path().to_path_buf();
        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name);
        let ext_ok = name.ends_with(".jpg") || name.ends_with(".png") || name.ends_with(".jpeg");
        if !ext_ok || size == 0 {
            continue;
        }
        if name == "library_hero.jpg" || name == "library_hero.png" {
            heroes.push((size, p));
        } else if name == "header.jpg" || name == "library_header.jpg" {
            headers.push((size, p));
        } else if is_hash_name(stem) && size < 200_000 {
            icons.push((e.depth(), size, p));
        }
    }
    icons.sort();
    heroes.sort();
    headers.sort();
    if let Some((_, _, p)) = icons.into_iter().next() {
        art.icon = Some(p);
    }
    if let Some((_, p)) = heroes.pop() {
        art.hero = Some(p);
    }
    if let Some((_, p)) = headers.pop() {
        art.header = Some(p);
    }
    art
}

#[cfg(test)]
mod art_tests {
    use super::*;

    fn w(p: &Path, bytes: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; bytes]).unwrap();
    }

    #[test]
    fn finds_art_in_new_layout() {
        let t = tempfile::tempdir().unwrap();
        let c = t.path().join("appcache/librarycache/3241660");
        w(&c.join("0792bd657a88c95b72c337de40de3f80151557a1.jpg"), 1500);
        w(&c.join("1ea445e044a2d5b09cfa8291350b63ebed6e5741/library_hero.jpg"), 300_000);
        w(&c.join("46b4813ef1cd20664299c9e5de847f3579b44f2e/header.jpg"), 40_000);
        w(&c.join("46b4813ef1cd20664299c9e5de847f3579b44f2e/logo.png"), 20_000);
        w(&c.join("c74ee0230d40b4cd12fad898930f7c3687dc3a05/library_600x900.jpg"), 90_000);
        let a = local_art(t.path(), 3241660);
        assert!(a.icon.unwrap().ends_with("0792bd657a88c95b72c337de40de3f80151557a1.jpg"));
        assert!(a.hero.unwrap().ends_with("library_hero.jpg"));
        assert!(a.header.unwrap().ends_with("header.jpg"));
        assert_eq!(local_art(t.path(), 1), SteamArt::default());
    }

    #[test]
    fn finds_art_in_old_layout() {
        let t = tempfile::tempdir().unwrap();
        let c = t.path().join("appcache/librarycache");
        w(&c.join("739630_icon.jpg"), 1200);
        w(&c.join("739630_library_hero.jpg"), 200_000);
        let a = local_art(t.path(), 739630);
        assert!(a.icon.unwrap().ends_with("739630_icon.jpg"));
        assert!(a.hero.is_some());
    }
}
