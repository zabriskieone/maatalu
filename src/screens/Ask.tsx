import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, fmtTime, inApp, type AiStatus, type Answer, type Note, type Passage } from "../api";
import { Icon } from "../icons";

const SUGGEST_ALL = ["What did we decide about the launch?", "Who said they'd follow up, and on what?", "What did people say about the budget?"];
const SUGGEST_ONE = ["What were the main points?", "What did we decide?", "What are the action items, and who owns them?"];

/** Answer text with **bold** and [n] marks turned into source buttons. */
function AnswerText({ text, onCite }: { text: string; onCite: (n: number) => void }) {
  const out: ReactNode[] = [];
  const re = /\[(\d+(?:\s*,\s*\d+)*)\]|\*\*(.+?)\*\*/g;
  let last = 0, m: RegExpExecArray | null, k = 0;
  while ((m = re.exec(text))) {
    if (m.index > last) out.push(text.slice(last, m.index));
    if (m[1]) m[1].split(",").map((s) => Number(s.trim())).forEach((n) =>
      out.push(<button key={k++} className="cite" onClick={() => onCite(n)} title={`Source ${n}`}>{n}</button>));
    else out.push(<b key={k++}>{m[2]}</b>);
    last = m.index + m[0].length;
  }
  out.push(text.slice(last));
  return <p className="answer">{out}</p>;
}

function Source({ p, n, open }: { p: Passage; n?: number; open: (id: string, at?: number) => void }) {
  return (
    <button className="src" id={n ? `src-${n}` : undefined} onClick={() => open(p.noteId, p.timed && !p.label ? p.startMs : undefined)}>
      <span className="srchead">{n && <span className="cite">{n}</span>}<b>{p.noteTitle}</b>
        <span>{new Date(p.created * 1000).toLocaleDateString()}{p.label ? ` · ${p.label}` : p.timed ? ` · ${fmtTime(p.startMs)}` : ""}</span></span>
      <span className="srctext">{p.text.length > 420 ? `${p.text.slice(0, 420)}…` : p.text}</span>
    </button>
  );
}

export default function Ask({ scope, setScope, openNote, goSettings }: {
  scope: string | null; setScope: (id: string | null) => void;
  openNote: (id: string, at?: number) => void; goSettings: () => void;
}) {
  const [notes, setNotes] = useState<Note[]>([]);
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState(false);
  const [answers, setAnswers] = useState<Answer[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const input = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (!inApp) return;
    api.libraryList().then(setNotes).catch(() => {});
    api.aiStatus().then(setStatus).catch(() => {});
  }, []);
  useEffect(() => { input.current?.focus(); }, [scope]);

  const ask = async (question = q) => {
    if (!question.trim() || busy) return;
    setBusy(true); setProblem(null);
    try {
      const a = await api.askLibrary(question, scope);
      setAnswers((x) => [a, ...x]); setQ("");
    } catch (e) { setProblem(String(e)); }
    setBusy(false);
  };
  const note = notes.find((n) => n.id === scope);

  return (
    <div className="wrap askwrap">
      <header className="askhead">
        <div>
          <h1>Ask</h1>
          <p className="lede">Ask about your meetings, dictations and notes. Every answer points to the moment it came from.</p>
        </div>
        {status && (status.ready
          ? <span className={`pill ${status.cloud ? "" : "go"}`} title={status.detail}><Icon name={status.cloud ? "cloud" : "lock"} />{status.cloud ? "Uses your cloud AI" : "On this computer"}</span>
          : <button className="btn" onClick={goSettings}>Set up an AI engine</button>)}
      </header>

      {status && !status.ready && <div className="banner soft">{status.detail} Without an engine, Ask shows the moments that best match your question.</div>}
      {status?.ready && status.cloud && <p className="note" style={{ marginTop: 10 }}>{status.detail}</p>}

      <div className="askbox card">
        <div className="askscope">
          <label htmlFor="scope">Ask about</label>
          <select id="scope" value={scope ?? ""} onChange={(e) => setScope(e.target.value || null)}>
            <option value="">Everything in the Library ({notes.length})</option>
            {notes.map((n) => <option key={n.id} value={n.id}>{n.title} · {new Date(n.created * 1000).toLocaleDateString()}</option>)}
          </select>
        </div>
        <textarea ref={input} rows={2} value={q} placeholder={note ? `Ask about “${note.title}”…` : "What did we decide about…"}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); ask(); } }} aria-label="Your question" />
        <div className="askfoot">
          <div className="chips" style={{ margin: 0 }}>
            {(scope ? SUGGEST_ONE : SUGGEST_ALL).map((s) => <button key={s} className="chip" onClick={() => ask(s)} disabled={busy || !inApp}>{s}</button>)}
          </div>
          <button className="btn pri" onClick={() => ask()} disabled={busy || !q.trim() || !inApp}>{busy ? "Thinking…" : "Ask"}</button>
        </div>
      </div>
      {problem && <div className="banner">{problem}</div>}
      {busy && <div className="answercard card thinking"><div className="wave" aria-hidden="true"><i /><i /><i /><i /><i /></div>Reading your notes…</div>}

      {answers.map((a, i) => {
        const cited = a.cited.map((n) => ({ n, p: a.passages[n - 1] })).filter((x) => x.p);
        const jump = (n: number) => document.getElementById(`a${i}-src-${n}`)?.scrollIntoView({ behavior: "smooth", block: "nearest" });
        return (
          <article className="answercard card" key={answers.length - i}>
            <p className="askq">{a.question}</p>
            {a.answer ? <>
              <AnswerText text={a.answer} onCite={jump} />
              {cited.length > 0 ? <>
                <h3 className="srch">Sources</h3>
                <div className="srcs">{cited.map(({ n, p }) => <div key={n} id={`a${i}-src-${n}`}><Source p={p} n={n} open={openNote} /></div>)}</div>
              </> : a.passages.length > 0 && <details className="srcmore">
                <summary className="srch">Written from {a.passages.length} {a.passages.length === 1 ? "moment" : "moments"}</summary>
                <div className="srcs">{a.passages.map((p, j) => <Source key={j} p={p} open={openNote} />)}</div>
              </details>}
              <p className="note">Answered by {a.engine}{a.byMeaning ? ", from moments matched by meaning and by words" : ""}. Check important details against the transcript.</p>
            </> : <>
              {a.problem && <p className="answer muted">{a.problem}</p>}
              {a.passages.length > 0 && <>
                <h3 className="srch">Best matching moments{a.byMeaning ? " (by meaning and words)" : ""}</h3>
                <div className="srcs">{a.passages.map((p, j) => <Source key={j} p={p} open={openNote} />)}</div>
              </>}
            </>}
          </article>
        );
      })}
      {!answers.length && !busy && notes.length === 0 && inApp && <p className="empty">Your Library is empty. Record a meeting, dictate, or import a recording, then ask about it here.</p>}
    </div>
  );
}
