//! Steam achievements read from Steam's own local cache (no API key, no internet), plus
//! clear guides that Claude writes into the vault (`games/<id>/achievements.json`).
//!
//! - `<Steam>/appcache/stats/UserGameStatsSchema_<appid>.bin`: achievement definitions
//! - `<Steam>/appcache/stats/UserGameStats_<account>_<appid>.bin`: this account's progress
//!   (per stat: `data` bit field, and/or `AchievementTimes` { bit: unix time })
//!
//! Both are binary KeyValues. Layouts vary a little between Steam versions, so parsing is lenient:
//! anything unexpected yields "unknown" rather than an error.

use crate::vault::write_json;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ binary KeyValues

#[derive(Debug, Clone, PartialEq)]
pub enum Kv {
    Obj(Vec<(String, Kv)>),
    Str(String),
    Int(i64),
    Float(f32),
}

impl Kv {
    pub fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Obj(items) => items.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Kv)] {
        match self {
            Kv::Obj(items) => items,
            _ => &[],
        }
    }
    pub fn as_str(&self) -> Option<String> {
        match self {
            Kv::Str(s) => Some(s.clone()),
            Kv::Int(i) => Some(i.to_string()),
            _ => None,
        }
    }
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Kv::Int(i) => Some(*i),
            Kv::Str(s) => s.trim().parse().ok(),
            Kv::Float(f) => Some(*f as i64),
            Kv::Obj(_) => None,
        }
    }
}

fn cstr(d: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    let end = start + d.get(start..)?.iter().position(|&b| b == 0)?;
    *pos = end + 1;
    Some(String::from_utf8_lossy(&d[start..end]).into_owned())
}

fn take<const N: usize>(d: &[u8], pos: &mut usize) -> Option<[u8; N]> {
    let s = d.get(*pos..*pos + N)?;
    *pos += N;
    s.try_into().ok()
}

fn parse_items(d: &[u8], pos: &mut usize, depth: usize) -> Option<Vec<(String, Kv)>> {
    if depth > 64 {
        return None;
    }
    let mut out = Vec::new();
    loop {
        let Some(&t) = d.get(*pos) else {
            // running out of data is fine at the top level only
            return if depth == 0 { Some(out) } else { None };
        };
        *pos += 1;
        if t == 8 || t == 11 {
            return Some(out);
        }
        let key = cstr(d, pos)?;
        let v = match t {
            0 => Kv::Obj(parse_items(d, pos, depth + 1)?),
            1 => Kv::Str(cstr(d, pos)?),
            2 | 4 | 6 => Kv::Int(i32::from_le_bytes(take::<4>(d, pos)?) as i64),
            3 => Kv::Float(f32::from_le_bytes(take::<4>(d, pos)?)),
            5 => {
                let mut units = Vec::new();
                loop {
                    let u = u16::from_le_bytes(take::<2>(d, pos)?);
                    if u == 0 {
                        break;
                    }
                    units.push(u);
                }
                Kv::Str(String::from_utf16_lossy(&units))
            }
            7 => Kv::Int(u64::from_le_bytes(take::<8>(d, pos)?) as i64),
            10 => Kv::Int(i64::from_le_bytes(take::<8>(d, pos)?)),
            _ => return None,
        };
        out.push((key, v));
    }
}

/// Parses a binary KeyValues document into an object holding its top-level keys.
pub fn parse_binary(data: &[u8]) -> Option<Kv> {
    let mut pos = 0;
    parse_items(data, &mut pos, 0).map(Kv::Obj)
}

// ------------------------------------------------------------------ schema + progress

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    pub api_name: String,
    pub name: String,
    pub description: String,
    pub hidden: bool,
    pub icon_url: Option<String>,
    pub icon_gray_url: Option<String>,
    pub unlocked: bool,
    pub unlocked_at: Option<i64>,
    #[serde(skip)]
    stat: String,
    #[serde(skip)]
    bit: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementList {
    pub items: Vec<Achievement>,
    /// false when the progress file couldn't be found/read (everything then shows as not unlocked).
    pub progress_known: bool,
    pub progress_file: Option<PathBuf>,
}

