import { useEffect, useState } from "react";
import { api, isTauri, pickFolder, type FoundVault } from "./api";
import type { Notify } from "./App";
import { CreateVaultModal } from "./Modals";

export function Onboarding({ error, onDone, notify }: { error: string | null; onDone: () => void; notify: Notify }) {
  const [found, setFound] = useState<FoundVault[] | null>(null);
  const [createAt, setCreateAt] = useState<string | null>(null);

  const scan = async () => {
    setFound(null);
    setFound(await api.findVaults().catch(() => []));
  };
  useEffect(() => {
    scan();
  }, []);

  const use = async (path: string) => {
    try {
      const r = await api.setVaultPath(path);
      if (r.connected) {
        notify("ok", "모드 금고를 연결했어요", [r.path]);
        onDone();
      } else {
        setCreateAt(r.path);
      }
    } catch (e) {
      notify("error", "연결하지 못했어요", [String(e)]);
    }
  };

  const choose = async () => {
    const p = await pickFolder("외장하드나 금고 폴더 선택");
    if (p) use(p);
    else if (!isTauri) notify("info", "브라우저 데모에서는 폴더를 고를 수 없어요");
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
            아직 금고가 없어요. 외장하드를 꽂았다면{" "}
            <button className="link" onClick={scan}>
              다시 찾기
            </button>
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

      <div className="ob-block">
        <h2>폴더 고르기</h2>
        <p className="muted">
          외장하드(예: <code>F:\</code>)나 금고로 쓸 폴더를 고르세요. 그 안에 금고가 있으면 바로 연결하고, 없으면 새 금고를 만들어요. 드라이브 맨 위를 고르면{" "}
          <code>ModVault</code> 폴더를 새로 만들어서 그 안에 둬요.
        </p>
        <button className="btn primary" onClick={choose}>
          폴더 고르기
        </button>
      </div>

      {createAt && (
        <CreateVaultModal
          path={createAt}
          onClose={() => setCreateAt(null)}
          onCreated={() => {
            setCreateAt(null);
            onDone();
          }}
          notify={notify}
        />
      )}
    </div>
  );
}
