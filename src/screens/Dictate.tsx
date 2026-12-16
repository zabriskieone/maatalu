import { useEffect, useState } from "react";
import { api, inApp, onDictation, type Dictation, type DictationEvent, type Settings } from "../api";
import { Icon } from "../icons";

const wave = (n: number) => <span className="wave" aria-hidden="true">{Array.from({ length: n }, (_, i) => <i key={i} style={{ animationDelay: `${(i * 0.13) % 1}s` }} />)}</span>;

export default function Dictate({ settings, save }: { settings: Settings | null; save: (s: Settings) => void }) {
  const [keys, setKeys] = useState<string>("⌥ Space");
  const [status, setStatus] = useState<DictationEvent | null>(null);
  const [level, setLevel] = useState(0);
  const listening = status?.state === "listening";
  const [recent, setRecent] = useState<Dictation[]>([]);
  const [draft, setDraft] = useState("um so we should uh ship on the 14th , right ?");
  const [cleaned, setCleaned] = useState("");
  const [word, setWord] = useState("");

  useEffect(() => { if (settings && inApp) api.displayShortcut(settings.shortcut).then(setKeys); }, [settings?.shortcut]);
  useEffect(() => { if (inApp) { api.recentDictations(5).then(setRecent); api.preloadModel(); } }, []);
  useEffect(() => {
    if (!inApp) return;
    const un = onDictation((e) => {
      setStatus(e);
      if (e.state === "done" && e.text) api.recentDictations(5).then(setRecent);
    });
    return () => { un.then((f) => f()); };
  }, []);
  // The level meter, while listening.
  useEffect(() => {
    if (!listening || !inApp) { setLevel(0); return; }
    const t = setInterval(() => api.micLevel().then(setLevel), 80);
    return () => clearInterval(t);
  }, [listening]);
  useEffect(() => { if (inApp) api.cleanText(draft).then(setCleaned); }, [draft, settings?.cleanup]);

  const words = settings?.cleanup.customWords ?? [];
  const setWords = (w: string[]) => settings && save({ ...settings, cleanup: { ...settings.cleanup, customWords: w } });

  return (
    <div className="wrap">
      <h1>Hold a key. Speak. It's typed.</h1>
      <p className="lede">Works in any app. Your shortcut is {keys.split(" ").map((k, i) => <span key={i}><span className="kbd">{k}</span> </span>)}
        ({settings?.mode === "toggle" ? "tap to start, tap again to stop" : "hold while you speak, let go to paste"}).</p>
      <div className="stage" style={{ minHeight: 200 }}>
        <div className="menubar"><span className="mi on"><Icon name="dictate" /></span></div>
        <div className="doc" style={{ marginTop: 40 }}>
          <header><i /><i /><i /><span style={{ marginLeft: 8 }}>Shortcut test</span></header>
          <div className="body">{
            status?.state === "listening" ? "Listening…" :
            status?.state === "transcribing" ? "Writing it down…" :
            status?.state === "done" && status.text ? status.text :
            status?.state === "error" ? <span style={{ color: "var(--danger, #c0392b)" }}>{status.message}</span> :
            "Click into any app, then use your shortcut. Or try it here with the button below."}</div>
        </div>
        {listening && <div className="dpill" style={{ ["--lvl" as string]: level }}>{wave(9)}<span>{settings?.mode === "toggle" ? "Listening… tap your shortcut to finish" : "Listening… let go to paste"}</span></div>}
        {status?.state === "transcribing" && <div className="dpill"><span>Writing it down…</span></div>}
      </div>
      <div className="row" style={{ marginTop: 12, gap: 10, alignItems: "center" }}>
        <button className="btn pri" onClick={() => api.toggleDictation()}>{listening ? "Stop and transcribe" : "Try it: start listening"}</button>
        {status?.state === "done" && status.message && <span className="note">{status.message}</span>}
        {status?.state === "done" && !status.message && status.outcome && <span className="note">{status.outcome === "typed" ? "Typed" : "Pasted"}{status.app ? ` into ${status.app}` : ""}. It's also in your Library.</span>}
      </div>
      <div className="g2">
        <section className="card">
          <h2>Clean-up preview</h2>
          <p className="lede" style={{ fontSize: 14 }}>How Maatalu tidies what you say: filler words out, punctuation fixed, your words spelled your way.</p>
          <textarea className="try" aria-label="Text to clean" value={draft} onChange={(e) => setDraft(e.target.value)} />
          <p style={{ marginTop: 10 }}><b>Becomes:</b> {cleaned || "—"}</p>
        </section>
        <section className="card">
          <h2>Custom words</h2>
          <p className="lede" style={{ fontSize: 14 }}>Names and terms Maatalu should always spell your way.</p>
          <div className="sugg">
            {words.map((w) => <button key={w} onClick={() => setWords(words.filter((x) => x !== w))} title="Remove">{w} ×</button>)}
          </div>
          <form className="row" style={{ marginTop: 10 }} onSubmit={(e) => { e.preventDefault(); const w = word.trim(); if (w && !words.includes(w)) setWords([...words, w]); setWord(""); }}>
            <input className="tin" aria-label="New word" placeholder="Add a word" value={word} onChange={(e) => setWord(e.target.value)} />
            <button className="btn">Add</button>
          </form>
        </section>
      </div>
      <section className="card" style={{ marginTop: 18 }}>
        <h2>Recent dictations</h2>
        {recent.length ? <div className="list">{recent.map((d) => (
          <div className="item" key={d.id}><span className="ico"><Icon name="dictate" /></span><span><b>{d.app || "Dictation"}</b><span>{d.text}</span></span>
            <span className="meta">{new Date(d.at * 1000).toLocaleString()}</span></div>))}</div>
          : <p className="note">Your dictations will appear here.</p>}
      </section>
    </div>
  );
}
