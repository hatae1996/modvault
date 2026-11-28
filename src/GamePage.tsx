import { useMemo, useState } from "react";
import { api, isTauri, pickFolder, type GameView, type ModView } from "./api";
import type { Notify } from "./App";
import { ConfirmModal, NewModModal } from "./Modals";
import { ClaudePanel } from "./ClaudePanel";
import { ago, buildMismatch, bytes, date, DEFAULT_ACCENT, isOn, needsUpdate, steamArt } from "./util";

interface Props {
  game: GameView;
  onRefresh: () => Promise<void> | void;
  notify: Notify;
}

type Pending = "install" | "remove" | "update" | null;

export function GamePage({ game, onRefresh, notify }: Props) {
  const [desired, setDesired] = useState<Record<string, boolean>>({});
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<ModView[] | null>(null);
  const [newMod, setNewMod] = useState(false);
  const accent = game.accent ?? DEFAULT_ACCENT;
  const byId = useMemo(() => new Map(game.mods.map((m) => [m.id, m])), [game.mods]);

  const want = (m: ModView) => desired[m.id] ?? isOn(m);
  // Claude has unsaved work for these: re-applying the vault copy would overwrite it in the game folder
  const claudeBusy = useMemo(
    () => new Set((game.workspace?.mods ?? []).filter((w) => w.state === "changed" || w.state === "conflict").map((w) => w.id)),
    [game.workspace],
  );
  const shouldUpdate = (m: ModView) => needsUpdate(m) && !claudeBusy.has(m.id);

  const plan = useMemo(() => {
    const install = game.mods.filter((m) => want(m) && !isOn(m));
    const remove = game.mods.filter((m) => !want(m) && isOn(m));
    const update = game.mods.filter((m) => want(m) && shouldUpdate(m));
    return { install, remove, update };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game.mods, desired]);
  const total = plan.install.length + plan.remove.length + plan.update.length;

  const pendingOf = (m: ModView): Pending => {
    const w = want(m);
    if (w && !isOn(m)) return "install";
    if (!w && isOn(m)) return "remove";
    if (w && shouldUpdate(m)) return "update";
    return null;
  };

  /** Checking pulls in requirements; unchecking drops mods that depend on it. */
  const toggle = (m: ModView, value: boolean) => {
    const next = { ...desired, [m.id]: value };
    const added: string[] = [];
    const dropped: string[] = [];
    const get = (x: ModView) => next[x.id] ?? isOn(x);
    if (value) {
      const stack = [...m.requires];
      while (stack.length) {
        const dep = byId.get(stack.pop()!);
        if (dep && !get(dep)) {
          next[dep.id] = true;
          added.push(dep.name);
          stack.push(...dep.requires);
        }
      }
    } else {
      let changed = true;
      while (changed) {
        changed = false;
        for (const x of game.mods) {
          if (get(x) && x.requires.some((r) => byId.get(r) && !get(byId.get(r)!))) {
            next[x.id] = false;
            dropped.push(x.name);
            changed = true;
          }
        }
      }
    }
    for (const x of game.mods) if (next[x.id] === isOn(x)) delete next[x.id];
    setDesired(next);
    if (added.length) notify("info", `필요한 모드도 함께 선택했어요: ${added.join(", ")}`);
    if (dropped.length) notify("info", `이 모드가 필요한 모드도 함께 해제돼요: ${dropped.join(", ")}`);
  };

  const run = async (allowUntracked: boolean) => {
    setConfirm(null);
    setBusy(true);
    try {
      const report = await api.applyChanges(game.id, {
        enable: [...plan.install, ...plan.update].map((m) => m.id),
        disable: plan.remove.map((m) => m.id),
        allowUntrackedRemoval: allowUntracked,
      });
      if (report.errors.length) notify("error", "일부 변경을 적용하지 못했어요", [...report.errors, ...report.log]);
      else notify("ok", "적용했어요", report.log);
      setDesired({});
      await onRefresh();
    } catch (e) {
      notify("error", "적용하지 못했어요", [String(e)]);
    } finally {
      setBusy(false);
    }
  };

  const apply = () => {
    const untracked = plan.remove.filter((m) => m.status.state === "appliedUntracked");
    if (untracked.length) setConfirm(untracked);
    else run(false);
  };

  const changeGamePath = async () => {
    const p = await pickFolder(`${game.name} 설치 폴더 선택`);
    if (!p) {
      if (!isTauri) notify("info", "브라우저 데모에서는 폴더를 고를 수 없어요");
      return;
    }
    try {
      await api.setGamePath(game.id, p);
      notify("ok", "게임 경로를 바꿨어요", [p]);
      await onRefresh();
    } catch (e) {
      notify("error", "경로를 바꾸지 못했어요", [String(e)]);
    }
  };

  const resetGamePath = async () => {
    await api.setGamePath(game.id, null);
    notify("ok", "Steam 자동 감지로 되돌렸어요");
    await onRefresh();
  };

  const onCount = game.mods.filter(isOn).length;

  return (
    <div className="game-page" style={{ ["--accent" as string]: accent }}>
      <Hero game={game} onChangePath={changeGamePath} onResetPath={resetGamePath} notify={notify} />

      {game.errors.length > 0 && (
        <div className="banner error">
          <strong>금고에서 읽지 못한 파일이 있어요</strong>
          {game.errors.map((e, i) => (
            <span key={i}>{e}</span>
          ))}
        </div>
      )}

      <ClaudePanel game={game} onRefresh={onRefresh} notify={notify} />

      <section className="mods" aria-labelledby="mods-title">
        <header className="mods-head">
          <h2 id="mods-title">모드</h2>
          <span className="mods-summary">{game.mods.length ? `${game.mods.length}개 중 ${onCount}개 적용됨` : ""}</span>
          <div className="spacer" />
          <button className="btn ghost small" onClick={() => api.openPath(game.dir)}>
            금고 폴더 열기
          </button>
          <button className="btn small" onClick={() => setNewMod(true)}>
            새 모드 만들기
          </button>
        </header>

        {game.mods.length === 0 ? (
          <div className="mods-empty">
            <p>
              이 게임의 모드가 아직 없어요. <b>새 모드 만들기</b>를 누르면 금고에 <code>mod.json</code>과 <code>files</code> 폴더가 생겨요.
            </p>
            <p className="muted">
              <code>files</code> 안에 게임 폴더와 똑같은 구조로 파일을 넣으면 돼요.
            </p>
          </div>
        ) : (
          <ul className="mod-list">
            {game.mods.map((m) => (
              <ModRow
                key={m.id}
                m={m}
                game={game}
                checked={want(m)}
                pending={pendingOf(m)}
                disabled={!game.install || busy}
                expanded={open === m.id}
                onToggle={(v) => toggle(m, v)}
                onExpand={() => setOpen(open === m.id ? null : m.id)}
                byId={byId}
                claudeBusy={claudeBusy.has(m.id)}
                onRefresh={onRefresh}
                notify={notify}
              />
            ))}
          </ul>
        )}
      </section>

      <footer className={`action-bar ${total ? "has-changes" : ""}`}>
        <div className="plan">
          {!game.install ? (
            <span className="muted">게임 설치 폴더를 찾아야 모드를 적용할 수 있어요</span>
          ) : total === 0 ? (
            <span className="muted">바꿀 내용이 없어요. 적용된 모드가 모두 금고와 같아요</span>
          ) : (
            <>
              {plan.install.length > 0 && <span className="chip install">설치 {plan.install.length}</span>}
              {plan.update.length > 0 && <span className="chip update">업데이트·복구 {plan.update.length}</span>}
              {plan.remove.length > 0 && <span className="chip remove">해제 {plan.remove.length}</span>}
            </>
          )}
        </div>
        <button className="btn ghost" disabled={Object.keys(desired).length === 0 || busy} onClick={() => setDesired({})}>
          되돌리기
        </button>
        <button className="btn primary" disabled={!total || !game.install || busy} onClick={apply}>
          {busy ? "적용 중…" : "적용"}
        </button>
      </footer>

      {confirm && (
        <ConfirmModal title="원본 백업 없이 해제할까요?" confirmLabel="해제" danger onCancel={() => setConfirm(null)} onConfirm={() => run(true)}>
          <p>
            <b>{confirm.map((m) => m.name).join(", ")}</b>는 이 앱으로 적용한 기록이 이 PC에 없어서, 덮어쓰기 전의 원본 파일이 백업되어 있지 않아요.
          </p>
          <p>해제하면 금고의 모드 파일과 같은 파일만 지워요. 이 모드가 게임 원본 파일을 덮어쓴 경우라면 해제 후 Steam에서 “게임 파일 무결성 확인”을 실행해 원본을 되살리세요.</p>
        </ConfirmModal>
      )}
      {newMod && (
        <NewModModal
          game={game}
          onClose={() => setNewMod(false)}
          onCreated={async () => {
            setNewMod(false);
            await onRefresh();
          }}
          notify={notify}
        />
      )}
    </div>
  );
}

