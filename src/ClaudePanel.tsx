import { useState } from "react";
import { api, copyText, type GameView, type WsMod } from "./api";
import type { Notify } from "./App";
import { ConfirmModal } from "./Modals";

interface Props {
  game: GameView;
  onRefresh: () => Promise<void> | void;
  notify: Notify;
}

/** The hand-off between Claude (working in the game folder) and the vault. */
export function ClaudePanel({ game, onRefresh, notify }: Props) {
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<{ kind: "overwrite" | "reset"; mod: WsMod } | null>(null);
  const ws = game.workspace;
  if (!game.install) return null;

  const wrap = async (key: string, fn: () => Promise<unknown>, ok: (r: unknown) => [string, string[]?]) => {
    setBusy(key);
    try {
      const r = await fn();
      const [title, detail] = ok(r);
      notify("ok", title, detail);
      await onRefresh();
    } catch (e) {
      notify("error", "하지 못했어요", [String(e)]);
    } finally {
      setBusy(null);
    }
  };

  const prepare = () => wrap("prepare", () => api.prepareWorkspace(game.id), (p) => ["Claude 작업 폴더를 준비했어요", [String(p)]]);

  const copyPrompt = async () => {
    const text = [
      `${game.name} 모드 작업을 부탁해.`,
      `게임 폴더: ${game.install!.path}`,
      `먼저 이 폴더의 _ModVault\\CLAUDE.md 를 읽고, 거기 적힌 규칙(원본 저장, 작업본 정리, 버전 기록)대로 작업해 줘.`,
      ``,
      `만들 모드: `,
    ].join("\n");
    if (await copyText(text)) notify("ok", "Claude에게 줄 안내를 복사했어요", ["Claude 채팅에 붙여 넣고, 만들 모드를 이어서 적으세요"]);
    else notify("error", "복사하지 못했어요");
  };

  const upload = (m: WsMod) =>
    wrap(`up-${m.id}`, () => api.uploadWorkspaceMod(game.id, m.id), (msg) => [`${m.name}을 금고에 저장했어요`, [String(msg)]]);

  /** Saves every new/changed working copy one after another; conflicts still need their own confirmation. */
  const uploadAll = async (list: WsMod[]) => {
    const failed: string[] = [];
    let saved = 0;
    for (let i = 0; i < list.length; i++) {
      const m = list[i];
      setBusy(`all ${i + 1}/${list.length}`);
      try {
        await api.uploadWorkspaceMod(game.id, m.id);
        saved++;
      } catch (e) {
        failed.push(`${m.name}: ${String(e)}`);
      }
    }
    if (failed.length === 0) notify("ok", `${saved}개를 금고에 저장했어요`);
    else notify("error", `${saved}개 저장, ${failed.length}개 실패`, failed);
    try {
      await onRefresh();
    } finally {
      setBusy(null);
    }
  };

  const discard = (m: WsMod) =>
    wrap(`discard-${m.id}`, () => api.discardWorkingCopy(game.id, m.id), () => [`${m.name} 작업본을 지웠어요`]);

  const reset = (m: WsMod) =>
    wrap(`reset-${m.id}`, () => api.resetWorkspaceMod(game.id, m.id), () => [`${m.name} 작업본을 금고 버전으로 바꿨어요`]);

  if (!ws) {
    return (
      <section className="claude-panel" aria-labelledby="claude-title">
        <div className="cp-head">
          <h2 id="claude-title">Claude 작업</h2>
        </div>
        <p className="cp-text">
          Claude에게 이 게임 폴더를 맡겨 모드를 만든다면 먼저 작업 폴더를 만들어 두세요. 게임 폴더 안에 <code>_ModVault</code>가 생기고, 그 안에 Claude가 읽을
          규칙 파일과 지금 금고에 있는 모드의 작업본이 들어가요. Claude가 완성한 모드는 여기에서 금고에 저장해요.
        </p>
        <button className="btn primary small" disabled={busy !== null} onClick={prepare}>
          {busy === "prepare" ? "만드는 중…" : "Claude 작업 폴더 만들기"}
        </button>
      </section>
    );
  }

  const incoming = ws.mods.filter((m) => m.state !== "same" || m.error);
  const savable = incoming.filter((m) => (m.state === "new" || m.state === "changed") && !m.error);

  return (
    <section className={`claude-panel ${incoming.some((m) => m.state === "new" || m.state === "changed") ? "has-incoming" : ""}`} aria-labelledby="claude-title">
      <div className="cp-head">
        <h2 id="claude-title">Claude 작업</h2>
        <code className="cp-path" title={ws.path}>
          {ws.path}
        </code>
        <div className="cp-head-actions">
          {savable.length > 1 && (
            <button className="btn small primary" disabled={busy !== null} onClick={() => uploadAll(savable)}>
              {busy?.startsWith("all ") ? `저장 중 ${busy.slice(4)}` : `모두 금고에 저장 (${savable.length})`}
            </button>
          )}
          <button className={`btn small ${savable.length > 1 ? "" : "primary"}`} onClick={copyPrompt}>
            Claude에게 줄 안내 복사
          </button>
          <button className="btn small" onClick={() => api.openPath(ws.path)}>
            폴더 열기
          </button>
          <button className="btn small ghost" disabled={busy !== null} onClick={prepare} title="CLAUDE.md의 모드 목록을 새로 쓰고, 금고가 더 새로운 작업본을 갱신해요">
            규칙 새로 쓰기
          </button>
        </div>
      </div>

      {incoming.length === 0 ? (
        <p className="cp-text muted">Claude가 보낸 새 작업이 없어요. 작업본이 모두 금고와 같아요.</p>
      ) : (
        <ul className="cp-list">
          {incoming.map((m) => (
            <li key={m.id} className={`cp-item ${m.state}`}>
              <div className="cp-item-text">
                <div className="cp-item-title">
                  <b>{m.name}</b>
                  <span className="cp-ver num">{versionText(m)}</span>
                  <span className={`cp-state ${m.state}`}>{STATE_LABEL[m.state]}</span>
                </div>
                {m.error ? (
                  <span className="cp-error">{m.error}</span>
                ) : (
                  <span className="muted">
                    {m.changelogTop ? `${m.changelogTop}, ` : ""}파일 {m.fileCount}개
                  </span>
                )}
                {m.state === "removed" && <span className="cp-warn">이 모드는 금고에서 삭제됐어요 (다른 PC에서 지웠을 수 있어요). 다시 쓰려면 금고의 _삭제한 모드 폴더에서 되살리세요.</span>}
                {m.state === "conflict" && <span className="cp-warn">이 작업본을 만든 뒤에 금고도 바뀌었어요 (다른 PC에서 저장했을 수 있어요). 저장하면 금고 쪽 변경을 덮어써요.</span>}
              </div>
              <div className="cp-actions">
                {(m.state === "new" || m.state === "changed") && (
                  <button className="btn primary small" disabled={busy !== null || !!m.error} onClick={() => upload(m)}>
                    {busy === `up-${m.id}` ? "저장 중…" : "금고에 저장"}
                  </button>
                )}
                {m.state === "conflict" && (
                  <>
                    <button className="btn small" disabled={busy !== null || !!m.error} onClick={() => setConfirm({ kind: "overwrite", mod: m })}>
                      그래도 저장
                    </button>
                    <button className="btn small ghost" disabled={busy !== null} onClick={() => setConfirm({ kind: "reset", mod: m })}>
                      금고 버전으로 되돌리기
                    </button>
                  </>
                )}
                {m.state === "removed" && (
                  <button className="btn small" disabled={busy !== null} onClick={() => discard(m)}>
                    작업본 지우기
                  </button>
                )}
                {m.state === "stale" && (
                  <button className="btn small" disabled={busy !== null} onClick={() => reset(m)}>
                    작업본 갱신
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
      {ws.originals > 0 && <p className="cp-foot muted">Claude가 저장해 둔 게임 원본 파일 {ws.originals}개가 작업 폴더에 있어요. 금고에 저장하면 앱의 원본 백업으로 옮겨져요.</p>}

      {confirm?.kind === "overwrite" && (
        <ConfirmModal
          title="금고 쪽 변경을 덮어쓸까요?"
          confirmLabel="덮어쓰고 저장"
          danger
          onCancel={() => setConfirm(null)}
          onConfirm={() => {
            const m = confirm.mod;
            setConfirm(null);
            upload(m);
          }}
        >
          <p>
            <b>{confirm.mod.name}</b>은 이 작업본을 만든 뒤에 금고에서도 바뀌었어요. 저장하면 금고에 있던 v{confirm.mod.vaultVersion}을 이 작업본(v{confirm.mod.version})으로 바꿔요.
          </p>
          <p>금고가 GitHub에 백업되어 있다면 이전 버전은 GitHub 기록에서 되살릴 수 있어요.</p>
        </ConfirmModal>
      )}
      {confirm?.kind === "reset" && (
        <ConfirmModal
          title="작업본의 수정을 버릴까요?"
          confirmLabel="금고 버전으로 되돌리기"
          danger
          onCancel={() => setConfirm(null)}
          onConfirm={() => {
            const m = confirm.mod;
            setConfirm(null);
            reset(m);
          }}
        >
          <p>
            게임 폴더의 <code>_ModVault/mods/{confirm.mod.id}</code>를 금고 버전(v{confirm.mod.vaultVersion})으로 바꿔요. 이 작업본에서 고친 내용은 사라져요.
          </p>
        </ConfirmModal>
      )}
    </section>
  );
}

const STATE_LABEL: Record<WsMod["state"], string> = {
  new: "새 모드",
  changed: "수정됨",
  conflict: "금고와 충돌",
  stale: "금고가 더 새로움",
  same: "같음",
  removed: "금고에서 삭제됨",
};

function versionText(m: WsMod): string {
  if (!m.vaultVersion) return `v${m.version}`;
  if (m.vaultVersion === m.version) return `v${m.version}`;
  return `금고 v${m.vaultVersion}에서 v${m.version}로`;
}
