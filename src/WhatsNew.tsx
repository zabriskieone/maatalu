import { useEffect, useRef } from "react";
import { Icon } from "./icons";
import { RELEASES, cmpVersion, type Release } from "./whatsnew";

/** What's new since `since` (exclusive) up to `version`, or the whole history when `history` is set. */
export default function WhatsNew({ version, since, history, go, close }: {
  version: string; since?: string | null; history?: boolean; go: (where: string) => void; close: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    box.current?.focus();
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") close(); };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);
  const shown: Release[] = RELEASES.filter((r) => cmpVersion(r.version, version) <= 0 && (history || !since || cmpVersion(r.version, since) > 0));
  const [top, ...rest] = shown;
  if (!top) return null;
  return (
    <div className="wn-veil" onMouseDown={(e) => { if (e.target === e.currentTarget) close(); }}>
      <div className="wn" role="dialog" aria-modal="true" aria-labelledby="wn-title" tabIndex={-1} ref={box}>
        <header className="wn-head">
          <div><span className="wn-kicker">{history ? "Version history" : `What's new in ${top.version}`}</span>
            <h2 id="wn-title">{top.title}</h2></div>
          <button className="iconbtn" onClick={close} aria-label="Close"><Icon name="x" /></button>
        </header>
        <div className="wn-body">
          <ReleaseView r={top} go={go} first />
          {rest.length > 0 && <div className="wn-older">
            <h3>{history ? "Earlier versions" : "Also new since you last updated"}</h3>
            {rest.map((r) => <ReleaseView key={r.version} r={r} go={go} />)}
          </div>}
        </div>
        <footer className="wn-foot"><button className="btn pri" onClick={close}>Got it</button></footer>
      </div>
    </div>
  );
}

function ReleaseView({ r, go, first }: { r: Release; go: (where: string) => void; first?: boolean }) {
  if (!first) return (
    <details className="wn-rel">
      <summary><b>{r.version}</b> · {r.title}<span>{r.month}</span></summary>
      <ul>{r.highlights.map((h) => <li key={h.title}><b>{h.title}.</b> {h.text}</li>)}{(r.fixes ?? []).map((f) => <li key={f}>{f}</li>)}</ul>
    </details>);
  return <>
    <div className="wn-cards">{r.highlights.map((h) => (
      <article className={`wn-card ${h.image ? "pic" : ""}`} key={h.title}>
        {h.image && <img src={h.image} alt="" loading="lazy" />}
        <div><h3>{h.title}</h3><p>{h.text}</p>
          {h.open && <button className="linkbtn" onClick={() => go(h.open!)}>Show me →</button>}</div>
      </article>))}</div>
    {r.fixes?.length ? <div className="wn-fixes"><h3>Also improved</h3><ul>{r.fixes.map((f) => <li key={f}>{f}</li>)}</ul></div> : null}
  </>;
}
