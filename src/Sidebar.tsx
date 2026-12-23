import { useState } from "react";
import { type GameView, type GitStatus, type Library } from "./api";
import { ago, DEFAULT_ACCENT, gameAttention, initials, isOn } from "./util";

interface Props {
  lib: Library | null;
  git: GitStatus | null;
  backup: "idle" | "running" | "failed";
  onBackup: () => void;
  selected: string | null;
  onSelect: (id: string) => void;
  onAddGame: () => void;
  onSettings: () => void;
}

export function Sidebar({ lib, git, backup, onBackup, selected, onSelect, onAddGame, onSettings }: Props) {
  const [query, setQuery] = useState("");
  const games = (lib?.games ?? []).filter((g) => g.name.toLowerCase().includes(query.toLowerCase()));
  const linked = !!git?.isRepo && git.hasRemote;
  const unsaved = linked ? git!.changes + git!.ahead : 0;

  return (
    <aside className="sidebar">
      <div className="brand">ModVault</div>

      {lib?.vault && (
        <>
          <input className="search" placeholder="게임 검색" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="게임 검색" />
          <nav className="game-list" aria-label="게임 목록">
            {games.map((g) => (
              <GameItem key={g.id} g={g} active={g.id === selected} onClick={() => onSelect(g.id)} />
            ))}
            <button className="add-game" onClick={onAddGame}>
              + 게임 추가
            </button>
          </nav>
        </>
      )}

      <div className="sidebar-foot">
        <div className="vault-card">
          <div className="vault-line">
            <span className={`dot ${lib?.vault ? "on" : ""}`} aria-hidden="true" />
            <div className="vault-text">
              <b>{lib?.vault ? lib.vault.name : "금고 연결 안 됨"}</b>
              {lib?.vault && <span title={lib.vault.path}>{lib.vault.path}</span>}
            </div>
          </div>
          {lib?.vault && git && (
            <>
              <div className={`git-line ${!git.installed || !linked || unsaved || backup === "failed" ? "warn" : "ok"}`}>
                {!git.installed
                  ? "이 PC에 git이 없어요"
                  : !linked
                    ? "GitHub 백업 설정 안 됨"
                    : backup === "running"
                      ? "GitHub에 백업 중…"
                      : backup === "failed"
                        ? "GitHub 백업 실패"
                    : git.changes > 0
                      ? `백업 안 된 변경 ${git.changes}개`
                      : git.ahead > 0
                        ? `올리지 않은 커밋 ${git.ahead}개`
                        : git.lastCommitTime
                          ? `GitHub 백업 ${ago(git.lastCommitTime)}`
                          : "GitHub 백업됨"}
              </div>
              {linked ? (
                (unsaved > 0 || backup === "failed") && (
                  <button className="btn small block" onClick={onBackup} disabled={backup === "running"}>
                    지금 백업
                  </button>
                )
              ) : (
                <button className="btn small block" onClick={onSettings}>
                  GitHub 연결하기
                </button>
              )}
            </>
          )}
        </div>
        <button className="settings-btn" onClick={onSettings}>
          설정
        </button>
      </div>
    </aside>
  );
}

function GameItem({ g, active, onClick }: { g: GameView; active: boolean; onClick: () => void }) {
  const [iconOk, setIconOk] = useState(true);
  const on = g.mods.filter(isOn).length;
  const attention = gameAttention(g);
  return (
    <button className={`game-item ${active ? "active" : ""}`} onClick={onClick} style={{ ["--accent" as string]: g.accent ?? DEFAULT_ACCENT }} aria-current={active}>
      <span className={`game-tile ${g.icon && iconOk ? "has-icon" : ""}`} aria-hidden="true">
        {g.icon && iconOk ? <img src={g.icon} alt="" onError={() => setIconOk(false)} /> : initials(g.name, g.short)}
      </span>
      <span className="game-item-text">
        <span className="game-item-name">{g.name}</span>
        <span className="game-item-sub">{g.unreadable ? "금고 폴더 응답 없음" : g.install ? `모드 ${g.mods.length}개 중 ${on}개 켜짐` : "이 PC에 설치되지 않음"}</span>
      </span>
      {attention > 0 && (
        <span className="attention" title={`확인할 모드 ${attention}개`}>
          {attention}
        </span>
      )}
    </button>
  );
}