function Hero({ game, onChangePath, onResetPath, notify }: { game: GameView; onChangePath: () => void; onResetPath: () => void; notify: Notify }) {
  const [imgOk, setImgOk] = useState(true);
  const art = game.cover ?? game.hero ?? steamArt(game.steamAppId, "hero");
  const inst = game.install;
  return (
    <header className="hero">
      <div className="hero-art" aria-hidden="true">
        {art && imgOk && <img src={art} alt="" onError={() => setImgOk(false)} />}
      </div>
      <div className="hero-body">
        <h1 className="hero-title">{game.name}</h1>
        {inst ? (
          <dl className="hero-facts">
            <div>
              <dt>설치 위치</dt>
              <dd title={inst.path}>
                {inst.path}
                {inst.source === "manual" && <span className="tag">직접 지정</span>}
              </dd>
            </div>
            {inst.buildId && (
              <div>
                <dt>Steam 빌드</dt>
                <dd className="num">{inst.buildId}</dd>
              </div>
            )}
            {inst.lastUpdated && (
              <div>
                <dt>마지막 게임 업데이트</dt>
                <dd>
                  {date(inst.lastUpdated)} <span className="soft">({ago(inst.lastUpdated)})</span>
                </dd>
              </div>
            )}
          </dl>
        ) : (
          <p className="hero-missing">이 PC에서 게임을 찾지 못했어요. Steam 밖에 설치했다면 폴더를 직접 지정하세요.</p>
        )}
        {game.notes && <p className="hero-note">{game.notes}</p>}
        {inst && !inst.fullyInstalled && <p className="hero-warn">Steam이 아직 이 게임을 다운로드하거나 업데이트하는 중이에요. 끝난 뒤에 적용하세요.</p>}
        {inst && inst.exeFound === false && <p className="hero-warn">지정한 폴더에서 실행 파일을 찾지 못했어요. 경로가 맞는지 확인하세요.</p>}
        <div className="hero-actions">
          {inst && game.steamAppId && (
            <button className="btn primary" onClick={() => api.launchGame(game.steamAppId!).catch((e) => notify("error", "게임을 실행하지 못했어요", [String(e)]))}>
              <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
                <path d="M4 2.5v11l9-5.5z" fill="currentColor" />
              </svg>
              플레이
            </button>
          )}
          {inst && (
            <button className="btn" onClick={() => api.openPath(inst.path)}>
              게임 폴더 열기
            </button>
          )}
          <button className="btn" onClick={onChangePath}>
            {inst ? "경로 바꾸기" : "게임 폴더 지정"}
          </button>
          {inst?.source === "manual" && (
            <button className="btn" onClick={onResetPath}>
              자동 감지로 되돌리기
            </button>
          )}
        </div>
      </div>
    </header>
  );
}

