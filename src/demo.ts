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
    category: null,
    icon: null,
    dir: `E:\\ModVault\\games\\…\\mods\\${p.id}`,
    status: status({}),
    ...p,
  };
}

/** Same look as the real icon.svg files: rounded square + white line drawing. */
function svgIcon(bg: string, art: string) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="16" fill="${bg}"/><g fill="none" stroke="#fff" stroke-width="4" stroke-linecap="round" stroke-linejoin="round">${art}</g></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

const lethalOn = (v: string, ago = 3) => status({ state: "applied", appliedVersion: v, appliedAt: now() - ago * DAY, fileCount: 2, totalSize: 90_000 });

const lethalMods: ModView[] = [
  mod({ id: "bepinex", name: "BepInExPack", version: "5.4.2100", author: "BepInEx", category: "기반", status: lethalOn("5.4.2100", 40), icon: svgIcon("#3b3f4a", '<path d="M20 22h24v20H20z"/><path d="M26 22v-6M38 22v-6M32 42v8"/>') }),
  mod({ id: "lckr", name: "LCKR 한글 패치", version: "2.3.0", category: "기반", status: lethalOn("2.3.0", 40), icon: svgIcon("#2f6f5e", '<path d="M18 20h16v4M26 24c0 8-4 12-8 14"/><path d="M40 18v28M40 30h6"/>') }),
  mod({ id: "lckr-fast-start", name: "LCKR 빠른 시작", version: "1.0.1", category: "기반", status: lethalOn("1.0.1"), icon: svgIcon("#2f6f5e", '<path d="M22 18l14 14-14 14"/><path d="M34 18l14 14-14 14"/>') }),
  mod({ id: "info-hud", name: "정보 HUD", version: "1.0.3", description: "오른쪽 위 구석에 시계·할당량·마감, 함선 스크랩, 남은 스크랩을 보여줘요.", category: "화면 표시", status: lethalOn("1.0.3"), icon: svgIcon("#e8731c", '<rect x="16" y="18" width="32" height="28" rx="4"/><path d="M22 28h20M22 36h12"/>') }),
  mod({ id: "danger-alert", name: "위험 알림", version: "1.2.1", category: "화면 표시", status: lethalOn("1.2.1"), icon: svgIcon("#d64545", '<path d="M32 16l18 32H14z"/><path d="M32 28v8M32 42v.5"/>') }),
  mod({ id: "combat-assist", name: "전투 보조", version: "1.0.1", category: "화면 표시", status: lethalOn("1.0.1"), icon: svgIcon("#d64545", '<circle cx="32" cy="32" r="12"/><path d="M32 14v8M32 42v8M14 32h8M42 32h8"/>') }),
  mod({ id: "crew-status", name: "동료 상태", version: "2.0.2", category: "화면 표시", status: lethalOn("2.0.2"), icon: svgIcon("#e8731c", '<circle cx="26" cy="26" r="6"/><circle cx="40" cy="28" r="5"/><path d="M16 46c2-7 7-10 10-10s8 3 10 10M38 38c4 0 8 3 10 8"/>') }),
  mod({ id: "exit-guide", name: "출구 안내", version: "2.0.3", category: "화면 표시", status: lethalOn("2.0.3"), icon: svgIcon("#e8731c", '<path d="M18 32h26M34 22l10 10-10 10"/>') }),
  mod({ id: "screen-tweaks", name: "화면 설정", version: "1.0.1", category: "화면 표시", status: lethalOn("1.0.1"), icon: svgIcon("#7a5af0", '<circle cx="32" cy="32" r="8"/><path d="M32 14v6M32 44v6M14 32h6M44 32h6M19 19l4 4M41 41l4 4M45 19l-4 4M23 41l-4 4"/>') }),
  mod({ id: "held-info", name: "들고 있는 아이템 정보", version: "1.1", category: "화면 표시", status: status({ fileCount: 1 }), icon: svgIcon("#e8731c", '<path d="M22 46V28l10-10 10 10v18z"/><path d="M28 36h8"/>') }),
  mod({ id: "sell-all", name: "판매대로 보내기", version: "1.4.0", category: "편의", status: lethalOn("1.4.0"), icon: svgIcon("#1f8a5b", '<path d="M16 24h32l-4 20H20z"/><path d="M26 24v-6h12v6"/>') }),
  mod({ id: "ship-tidy", name: "함선 정리", version: "1.1.0", category: "편의", status: status({ state: "applied", outdated: true, appliedVersion: "1.0.0", appliedAt: now() - 9 * DAY, fileCount: 2 }), icon: svgIcon("#1f8a5b", '<path d="M18 22h28M18 32h28M18 42h28"/>') }),
  mod({ id: "car-assist", name: "운전 보조 (CarAssist)", version: "1.4.1", category: "편의", status: lethalOn("1.4.1"), icon: svgIcon("#2d6fd6", '<circle cx="32" cy="32" r="14"/><circle cx="32" cy="32" r="3"/><path d="M18 32h11M35 32h11M32 35v11"/>') }),
  mod({ id: "moons-all", name: "위성 목록 전부", version: "1.0.0", category: "편의", status: lethalOn("1.0.0", 0), icon: svgIcon("#2d6fd6", '<circle cx="32" cy="32" r="10"/><path d="M14 38c10-6 26-10 36-12"/>') }),
  mod({ id: "slot-keys", name: "숫자 키 슬롯", version: "1.0.0", category: "편의", status: lethalOn("1.0.0", 20), icon: svgIcon("#1f8a5b", '<rect x="16" y="22" width="14" height="20" rx="3"/><rect x="34" y="22" width="14" height="20" rx="3"/>') }),
  mod({ id: "lc-replay", name: "LC Replay", version: "1.0.8", author: "asta", category: "리플레이", status: lethalOn("1.0.8", 5), icon: svgIcon("#8a3fd1", '<circle cx="32" cy="32" r="14"/><path d="M28 25l10 7-10 7z"/>') }),
  mod({ id: "lethal-replay", name: "리썰 리플레이", version: "1.0.1", category: "리플레이", requires: ["lc-replay"], status: lethalOn("1.0.1", 1), icon: svgIcon("#8a3fd1", '<rect x="16" y="20" width="32" height="24" rx="4"/><path d="M16 28h32M24 20v8M40 20v8"/>') }),
  mod({ id: "cheat-menu", name: "치트 메뉴", version: "1.0.0", category: "치트", status: status({}), icon: svgIcon("#555b66", '<path d="M32 16l4 10 10 1-8 7 3 10-9-6-9 6 3-10-8-7 10-1z"/>') }),
];

const lib: Library = {
  vault: { id: "demo", name: "내 모드 금고", path: "E:\\ModVault" },
  vaultError: null,
  steamRoot: "C:\\Program Files (x86)\\Steam",
  dataDir: "C:\\Users\\me\\AppData\\Roaming\\com.modvault.desktop",
  games: [
    {
      id: "lethal-company",
      name: "Lethal Company",
      steamAppId: 1966720,
      accent: "#e8731c",
      short: "LC",
      notes: null,
      dir: "E:\\ModVault\\games\\lethal-company",
      workspace: {
        path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Lethal Company\\_ModVault",
        originals: 0,
        mods: lethalMods.slice(0, 6).map((m) => ({ id: m.id, name: m.name, version: m.version, vaultVersion: m.version, state: "changed" as const, fileCount: 1, changelogTop: "아이콘·분류 추가", error: null })),
      },
      orphans: [],
      icon: null,
      checking: false,
      unreadable: false,
      errors: [],
      install: { path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Lethal Company", source: "steam", buildId: "22825947", lastUpdated: now() - 6 * DAY, fullyInstalled: true, exeFound: true },
      mods: lethalMods,
    },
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
      await new Promise((r) => setTimeout(r, 250));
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
