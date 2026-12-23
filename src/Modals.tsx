import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, isTauri, pickFolder, type GameView, type GitStatus, type Library } from "./api";
import type { Notify } from "./App";
import { ago } from "./util";

export function Modal({ title, onClose, children, wide, header }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean; header?: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    ref.current?.querySelector<HTMLElement>("input, button")?.focus();
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal ${wide ? "wide" : ""}`} role="dialog" aria-modal="true" aria-label={title} ref={ref}>
        {header ?? <h2 className="modal-title">{title}</h2>}
        {children}
      </div>
    </div>
  );
}

export function ConfirmModal(props: { title: string; confirmLabel: string; danger?: boolean; onCancel: () => void; onConfirm: () => void; children: ReactNode }) {
  return (
    <Modal title={props.title} onClose={props.onCancel}>
      <div className="modal-text">{props.children}</div>
      <div className="modal-actions">
        <button className="btn ghost" onClick={props.onCancel}>
          취소
        </button>
        <button className={`btn ${props.danger ? "danger" : "primary"}`} onClick={props.onConfirm}>
          {props.confirmLabel}
        </button>
      </div>
    </Modal>
  );
}

export function NewModModal({ game, onClose, onCreated, notify }: { game: GameView; onClose: () => void; onCreated: () => void; notify: Notify }) {
  const [name, setName] = useState("");
  const [id, setId] = useState("");
  const submit = async () => {
    try {
      const created = await api.createMod(game.id, name.trim(), id.trim());
      notify("ok", "모드를 만들었어요", [`금고의 games/${game.id}/mods/${created ?? id} 폴더에 파일을 넣으세요`]);
      onCreated();
    } catch (e) {
      notify("error", "모드를 만들지 못했어요", [String(e)]);
    }
  };
  return (
    <Modal title={`${game.name} 새 모드`} onClose={onClose}>
      <label className="field">
        <span>모드 이름</span>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="예: 상점 한글화" />
      </label>
      <label className="field">
        <span>폴더 이름 (영문, 비우면 자동)</span>
        <input value={id} onChange={(e) => setId(e.target.value)} placeholder="shop-korean" />
      </label>
      <p className="hint">
        만들면 모드 폴더가 열려요. <code>files</code> 안에 게임 폴더와 같은 구조로 파일을 넣고, <code>mod.json</code>에 버전과 대상 게임 버전을 적으세요.
      </p>
      <div className="modal-actions">
        <button className="btn ghost" onClick={onClose}>
          취소
        </button>
        <button className="btn primary" disabled={!name.trim()} onClick={submit}>
          모드 만들기
        </button>
      </div>
    </Modal>
  );
}

const ACCENTS = ["#e040fb", "#8b5cf6", "#22d3ee", "#2ee6a0", "#ff8a3d", "#facc15", "#ff4d6d"];

export function AddGameModal({ onClose, onCreated, notify }: { onClose: () => void; onCreated: (id: string) => void; notify: Notify }) {
  const [name, setName] = useState("");
  const [appId, setAppId] = useState("");
  const [installDir, setInstallDir] = useState("");
  const [exe, setExe] = useState("");
  const [short, setShort] = useState("");
  const [accent, setAccent] = useState(ACCENTS[0]);
  const submit = async () => {
    try {
      const id = await api.createGame({
        name: name.trim(),
        steamAppId: appId.trim() ? Number(appId.trim()) : undefined,
        installDir: installDir.trim() || undefined,
        exe: exe.trim() || undefined,
        short: short.trim() || undefined,
        accent,
      });
      notify("ok", `${name} 프로필을 만들었어요`);
      onCreated(id);
    } catch (e) {
      notify("error", "게임을 추가하지 못했어요", [String(e)]);
    }
  };
  return (
    <Modal title="게임 추가" onClose={onClose}>
      <label className="field">
        <span>게임 이름</span>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="예: R.E.P.O." />
      </label>
      <label className="field">
        <span>Steam 앱 ID</span>
        <input value={appId} inputMode="numeric" onChange={(e) => setAppId(e.target.value.replace(/\D/g, ""))} placeholder="상점 주소 store.steampowered.com/app/ 뒤의 숫자" />
      </label>
      <div className="field-row">
        <label className="field">
          <span>설치 폴더 이름 (선택)</span>
          <input value={installDir} onChange={(e) => setInstallDir(e.target.value)} placeholder="steamapps/common 아래 이름" />
        </label>
        <label className="field">
          <span>실행 파일 (선택)</span>
          <input value={exe} onChange={(e) => setExe(e.target.value)} placeholder="REPO.exe" />
        </label>
      </div>
      <label className="field">
        <span>타일 글자 (선택, 3자까지)</span>
        <input value={short} maxLength={3} onChange={(e) => setShort(e.target.value)} placeholder="RP" />
      </label>
      <div className="field">
        <span>테마 색</span>
        <div className="swatches" role="radiogroup" aria-label="테마 색">
          {ACCENTS.map((c) => (
            <button key={c} className={`swatch ${c === accent ? "on" : ""}`} style={{ background: c }} onClick={() => setAccent(c)} role="radio" aria-checked={c === accent} aria-label={c} />
          ))}
        </div>
      </div>
      <p className="hint">Steam 앱 ID를 적으면 두 PC 모두에서 설치 위치와 게임 빌드를 자동으로 찾아요.</p>
      <div className="modal-actions">
        <button className="btn ghost" onClick={onClose}>
          취소
        </button>
        <button className="btn primary" disabled={!name.trim()} onClick={submit}>
          게임 추가
        </button>
      </div>
    </Modal>
  );
}

export function SettingsModal({ lib, git, onClose, onChanged, notify }: { lib: Library; git: GitStatus | null; onClose: () => void; onChanged: () => void; notify: Notify }) {
  const [remote, setRemote] = useState(git?.remoteUrl ?? "");
  const [busy, setBusy] = useState(false);

  const wrap = async (fn: () => Promise<string | void>, ok: string) => {
    setBusy(true);
    try {
      const r = await fn();
      notify("ok", ok, r ? [r] : undefined);
      onChanged();
    } catch (e) {
      notify("error", "하지 못했어요", [String(e)]);
    } finally {
      setBusy(false);
    }
  };

  const [createAt, setCreateAt] = useState<string | null>(null);
  const chooseVault = async () => {
    const p = await pickFolder("모드 금고 폴더 선택 (외장하드)");
    if (!p) return !isTauri && notify("info", "브라우저 데모에서는 폴더를 고를 수 없어요");
    try {
      const r = await api.setVaultPath(p);
      if (r.connected) {
        notify("ok", "모드 금고를 연결했어요", [r.path]);
        onChanged();
      } else {
        setCreateAt(r.path);
      }
    } catch (e) {
      notify("error", "금고를 연결하지 못했어요", [String(e)]);
    }
  };

  return (
    <Modal title="설정" onClose={onClose} wide>
      <section className="settings-section">
        <h3>모드 금고</h3>
        <p className="setting-value">{lib.vault ? lib.vault.path : "연결 안 됨"}</p>
        <p className="hint">외장하드에 금고가 없으면 폴더를 고를 때 새로 만들 수 있어요. 드라이브 문자가 PC마다 달라도 자동으로 다시 찾아요.</p>
        <div className="row-actions">
          <button className="btn small" onClick={chooseVault} disabled={busy}>
            {lib.vault ? "다른 금고 폴더 선택" : "금고 폴더 선택"}
          </button>
          {lib.vault && (
            <button className="btn small ghost" onClick={() => api.openPath(lib.vault!.path)}>
              폴더 열기
            </button>
          )}
        </div>
      </section>

      <section className="settings-section">
        <h3>GitHub 백업</h3>
        {!git?.installed ? (
          <p className="hint">
            이 PC에 git이 없어요. <b>git-scm.com</b>에서 설치한 뒤 앱을 다시 열어 주세요.
          </p>
        ) : git.isRepo && git.hasRemote ? (
          <>
            <p className="setting-value">{git.remoteUrl ?? "원격 저장소 없음"}</p>
            <p className="hint">
              {git.branch} 브랜치{git.lastCommitTime ? `, 마지막 커밋 ${ago(git.lastCommitTime)} “${git.lastCommitMessage}”` : ""}
              {git.changes > 0 ? `, 백업 안 된 변경 ${git.changes}개` : ""}
            </p>
            <div className="row-actions">
              <button className="btn small" disabled={busy} onClick={() => wrap(() => api.gitPull(), "GitHub에서 받아왔어요")}>
                GitHub에서 최신 받기
              </button>
            </div>
            <p className="hint">외장하드를 깜빡했다면: 이 PC에 GitHub 저장소를 clone한 뒤 그 폴더를 금고로 선택하면 같은 모드를 쓸 수 있어요.</p>
          </>
        ) : (
          <>
            <p className="hint">
              GitHub에서 비공개(Private) 저장소를 하나 만들고 주소를 붙여 넣으세요. 연결하면 금고가 바뀔 때마다 자동으로 올라가요.
            </p>
            <label className="field">
              <span>저장소 주소</span>
              <input value={remote} onChange={(e) => setRemote(e.target.value)} placeholder="https://github.com/아이디/my-mods.git" />
            </label>
            <div className="row-actions">
              <button className="btn small primary" disabled={busy || !remote.trim()} onClick={() => wrap(() => api.gitInit(remote.trim()), "금고를 GitHub와 연결했어요")}>
                금고를 GitHub와 연결
              </button>
            </div>
          </>
        )}
      </section>

      <section className="settings-section">
        <h3>이 PC</h3>
        <dl className="facts">
          <dt>Steam</dt>
          <dd>{lib.steamRoot ?? "찾지 못함"}</dd>
          <dt>적용 기록과 원본 백업</dt>
          <dd>{lib.dataDir}</dd>
        </dl>
        <p className="hint">원본 백업은 PC마다 따로 보관돼요. 이 폴더는 지우지 마세요.</p>
        <div className="row-actions">
          <button className="btn small ghost" onClick={() => api.openPath(lib.dataDir)}>
            백업 폴더 열기
          </button>
        </div>
      </section>

      <div className="modal-actions">
        <button className="btn primary" onClick={onClose}>
          닫기
        </button>
      </div>
      {createAt && (
        <CreateVaultModal
          path={createAt}
          onClose={() => setCreateAt(null)}
          onCreated={() => {
            setCreateAt(null);
            onChanged();
            onClose();
          }}
          notify={notify}
        />
      )}
    </Modal>
  );
}

/** Offered when the picked folder has no vault yet. */
export function CreateVaultModal({ path, onClose, onCreated, notify }: { path: string; onClose: () => void; onCreated: () => void; notify: Notify }) {
  const [name, setName] = useState("내 모드 금고");
  const [starter, setStarter] = useState(true);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    try {
      const made = await api.createVault(path, name.trim() || "내 모드 금고", starter);
      notify("ok", "새 모드 금고를 만들었어요", [made]);
      onCreated();
    } catch (e) {
      notify("error", "금고를 만들지 못했어요", [String(e)]);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal title="여기에 새 금고를 만들까요?" onClose={onClose}>
      <p className="modal-lead">고른 폴더에는 아직 금고가 없어요. 아래 위치에 새 금고를 만들어요.</p>
      <p className="setting-value">{path}</p>
      <label className="field" style={{ marginTop: 14 }}>
        <span>금고 이름</span>
        <input value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label className="check-line">
        <input type="checkbox" className="check" checked={starter} onChange={(e) => setStarter(e.target.checked)} />
        <span>R.E.P.O., Phasmophobia, REKA 게임 프로필도 같이 만들기</span>
      </label>
      <div className="modal-actions">
        <button className="btn ghost" onClick={onClose}>
          취소
        </button>
        <button className="btn primary" disabled={busy} onClick={submit}>
          {busy ? "만드는 중…" : "금고 만들기"}
        </button>
      </div>
    </Modal>
  );
}
