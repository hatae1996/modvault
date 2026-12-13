# 내 모드 금고

이 폴더가 모든 게임 모드의 **원본**이에요. 외장하드에 두고 다니면서, GitHub에 백업해요.
ModVault 앱은 이 폴더를 보고 각 PC의 게임 폴더에 모드를 복사(적용)하거나 원래대로 되돌려요(해제).

## 폴더 구조

```
ModVault/
  vault.json                 금고 이름과 ID (지우거나 ID를 바꾸지 마세요)
  games/
    <게임 id>/
      game.json              게임 정보 (Steam 앱 ID 등)
      cover.jpg              (선택) 앱에 보일 커버 이미지
      achievements.json      (선택) Claude가 쓴 Steam 도전과제 공략
      mods/
        <모드 id>/
          mod.json           모드 정보 (버전, 대상 게임 버전, 설치 위치)
          files/             게임 폴더와 똑같은 구조로 넣는 모드 파일
          README.txt 등      files 바깥의 파일은 게임에 복사되지 않아요 (메모, 원본 작업 파일용)
```

## game.json

```json
{
  "name": "R.E.P.O.",
  "steamAppId": 3241660,
  "installDir": "REPO",
  "exe": "REPO.exe",
  "accent": "#f2b134"
}
```

| 항목 | 뜻 |
|---|---|
| `name` | 앱에 보일 이름 |
| `steamAppId` | Steam 상점 주소 `store.steampowered.com/app/숫자`의 숫자. 이걸로 설치 위치와 게임 빌드를 자동으로 찾아요 |
| `installDir` | (선택) `steamapps/common` 아래 폴더 이름. 앱 ID로 못 찾을 때 씀 |
| `exe` | (선택) 실행 파일 이름. 직접 지정한 폴더가 맞는지 확인할 때 씀 |
| `accent` | (선택) 게임 화면의 테마 색 |
| `notes` | (선택) 게임 화면에 보일 메모 |

## mod.json

```json
{
  "name": "REKA 한글 번역",
  "version": "1.4.0",
  "author": "나",
  "description": "대사, 퀘스트, UI 한국어 번역",
  "gameVersion": "1.0.3",
  "gameBuild": "21050012",
  "requires": [],
  "install": [
    { "from": "files", "root": "game", "to": "" }
  ],
  "changelog": [
    { "version": "1.4.0", "date": "2026-11-24", "notes": "3장 대사 번역" }
  ]
}
```

| 항목 | 뜻 |
|---|---|
| `version` | 모드 버전. **파일을 고칠 때마다 올리세요.** 다른 PC에서 "새 버전 있음"으로 보여요 |
| `gameVersion` | 이 모드를 만든 게임 버전 (사람이 읽는 값, 예: `1.0.3`) |
| `gameBuild` | 동작을 확인한 Steam 빌드 번호. 앱의 "지금 빌드에서 동작 확인함" 버튼이 자동으로 적어 줘요. 게임이 업데이트되면 앱에 "게임 업데이트 후 확인 안 됨"이 떠요 |
| `requires` | 먼저 적용돼야 하는 같은 게임의 모드 id. 예: `["bepinex"]` |
| `replaces` | (합친 모드) 이 모드에 합쳐진 모드 id. 켜면 그 모드들은 자동으로 꺼지고, 앱에서 금고 정리를 할 수 있어요 |
| `category` | 앱에서 모드를 묶어 보여 주는 분류. 예: `"화면 표시"`. 없으면 '기타' |
| `install` | 어디에 복사할지. 생략하면 `files` → 게임 폴더 |
| `changelog` | 버전별 변경 기록. 앱에 보여요 |

### install 규칙

`files` 폴더 안의 내용을 `root`의 `to` 폴더 아래로 복사해요.

| `root` | 위치 |
|---|---|
| `game` | 게임 설치 폴더 (기본값) |
| `localLow` | `%USERPROFILE%\AppData\LocalLow` (Unity 게임의 설정/세이브) |
| `roaming` | `%APPDATA%` |
| `localAppData` | `%LOCALAPPDATA%` (언리얼 게임의 설정/세이브) |
| `documents` | 문서 폴더 |

예시:

```json
"install": [
  { "from": "files", "root": "game", "to": "" },
  { "from": "plugins", "root": "game", "to": "BepInEx/plugins/MyMod" },
  { "from": "build/ko.pak", "root": "game", "to": "REKA/Content/Paks/~mods/ko_P.pak" }
]
```

`from`이 파일 하나면 `to`는 그 파일이 놓일 전체 경로예요.

## 규칙

- 모드 아이콘: `mod.json` 옆에 `icon.svg`(또는 `icon.png`, 512KB 이하)를 두면 앱이 그 그림을 써요. 없으면 이름 첫 글자로 그려요.
- 두 모드가 같은 파일을 덮어쓰면 앱이 적용을 막아요. 겹치는 파일은 한 모드로 합치고 `replaces`에 합쳐진 모드를 적으세요.
- 앱에서 "금고에서 삭제"한 모드는 `_삭제한 모드` 폴더로 옮겨져요. 다시 쓰려면 그 폴더를 `games/<게임>/mods/`로 옮기면 돼요.
- 모드 파일을 고친 뒤엔 `version`을 올리고 `changelog`에 한 줄 적으세요.
- 게임이 업데이트되어 모드 파일이 덮어써지면 앱이 "게임 업데이트로 파일이 바뀜"을 보여 줘요. 체크된 채로 **적용**을 누르면 새 게임 파일을 원본으로 백업하고 모드를 다시 넣어요.
- 100MB가 넘는 파일은 GitHub에 그냥 올라가지 않아요. `.gitattributes`를 참고해 Git LFS를 쓰세요.
