//! The Claude workspace: `<game folder>/_ModVault/`.
//!
//! Claude works directly in the game folder (that's the folder the user grants it). The app
//! keeps a working copy of every mod there and a rules file, and picks finished mods up:
//!
//! ```text
//! <game>/_ModVault/
//!   CLAUDE.md                    rules + current mod list (written by the app)
//!   originals/<rel path>         untouched game files, saved by Claude before editing
//!   mods/<mod id>/               working copy of a mod (mod.json, files/, work/ ...)
//!     .modvault-base.json        which vault version this copy started from (app-owned)
//! ```

use crate::engine::HashCache;
use crate::model::ModManifest;
use crate::state::now;
use crate::vault::{mod_files, write_json, VaultGame, VaultMod, MOD_FILE};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub const WS_DIR: &str = "_ModVault";
pub const BASE_FILE: &str = ".modvault-base.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Base {
    vault_hash: String,
    version: String,
    synced_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WsState {
    /// Not in the vault yet.
    New,
    /// Edited here, vault unchanged since: ready to save.
    Changed,
    /// Edited here AND the vault changed meanwhile (e.g. updated from the other PC).
    Conflict,
    /// Unchanged here, but the vault has something newer.
    Stale,
    /// Same as the vault.
    Same,
    /// Came from the vault, but the mod was deleted from the vault since (e.g. on the other PC).
    Removed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsMod {
    pub id: String,
    pub name: String,
    pub version: String,
    pub vault_version: Option<String>,
    pub state: WsState,
    pub file_count: usize,
    pub changelog_top: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub path: PathBuf,
    pub mods: Vec<WsMod>,
    pub originals: usize,
}

pub fn ws_dir(game_dir: &Path) -> PathBuf {
    game_dir.join(WS_DIR)
}

fn skip(name: &str) -> bool {
    name == BASE_FILE || name == ".DS_Store" || name == "Thumbs.db" || name == "desktop.ini"
}

/// One hash for a whole mod folder (paths + contents), ignoring app bookkeeping files.
pub fn package_hash(dir: &Path, cache: &HashCache) -> Result<String> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for e in WalkDir::new(dir).follow_links(true) {
        let e = e.map_err(|e| Error::Invalid(e.to_string()))?;
        if !e.file_type().is_file() || skip(&e.file_name().to_string_lossy()) {
            continue;
        }
        let rel = e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
        entries.push((rel, cache.hash(e.path())?));
    }
    entries.sort();
    let mut h = blake3::Hasher::new();
    for (rel, fh) in entries {
        h.update(rel.as_bytes());
        h.update(b"\0");
        h.update(fh.as_bytes());
        h.update(b"\n");
    }
    Ok(h.finalize().to_hex().to_string())
}

fn read_base(wdir: &Path) -> Option<Base> {
    serde_json::from_str(&fs::read_to_string(wdir.join(BASE_FILE)).ok()?).ok()
}

fn write_base(wdir: &Path, vault_hash: String, version: &str) -> Result<()> {
    write_json(&wdir.join(BASE_FILE), &Base { vault_hash, version: version.to_string(), synced_at: now() })
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    for e in WalkDir::new(src).follow_links(true) {
        let e = e.map_err(|e| Error::Invalid(e.to_string()))?;
        let rel = e.path().strip_prefix(src).unwrap();
        let to = dst.join(rel);
        if e.file_type().is_dir() {
            fs::create_dir_all(&to).map_err(|er| Error::io(&to, er))?;
        } else if e.file_type().is_file() && !skip(&e.file_name().to_string_lossy()) {
            if let Some(p) = to.parent() {
                fs::create_dir_all(p).map_err(|er| Error::io(p, er))?;
            }
            fs::copy(e.path(), &to).map_err(|er| Error::io(&to, er))?;
        }
    }
    Ok(())
}

fn state_of(wdir: &Path, vm: Option<&VaultMod>, cache: &HashCache) -> Result<WsState> {
    let Some(vm) = vm else {
        return Ok(if read_base(wdir).is_some() { WsState::Removed } else { WsState::New });
    };
    let work = package_hash(wdir, cache)?;
    let vault = package_hash(&vm.dir, cache)?;
    if work == vault {
        return Ok(WsState::Same);
    }
    Ok(match read_base(wdir) {
        Some(b) => match (work != b.vault_hash, vault != b.vault_hash) {
            (true, false) => WsState::Changed,
            (false, true) => WsState::Stale,
            (true, true) => WsState::Conflict,
            (false, false) => WsState::Same,
        },
        None => WsState::Changed,
    })
}

