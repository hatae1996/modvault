import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type GitStatus, type Library } from "./api";
import { Sidebar } from "./Sidebar";
import { GamePage } from "./GamePage";
import { Onboarding } from "./Onboarding";
import { AddGameModal, SettingsModal } from "./Modals";

export interface Toast {
  id: number;
  kind: "ok" | "error" | "info";
  text: string;
  detail?: string[];
}

export type Notify = (kind: Toast["kind"], text: string, detail?: string[]) => void;

export default function App() {
  const [lib, setLib] = useState<Library | null>(null);
  const [git, setGit] = useState<GitStatus | null>(null);
  const [selected, setSelected] = useState<string | null>(() => localStorageGet("selectedGame"));
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [modal, setModal] = useState<"settings" | "addGame" | null>(null);
  const [loading, setLoading] = useState(true);

  const notify: Notify = useCallback((kind, text, detail) => {
    const id = Date.now() + Math.random();
    setToasts((t) => [...t, { id, kind, text, detail }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === "error" ? 9000 : 5000);
  }, []);

  const fullLoad = useRef<Promise<void> | null>(null);
  const lastFull = useRef(0);

  /** Full check (reads files when they changed). Concurrent calls share one run. */
  const refresh = useCallback(async () => {
    if (fullLoad.current) return fullLoad.current;
    const run = (async () => {
      try {
        const [l, g] = await Promise.all([api.loadLibrary(false), api.gitStatus().catch(() => null)]);
        setLib(l);
        setGit(g);
        lastFull.current = Date.now();
      } catch (e) {
        notify("error", "라이브러리를 불러오지 못했어요", [String(e)]);
      } finally {
        setLoading(false);
        fullLoad.current = null;
      }
    })();
    fullLoad.current = run;
    return run;
  }, [notify]);

  useEffect(() => {
    // 1) show the library right away from this PC's records, 2) verify files in the background
    api
      .loadLibrary(true)
      .then((l) => {
        setLib((cur) => cur ?? l);
        setLoading(false);
      })
      .catch(() => {})
      .finally(() => refresh());
    const onFocus = () => {
      if (Date.now() - lastFull.current > 30_000) refresh();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

  // Automatic backup: whenever a check finds something GitHub doesn't have yet.
  const backingUp = useRef(false);
  const failedAt = useRef(0);
  const doneAt = useRef(0);
  const [backup, setBackup] = useState<"idle" | "running" | "failed">("idle");
  const runBackup = useCallback(async () => {
    if (backingUp.current) return;
    backingUp.current = true;
    setBackup("running");
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    try {
      await api.gitBackup(`모드 백업 ${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`);
      failedAt.current = 0;
      doneAt.current = Date.now();
      setBackup("idle");
    } catch (e) {
      // say it once, then retry quietly every 10 minutes
      if (!failedAt.current) notify("error", "GitHub에 백업하지 못했어요", [String(e)]);
      failedAt.current = Date.now();
      setBackup("failed");
    } finally {
      backingUp.current = false;
      setGit(await api.gitStatus().catch(() => null));
    }
  }, [notify]);

  useEffect(() => {
    if (!git?.isRepo || !git.hasRemote || (git.changes === 0 && git.ahead === 0 && git.lastCommitTime)) return;
    const wait = failedAt.current ? Math.max(0, failedAt.current + 600_000 - Date.now()) : Math.max(3000, doneAt.current + 60_000 - Date.now());
    const t = setTimeout(runBackup, wait);
    return () => clearTimeout(t);
  }, [git, runBackup]);

  const game = useMemo(() => {
    if (!lib) return null;
    return lib.games.find((g) => g.id === selected) ?? lib.games[0] ?? null;
  }, [lib, selected]);

  const select = (id: string) => {
    setSelected(id);
    localStorageSet("selectedGame", id);
  };

  if (loading && !lib) {
    return (
      <div className="app">
        <Boot />
      </div>
    );
  }

  return (
    <div className="app">
      <Sidebar
        lib={lib}
        git={git}
        backup={backup}
        onBackup={runBackup}
        selected={game?.id ?? null}
        onSelect={select}
        onAddGame={() => setModal("addGame")}
        onSettings={() => setModal("settings")}
      />
      <main className="panel">
        <div className="panel-body">
          {!lib?.vault ? (
            <Onboarding error={lib?.vaultError ?? null} onDone={refresh} notify={notify} />
          ) : game ? (
            <GamePage key={game.id} game={game} onRefresh={refresh} notify={notify} />
          ) : (
            <div className="empty-main">
              <h2>아직 등록한 게임이 없어요</h2>
              <p>게임을 추가하면 금고에 그 게임의 폴더가 생기고, 그 안에 모드를 넣을 수 있어요.</p>
              <button className="btn primary" onClick={() => setModal("addGame")}>
                게임 추가
              </button>
            </div>
          )}
        </div>
      </main>

      {modal === "settings" && lib && <SettingsModal lib={lib} git={git} onClose={() => setModal(null)} onChanged={refresh} notify={notify} />}
      {modal === "addGame" && (
        <AddGameModal
          onClose={() => setModal(null)}
          onCreated={async (id) => {
            setModal(null);
            await refresh();
            select(id);
          }}
          notify={notify}
        />
      )}

      <div className="toasts" role="status" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.kind}`}>
            <strong>{t.text}</strong>
            {t.detail?.map((d, i) => (
              <span key={i}>{d}</span>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

function localStorageGet(k: string): string | null {
  try {
    return localStorage.getItem(k);
  } catch {
    return null;
  }
}
function localStorageSet(k: string, v: string) {
  try {
    localStorage.setItem(k, v);
  } catch {
    /* ignore */
  }
}

function Boot() {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setSlow(true), 8000);
    return () => clearTimeout(t);
  }, []);
  return (
    <div className="boot">
      <div>
        <p>모드 금고를 여는 중…</p>
        {slow && <p className="muted boot-slow">외장하드가 잠들어 있거나 느리면 조금 걸려요. 응답하지 않는 폴더는 곧 건너뛰고 열어요.</p>}
      </div>
    </div>
  );
}
