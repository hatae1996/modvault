import { useCallback, useEffect, useMemo, useState } from "react";
import { api, copyText, type Achievement, type AchievementsView, type GameView, type Guide } from "./api";
import type { Notify } from "./App";
import { date } from "./util";

interface Props {
  game: GameView;
  notify: Notify;
}

export function AchievementsTab({ game, notify }: Props) {
  const [view, setView] = useState<AchievementsView | null>(null);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState<"left" | "all">("left");
  const [revealed, setRevealed] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [showExtra, setShowExtra] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setView(await api.getAchievements(game.id));
    } catch (e) {
      notify("error", "도전과제를 불러오지 못했어요", [String(e)]);
    } finally {
      setLoading(false);
    }
  }, [game.id, notify]);

  useEffect(() => {
    load();
  }, [load]);

  const all = view?.items ?? [];
  // like Steam: DLC sets you don't own aren't counted
  const items = useMemo(() => all.filter((a) => a.counted), [all]);
  const extra = useMemo(() => all.filter((a) => !a.counted), [all]);
  const left = useMemo(() => items.filter((a) => !a.unlocked), [items]);
  const doneCount = view?.steamUnlocked ?? items.length - left.length;
  const totalCount = view?.steamTotal ?? items.length;
  const guides = view?.guides?.items ?? {};
  const shown = filter === "left" ? left : [...left, ...items.filter((a) => a.unlocked)];
  const extraSets = [...new Set(extra.map((a) => a.group ?? "DLC"))];
  const guidedLeft = left.filter((a) => guides[a.apiName]).length;

  const requestGuides = async () => {
    if (!game.install) {
      notify("error", "이 PC에서 게임 폴더를 찾아야 Claude 작업 폴더를 만들 수 있어요");
      return;
    }
    setBusy(true);
    try {
      await api.prepareWorkspace(game.id);
      const targets = left.filter((a) => !guides[a.apiName]);
      const list = (targets.length ? targets : left).map(
        (a) => `- ${a.apiName} | ${a.name} | ${a.hidden && !a.description ? "숨겨진 도전과제" : a.description || "설명 없음"}${a.hidden ? " (숨김)" : ""}`,
      );
      const text = [
        `${game.name} Steam 도전과제 공략을 부탁해.`,
        `게임 폴더: ${game.install.path}`,
        `먼저 이 폴더의 _ModVault\\CLAUDE.md에서 "도전과제 공략" 부분을 읽고, 그 형식대로 _ModVault\\achievements.json에 써 줘.`,
        `웹에서 공략을 찾아보고, 확실하지 않은 건 확실하지 않다고 적어 줘. 놓치면 다시 못 하는 도전과제는 꼭 표시해 줘.`,
        ``,
        `${targets.length ? "공략이 아직 없는" : "남은"} 도전과제 ${list.length}개 (영문 ID | 이름 | 설명):`,
        ...list,
      ].join("\n");
      if (await copyText(text)) {
        notify("ok", "Claude에게 줄 공략 요청을 복사했어요", [
          "Claude 채팅에 붙여 넣으세요. 게임 폴더 접근을 허락하면 Claude가 공략을 써 줘요",
          "다 되면 이 화면에서 '금고에 저장'을 누르면 돼요",
        ]);
      } else notify("error", "복사하지 못했어요");
      await load();
    } catch (e) {
      notify("error", "공략 요청을 준비하지 못했어요", [String(e)]);
    } finally {
      setBusy(false);
    }
  };

  const saveIncoming = async () => {
    setBusy(true);
    try {
      const n = await api.saveIncomingGuides(game.id);
      notify("ok", `공략 ${n}개를 금고에 저장했어요`, ["다른 PC에서도 같은 공략이 보여요"]);
      await load();
    } catch (e) {
      notify("error", "공략을 저장하지 못했어요", [String(e)]);
    } finally {
      setBusy(false);
    }
  };

  if (loading && !view) return <section className="ach">불러오는 중…</section>;
  if (!view) return null;

  return (
    <section className="ach" aria-label="도전과제">
      {!view.available ? (
        <div className="mods-empty">
          <p>{view.reason}</p>
          <button className="btn small" onClick={load}>
            다시 확인
          </button>
        </div>
      ) : (
        <>
          <header className="ach-head">
            <div className="ach-progress">
              <div className="ach-count">
                <b className="num">{view.progressKnown ? doneCount : "?"}</b>
                <span className="muted num"> / {totalCount} 달성</span>
                {view.progressKnown && <span className="ach-pct num">{Math.round((doneCount / Math.max(totalCount, 1)) * 100)}%</span>}
              </div>
              <div className="bar" aria-hidden="true">
                <span style={{ width: `${view.progressKnown ? (doneCount / Math.max(totalCount, 1)) * 100 : 0}%` }} />
              </div>
              <span className="muted ach-sub">
                남은 도전과제 {left.length}개 중 공략 있는 것 {guidedLeft}개
              </span>
            </div>
            <div className="ach-actions">
              <button className="btn primary small" disabled={busy || left.length === 0} onClick={requestGuides}>
                Claude에게 공략 요청
              </button>
              <button className="btn small ghost" disabled={loading} onClick={load}>
                새로 고침
              </button>
            </div>
          </header>

          {!view.progressKnown && (
            <p className="banner warn-banner">
              이 PC의 Steam에서 진행 상황 파일을 찾지 못해서 모두 미달성으로 보여요. 게임을 한 번 실행하거나 Steam에서 이 게임의 도전과제 화면을 열면 생겨요.
            </p>
          )}
          {view.incoming > 0 && (
            <div className="incoming">
              <div>
                <b>Claude가 쓴 공략 {view.incoming}개가 도착했어요</b>
                <span className="muted">게임 폴더의 _ModVault에 있어요. 저장하면 외장하드 금고에 들어가서 두 PC에서 같이 보여요.</span>
              </div>
              <button className="btn primary small" disabled={busy} onClick={saveIncoming}>
                금고에 저장
              </button>
            </div>
          )}
          {view.guideError && <p className="banner error">{view.guideError}</p>}
          {view.guides?.overview && (
            <div className="overview">
              <h3>전체 공략 순서</h3>
              <p>{view.guides.overview}</p>
            </div>
          )}

          <div className="seg" role="radiogroup" aria-label="보기">
            <button role="radio" aria-checked={filter === "left"} className={filter === "left" ? "on" : ""} onClick={() => setFilter("left")}>
              남은 도전과제 <span className="num">{left.length}</span>
            </button>
            <button role="radio" aria-checked={filter === "all"} className={filter === "all" ? "on" : ""} onClick={() => setFilter("all")}>
              전체 <span className="num">{items.length}</span>
            </button>
          </div>

          {extra.length > 0 && (
            <p className="ach-extra">
              가지고 있지 않은 DLC({extraSets.join(", ")})의 도전과제 {extra.length}개는 Steam처럼 세지 않았어요.{" "}
              <button className="link" onClick={() => setShowExtra(!showExtra)}>
                {showExtra ? "숨기기" : "보기"}
              </button>
            </p>
          )}

          {shown.length === 0 ? (
            <div className="mods-empty">
              <p>모든 도전과제를 달성했어요.</p>
            </div>
          ) : (
            <ul className="ach-list">
              {shown.map((a) => (
                <AchievementRow
                  key={a.apiName}
                  a={a}
                  g={guides[a.apiName]}
                  revealed={revealed.has(a.apiName)}
                  onReveal={() => setRevealed(new Set(revealed).add(a.apiName))}
                />
              ))}
            </ul>
          )}

          {showExtra && extra.length > 0 && (
            <>
              <h3 className="ach-section">가지고 있지 않은 DLC 도전과제</h3>
              <ul className="ach-list extra">
                {extra.map((a) => (
                  <AchievementRow key={a.apiName} a={a} g={guides[a.apiName]} revealed={revealed.has(a.apiName)} onReveal={() => setRevealed(new Set(revealed).add(a.apiName))} />
                ))}
              </ul>
            </>
          )}
        </>
      )}
    </section>
  );
}