fn read_manifest(wdir: &Path) -> Result<ModManifest> {
    let p = wdir.join(MOD_FILE);
    let text = fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Error::Json(p, e.to_string()))
}

fn dir_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// What's in the workspace, compared with the vault. `None` when there is no workspace.
pub fn scan(game_dir: &Path, game: &VaultGame, cache: &HashCache) -> Option<Workspace> {
    let ws = ws_dir(game_dir);
    if !ws.is_dir() {
        return None;
    }
    let mut mods = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(ws.join("mods"))
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    dirs.sort();
    for wdir in dirs {
        let id = dir_name(&wdir);
        if id.starts_with('.') {
            continue;
        }
        let vm = game.get_mod(&id);
        let mut item = WsMod {
            id: id.clone(),
            name: id.clone(),
            version: String::new(),
            vault_version: vm.map(|m| m.manifest.version.clone()),
            state: WsState::Same,
            file_count: 0,
            changelog_top: None,
            error: None,
        };
        match read_manifest(&wdir) {
            Ok(m) => {
                item.name = m.name.clone();
                item.version = m.version.clone();
                item.changelog_top = m.changelog.first().map(|c| c.notes.clone()).filter(|s| !s.is_empty());
                let check = VaultMod { manifest: ModManifest { id: id.clone(), ..m.clone() }, dir: wdir.clone() };
                match mod_files(&check) {
                    Ok(f) => item.file_count = f.len(),
                    Err(e) => item.error = Some(e.to_string()),
                }
                if !m.id.is_empty() && m.id != id {
                    item.error = Some(format!("mod.json의 id('{}')와 폴더 이름('{id}')이 달라요", m.id));
                }
            }
            Err(e) => item.error = Some(e.to_string()),
        }
        match state_of(&wdir, vm, cache) {
            Ok(s) => item.state = s,
            Err(e) => item.error = item.error.or(Some(e.to_string())),
        }
        mods.push(item);
    }
    let originals = WalkDir::new(ws.join("originals")).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()).count();
    Some(Workspace { path: ws, mods, originals })
}

/// Info written into CLAUDE.md.
pub struct GameInfo<'a> {
    pub name: &'a str,
    pub game_dir: &'a Path,
    pub build: Option<&'a str>,
    /// (id, name, version, status on this PC)
    pub mods: Vec<(String, String, String, String)>,
}

/// Creates/refreshes the workspace: rules file, and working copies of vault mods that are
/// missing or behind the vault. Copies with unsaved edits are never touched.
pub fn prepare(game_dir: &Path, game: &VaultGame, info: &GameInfo, cache: &HashCache) -> Result<PathBuf> {
    let ws = ws_dir(game_dir);
    for d in [ws.join("mods"), ws.join("originals")] {
        fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
    }
    for vm in &game.mods {
        let wdir = ws.join("mods").join(&vm.manifest.id);
        let refresh = !wdir.exists() || state_of(&wdir, Some(vm), cache)? == WsState::Stale;
        if refresh {
            refresh_from_vault(&wdir, vm, cache)?;
        }
    }
    fs::write(ws.join("CLAUDE.md"), claude_md(info)).map_err(|e| Error::io(&ws, e))?;
    Ok(ws)
}

/// Overwrites a working copy with the vault version (drops edits made here).
pub fn refresh_from_vault(wdir: &Path, vm: &VaultMod, cache: &HashCache) -> Result<()> {
    if wdir.exists() {
        fs::remove_dir_all(wdir).map_err(|e| Error::io(wdir, e))?;
    }
    copy_dir(&vm.dir, wdir)?;
    write_base(wdir, package_hash(&vm.dir, cache)?, &vm.manifest.version)
}

/// Deletes a mod's working copy from the game folder's `_ModVault/mods/`.
pub fn remove_working_copy(game_dir: &Path, mod_id: &str) -> Result<()> {
    let wdir = ws_dir(game_dir).join("mods").join(mod_id);
    if wdir.exists() {
        fs::remove_dir_all(&wdir).map_err(|e| Error::io(&wdir, e))?;
    }
    Ok(())
}

