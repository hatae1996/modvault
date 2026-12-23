# ModVault

내 게임 모드를 외장하드 하나에 모아 두고, 어느 PC에서든 체크박스와 **적용** 버튼으로 똑같이 맞추는 Windows 앱.

- 게임별 프로필 (Steam처럼 왼쪽 목록 + 게임 화면)
- Steam 라이브러리를 읽어 게임 설치 여부, 설치 위치, 게임 빌드를 자동으로 찾음
- 게임 폴더와 금고를 해시로 비교해서 적용됨 / 새 버전 있음 / 게임 업데이트로 파일이 바뀜을 표시
- 적용할 때 덮어쓰는 원본은 PC마다 백업하고, 해제하면 원래대로 되돌림
- 모드 버전과 동작 확인한 게임 빌드를 기록. 게임이 업데이트되면 확인이 필요한 모드를 알려 줌
- 외장하드 드라이브 문자가 바뀌어도 자동으로 다시 찾음
- 금고가 바뀌면 GitHub 비공개 저장소에 자동 백업 (100MB 넘는 파일은 제외, 파일이 갑자기 많이 사라지면 멈춤)

## 폴더

| 폴더 | 내용 |
|---|---|
| `modcore/` | 핵심 로직 (Rust). 금고 읽기, Steam 탐지, 적용/백업/복원 엔진, git. 테스트 포함 |
| `src-tauri/` | Tauri 앱. modcore를 화면에서 부를 수 있는 명령으로 연결 |
| `src/` | 화면 (React + TypeScript) |
| `sample-vault/ModVault/` | 외장하드에 복사해서 쓸 금고 예시 (R.E.P.O., 파스모포비아, REKA) |

## 설치 파일 만들기

### 방법 1: GitHub에서 자동으로 (추천, PC에 아무것도 안 깔아도 됨)

1. 이 폴더를 GitHub 저장소(비공개 가능)에 올려요.
2. 저장소의 **Actions** 탭 → **Windows 설치 파일 만들기** → **Run workflow**.
3. 10분쯤 뒤 끝나면 실행 결과 페이지 아래 **Artifacts**에서 `ModVault-windows-setup`을 받아요. 안의 `ModVault_0.1.0_x64-setup.exe`를 두 PC에 설치하면 돼요.

### 방법 2: 내 PC에서 직접

1. [Rust](https://rustup.rs) 설치 (설치 중 Visual Studio C++ Build Tools 설치를 안내하면 따라가요)
2. [Node.js](https://nodejs.org) LTS 설치
3. 이 폴더에서:

```powershell
npm install
npm run tauri build      # 설치 파일: src-tauri\target\release\bundle\nsis\
npm run tauri dev        # 개발 모드로 바로 실행
```

`npm run dev`만 실행하면 브라우저에서 예시 데이터로 화면만 볼 수 있어요.

## 처음 쓰기

1. `sample-vault/ModVault` 폴더를 외장하드 맨 위에 복사해요 (예: `E:\ModVault`).
2. 지금 쓰는 모드 파일을 각 모드의 `files/` 폴더에 게임 폴더와 같은 구조로 넣어요. 형식은 금고 안의 `README.md`를 보세요.
3. 앱을 열면 외장하드의 금고를 자동으로 찾아요.
4. 설정 → GitHub 백업에서 비공개 저장소 주소를 넣고 연결해요 (PC에 [git](https://git-scm.com)이 필요해요).

이미 손으로 모드를 넣어 둔 PC라면, 금고 파일과 같은 파일이 게임 폴더에 있는 모드는 **적용됨 (기록 없음)**으로 보여요.
그대로 써도 되지만, 원본 백업이 없으니 한 번 Steam에서 "게임 파일 무결성 확인"을 하고 앱으로 다시 적용하는 걸 추천해요.

## Claude로 모드 만들기

Claude에게는 **게임 폴더 접근 권한만** 주면 돼요. 외장하드 금고는 앱이 관리해요.

1. 앱에서 게임을 고르고 **Claude 작업 → Claude 작업 폴더 만들기**를 눌러요.
   게임 폴더 안에 `_ModVault/`가 생겨요.
   - `CLAUDE.md`: Claude가 지킬 규칙과 지금 금고에 있는 모드 목록
   - `mods/<모드>/`: 금고에 있는 모드의 작업본
   - `originals/`: Claude가 게임 파일을 고치기 전에 원본을 저장해 두는 곳
2. **Claude에게 줄 안내 복사**를 눌러 Claude 채팅에 붙여 넣고, 만들 모드를 적어요.
   Claude가 게임 폴더 접근 권한을 요청하면 허락해요.
3. Claude는 원본을 저장하고, 게임 폴더를 직접 고쳐 가며 함께 테스트해요. 그다음 완성본을 `_ModVault/mods/<모드>/`에 정리하고, 버전과 변경 기록을 적어요.
4. 앱의 Claude 작업에 **수정됨** 또는 **새 모드**가 뜨면 **금고에 저장**을 눌러요.
   - 외장하드 금고에 새 버전이 저장돼요.
   - 게임 폴더에 이미 들어간 파일은 이 PC의 적용 기록으로 등록돼요. Claude가 저장한 원본은 앱의 백업으로 옮겨져서 나중에 해제하면 원래대로 돌아가요.
5. GitHub를 연결해 뒀으면 백업은 자동으로 돼요. 다른 PC에서는 체크하고 **적용**만 누르면 돼요.

다른 PC에서 금고가 먼저 바뀌었는데 작업본도 고쳐져 있으면 **금고와 충돌**로 표시돼요. 그러면 덮어쓸지, 작업본을 버릴지 고를 수 있어요.

금고 폴더 자체를 Claude에게 맡길 때 쓰는 규칙은 금고 안의 `CLAUDE.md`에 있어요.

## 테스트

```bash
cargo test --manifest-path modcore/Cargo.toml
cargo run --manifest-path modcore/Cargo.toml --example inspect -- E:\ModVault
```