function AchievementRow({ a, g, revealed, onReveal }: { a: Achievement; g?: Guide; revealed: boolean; onReveal: () => void }) {
  const [imgOk, setImgOk] = useState(true);
  const secret = a.hidden && !a.unlocked && !revealed;
  const icon = a.unlocked ? a.iconUrl : a.iconGrayUrl ?? a.iconUrl;
  return (
    <li className={`ach-item ${a.unlocked ? "done" : ""}`}>
      <span className="ach-icon" aria-hidden="true">
        {icon && imgOk ? <img src={icon} alt="" onError={() => setImgOk(false)} /> : <span>{a.unlocked ? "✓" : "?"}</span>}
      </span>
      <div className="ach-text">
        <div className="ach-title">
          <b>{secret ? "숨겨진 도전과제" : a.name}</b>
          {a.unlocked && a.unlockedAt && <span className="muted num">{date(a.unlockedAt)} 달성</span>}
          {a.group && <span className="badge plain">{a.group}</span>}
          {!a.unlocked && g?.missable && <span className="badge bad">놓치면 다시 못 함</span>}
          {!a.unlocked && g?.difficulty && <span className="badge plain-strong">{g.difficulty}</span>}
        </div>
        {secret ? (
          <p className="ach-desc muted">
            내용이 공개되지 않은 도전과제예요.{" "}
            <button className="link" onClick={onReveal}>
              {g ? "이름과 공략 보기" : "이름 보기"}
            </button>
          </p>
        ) : (
          <>
            {a.description && <p className="ach-desc">{a.description}</p>}
            {!a.unlocked &&
              (g ? (
                <div className="guide">
                  <p>{g.guide}</p>
                  {g.tips && g.tips.length > 0 && (
                    <ul>
                      {g.tips.map((t, i) => (
                        <li key={i}>{t}</li>
                      ))}
                    </ul>
                  )}
                  {g.sources && g.sources.length > 0 && (
                    <div className="sources">
                      {g.sources.slice(0, 4).map((s, i) => (
                        <button key={i} className="link" onClick={() => api.openUrl(s)} title={s}>
                          출처 {i + 1}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              ) : (
                <p className="ach-noguide">아직 공략이 없어요</p>
              ))}
          </>
        )}
      </div>
    </li>
  );
}