/// Saves a working copy into the vault (`games/<game>/mods/<id>/`), replacing what was there.
pub fn upload(game_dir: &Path, game: &VaultGame, mod_id: &str, cache: &HashCache) -> Result<String> {
    let wdir = ws_dir(game_dir).join("mods").join(mod_id);
    let manifest = read_manifest(&wdir)?;
    if !manifest.id.is_empty() && manifest.id != mod_id {
        return Err(Error::Invalid(format!("mod.json의 id('{}')와 폴더 이름('{mod_id}')이 달라요", manifest.id)));
    }
    if manifest.name.trim().is_empty() {
        return Err(Error::Invalid("mod.json에 name이 없어요".into()));
    }
    let check = VaultMod { manifest: ModManifest { id: mod_id.to_string(), ..manifest.clone() }, dir: wdir.clone() };
    if mod_files(&check)?.is_empty() {
        return Err(Error::Invalid("files 폴더에 게임에 넣을 파일이 없어요".into()));
    }
    for f in mod_files(&check)? {
        if f.target.rel.split('/').next().is_some_and(|p| p.eq_ignore_ascii_case(WS_DIR)) {
            return Err(Error::Invalid(format!("모드 파일이 {WS_DIR} 폴더 안을 가리켜요: {}", f.target.rel)));
        }
    }

    let mods_dir = game.dir.join("mods");
    let dest = mods_dir.join(mod_id);
    let tmp = mods_dir.join(format!(".{mod_id}.uploading"));
    let old = mods_dir.join(format!(".{mod_id}.old"));
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_dir_all(&old);
    copy_dir(&wdir, &tmp)?;
    if dest.exists() {
        fs::rename(&dest, &old).map_err(|e| Error::io(&dest, e))?;
    }
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::rename(&old, &dest);
        return Err(Error::io(&dest, e));
    }
    let _ = fs::remove_dir_all(&old);
    write_base(&wdir, package_hash(&dest, cache)?, &manifest.version)?;
    Ok(manifest.version)
}

