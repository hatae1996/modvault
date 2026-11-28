import { useCallback, useEffect, useMemo, useState } from "react";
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

  const refresh = useCallback(async () => {
    try {
      const [l, g] = await Promise.all([api.loadLibrary(), api.gitStatus().catch(() => null)]);
      setLib(l);
      setGit(g);
    } catch (e) {
      notify("error", "라이브러리를 불러오지 못했어요", [String(e)]);
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    refresh();
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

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
        <div className="boot">모드 금고를 여는 중…</div>
      </div>
    );
  }

  return (
    <div className="app">
      <Sidebar
        lib={lib}
        git={git}
        selected={game?.id ?? null}
        onSelect={select}
        onAddGame={() => setModal("addGame")}
        onSettings={() => setModal("settings")}
        onRefresh={refresh}
        notify={notify}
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