const PENDING_LABEL = { install: "적용 예정", remove: "해제 예정", update: "업데이트 예정" } as const;

interface RowProps {
  m: ModView;
  game: GameView;
  checked: boolean;
  pending: Pending;
  disabled: boolean;
  expanded: boolean;
  onToggle: (v: boolean) => void;
  onExpand: () => void;
  byId: Map<string, ModView>;
  claudeBusy: boolean;
  onRefresh: () => Promise<void> | void;
  notify: Notify;
}

function ModRow({ m, game, checked, pending, disabled, expanded, onToggle, onExpand, byId, claudeBusy, onRefresh, notify }: RowProps) {
  const s = m.status;
  const mismatch = isOn(m) && buildMismatch(m, game);
  const id = `mod-${m.id}`;

  const markVerified = async () => {
    try {
      const b = await api.markVerified(game.id, m.id);
      notify("ok", `빌드 ${b}에서 동작 확인으로 기록했어요`, ["금고의 mod.json에 저장돼서 다른 PC에서도 보여요"]);
      await onRefresh();
    } catch (e) {
      notify("error", "기록하지 못했어요", [String(e)]);
    }
  };

  return (
    <li className={`mod ${pending ? `pending ${pending}` : ""} ${expanded ? "expanded" : ""}`}>
      <div className="mod-main">
        <input id={id} type="checkbox" className="check" checked={checked} disabled={disabled} onChange={(e) => onToggle(e.target.checked)} />
        <div className="mod-text">
          <div className="mod-title-line">
            <label htmlFor={id} className="mod-name">
              {m.name}
            </label>
            <span className="mod-version num">v{m.version}</span>
            {pending && <span className="pending-label">{PENDING_LABEL[pending]}</span>}
          </div>
          {m.description && <p className="mod-desc">{m.description}</p>}
          <div className="badges">
            <StateBadge m={m} />
            {claudeBusy && (
              <span className="badge claude" title="위 Claude 작업에서 금고에 저장하면 이 PC의 적용 상태도 함께 맞춰져요">
                Claude 작업본을 금고에 저장하기 전
              </span>
            )}
            {s.state === "applied" && s.outdated && (
              <span className="badge warn">{s.appliedVersion && s.appliedVersion !== m.version ? `새 버전 (이 PC는 v${s.appliedVersion})` : "새 버전 있음 (파일 변경)"}</span>
            )}
            {s.damaged && <span className="badge bad">게임 업데이트로 파일 {s.damagedFiles.length}개가 바뀜</span>}
            {mismatch && (
              <span className="badge warn-outline" title={`이 모드는 빌드 ${m.gameBuild}에서 확인됨. 지금 설치된 빌드는 ${game.install?.buildId}`}>
                게임 업데이트 후 확인 안 됨
              </span>
            )}
            {m.requires.length > 0 && <span className="badge plain">필요: {m.requires.map((r) => byId.get(r)?.name ?? r).join(", ")}</span>}
            {s.error && <span className="badge bad">{s.error}</span>}
          </div>
        </div>
        <button className="expand" onClick={onExpand} aria-expanded={expanded} aria-label={`${m.name} 자세히`}>
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </button>
      </div>

      {expanded && (
        <div className="mod-details">
          <div className="details-grid">
            <dl className="facts">
              <dt>모드 버전</dt>
              <dd className="num">v{m.version}</dd>
              {s.appliedVersion && (
                <>
                  <dt>이 PC에 적용된 버전</dt>
                  <dd className="num">
                    v{s.appliedVersion} <span className="muted">({ago(s.appliedAt)})</span>
                  </dd>
                </>
              )}
              <dt>대상 게임 버전</dt>
              <dd>{m.gameVersion || <span className="muted">적지 않음</span>}</dd>
              <dt>동작 확인한 빌드</dt>
              <dd className="num">
                {m.gameBuild ?? <span className="muted">기록 없음</span>}
                {game.install?.buildId && <span className="muted"> (현재 {game.install.buildId})</span>}
              </dd>
              {m.author && (
                <>
                  <dt>만든 사람</dt>
                  <dd>{m.author}</dd>
                </>
              )}
              <dt>파일</dt>
              <dd>
                {s.fileCount}개, {bytes(s.totalSize)}
              </dd>
            </dl>
            <div className="changelog">
              <h3>변경 기록</h3>
              {m.changelog.length ? (
                <ol>
                  {m.changelog.map((c, i) => (
                    <li key={i}>
                      <span className="num cl-ver">v{c.version}</span>
                      <span className="muted cl-date">{c.date ?? ""}</span>
                      <span className="cl-notes">{c.notes}</span>
                    </li>
                  ))}
                </ol>
              ) : (
                <p className="muted">mod.json의 changelog에 적으면 여기에 보여요.</p>
              )}
            </div>
          </div>
          {s.damaged && (
            <div className="damaged-list">
              <b>바뀐 파일</b>
              {s.damagedFiles.slice(0, 8).map((f) => (
                <code key={f}>{f}</code>
              ))}
              <span className="muted">체크된 상태로 “적용”을 누르면 새 게임 파일을 원본으로 백업하고 모드를 다시 넣어요.</span>
            </div>
          )}
          <div className="details-actions">
            <button className="btn small" onClick={() => api.openPath(m.dir)}>
              모드 폴더 열기
            </button>
            {game.install?.buildId && m.gameBuild !== game.install.buildId && (
              <button className="btn small" onClick={markVerified}>
                지금 빌드에서 동작 확인함
              </button>
            )}
          </div>
        </div>
      )}
    </li>
  );
}

function StateBadge({ m }: { m: ModView }) {
  switch (m.status.state) {
    case "applied":
      return <span className="badge ok">적용됨</span>;
    case "appliedUntracked":
      return (
        <span className="badge info" title="파일은 게임 폴더에 있지만 이 앱으로 적용한 기록은 없어요">
          적용됨 (기록 없음)
        </span>
      );
    default:
      return <span className="badge off">적용 안 됨</span>;
  }
}
