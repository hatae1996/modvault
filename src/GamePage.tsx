import { useEffect, useMemo, useState } from "react";
import { api, isTauri, pickFolder, type GameView, type ModView } from "./api";
import type { Notify } from "./App";
import { ConfirmModal, Modal, NewModModal } from "./Modals";
import { ClaudePanel } from "./ClaudePanel";
import { AchievementsTab } from "./AchievementsTab";
import { ago, buildMismatch, bytes, date, DEFAULT_ACCENT, isOn, needsUpdate, steamArt } from "./util";

interface Props {
  game: GameView;
  onRefresh: () => Promise<void> | void;
  notify: Notify;
}

interface PendingOff {
  mods: ModView[];
  /** mods that had to be turned off because they need the one the user switched off */
  dependents: ModView[];
  untracked: ModView[];
}

export function GamePage({ game, onRefresh, notify }: Props) {
  const [tab, setTab] = useState<"mods" | "achievements">("mods");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [confirmOff, setConfirmOff] = useState<PendingOff | null>(null);
  const [newMod, setNewMod] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<ModView[] | null>(null);
  const accent = game.accent ?? DEFAULT_ACCENT;
  const byId = useMemo(() => new Map(game.mods.map((m) => [m.id, m])), [game.mods]);
  const busy = busyId !== null;

  // Claude has unsaved work for these: re-applying the vault copy would overwrite it in the game folder
  const claudeBusy = useMemo(
    () => new Set((game.workspace?.mods ?? []).filter((w) => w.state === "changed" || w.state === "conflict").map((w) => w.id)),
    [game.workspace],
  );
  const shouldUpdate = (m: ModView) => needsUpdate(m) && !claudeBusy.has(m.id);
  const updatable = game.mods.filter(shouldUpdate);

  const run = async (key: string, enable: string[], disable: string[], allowUntrackedRemoval = false) => {
    setBusyId(key);
    try {
      const report = await api.applyChanges(game.id, { enable, disable, allowUntrackedRemoval });
      if (report.errors.length) notify("error", "일부를 처리하지 못했어요", [...report.errors, ...report.log]);
      else notify("ok", report.log.length === 1 ? report.log[0] : "처리했어요", report.log.length > 1 ? report.log : undefined);
      await onRefresh();
    } catch (e) {
      notify("error", "처리하지 못했어요", [String(e)]);
    } finally {
      setBusyId(null);
    }
  };

  /** Turning on also turns on what the mod needs; turning off also turns off what needs it. */
  const toggle = (m: ModView) => {
    if (!isOn(m)) {
      const needed: ModView[] = [];
      const stack = [...m.requires];
      while (stack.length) {
        const dep = byId.get(stack.pop()!);
        if (dep && !isOn(dep) && !needed.includes(dep)) {
          needed.push(dep);
          stack.push(...dep.requires);
        }
      }
      if (needed.length) notify("info", `필요한 모드도 같이 켜요: ${needed.map((d) => d.name).join(", ")}`);
      // a merged mod replaces its parts: turn those off in the same step
      const replaced = m.replaces.map((r) => byId.get(r)).filter((x): x is ModView => !!x && isOn(x));
      if (replaced.length) notify("info", `이 모드에 합쳐진 모드는 껐어요: ${replaced.map((x) => x.name).join(", ")}`);
      run(m.id, [...needed.reverse().map((d) => d.id), m.id], replaced.map((x) => x.id), replaced.some((x) => x.status.state === "appliedUntracked"));
      return;
    }
    const off = new Set([m.id]);
    let grew = true;
    while (grew) {
      grew = false;
      for (const x of game.mods) {
        if (isOn(x) && !off.has(x.id) && x.requires.some((r) => off.has(r))) {
          off.add(x.id);
          grew = true;
        }
      }
    }
    const mods = game.mods.filter((x) => off.has(x.id));
    const dependents = mods.filter((x) => x.id !== m.id);
    const untracked = mods.filter((x) => x.status.state === "appliedUntracked");
    if (dependents.length || untracked.length) setConfirmOff({ mods, dependents, untracked });
    else run(m.id, [], [m.id]);
  };

  const deleteMods = async (mods: ModView[]) => {
    setConfirmDelete(null);
    setBusyId(mods[0].id);
    const done: string[] = [];
    try {
      for (const m of mods) {
        await api.deleteMod(game.id, m.id);
        done.push(m.name);
      }
      notify("ok", `금고에서 ${done.length}개를 지웠어요`, [done.join(", "), "금고의 '_삭제한 모드' 폴더로 옮겨 뒀어요. 필요하면 다시 꺼내 쓸 수 있어요"]);
    } catch (e) {
      notify("error", done.length ? `${done.length}개만 지웠어요` : "지우지 못했어요", [String(e)]);
    } finally {
      setBusyId(null);
      await onRefresh();
    }
  };

  const removeOrphan = async (id: string) => {
    setBusyId(`orphan-${id}`);
    try {
      const rep = await api.removeOrphan(game.id, id);
      if (rep.errors.length) notify("error", "게임에서 빼지 못했어요", rep.errors);
      else notify("ok", "게임에서 뺐어요", [id]);
    } catch (e) {
      notify("error", "게임에서 빼지 못했어요", [String(e)]);
    } finally {
      setBusyId(null);
      await onRefresh();
    }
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
  const groups = useMemo(() => groupMods(game.mods), [game.mods]);
  const opened = open ? byId.get(open) ?? null : null;

  return (
    <div className="game-page" style={{ ["--accent" as string]: accent }}>
      <Hero game={game} onChangePath={changeGamePath} onResetPath={resetGamePath} notify={notify} />

      {game.errors.length > 0 && (
        <div className="banner error">
          <strong>{game.unreadable ? "금고에서 이 게임을 읽지 못하고 있어요" : "금고에서 읽지 못한 파일이 있어요"}</strong>
          {game.errors.map((e, i) => (
            <span key={i}>{e}</span>
          ))}
          {(game.unreadable || game.checking) && (
            <span>
              <button
                className="link"
                onClick={async () => {
                  await api.retryStuck();
                  notify("info", "다시 확인하는 중이에요");
                  await onRefresh();
                }}
              >
                다시 시도
              </button>
            </span>
          )}
        </div>
      )}

      <nav className="tabs" role="tablist" aria-label="게임 화면">
        <button role="tab" aria-selected={tab === "mods"} className={`tab ${tab === "mods" ? "on" : ""}`} onClick={() => setTab("mods")}>
          모드 <span className="tab-count">{game.mods.length}</span>
        </button>
        <button
          role="tab"
          aria-selected={tab === "achievements"}
          className={`tab ${tab === "achievements" ? "on" : ""}`}
          onClick={() => setTab("achievements")}
          disabled={!game.steamAppId}
          title={game.steamAppId ? undefined : "Steam 앱 ID가 있는 게임만 볼 수 있어요"}
        >
          도전과제
        </button>
      </nav>

      {tab === "achievements" ? (
        <AchievementsTab key={game.id} game={game} notify={notify} />
      ) : (
        <>
          <ClaudePanel game={game} onRefresh={onRefresh} notify={notify} />

          <section className="mods" aria-labelledby="mods-title">
            <header className="mods-head">
              <h2 id="mods-title">모드</h2>
              <span className="mods-summary">{game.mods.length ? `${game.mods.length}개 중 ${onCount}개 켜짐` : ""}</span>
              <div className="spacer" />
              {updatable.length > 1 && (
                <button className="btn small primary" disabled={busy || !game.install || game.checking} onClick={() => run("all", updatable.map((m) => m.id), [])}>
                  {busyId === "all" ? "업데이트 중…" : `모두 업데이트 (${updatable.length})`}
                </button>
              )}
              <button className="btn ghost small" onClick={() => api.openPath(game.dir)}>
                금고 폴더 열기
              </button>
              <button className="btn small" onClick={() => setNewMod(true)}>
                새 모드 만들기
              </button>
            </header>
            {(game.checking || !game.install) && (
              <p className="mods-hint">
                {game.checking ? "모드 파일 상태를 확인하는 중이에요. 끝나면 켜고 끌 수 있어요." : "이 PC에서 게임 설치 폴더를 찾아야 모드를 켜고 끌 수 있어요."}
              </p>
            )}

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
              <div className="mod-groups">
                {groups.map(([cat, mods]) => (
                  <section key={cat} className="mod-group" aria-label={cat}>
                    {groups.length > 1 && (
                      <h3 className="group-title">
                        {cat} <span className="num">{mods.length}</span>
                      </h3>
                    )}
                    <ul className="tile-grid">
                      {mods.map((m) => (
                        <ModTile
                          key={m.id}
                          m={m}
                          accent={accent}
                          working={busyId === m.id || (busyId === "all" && shouldUpdate(m))}
                          flag={tileFlag(m, game, shouldUpdate(m), claudeBusy.has(m.id))}
                          onOpen={() => setOpen(m.id)}
                        />
                      ))}
                    </ul>
                  </section>
                ))}
              </div>
            )}

            {game.orphans.length > 0 && (
              <div className="orphans">
                <h3>금고에서 삭제된 모드</h3>
                <p>금고에서는 지워졌지만 이 PC의 게임에는 아직 들어 있어요 (다른 PC에서 지웠을 수 있어요). 빼면 원래 게임 파일로 돌아가요.</p>
                <ul className="mod-list">
                  {game.orphans.map((o) => (
                    <li key={o.id} className="mod is-off">
                      <div className="mod-main">
                        <div className="mod-text">
                          <div className="mod-title-line">
                            <span className="mod-name">{o.id}</span>
                            <span className="mod-version num">v{o.version}</span>
                          </div>
                          <p className="mod-desc">파일 {o.fileCount}개, {ago(o.appliedAt)} 이 PC에 켬</p>
                        </div>
                        <button className="btn small" disabled={busy || !game.install} onClick={() => removeOrphan(o.id)}>
                          {busyId === `orphan-${o.id}` ? "빼는 중…" : "게임에서 빼기"}
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </section>
        </>
      )}

      {opened && (
        <ModSheet
          m={opened}
          game={game}
          accent={accent}
          working={busyId === opened.id || (busyId === "all" && shouldUpdate(opened))}
          disabled={!game.install || busy || game.checking}
          canUpdate={shouldUpdate(opened)}
          onClose={() => setOpen(null)}
          onToggle={() => toggle(opened)}
          onUpdate={() => run(opened.id, [opened.id], [])}
          byId={byId}
          claudeBusy={claudeBusy.has(opened.id)}
          mergedParts={opened.replaces.map((r) => byId.get(r)).filter((x): x is ModView => !!x)}
          onDelete={() => {
            setOpen(null);
            setConfirmDelete([opened]);
          }}
          onCleanup={(parts) => {
            setOpen(null);
            setConfirmDelete(parts);
          }}
          onRefresh={onRefresh}
          notify={notify}
        />
      )}

      {confirmDelete && (
        <ConfirmModal
          title={confirmDelete.length > 1 ? `모드 ${confirmDelete.length}개를 금고에서 지울까요?` : "금고에서 지울까요?"}
          confirmLabel="금고에서 지우기"
          danger
          onCancel={() => setConfirmDelete(null)}
          onConfirm={() => deleteMods(confirmDelete)}
        >
          <p>
            금고에서 뺄 모드: <b>{confirmDelete.map((m) => m.name).join(", ")}</b>
          </p>
          {confirmDelete.some(isOn) && <p>이 PC에서 켜져 있는 모드는 먼저 끄고(게임 원본으로 되돌리고) 금고에서 빼요.</p>}
          <p>
            지운 모드는 바로 사라지지 않고 금고 안 <code>_삭제한 모드</code> 폴더로 옮겨져요. 다시 쓰고 싶으면 그 폴더를 <code>games/{game.id}/mods</code>로 옮기면 돼요.
          </p>
          <p>다른 PC에 이 모드가 켜져 있으면, 그 PC의 앱에 "금고에서 삭제된 모드"로 보이고 버튼 하나로 뺄 수 있어요.</p>
        </ConfirmModal>
      )}

      {confirmOff && (
        <ConfirmModal
          title={confirmOff.dependents.length ? "같이 꺼지는 모드가 있어요" : "원본 백업 없이 끌까요?"}
          confirmLabel={`${confirmOff.mods.length}개 끄기`}
          danger={confirmOff.untracked.length > 0}
          onCancel={() => setConfirmOff(null)}
          onConfirm={() => {
            const c = confirmOff;
            setConfirmOff(null);
            run(
              c.mods[0].id,
              [],
              c.mods.map((m) => m.id),
              c.untracked.length > 0,
            );
          }}
        >
          {confirmOff.dependents.length > 0 && (
            <p>
              <b>{confirmOff.dependents.map((m) => m.name).join(", ")}</b>는 <b>{confirmOff.mods[0].name}</b>가 있어야 동작해서 같이 꺼져요. 금고에는 그대로 남아요.
            </p>
          )}
          {confirmOff.untracked.length > 0 && (
            <p>
              <b>{confirmOff.untracked.map((m) => m.name).join(", ")}</b>는 이 앱으로 켠 기록이 이 PC에 없어서 원본 백업이 없어요. 끄면 금고의 모드 파일과 같은 파일만 지워요. 게임 원본 파일을
              덮어쓴 모드였다면 끈 뒤 Steam에서 “게임 파일 무결성 확인”을 실행하세요.
            </p>
          )}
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
  const [local, setLocal] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    let alive = true;
    api
      .gameArt(game.id)
      .then((a) => alive && setLocal(a))
      .catch(() => alive && setLocal(null));
    return () => {
      alive = false;
    };
  }, [game.id]);
  // local Steam art first; the web copy only if there is none (undefined = still loading)
  const art = local === undefined ? null : (local ?? steamArt(game.steamAppId, "hero"));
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
        {inst && !inst.fullyInstalled && <p className="hero-warn">Steam이 아직 이 게임을 다운로드하거나 업데이트하는 중이에요. 끝난 뒤에 모드를 켜세요.</p>}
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

interface SheetProps {
  m: ModView;
  game: GameView;
  accent: string;
  working: boolean;
  disabled: boolean;
  canUpdate: boolean;
  onClose: () => void;
  onToggle: () => void;
  onUpdate: () => void;
  byId: Map<string, ModView>;
  claudeBusy: boolean;
  /** mods this one was merged from that are still in the vault */
  mergedParts: ModView[];
  onDelete: () => void;
  onCleanup: (parts: ModView[]) => void;
  onRefresh: () => Promise<void> | void;
  notify: Notify;
}

function ModSheet(props: SheetProps) {
  const { m, game, accent, working, disabled, canUpdate, onClose, onToggle, onUpdate, byId, claudeBusy, mergedParts, onDelete, onCleanup, onRefresh, notify } = props;
  const s = m.status;
  const on = isOn(m);
  const mismatch = on && buildMismatch(m, game);

  const markVerified = async () => {
    try {
      const b = await api.markVerified(game.id, m.id);
      notify("ok", `빌드 ${b}에서 동작 확인으로 기록했어요`, ["금고의 mod.json에 저장돼서 다른 PC에서도 보여요"]);
      await onRefresh();
    } catch (e) {
      notify("error", "기록하지 못했어요", [String(e)]);
    }
  };

  const header = (
    <div className="sheet-head">
      <ModIcon m={m} accent={accent} size={60} />
      <div className="sheet-title">
        <h2>{m.name}</h2>
        <div className="sheet-sub">
          <span className="num">v{m.version}</span>
          <StateBadge m={m} />
          {working && <span className="pending-label">처리 중…</span>}
        </div>
      </div>
      <button
        className={`switch ${on ? "on" : ""} ${working ? "working" : ""}`}
        role="switch"
        aria-checked={on}
        aria-label={`${m.name} ${on ? "끄기" : "켜기"}`}
        disabled={disabled}
        onClick={onToggle}
        title={on ? "끄면 이 PC의 게임에서 빠져요 (금고엔 남아요)" : "켜면 이 PC의 게임에 들어가요"}
      >
        <span className="knob" />
      </button>
    </div>
  );

  return (
    <Modal title={m.name} onClose={onClose} wide header={header}>
      {m.description && <p className="sheet-desc">{m.description}</p>}
      <div className="badges">
        {claudeBusy && (
          <span className="badge claude" title="위 Claude 작업에서 금고에 저장하면 이 PC의 상태도 함께 맞춰져요">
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
        {mergedParts.length > 0 && (
          <span className="badge merge">
            합쳐진 모드가 아직 금고에 있어요: {mergedParts.map((x) => x.name).join(", ")}{" "}
            <button className="link inline" disabled={disabled} onClick={() => onCleanup(mergedParts)}>
              금고에서 정리
            </button>
          </span>
        )}
        {s.error && <span className="badge bad">{s.error}</span>}
        {canUpdate && (
          <button className="btn small primary" disabled={disabled} onClick={onUpdate}>
            {s.damaged && !s.outdated ? "복구" : "업데이트"}
          </button>
        )}
      </div>
        <div className="mod-details">
          <div className="details-grid">
            <dl className="facts">
              <dt>모드 버전</dt>
              <dd className="num">v{m.version}</dd>
              {s.appliedVersion && (
                <>
                  <dt>이 PC에 켜진 버전</dt>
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
              <span className="muted">“복구”를 누르면 새 게임 파일을 원본으로 백업하고 모드를 다시 넣어요.</span>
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
            <span className="spacer" />
            <button className="btn small danger-ghost" disabled={disabled} onClick={onDelete}>
              금고에서 삭제
            </button>
          </div>
        </div>
    </Modal>
  );
}

function StateBadge({ m }: { m: ModView }) {
  switch (m.status.state) {
    case "applied":
      return <span className="badge ok">켜짐</span>;
    case "appliedUntracked":
      return (
        <span className="badge info" title="파일은 게임 폴더에 있지만 이 앱으로 켠 기록은 없어요">
          켜짐 (기록 없음)
        </span>
      );
    default:
      return <span className="badge off">꺼짐</span>;
  }
}

/** "운전 보조 (CarAssist)" -> "운전 보조": the part in brackets is only for the details. */
function shortName(name: string) {
  const t = name.replace(/\s*\([^)]*\)\s*$/, "").trim();
  return t || name;
}

const OTHER = "기타";

/** Category groups, biggest first; mods without a category go last. */
function groupMods(mods: ModView[]): [string, ModView[]][] {
  const map = new Map<string, ModView[]>();
  for (const m of mods) {
    const c = m.category?.trim() || OTHER;
    if (!map.has(c)) map.set(c, []);
    map.get(c)!.push(m);
  }
  for (const list of map.values()) list.sort((a, b) => shortName(a.name).localeCompare(shortName(b.name), "ko"));
  return [...map.entries()].sort(([a, x], [b, y]) => {
    if (a === OTHER) return 1;
    if (b === OTHER) return -1;
    return y.length - x.length || a.localeCompare(b, "ko");
  });
}

type Flag = "bad" | "warn" | "claude" | null;

function tileFlag(m: ModView, game: GameView, canUpdate: boolean, claudeBusy: boolean): Flag {
  const s = m.status;
  if (s.damaged || s.error) return "bad";
  if (canUpdate || (isOn(m) && buildMismatch(m, game))) return "warn";
  if (claudeBusy) return "claude";
  return null;
}

const FLAG_TITLE: Record<Exclude<Flag, null>, string> = {
  bad: "문제가 있어요",
  warn: "업데이트나 확인이 필요해요",
  claude: "Claude 작업본을 금고에 저장하기 전",
};

function ModIcon({ m, accent, size }: { m: ModView; accent: string; size: number }) {
  const [ok, setOk] = useState(true);
  if (m.icon && ok) return <img className="mod-icon" src={m.icon} alt="" width={size} height={size} onError={() => setOk(false)} />;
  const letter = [...shortName(m.name)][0]?.toUpperCase() ?? "?";
  return (
    <span className="mod-icon fallback" style={{ width: size, height: size, ["--accent" as string]: accent, fontSize: size * 0.42 }} aria-hidden="true">
      {letter}
    </span>
  );
}

function ModTile({ m, accent, working, flag, onOpen }: { m: ModView; accent: string; working: boolean; flag: Flag; onOpen: () => void }) {
  const on = isOn(m);
  return (
    <li>
      <button className={`tile ${on ? "on" : "off"} ${working ? "working" : ""}`} onClick={onOpen} title={m.description ?? m.name}>
        <span className="tile-icon">
          <ModIcon m={m} accent={accent} size={58} />
          {flag && <span className={`tile-flag ${flag}`} title={FLAG_TITLE[flag]} />}
        </span>
        <span className="tile-name">{shortName(m.name)}</span>
        <span className="tile-ver num">{on ? `v${m.version}` : "꺼짐"}</span>
      </button>
    </li>
  );
}
