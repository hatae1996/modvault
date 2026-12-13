// Types mirror src-tauri/src/lib.rs. Outside Tauri (plain browser) a demo backend is used.

export type ApplyState = "notApplied" | "applied" | "appliedUntracked";

export interface ModStatus {
  state: ApplyState;
  outdated: boolean;
  damaged: boolean;
  damagedFiles: string[];
  appliedVersion: string | null;
  appliedAt: number | null;
  appliedGameBuild: string | null;
  fileCount: number;
  totalSize: number;
  files: string[];
  error: string | null;
}

export interface ChangelogEntry {
  version: string;
  date?: string | null;
  notes: string;
}

export interface ModView {
  id: string;
  name: string;
  version: string;
  author: string | null;
  description: string | null;
  gameVersion: string | null;
  gameBuild: string | null;
  requires: string[];
  replaces: string[];
  changelog: ChangelogEntry[];
  /** group in the mod grid (mod.json "category") */
  category: string | null;
  /** data URL of the mod's icon.svg / icon.png, if it has one */
  icon: string | null;
  dir: string;
  status: ModStatus;
}

export interface InstallView {
  path: string;
  source: "steam" | "manual";
  buildId: string | null;
  lastUpdated: number | null;
  fullyInstalled: boolean;
  exeFound: boolean | null;
}

export type WsState = "new" | "changed" | "conflict" | "stale" | "same" | "removed";

export interface WsMod {
  id: string;
  name: string;
  version: string;
  vaultVersion: string | null;
  state: WsState;
  fileCount: number;
  changelogTop: string | null;
  error: string | null;
}

export interface Workspace {
  path: string;
  mods: WsMod[];
  originals: number;
}

export interface GameView {
  id: string;
  name: string;
  steamAppId: number | null;
  accent: string | null;
  short: string | null;
  notes: string | null;
  dir: string;
  icon: string | null;
  /** true while only the quick status is known; the full check is still running */
  checking: boolean;
  /** the game's vault folder didn't answer (failing or stuck drive) */
  unreadable: boolean;
  errors: string[];
  install: InstallView | null;
  mods: ModView[];
  workspace: Workspace | null;
  orphans: { id: string; version: string; appliedAt: number; fileCount: number }[];
}

export interface Library {
  vault: { id: string; name: string; path: string } | null;
  vaultError: string | null;
  steamRoot: string | null;
  dataDir: string;
  games: GameView[];
}

export interface ApplyReport {
  log: string[];
  errors: string[];
}

export interface ChangeRequest {
  enable: string[];
  disable: string[];
  allowUntrackedRemoval: boolean;
}

export interface GitStatus {
  installed: boolean;
  isRepo: boolean;
  branch: string | null;
  hasRemote: boolean;
  remoteUrl: string | null;
  changes: number;
  ahead: number;
  behind: number;
  lastCommitMessage: string | null;
  lastCommitTime: number | null;
}

export interface FoundVault {
  path: string;
  name: string;
  id: string;
}

export interface NewGame {
  name: string;
  steamAppId?: number;
  installDir?: string;
  exe?: string;
  accent?: string;
  short?: string;
}

export interface Achievement {
  apiName: string;
  name: string;
  description: string;
  hidden: boolean;
  iconUrl: string | null;
  iconGrayUrl: string | null;
  unlocked: boolean;
  unlockedAt: number | null;
  group: string | null;
  dlcAppId: number | null;
  counted: boolean;
}

export interface Guide {
  guide: string;
  tips?: string[];
  missable?: boolean;
  difficulty?: string;
  sources?: string[];
}

export interface GuideFile {
  updated?: string;
  overview?: string;
  items: Record<string, Guide>;
}

export interface AchievementsView {
  available: boolean;
  steamUnlocked: number | null;
  steamTotal: number | null;
  reason: string | null;
  progressKnown: boolean;
  items: Achievement[];
  guides: GuideFile | null;
  guideError: string | null;
  incoming: number;
  workspace: boolean;
}

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  const { demoInvoke } = await import("./demo");
  return demoInvoke<T>(cmd, args ?? {});
}

export const api = {
  loadLibrary: (quick = false) => call<Library>("load_library", { quick }),
  gameArt: (gameId: string) => call<string | null>("game_art", { gameId }),
  retryStuck: () => call<void>("retry_stuck"),
  applyChanges: (gameId: string, request: ChangeRequest) => call<ApplyReport>("apply_changes", { gameId, request }),
  findVaults: () => call<FoundVault[]>("find_vaults"),
  setVaultPath: (path: string) => call<{ connected: boolean; path: string }>("set_vault_path", { path }),
  createVault: (path: string, name: string, starter: boolean) => call<string>("create_vault", { path, name, starter }),
  setGamePath: (gameId: string, path: string | null) => call<void>("set_game_path", { gameId, path }),
  markVerified: (gameId: string, modId: string) => call<string>("mark_verified", { gameId, modId }),
  createMod: (gameId: string, name: string, id: string) => call<string>("create_mod", { gameId, name, id }),
  createGame: (def: NewGame) => call<string>("create_game", { def }),
  openPath: (path: string) => call<void>("open_path", { path }),
  launchGame: (appId: number) => call<void>("launch_game", { appId }),
  openUrl: (url: string) => call<void>("open_url", { url }),
  deleteMod: (gameId: string, modId: string) => call<string>("delete_mod", { gameId, modId }),
  removeOrphan: (gameId: string, modId: string) => call<ApplyReport>("remove_orphan", { gameId, modId }),
  discardWorkingCopy: (gameId: string, modId: string) => call<void>("discard_working_copy", { gameId, modId }),
  getAchievements: (gameId: string) => call<AchievementsView>("get_achievements", { gameId }),
  saveIncomingGuides: (gameId: string) => call<number>("save_incoming_guides", { gameId }),
  gitStatus: () => call<GitStatus>("git_status"),
  gitBackup: (message: string) => call<string>("git_backup", { message }),
  gitPull: () => call<string>("git_pull"),
  gitInit: (remote: string | null) => call<string>("git_init", { remote }),
  prepareWorkspace: (gameId: string) => call<string>("prepare_workspace", { gameId }),
  uploadWorkspaceMod: (gameId: string, modId: string) => call<string>("upload_workspace_mod", { gameId, modId }),
  resetWorkspaceMod: (gameId: string, modId: string) => call<void>("reset_workspace_mod", { gameId, modId }),
};

export async function pickFolder(title: string): Promise<string | null> {
  if (!isTauri) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const r = await open({ directory: true, multiple: false, title });
  return typeof r === "string" ? r : null;
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand("copy");
    ta.remove();
    return ok;
  }
}