fn claude_md(info: &GameInfo) -> String {
    let mut table = String::new();
    if info.mods.is_empty() {
        table.push_str("(아직 없음)\n");
    } else {
        table.push_str("| 폴더(id) | 이름 | 금고 버전 | 이 PC 상태 |\n|---|---|---|---|\n");
        for (id, name, ver, st) in &info.mods {
            table.push_str(&format!("| `{id}` | {name} | {ver} | {st} |\n"));
        }
    }
    format!(
        r#"# ModVault 작업 규칙: {name}

이 `_ModVault` 폴더는 사용자의 모드 관리 앱(ModVault)과 Claude가 모드를 주고받는 곳이야.
이 파일은 앱이 자동으로 만들었어. 작업을 시작하기 전에 끝까지 읽고 규칙대로 해 줘.

## 이 게임

- 게임 폴더: `{dir}`
- Steam 빌드: {build}
- 금고에 있는 모드 (작업본이 `_ModVault/mods/<폴더>/`에 들어 있어):

{table}
## 작업 순서

1. **게임 파일을 고치기 전에 원본부터 저장해.**
   고칠 게임 파일을 `_ModVault/originals/` 아래 **같은 상대 경로**로 먼저 복사해.
   - 예: `Game_Data/Managed/Assembly-CSharp.dll`을 고치려면 먼저
     `_ModVault/originals/Game_Data/Managed/Assembly-CSharp.dll`로 복사.
   - 그 경로에 이미 파일이 있으면 **덮어쓰지 마.** 그게 진짜 원본이야.
   - 게임 폴더 밖 파일이면 앞에 위치를 붙여: `originals/@localLow/...`, `originals/@roaming/...`,
     `originals/@localAppData/...`, `originals/@documents/...`
   - 새로 만드는 파일은 원본이 없으니 복사하지 않아도 돼.
   - 위 표에서 "적용됨"인 모드의 파일은 앱이 진짜 원본을 따로 갖고 있어. 그 파일들은 originals에 복사하지 마.
2. 게임 폴더에서 직접 고치고, 사용자와 함께 게임에서 테스트해.
3. 완성되면 모드를 `_ModVault/mods/<폴더>/`에 정리해.
   - 기존 모드를 고칠 때는 이미 있는 그 폴더를 고쳐. 폴더 이름을 바꾸지 마.
   - 새 모드는 영문 소문자와 `-`로 된 폴더를 새로 만들어 (예: `shop-korean`).
   - `mod.json`: 아래 형식
   - `files/`: 게임에 들어갈 **최종 파일만**, 게임 폴더와 같은 상대 경로로
     (예: `files/BepInEx/plugins/MyMod/MyMod.dll`)
   - `work/`: 번역 원문, 용어집, 소스 코드, 빌드 스크립트 같은 작업 파일 (게임에 복사되지 않아)
   - 게임 폴더에 넣은 파일과 `files/` 안의 파일이 **똑같아야** 앱이 "이미 적용됨"으로 인식해.
4. `mod.json`의 `version`을 올리고 `changelog` 맨 앞에 이번 변경을 한 줄 적어.
5. 사용자에게 이렇게 알려 줘: **"ModVault 앱에서 {name} 화면의 'Claude 작업'에 있는 '금고에 저장'을 눌러 주세요."**

## mod.json 형식

```json
{{
  "name": "모드 이름",
  "version": "1.0.0",
  "author": "작성자",
  "description": "한 줄 설명",
  "gameVersion": "이 모드를 만든 게임 버전 (모르면 비워 둬)",
  "requires": [],
  "category": "화면 표시",
  "install": [{{ "from": "files", "root": "game", "to": "" }}],
  "changelog": [{{ "version": "1.0.0", "date": "YYYY-MM-DD", "notes": "무엇을 바꿨는지" }}]
}}
```

- `requires`: 먼저 적용돼야 하는 같은 게임의 다른 모드 폴더 이름 (예: `["bepinex"]`)
- `install.root`: `game`(게임 폴더), `localLow`, `roaming`, `localAppData`, `documents`
- `category`: 앱이 모드를 아이콘으로 묶어 보여 주는 분류. 다른 모드의 `mod.json`에 있는 분류 중 맞는 걸 그대로 쓰고, 맞는 게 없을 때만 짧은 새 이름을 써.
- 아이콘: `mod.json` 옆에 `icon.svg`(64×64)를 둬. 다른 모드의 `icon.svg`와 같은 모양(둥근 사각 배경 + 흰 선 그림)으로 맞춰. 버전은 올리지 않아도 돼.
- 버전 규칙: 번역 추가나 버그 수정은 끝자리(1.0.0 → 1.0.1), 기능 추가는 가운데 자리(1.0.0 → 1.1.0)
- `gameBuild`는 적지 마. 사용자가 앱에서 "지금 빌드에서 동작 확인함"으로 기록해.

## 모드 합치기

여러 모드를 하나로 합칠 때는 기존 모드 폴더를 고치거나 지우지 말고:

1. 새 폴더 `_ModVault/mods/<새 id>/`를 만들어 합친 결과를 넣어.
2. `mod.json`에 `"replaces": ["합쳐진 모드 id", ...]`를 적어. 다른 모드가 기존 모드를 `requires`로 쓰고 있었다면 그 모드의 `requires`도 새 id로 바꿔 줘.
3. 사용자에게 알려 줘: "앱에서 새 모드를 금고에 저장하고 켜면 합쳐진 모드들은 자동으로 꺼져요. 그다음 새 모드의 '합쳐진 모드 금고에서 정리'를 누르면 돼요."

## 도전과제 공략 (사용자가 부탁할 때)

사용자가 ModVault 앱의 "Claude에게 공략 요청"으로 남은 도전과제 목록을 보내면:

1. 웹에서 각 도전과제의 공략을 찾아봐 (Steam 가이드, 위키, 공략 사이트 등).
2. `_ModVault/achievements.json`에 한국어로 정리해. 파일이 이미 있으면 기존 항목은 남기고 추가하거나 고쳐.
3. 사용자에게 **"ModVault 앱의 도전과제 탭에서 '금고에 저장'을 눌러 주세요"**라고 알려 줘.

```json
{{
  "updated": "YYYY-MM-DD",
  "overview": "게임 전체 공략 순서나 먼저 챙길 것 (선택)",
  "items": {{
    "ACH_API_NAME": {{
      "guide": "어떻게 하면 되는지 구체적인 단계. 줄바꿈 가능",
      "tips": ["짧은 팁"],
      "missable": false,
      "difficulty": "쉬움",
      "sources": ["https://참고한-주소"]
    }}
  }}
}}
```

- 키는 앱이 보낸 목록의 **영문 ID**(API 이름)를 그대로 써.
- `missable`: 한 번 지나가면 다시 못 하는 도전과제면 true
- `difficulty`: 쉬움 / 보통 / 어려움 / 노가다 중 하나
- 확인이 안 되는 내용은 지어내지 말고 "확실하지 않음"이라고 적어. 게임 버전에 따라 바뀐 내용이면 그것도 적어.

## 하지 말 것

- `mods/*/.modvault-base.json`을 고치거나 지우지 마 (앱이 쓰는 파일이야).
- `files/` 안에 `_ModVault` 폴더를 넣지 마.
- 두 모드가 같은 게임 파일을 덮어쓰게 만들지 마. 겹치면 한 모드로 합쳐 (아래 "모드 합치기").
- 이 `CLAUDE.md`는 앱이 다시 만들 때 덮어써지니까 고치지 마.
"#,
        name = info.name,
        dir = info.game_dir.display(),
        build = info.build.unwrap_or("알 수 없음"),
        table = table,
    )
}