/// Picks the localized text: Korean first, then English, then anything.
fn localized(node: Option<&Kv>) -> String {
    match node {
        Some(Kv::Str(s)) => s.clone(),
        Some(Kv::Obj(items)) => ["koreana", "english"]
            .iter()
            .find_map(|l| items.iter().find(|(k, _)| k.eq_ignore_ascii_case(l)).and_then(|(_, v)| v.as_str()).filter(|s| !s.trim().is_empty()))
            .or_else(|| {
                items
                    .iter()
                    .filter(|(k, _)| !k.eq_ignore_ascii_case("token"))
                    .find_map(|(_, v)| v.as_str().filter(|s| !s.trim().is_empty()))
            })
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn icon_url(app_id: u32, file: Option<String>) -> Option<String> {
    file.filter(|f| !f.trim().is_empty())
        .map(|f| format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/{app_id}/{f}"))
}

fn stats_dir(steam_root: &Path) -> PathBuf {
    steam_root.join("appcache").join("stats")
}

pub fn schema_path(steam_root: &Path, app_id: u32) -> PathBuf {
    stats_dir(steam_root).join(format!("UserGameStatsSchema_{app_id}.bin"))
}

/// Achievement definitions from the schema, in Steam's order. Err when there is no schema yet.
pub fn read_schema(steam_root: &Path, app_id: u32) -> Result<Vec<Achievement>> {
    let p = schema_path(steam_root, app_id);
    let data = fs::read(&p).map_err(|e| Error::io(&p, e))?;
    let root = parse_binary(&data).ok_or_else(|| Error::Invalid("Steam 도전과제 정보 파일을 읽지 못했어요".into()))?;
    let app = root
        .get(&app_id.to_string())
        .or_else(|| root.entries().iter().map(|(_, v)| v).find(|v| v.get("stats").is_some()))
        .ok_or_else(|| Error::Invalid("Steam 도전과제 정보 파일의 형식이 예상과 달라요".into()))?;
    let mut out = Vec::new();
    let mut stats: Vec<&(String, Kv)> = app.get("stats").map(|s| s.entries().iter().collect()).unwrap_or_default();
    stats.sort_by_key(|(k, _)| k.parse::<i64>().unwrap_or(i64::MAX));
    for (sid, stat) in stats {
        let Some(bits) = stat.get("bits") else { continue };
        let mut list: Vec<&(String, Kv)> = bits.entries().iter().collect();
        list.sort_by_key(|(k, v)| v.get("bit").and_then(Kv::as_int).or_else(|| k.parse().ok()).unwrap_or(i64::MAX));
        for (bid, b) in list {
            let bit = b.get("bit").and_then(Kv::as_int).or_else(|| bid.parse().ok()).unwrap_or(0) as u32;
            let display = b.get("display");
            let api_name = b.get("name").and_then(Kv::as_str).unwrap_or_else(|| format!("{sid}_{bit}"));
            let name = localized(display.and_then(|d| d.get("name")));
            out.push(Achievement {
                name: if name.is_empty() { api_name.clone() } else { name },
                api_name,
                description: localized(display.and_then(|d| d.get("desc"))),
                hidden: display.and_then(|d| d.get("hidden")).and_then(Kv::as_int).unwrap_or(0) != 0,
                icon_url: icon_url(app_id, display.and_then(|d| d.get("icon")).and_then(Kv::as_str)),
                icon_gray_url: icon_url(app_id, display.and_then(|d| d.get("icon_gray")).and_then(Kv::as_str)),
                unlocked: false,
                unlocked_at: None,
                stat: sid.clone(),
                bit,
            });
        }
    }
    Ok(out)
}

/// The progress file of the Steam account that played most recently.
pub fn progress_path(steam_root: &Path, app_id: u32) -> Option<PathBuf> {
    let suffix = format!("_{app_id}.bin");
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(stats_dir(steam_root))
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with("UserGameStats_") && !n.starts_with("UserGameStatsSchema_") && n.ends_with(&suffix)
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    files.pop().map(|(_, p)| p)
}

/// stat id -> (bit field, bit -> unlock time)
type Progress = HashMap<String, (u32, HashMap<u32, i64>)>;

fn collect_progress(node: &Kv, stats: &std::collections::HashSet<String>, out: &mut Progress) {
    for (k, v) in node.entries() {
        if let Kv::Obj(_) = v {
            if stats.contains(k) {
                let entry = out.entry(k.clone()).or_default();
                if let Some(d) = v.get("data").and_then(Kv::as_int) {
                    entry.0 |= d as u32;
                }
                if let Some(times) = v.get("AchievementTimes") {
                    for (bit, t) in times.entries() {
                        if let (Ok(b), Some(t)) = (bit.parse::<u32>(), t.as_int()) {
                            if t > 0 {
                                entry.1.insert(b, t);
                            }
                        }
                    }
                }
            }
            collect_progress(v, stats, out);
        }
    }
}

pub fn read(steam_root: &Path, app_id: u32) -> Result<AchievementList> {
    let mut items = read_schema(steam_root, app_id)?;
    let mut list = AchievementList { items: vec![], progress_known: false, progress_file: None };
    if let Some(p) = progress_path(steam_root, app_id) {
        if let Some(root) = fs::read(&p).ok().and_then(|d| parse_binary(&d)) {
            let ids: std::collections::HashSet<String> = items.iter().map(|a| a.stat.clone()).collect();
            let mut prog = Progress::new();
            collect_progress(&root, &ids, &mut prog);
            for a in &mut items {
                if let Some((bits, times)) = prog.get(&a.stat) {
                    let t = times.get(&a.bit).copied();
                    a.unlocked = bits & (1u32 << (a.bit % 32)) != 0 || t.is_some();
                    a.unlocked_at = t;
                }
            }
            list.progress_known = true;
            list.progress_file = Some(p);
        }
    }
    list.items = items;
    Ok(list)
}

// ------------------------------------------------------------------ guides

pub const GUIDE_FILE: &str = "achievements.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    /// How to get it, in plain Korean. May contain line breaks.
    #[serde(default)]
    pub guide: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tips: Vec<String>,
    /// Can be permanently missed in a playthrough.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missable: bool,
    /// "쉬움" | "보통" | "어려움" | "노가다" etc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
    /// Advice for the whole game (order to do things in, what to do first, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    /// Keyed by the achievement's API name (e.g. "ACH_WIN_ONE_GAME").
    #[serde(default)]
    pub items: BTreeMap<String, Guide>,
}

pub fn read_guides(path: &Path) -> Result<Option<GuideFile>> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map(Some)
        .map_err(|e| Error::Json(path.to_path_buf(), e.to_string()))
}

/// How many guides in `incoming` are new or different from `current`.
pub fn incoming_changes(current: Option<&GuideFile>, incoming: &GuideFile) -> usize {
    let changed = incoming
        .items
        .iter()
        .filter(|(k, g)| current.and_then(|c| c.items.get(*k)) != Some(*g))
        .count();
    let overview = incoming.overview.is_some() && current.and_then(|c| c.overview.as_ref()) != incoming.overview.as_ref();
    changed + overview as usize
}

/// Adds/updates guides from `incoming` into the vault file. Guides already in the vault
/// that `incoming` doesn't mention are kept. Returns how many changed.
pub fn merge_guides(vault_file: &Path, incoming: &GuideFile) -> Result<usize> {
    let mut current = read_guides(vault_file)?.unwrap_or_default();
    let n = incoming_changes(Some(&current), incoming);
    for (k, g) in &incoming.items {
        current.items.insert(k.clone(), g.clone());
    }
    if incoming.overview.is_some() {
        current.overview = incoming.overview.clone();
    }
    if incoming.updated.is_some() {
        current.updated = incoming.updated.clone();
    }
    write_json(vault_file, &current)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tiny binary KeyValues writer for tests.
    pub enum W<'a> {
        O(&'a str, Vec<W<'a>>),
        S(&'a str, &'a str),
        I(&'a str, i32),
        L(&'a str, u64),
    }
    pub fn enc(items: &[W], out: &mut Vec<u8>) {
        for it in items {
            match it {
                W::O(k, c) => {
                    out.push(0);
                    out.extend(k.as_bytes());
                    out.push(0);
                    enc(c, out);
                    out.push(8);
                }
                W::S(k, v) => {
                    out.push(1);
                    out.extend(k.as_bytes());
                    out.push(0);
                    out.extend(v.as_bytes());
                    out.push(0);
                }
                W::I(k, v) => {
                    out.push(2);
                    out.extend(k.as_bytes());
                    out.push(0);
                    out.extend(v.to_le_bytes());
                }
                W::L(k, v) => {
                    out.push(7);
                    out.extend(k.as_bytes());
                    out.push(0);
                    out.extend(v.to_le_bytes());
                }
            }
        }
    }

    fn ach<'a>(bit: &'a str, api: &'a str, ko: &'a str, en: &'a str, hidden: &'a str) -> W<'a> {
        W::O(
            bit,
            vec![
                W::S("name", api),
                W::I("bit", bit.parse().unwrap()),
                W::O(
                    "display",
                    vec![
                        W::O("name", vec![W::S("english", en), W::S("koreana", ko), W::S("token", "NEW_ACHIEVEMENT")]),
                        W::O("desc", vec![W::S("english", "Do the thing")]),
                        W::S("hidden", hidden),
                        W::S("icon", "abc.jpg"),
                        W::S("icon_gray", "abc_gray.jpg"),
                    ],
                ),
            ],
        )
    }

    fn setup(t: &Path) {
        let stats = t.join("appcache/stats");
        fs::create_dir_all(&stats).unwrap();
        let mut b = Vec::new();
        enc(
            &[W::O(
                "3241660",
                vec![
                    W::S("gamename", "R.E.P.O."),
                    W::O(
                        "stats",
                        vec![
                            W::O("2", vec![W::S("type", "4"), W::O("bits", vec![ach("1", "ACH_B", "", "Second", "1"), ach("0", "ACH_A", "첫 탈출", "First", "0")])]),
                            W::O("1", vec![W::S("type", "1"), W::S("name", "kills")]), // a plain stat, no bits
                            W::O("3", vec![W::S("type", "4"), W::O("bits", vec![ach("0", "ACH_C", "", "Third", "0")])]),
                        ],
                    ),
                ],
            )],
            &mut b,
        );
        b.push(8);
        fs::write(stats.join("UserGameStatsSchema_3241660.bin"), &b).unwrap();
    }

    #[test]
    fn reads_schema_and_progress() {
        let t = tempfile::tempdir().unwrap();
        setup(t.path());
        // no progress file yet
        let l = read(t.path(), 3241660).unwrap();
        assert_eq!(l.items.len(), 3);
        assert!(!l.progress_known);
        assert_eq!(l.items[0].api_name, "ACH_A");
        assert_eq!(l.items[0].name, "첫 탈출");
        assert_eq!(l.items[1].name, "Second");
        assert!(l.items[1].hidden);
        assert_eq!(l.items[0].description, "Do the thing");
        assert!(l.items[0].icon_url.as_deref().unwrap().ends_with("/3241660/abc.jpg"));

        // progress: stat 2 bit 0 via data bits, stat 3 bit 0 via AchievementTimes only
        let mut p = Vec::new();
        enc(
            &[W::O(
                "cache",
                vec![
                    W::I("crc", 1),
                    W::O("2", vec![W::I("data", 0b01), W::O("AchievementTimes", vec![W::I("0", 1_764_000_000)])]),
                    W::O("3", vec![W::O("AchievementTimes", vec![W::L("0", 1_765_000_000)])]),
                ],
            )],
            &mut p,
        );
        p.push(8);
        fs::write(t.path().join("appcache/stats/UserGameStats_12345_3241660.bin"), &p).unwrap();
        let l = read(t.path(), 3241660).unwrap();
        assert!(l.progress_known);
        let get = |api: &str| l.items.iter().find(|a| a.api_name == api).unwrap().clone();
        assert!(get("ACH_A").unlocked);
        assert_eq!(get("ACH_A").unlocked_at, Some(1_764_000_000));
        assert!(!get("ACH_B").unlocked);
        assert!(get("ACH_C").unlocked);
    }

    #[test]
    fn garbage_is_not_a_crash() {
        assert!(parse_binary(&[0, b'a', 0, 99, 1, 2]).is_none());
        let t = tempfile::tempdir().unwrap();
        assert!(read(t.path(), 1).is_err());
    }

    #[test]
    fn merges_guides_without_losing_old_ones() {
        let t = tempfile::tempdir().unwrap();
        let vault_file = t.path().join("achievements.json");
        let mut a = GuideFile::default();
        a.items.insert("ACH_A".into(), Guide { guide: "옛 공략".into(), ..Default::default() });
        a.items.insert("ACH_B".into(), Guide { guide: "B 공략".into(), ..Default::default() });
        write_json(&vault_file, &a).unwrap();
        let mut inc = GuideFile::default();
        inc.items.insert("ACH_A".into(), Guide { guide: "새 공략".into(), missable: true, ..Default::default() });
        inc.items.insert("ACH_B".into(), Guide { guide: "B 공략".into(), ..Default::default() });
        inc.items.insert("ACH_C".into(), Guide { guide: "C 공략".into(), ..Default::default() });
        assert_eq!(incoming_changes(read_guides(&vault_file).unwrap().as_ref(), &inc), 2);
        assert_eq!(merge_guides(&vault_file, &inc).unwrap(), 2);
        let g = read_guides(&vault_file).unwrap().unwrap();
        assert_eq!(g.items.len(), 3);
        assert_eq!(g.items["ACH_A"].guide, "새 공략");
        assert!(g.items["ACH_A"].missable);
        assert_eq!(incoming_changes(Some(&g), &inc), 0);
    }
}
