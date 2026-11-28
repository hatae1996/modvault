# 모드 금고 작업 규칙 (Claude용)

이 폴더는 ModVault 앱이 읽는 모드 금고야. 모드를 만들거나 고칠 때 아래 규칙을 지켜 줘. 형식의 전체 설명은 README.md에 있어.

## 새 게임

- `games/<id>/game.json`을 만든다. `id`는 영문 소문자와 `-`만.
- `steamAppId`는 Steam 상점 주소의 숫자. 확실하지 않으면 사용자에게 물어본다.

## 새 모드

1. `games/<게임 id>/mods/<모드 id>/`를 만든다.
2. `mod.json`에 `name`, `version`(`0.1.0`부터), `description`, `gameVersion`, `changelog`를 적는다.
3. 게임에 들어갈 파일은 `files/` 아래에 **게임 설치 폴더와 똑같은 상대 경로**로 둔다.
   - 예: BepInEx 플러그인 → `files/BepInEx/plugins/<모드이름>/<모드이름>.dll`
   - 게임 폴더 밖(AppData 등)에 들어가야 하면 `install` 규칙에 `root`를 지정한다.
4. 모드 로더가 필요하면 `requires`에 로더 모드 id를 넣는다 (예: `["bepinex"]`).
5. 소스 코드, 번역 원문 시트, 빌드 스크립트 같은 작업 파일은 `files/` **바깥**(예: `src/`, `work/`)에 둔다. `files/` 안의 모든 것은 게임 폴더로 복사된다.

## 모드 수정

- 파일을 바꿨으면 반드시 `version`을 올린다 (번역 추가·버그 수정은 끝자리, 큰 변경은 가운데 자리).
- `changelog` 맨 앞에 `{ "version", "date": "YYYY-MM-DD", "notes" }`를 추가한다.
- 게임 업데이트에 맞춰 고쳤다면 `gameVersion`도 고친다. `gameBuild`는 사용자가 앱에서 "지금 빌드에서 동작 확인함"을 눌러 기록하니 직접 추측해서 쓰지 않는다.

## 번역 모드

- 번역은 원문 파일을 `work/`에 보관하고, 게임이 읽는 결과물만 `files/`에 둔다.
- 게임이 업데이트되면 `work/`의 원문과 새 게임 파일을 비교해 바뀐 문장만 다시 번역한다.
- 용어집은 `work/glossary.md`에 모아서 용어를 통일한다.

## 하지 말 것

- `vault.json`의 `id`를 바꾸지 않는다 (앱이 외장하드를 다시 찾을 때 쓴다).
- 두 모드가 같은 파일을 덮어쓰게 만들지 않는다.
- `files/` 안에 메모나 임시 파일을 두지 않는다.
