import type { GameView, ModView } from "./api";

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(0)} KB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${(n / 1024 ** 3).toFixed(2)} GB`;
}

export function ago(unix: number | null | undefined): string {
  if (!unix) return "";
  const s = Math.max(0, Date.now() / 1000 - unix);
  if (s < 60) return "방금";
  if (s < 3600) return `${Math.floor(s / 60)}분 전`;
  if (s < 86400) return `${Math.floor(s / 3600)}시간 전`;
  if (s < 86400 * 30) return `${Math.floor(s / 86400)}일 전`;
  return date(unix);
}

export function date(unix: number): string {
  const d = new Date(unix * 1000);
  return `${d.getFullYear()}. ${d.getMonth() + 1}. ${d.getDate()}.`;
}

export const isOn = (m: ModView) => m.status.state !== "notApplied";

/** Mod was confirmed on a different Steam build than the one installed now. */
export function buildMismatch(m: ModView, g: GameView): boolean {
  const cur = g.install?.buildId;
  return !!(m.gameBuild && cur && m.gameBuild !== cur);
}

export function needsUpdate(m: ModView): boolean {
  return m.status.state === "applied" && (m.status.outdated || m.status.damaged);
}

export function gameAttention(g: GameView): number {
  const incoming = g.workspace?.mods.filter((w) => w.state === "new" || w.state === "changed" || w.state === "conflict").length ?? 0;
  return g.mods.filter((m) => needsUpdate(m) || (isOn(m) && buildMismatch(m, g)) || m.status.error).length + g.errors.length + incoming;
}

export function initials(name: string, short?: string | null): string {
  if (short?.trim()) return short.trim().slice(0, 3);
  const clean = name.replace(/[^\p{L}\p{N} ]/gu, "").trim();
  const parts = clean.split(/\s+/).filter(Boolean);
  if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
  return clean.slice(0, 2).toUpperCase();
}

export const DEFAULT_ACCENT = "#a855f7";

export function steamArt(appId: number | null, kind: "hero" | "header"): string | null {
  if (!appId) return null;
  const file = kind === "hero" ? "library_hero.jpg" : "header.jpg";
  return `https://cdn.cloudflare.steamstatic.com/steam/apps/${appId}/${file}`;
}

