// Demo backend used when the UI runs in a normal browser (npm run dev without Tauri).
import type { ApplyReport, ChangeRequest, GameView, GitStatus, Library, ModStatus, ModView } from "./api";

const DAY = 86400;
const now = () => Math.floor(Date.now() / 1000);

function status(p: Partial<ModStatus>): ModStatus {
  return {
    state: "notApplied",
    outdated: false,
    damaged: false,
    damagedFiles: [],
    appliedVersion: null,
    appliedAt: null,
    appliedGameBuild: null,
    fileCount: 1,
    totalSize: 120_000,
    files: [],
    error: null,
    ...p,
  };
}

function mod(p: Partial<ModView> & { id: string; name: string }): ModView {
  return {
    version: "1.0.0",
    author: "나",
    description: null,
    gameVersion: null,
    gameBuild: null,
    requires: [],
    replaces: [],
    changelog: [],
    dir: `E:\\ModVault\\games\\…\\mods\\${p.id}`,
    status: status({}),
    ...p,
  };
}

const lib: Library = {
  vault: { id: "demo", name: "내 모드 금고", path: "E:\\ModVault" },
  vaultError: null,
  steamRoot: "C:\\Program Files (x86)\\Steam",
  dataDir: "C:\\Users\\me\\AppData\\Roaming\\com.modvault.desktop",
  games: [
    {
      id: "phasmophobia",
      name: "Phasmophobia",
      steamAppId: 739630,
      accent: "#8b5cf6",
      short: "PH",
      notes: "공식 모드 지원이 없는 게임이에요. 모드를 켠 채 다른 사람의 공개 방에 들어가지 않도록 주의하세요.",
      dir: "E:\\ModVault\\games\\phasmophobia",
      workspace: null,
      orphans: [],
      icon: null,
      checking: false,
      unreadable: false,
      errors: [],
      install: { path: "D:\\SteamLibrary\\steamapps\\common\\Phasmophobia", source: "steam", buildId: "20877120", lastUpdated: now() - 9 * DAY, fullyInstalled: true, exeFound: true },
      mods: [
        mod({
          id: "melonloader",
          name: "MelonLoader",
          version: "0.7.1",
          author: "LavaGang",
          description: "모드 로더. 다른 모드보다 먼저 적용돼야 해요.",
          gameBuild: "20877120",
          status: status({ state: "applied", appliedVersion: "0.7.1", appliedAt: now() - 6 * DAY, fileCount: 214, totalSize: 48_200_000 }),
        }),
        mod({
          id: "ui-korean-fix",
          name: "UI 한글 폰트 보정",
          version: "0.3.0",
          description: "일부 메뉴에서 한글이 네모로 깨지는 부분의 폰트를 바꿔줘요.",
          requires: ["melonloader"],
          gameBuild: "20877120",
          changelog: [
            { version: "0.3.0", date: "2026-11-20", notes: "저널 페이지 폰트 추가" },
            { version: "0.2.0", date: "2026-10-02", notes: "로비 메뉴 지원" },
          ],
          status: status({ fileCount: 3, totalSize: 4_800_000 }),
        }),
      ],
    },
    {
      id: "repo",
      name: "R.E.P.O.",
      steamAppId: 3241660,
      accent: "#ff8a3d",
      short: "RP",
      notes: null,
      dir: "E:\\ModVault\\games\\repo",
      orphans: [{ id: "old-hud", version: "0.9.0", appliedAt: now() - 15 * DAY, fileCount: 2 }],
      workspace: {
        path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\REPO\\_ModVault",
        originals: 0,
        mods: [
          { id: "bepinex", name: "BepInExPack", version: "5.4.2305", vaultVersion: "5.4.2305", state: "same", fileCount: 31, changelogTop: null, error: null },
          { id: "loot-radar", name: "전리품 레이더", version: "0.1.0", vaultVersion: null, state: "new", fileCount: 1, changelogTop: "근처 귀중품 위치를 화면 가장자리에 표시", error: null },
        ],
      },
      icon: null,
      checking: false,
      unreadable: false,
      errors: [],
      install: { path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\REPO", source: "steam", buildId: "21034410", lastUpdated: now() - 2 * DAY, fullyInstalled: true, exeFound: true },
      mods: [
        mod({
          id: "bepinex",
          name: "BepInExPack",
          version: "5.4.2305",
          author: "BepInEx",
          description: "R.E.P.O. 모드 로더. 다른 모드들이 이걸 필요로 해요.",
          gameBuild: "21034410",
          status: status({ state: "applied", appliedVersion: "5.4.2305", appliedAt: now() - 30 * DAY, fileCount: 31, totalSize: 2_600_000 }),
        }),
        mod({
          id: "team-hud",
          name: "팀 체력 HUD",
          replaces: ["shop-korean"],
          version: "1.2.0",
          description: "화면 왼쪽에 팀원 체력과 들고 있는 물건 가격을 보여줘요.",
          requires: ["bepinex"],
          gameVersion: "v0.3",
          gameBuild: "20990001",
          changelog: [
            { version: "1.2.0", date: "2026-11-25", notes: "물건 가격 표시 추가, 색상 설정" },
            { version: "1.1.0", date: "2026-11-01", notes: "6인 이상 로비 지원" },
          ],
          status: status({ state: "applied", outdated: true, appliedVersion: "1.1.0", appliedAt: now() - 20 * DAY, appliedGameBuild: "20990001", fileCount: 2, totalSize: 86_000 }),
        }),
        mod({
          id: "shop-korean",
          name: "상점 한글화",
          version: "0.9.0",
          description: "상점 아이템 이름과 설명을 한국어로 바꿔요.",
          requires: ["bepinex"],
          gameBuild: "21034410",
          status: status({ fileCount: 2, totalSize: 340_000 }),
        }),
      ],
    },
    {
      id: "reka",
      name: "REKA",
      steamAppId: 1737870,
      accent: "#2ee6a0",
      short: "RK",
      notes: null,
      dir: "E:\\ModVault\\games\\reka",
      orphans: [],
      workspace: {
        path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\REKA\\_ModVault",
        originals: 2,
        mods: [
          { id: "korean", name: "REKA 한글 번역", version: "1.5.0", vaultVersion: "1.4.0", state: "changed", fileCount: 6, changelogTop: "게임 1.0.4 대사 변경분 반영, 바뀐 en.json 다시 번역", error: null },
        ],
      },
      icon: null,
      checking: false,
      unreadable: false,
      errors: [],
      install: { path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\REKA", source: "steam", buildId: "21102233", lastUpdated: now() - 1 * DAY, fullyInstalled: true, exeFound: true },
      mods: [
        mod({
          id: "korean",
          name: "REKA 한글 번역",
          version: "1.4.0",
          description: "대사, 퀘스트, 레시피, UI 전체 한국어 번역. Claude와 함께 번역 중.",
          gameVersion: "1.0.3",
          gameBuild: "21050012",
          changelog: [
            { version: "1.4.0", date: "2026-11-24", notes: "바바 야가 3장 대사 번역, 레시피 용어 통일" },
            { version: "1.3.0", date: "2026-11-10", notes: "숲 지역 퀘스트 번역" },
            { version: "1.2.0", date: "2026-10-28", notes: "UI 전체 번역" },
          ],
          status: status({
            state: "applied",
            damaged: true,
            damagedFiles: ["REKA_Data/StreamingAssets/Localization/en.json"],
            appliedVersion: "1.4.0",
            appliedAt: now() - 4 * DAY,
            appliedGameBuild: "21050012",
            fileCount: 6,
            totalSize: 9_400_000,
          }),
        }),
      ],
    },
  ],
};

let git: GitStatus = {
  installed: true,
  isRepo: true,
  branch: "main",
  hasRemote: true,
  remoteUrl: "https://github.com/me/my-mods.git",
  changes: 4,
  ahead: 0,
  behind: 0,
  lastCommitMessage: "REKA 번역 1.4.0",
  lastCommitTime: now() - 3 * 3600,
};

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

function applyDemo(game: GameView, req: ChangeRequest): ApplyReport {
  const log: string[] = [];
  for (const id of req.disable) {
    const m = game.mods.find((x) => x.id === id)!;
    m.status = status({ fileCount: m.status.fileCount, totalSize: m.status.totalSize });
    log.push(`껐어요: ${m.name}`);
  }
  for (const id of req.enable) {
    const m = game.mods.find((x) => x.id === id)!;
    const re = m.status.state !== "notApplied";
    m.status = status({ state: "applied", appliedVersion: m.version, appliedAt: now(), appliedGameBuild: game.install?.buildId ?? null, fileCount: m.status.fileCount, totalSize: m.status.totalSize });
    log.push(`${re ? "업데이트했어요" : "켰어요"}: ${m.name} v${m.version}`);
  }
  return { log, errors: [] };
}

export async function demoInvoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  await wait(cmd === "apply_changes" ? 700 : 120);
  const out = (v: unknown) => structuredClone(v) as T;
  switch (cmd) {
    case "load_library":
      return out(lib);
    case "apply_changes":
      return out(applyDemo(lib.games.find((g) => g.id === args.gameId)!, args.request as ChangeRequest));
    case "git_status":
      return out(git);
    case "git_backup":
      git = { ...git, changes: 0, lastCommitMessage: String(args.message), lastCommitTime: now() };
      return out("변경 4개 커밋 · GitHub에 올림");
    case "git_pull":
      return out("이미 최신 상태예요");
    case "mark_verified": {
      const g = lib.games.find((x) => x.id === args.gameId)!;
      const m = g.mods.find((x) => x.id === args.modId)!;
      m.gameBuild = g.install?.buildId ?? null;
      return out(m.gameBuild);
    }
    case "prepare_workspace":
      return out("C:\\Games\\_ModVault");
    case "upload_workspace_mod": {
      const g = lib.games.find((x) => x.id === args.gameId)!;
      const w = g.workspace!.mods.find((x) => x.id === args.modId)!;
      w.state = "same";
      w.vaultVersion = w.version;
      return out(`v${w.version}을 금고에 저장하고, 게임에 들어 있는 파일을 이 PC의 적용 기록으로 등록했어요`);
    }
    case "game_art":
      return out(null);
    case "get_achievements": {
      const ic = null;
      const items: import("./api").Achievement[] = [
        { apiName: "ESCAPE_1", name: "첫 탈출", description: "탈출 지점에서 처음으로 탈출하세요.", hidden: false, iconUrl: ic, iconGrayUrl: ic, unlocked: true, unlockedAt: now() - 40 * DAY, group: null, dlcAppId: null, counted: true },
        { apiName: "LOOT_100K", name: "부자 아저씨", description: "한 판에 $100K 이상을 모으세요.", hidden: false, iconUrl: ic, iconGrayUrl: ic, unlocked: true, unlockedAt: now() - 12 * DAY, group: null, dlcAppId: null, counted: true },
        { apiName: "NO_DAMAGE", name: "흠집 하나 없이", description: "물건을 하나도 망가뜨리지 않고 한 레벨을 끝내세요.", hidden: false, iconUrl: ic, iconGrayUrl: ic, unlocked: false, unlockedAt: null, group: null, dlcAppId: null, counted: true },
        { apiName: "TOKEN_ALL", name: "수집가", description: "모든 꾸미기 아이템을 모으세요.", hidden: false, iconUrl: ic, iconGrayUrl: ic, unlocked: false, unlockedAt: null, group: null, dlcAppId: null, counted: true },
        { apiName: "SECRET_DUCK", name: "오리의 복수", description: "", hidden: true, iconUrl: ic, iconGrayUrl: ic, unlocked: false, unlockedAt: null, group: null, dlcAppId: null, counted: true },
      ];
      items.push({ apiName: "DLC_1", name: "심해의 손님", description: "DLC 지역에 도착하세요.", hidden: false, iconUrl: ic, iconGrayUrl: ic, unlocked: false, unlockedAt: null, group: "The Pale Reach", dlcAppId: 2079550, counted: false });
      return out({
        available: true,
        steamUnlocked: null,
        steamTotal: null,
        reason: null,
        progressKnown: true,
        items,
        guides: {
          updated: "2026-12-03",
          overview: "수집가는 시간이 오래 걸리니 다른 도전과제를 하면서 토큰을 계속 모으세요. 흠집 하나 없이는 가장 작은 맵에서 혼자 하는 게 쉬워요.",
          items: {
            NO_DAMAGE: {
              guide: "레벨 1에서 혼자 시작하세요. 가벼운 물건만 골라 천천히 옮기고, 무거운 물건은 놔두고 할당량만 채우면 돼요.\n카트를 쓰면 부딪힐 일이 줄어요.",
              tips: ["몬스터가 보이면 물건을 내려놓고 피하세요", "계단에서는 물건을 들고 뛰지 마세요"],
              difficulty: "보통",
              sources: ["https://example.com/guide"],
            },
            SECRET_DUCK: { guide: "오리 몬스터를 다른 몬스터에게 던지면 달성돼요.", difficulty: "쉬움" },
          },
        },
        guideError: null,
        incoming: 1,
        workspace: true,
      });
    }
    case "delete_mod": {
      const g = lib.games.find((x) => x.id === args.gameId)!;
      g.mods = g.mods.filter((x) => x.id !== args.modId);
      return out("E:\\ModVault\\_삭제한 모드");
    }
    case "remove_orphan": {
      const g = lib.games.find((x) => x.id === args.gameId)!;
      g.orphans = g.orphans.filter((x) => x.id !== args.modId);
      return out({ log: ["껐어요"], errors: [] });
    }
    case "save_incoming_guides":
      return out(1);
    case "find_vaults":
      return out([{ path: "E:\\ModVault", name: "내 모드 금고", id: "demo" }]);
    default:
      return out(null);
  }
}
