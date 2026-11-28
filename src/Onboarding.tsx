import { useEffect, useState } from "react";
import { api, isTauri, pickFolder, type FoundVault } from "./api";
import type { Notify } from "./App";

export function Onboarding({ error, onDone, notify }: { error: string | null; onDone: () => void; notify: Notify }) {
  const [found, setFound] = useState<FoundVault[] | null>(null);
  const [name, setName] = useState("내 모드 금고");

  const scan = async () => {
    setFound(null);
    setFound(await api.findVaults().catch(() => []));
  };
  useEffect(() => {
    scan();
  }, []);

  const use = async (path: string) => {
    try {
      await api.setVaultPath(path);
      notify("ok", "모드 금고를 연결했어요", [path]);
      onDone();
    } catch (e) {
      notify("error", "연결하지 못했어요", [String(e)]);
    }
  };

  const choose = async () => {
    const p = await pickFolder("모드 금고 폴더 선택");
    if (p) use(p);
    else if (!isTauri) notify("info", "브라우저 데모에서는 폴더를 고를 수 없어요");
  };

  const create = async () => {
    const p = await pickFolder("새 금고를 만들 폴더 선택 (예: E:\\ModVault)");
    if (!p) return !isTauri && notify("info", "브라우저 데모에서는 폴더를 고를 수 없어요");
    try {
      await api.createVault(p, name.trim() || "내 모드 금고");
      notify("ok", "새 모드 금고를 만들었어요", [p]);
      onDone();
    } catch (e) {
      notify("error", "금고를 만들지 못했어요", [String(e)]);
    }
  };

  return (
    <div className="onboarding">
      <h1>모드 금고를 연결하세요</h1>
      <p className="lead">
        금고는 외장하드에 두는 폴더예요. 모든 게임의 모드 원본이 여기 있고, 이 앱은 금고와 이 PC의 게임 폴더를 비교해서 맞춰 줘요.
      </p>
      {error && <p className="banner error">{error}</p>}

      <div className="ob-block">
        <h2>외장하드에서 찾은 금고</h2>
        {found === null ? (
          <p className="muted">드라이브를 살펴보는 중…</p>
        ) : found.length === 0 ? (
          <p className="muted">
            찾지 못했어요. 외장하드를 꽂았다면 <button className="link" onClick={scan}>다시 찾기</button>
          </p>
        ) : (
          <ul className="found">
            {found.map((v) => (
              <li key={v.path}>
                <div>
                  <b>{v.name}</b>
                  <span className="muted">{v.path}</span>
                </div>
                <button className="btn primary small" onClick={() => use(v.path)}>
                  이 금고 사용
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="ob-split">
        <div className="ob-block">
          <h2>금고 폴더가 이미 있어요</h2>
          <p className="muted">vault.json이 들어 있는 폴더를 고르세요. GitHub에서 clone한 폴더도 돼요.</p>
          <button className="btn" onClick={choose}>
            폴더 선택
          </button>
        </div>
        <div className="ob-block">
          <h2>처음이에요</h2>
          <label className="field">
            <span>금고 이름</span>
            <input value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <button className="btn" onClick={create}>
            새 금고 만들기
          </button>
        </div>
      </div>
    </div>
  );
}
