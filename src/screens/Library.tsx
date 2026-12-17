import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, fmtTime, inApp, noteText, onImport, onSummary, type AiStatus, type Attachment, type ImportProgress, type Item, type Note, type NoteSource, type Settings, type Summary, type SummaryProgress } from "../api";
import { Icon } from "../icons";

const KIND: Record<NoteSource, string> = { dictation: "Dictation", importedAudio: "Transcribed file", importedText: "Imported notes", meeting: "Meeting" };
const AUDIO = ["mp3", "m4a", "wav", "aac", "flac", "ogg", "aiff", "aif", "mp4", "mov", "caf"];
const TEXT = ["txt", "md", "srt", "vtt"];

function toSrt(n: Note) {
  const t = (ms: number) => { const d = new Date(ms); return `${String(Math.floor(ms / 3600000)).padStart(2, "0")}:${String(d.getUTCMinutes()).padStart(2, "0")}:${String(d.getUTCSeconds()).padStart(2, "0")},${String(d.getUTCMilliseconds()).padStart(3, "0")}`; };
  return n.segments.map((s, i) => `${i + 1}\n${t(s.startMs)} --> ${t(s.endMs)}\n${s.speaker ? `${s.speaker}: ` : ""}${s.text}\n`).join("\n");
}
function toMarkdown(n: Note) {
  const when = new Date(n.created * 1000).toLocaleString();
  const body = n.segments.map((s) => (s.endMs ? `**${fmtTime(s.startMs)}** ` : "") + (s.speaker ? `**${s.speaker}:** ` : "") + s.text).join("\n\n");
  const mine = n.myNotes?.trim() ? `## Your notes\n\n${n.myNotes.trim()}\n\n` : "";
  const files = n.attachments?.length ? `## Files\n\n${n.attachments.map((a) => `- ${a.name}`).join("\n")}\n\n` : "";
  return `# ${n.title}\n\n_${KIND[n.source]} · ${when}${n.model ? ` · ${n.model}` : ""}_\n\n${n.summary ? summaryMarkdown(n.summary) : ""}${mine}${files}${n.summary || mine || files ? "## Transcript\n\n" : ""}${body}\n`;
}
function summaryMarkdown(s: Summary) {
  const at = (i: Item) => (i.atMs != null ? ` (${fmtTime(i.atMs)})` : "");
  const list = (t: string, items: Item[]) => (items.length ? `### ${t}\n\n${items.map((i) => `- ${i.text}${i.owner ? ` — ${i.owner}` : ""}${at(i)}`).join("\n")}\n\n` : "");
  return `## Summary\n\n${s.overview}\n\n${list("Key points", s.points)}${list("Decisions", s.decisions)}${list("Action items", s.actions)}_Summary by ${s.engine}._\n\n## Transcript\n\n`;
}

const size = (b: number) => b < 1024 ? `${b} B` : b < 1048576 ? `${Math.round(b / 1024)} KB` : `${(b / 1048576).toFixed(1)} MB`;

/** The person's own notes and the files they added to a note. Both feed summaries and Ask. */
function NotesFiles({ note, changed, fail }: { note: Note; changed: (n: Note) => void; fail: (e: string) => void }) {
  const [text, setText] = useState(note.myNotes ?? "");
  const [editing, setEditing] = useState(false);
  const [saved, setSaved] = useState<"idle" | "saving" | "saved">("idle");
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => { setText(note.myNotes ?? ""); setEditing(false); setSaved("idle"); }, [note.id]);
  const persist = async (t: string) => {
    if (t === (note.myNotes ?? "")) return;
    setSaved("saving");
    try { changed(await api.setNotes(note.id, t)); setSaved("saved"); } catch (e) { fail(String(e)); setSaved("idle"); }
  };
  const type = (t: string) => { setText(t); window.clearTimeout(timer.current); timer.current = window.setTimeout(() => persist(t), 800); };
  const add = async () => {
    const picked = await open({ multiple: true, title: `Add files to "${note.title}"` });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (paths.length) try { changed(await api.addFiles(note.id, paths)); } catch (e) { fail(String(e)); }
  };
  const drop = async (a: Attachment) => {
    if (!confirm(`Remove "${a.name}" from this note? Maatalu's copy is deleted; the original file is untouched.`)) return;
    try { changed(await api.removeFile(note.id, a.file)); } catch (e) { fail(String(e)); }
  };
  const files = note.attachments ?? [];
  const hasNotes = !!(note.myNotes ?? "").trim() || editing;
  if (!hasNotes && !files.length) return (
    <div className="nfempty">
      <span><b><Icon name="pen" />Your notes and files</b><span>Add what you wrote down, an agenda or slides. Summaries and Ask use them too.</span></span>
      <span className="nfbtns"><button className="btn" onClick={() => setEditing(true)} disabled={!inApp}><Icon name="pen" />Write notes</button>
        <button className="btn" onClick={add} disabled={!inApp}><Icon name="clip" />Add files</button></span>
    </div>);
  return (
    <section className="nf" aria-label="Your notes and files">
      <div className="nfhead"><h3><Icon name="pen" />Your notes</h3>
        <span className="nfstate" aria-live="polite">{saved === "saving" ? "Saving…" : saved === "saved" ? "Saved" : ""}</span></div>
      <textarea className="nfnotes" value={text} placeholder="What you want to remember: decisions, follow-ups, context the recording missed." autoFocus={editing && !text}
        onChange={(e) => type(e.target.value)} onBlur={() => { window.clearTimeout(timer.current); persist(text); }} rows={Math.min(14, Math.max(3, text.split("\n").length + 1))} />
      <div className="nfhead" style={{ marginTop: 14 }}><h3><Icon name="clip" />Files</h3>
        <button className="btn" onClick={add} disabled={!inApp}>Add files</button></div>
      {files.length ? <ul className="nffiles">{files.map((a) => (
        <li key={a.file}>
          <button className="nffile" onClick={() => api.openFile(note.id, a.file).catch((e) => fail(String(e)))} title="Open">
            <Icon name="file" /><span><b>{a.name}</b><span>{size(a.bytes)}{a.text ? " · searchable" : " · kept, not read"}</span></span>
          </button>
          <button className="iconbtn" onClick={() => drop(a)} aria-label={`Remove ${a.name}`}><Icon name="x" /></button>
        </li>))}</ul>
        : <p className="note" style={{ margin: "4px 0 0" }}>Text, Markdown, CSV and subtitle files are read for summaries and Ask. Others, like PDFs and slides, are kept with the note.</p>}
    </section>);
}

function SummaryCard({ s, jump, again, remove, busy }: { s: Summary; jump: (ms: number) => void; again: () => void; remove: () => void; busy: boolean }) {
  const row = (i: Item, k: number) => (
    <li key={k}>
      <span>{i.text}{i.owner && <span className="pill owner">{i.owner}</span>}</span>
      {i.atMs != null && <button className="tsbtn" onClick={() => jump(i.atMs!)} title="Go to this moment">{fmtTime(i.atMs)}</button>}
    </li>);
  const sect = (t: string, items: Item[]) => items.length > 0 && <section><h4>{t}</h4><ul>{items.map(row)}</ul></section>;
  return (
    <section className="summary" aria-label="Summary">
      <div className="sumhead"><h3><Icon name="spark" />Summary</h3>
        <div className="tools"><button className="btn sm" onClick={again} disabled={busy}>Summarize again</button><button className="btn sm ghost" onClick={remove}>Remove</button></div></div>
      <p className="overview">{s.overview}</p>
      <div className="sumgrid">{sect("Key points", s.points)}{sect("Decisions", s.decisions)}{sect("Action items", s.actions)}</div>
      <p className="note" style={{ marginTop: 10 }}>Written by {s.engine} on {new Date(s.created * 1000).toLocaleDateString()}. Check important details against the transcript.</p>
    </section>
  );
}

export default function Library({ settings, focus, askAbout, goSettings }: {
  settings: Settings | null; focus?: { id: string; at?: number; n: number } | null;
  askAbout: (id: string) => void; goSettings: () => void;
}) {
  const [all, setAll] = useState<Note[]>([]);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<string | null>(null);
  const [imports, setImports] = useState<Record<string, ImportProgress>>({});
  const [copied, setCopied] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [audioSrc, setAudioSrc] = useState<string | null>(null);
  const [playing, setPlaying] = useState<number>(-1);
  const player = useRef<HTMLAudioElement>(null);
  const [ai, setAi] = useState<AiStatus | null>(null);
  const [summ, setSumm] = useState<SummaryProgress | null>(null);
  const [summErr, setSummErr] = useState<string | null>(null);
  const [lit, setLit] = useState(-1);
  const pendingJump = useRef<number | null>(null);

  const reload = () => inApp && api.libraryList().then((n) => { setAll(n); setSel((s) => s ?? n[0]?.id ?? null); });
  useEffect(() => { reload(); }, []);
  useEffect(() => { if (focus) { setSel(focus.id); pendingJump.current = focus.at ?? null; reload(); } }, [focus?.n]);
  useEffect(() => { if (inApp) api.aiStatus().then(setAi).catch(() => {}); }, [settings?.summaryEngine]);
  useEffect(() => {
    if (!inApp) return;
    const un = onSummary((p) => setSumm(p));
    return () => { un.then((f) => f()); };
  }, []);
  useEffect(() => {
    if (!inApp) return;
    const un = onImport((p) => {
      setImports((x) => ({ ...x, [p.file]: p }));
      if (p.finished && p.noteId) { reload(); setSel(p.noteId); }
    });
    return () => { un.then((f) => f()); };
  }, []);

  const shown = useMemo(() => {
    const t = q.trim().toLowerCase();
    return all.filter((n) => !t || n.title.toLowerCase().includes(t) || n.segments.some((s) => s.text.toLowerCase().includes(t)) || (n.myNotes ?? "").toLowerCase().includes(t) || (n.attachments ?? []).some((a) => a.name.toLowerCase().includes(t) || (a.text ?? "").toLowerCase().includes(t)));
  }, [all, q]);
  const note = all.find((n) => n.id === sel) ?? null;
  // A kept meeting recording, for playback.
  useEffect(() => {
    setAudioSrc(null); setPlaying(-1);
    if (!note?.audio || !inApp) return;
    api.recordingPath(note.audio).then((p) => setAudioSrc(convertFileSrc(p))).catch(() => setAudioSrc(null));
  }, [note?.id, note?.audio]);
  // Go to a moment: highlight and scroll to the line, and play from there when there's a recording.
  const jump = (ms: number) => {
    if (!note) return;
    let i = note.segments.findIndex((s) => s.startMs <= ms && ms < Math.max(s.endMs, s.startMs + 1));
    if (i < 0) i = Math.max(0, note.segments.findIndex((s) => s.startMs >= ms));
    setLit(i);
    document.getElementById(`seg-${i}`)?.scrollIntoView({ behavior: "smooth", block: "center" });
    const a = player.current;
    if (a && audioSrc) { a.currentTime = ms / 1000; a.play().catch(() => {}); }
    setTimeout(() => setLit(-1), 2500);
  };
  useEffect(() => {
    if (note && pendingJump.current != null) { const ms = pendingJump.current; pendingJump.current = null; setTimeout(() => jump(ms), 60); }
  }, [note?.id, all]);
  const summarize = async () => {
    if (!note) return;
    setSummErr(null); setSumm({ id: note.id, step: 0, steps: 1 });
    try { const n = await api.summarizeNote(note.id); setAll((x) => x.map((y) => (y.id === n.id ? n : y))); }
    catch (e) { setSummErr(String(e)); }
    setSumm(null);
  };
  const removeSummary = async () => { if (note) { await api.clearSummary(note.id); reload(); } };
  const seek = (i: number) => {
    const a = player.current; const s = note?.segments[i];
    if (!a || !s) return;
    a.currentTime = s.startMs / 1000; a.play(); setPlaying(i);
  };
  const onTime = () => {
    const a = player.current; if (!a || !note) return;
    const ms = a.currentTime * 1000;
    setPlaying(note.segments.findIndex((s) => ms >= s.startMs && ms < Math.max(s.endMs, s.startMs + 1)));
  };
  const speakers = note ? [...new Set(note.segments.map((s) => s.speaker).filter(Boolean))] as string[] : [];
  const renameSpeaker = async (from: string) => {
    if (!note) return;
    const to = prompt(`Who is "${from}"? This renames them everywhere in this note.`, from === "Speaker ?" ? "" : from);
    if (to && to.trim() && to.trim() !== from) { await api.renameSpeaker(note.id, from, to.trim()); reload(); }
  };

  const doImport = async () => {
    setProblem(null);
    const picked = await open({ multiple: true, title: "Import into Maatalu", filters: [{ name: "Audio, video and transcripts", extensions: [...AUDIO, ...TEXT] }] });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!paths.length) return;
    try { await api.importFiles(paths); } catch (e) { setProblem(String(e)); }
  };
  const doExport = async (n: Note, kind: "md" | "txt" | "srt") => {
    const path = await save({ defaultPath: `${n.title.replace(/[\\/:*?"<>|]/g, "-")}.${kind}`, filters: [{ name: kind.toUpperCase(), extensions: [kind] }] });
    if (!path) return;
    const body = kind === "md" ? toMarkdown(n) : kind === "srt" ? toSrt(n) : noteText(n);
    try { await api.writeTextFile(path, body); } catch (e) { setProblem(String(e)); }
  };
  const copy = async (n: Note) => { await navigator.clipboard.writeText(noteText(n)); setCopied(true); setTimeout(() => setCopied(false), 1500); };
  const remove = async (n: Note) => {
    if (!confirm(`Delete "${n.title}"? This can't be undone.`)) return;
    await api.libraryDelete(n.id); setSel(null); reload();
  };
  const rename = async (n: Note) => {
    const t = prompt("Rename this note", n.title);
    if (t && t.trim()) { await api.libraryRename(n.id, t); reload(); }
  };

  const active = Object.values(imports).filter((p) => !p.finished || p.error);
  const silentMeeting = !!note && note.segments.length === 0;
  return (
    <div className="libpage">
      <header className="libhead">
        <div><h1>Library</h1><p className="lede">Every meeting, dictation and import, on this computer only.</p></div>
        <label className="msearch"><Icon name="search" /><input placeholder="Search every note" value={q} onChange={(e) => setQ(e.target.value)} /></label>
        <button className="btn pri" onClick={doImport} disabled={!inApp} title={`Audio or video is transcribed with your meeting model${settings ? ` (${settings.meetingModel})` : ""}. Transcripts and notes (TXT, Markdown, SRT, VTT) come in as text.`}><Icon name="download" />Import</button>
      </header>
      {problem && <div className="banner" style={{ margin: "0 0 10px" }}>{problem}</div>}
      {active.length > 0 && <div className="imports">{active.map((p) => (
        <div key={p.file} className={`imp ${p.error ? "err" : ""}`}>
          <span><b>{p.file}</b><br /><span>{p.error ?? (p.done > 0 ? `Transcribing… ${Math.round(p.done * 100)}%` : "Reading the file…")}</span></span>
          {p.error ? <button className="btn" onClick={() => setImports(({ [p.file]: _, ...rest }) => rest)}>Dismiss</button> : <div className="bar"><i style={{ width: `${Math.round(p.done * 100)}%` }} /></div>}
        </div>))}</div>}
      <div className="libsplit">
        <div className="liblist" role="list">
          {shown.map((n) => (
            <div className="item" role="listitem button" key={n.id} tabIndex={0} aria-current={n.id === sel} onClick={() => setSel(n.id)} onKeyDown={(e) => e.key === "Enter" && setSel(n.id)}>
              <span className="ico"><Icon name={n.source === "dictation" ? "dictate" : n.source === "meeting" ? "meeting" : "library"} /></span>
              <span><b>{n.title}</b><span>{KIND[n.source]}{n.durationMs ? ` · ${fmtTime(n.durationMs)}` : ""}</span></span>
              <span className="meta">{new Date(n.created * 1000).toLocaleDateString()}</span>
            </div>))}
          {!shown.length && <p className="empty">{all.length ? "Nothing matches." : "Nothing here yet. Dictate, record a meeting, or import a recording or transcript."}</p>}
        </div>
        <article className="note-view">
          {note ? <>
            <div className="nvhead">
              <div style={{ minWidth: 0 }}>
                <h2 title="Rename" onClick={() => rename(note)}>{note.title}</h2>
                <p className="meta">{KIND[note.source]} · {new Date(note.created * 1000).toLocaleString()}{note.durationMs ? ` · ${fmtTime(note.durationMs)}` : ""}{note.model ? ` · ${note.model}` : ""}{note.fileName ? ` · ${note.fileName}` : ""}</p>
              </div>
              <div className="tools">
                <button className="btn" onClick={() => copy(note)} disabled={silentMeeting}>{copied ? "Copied" : "Copy"}</button>
                <details className="menu">
                  <summary className="btn">Export ▾</summary>
                  <div className="menulist">
                    <button onClick={() => doExport(note, "md")}>Markdown</button>
                    <button onClick={() => doExport(note, "txt")}>Plain text</button>
                    {note.segments.some((s) => s.endMs > 0) && <button onClick={() => doExport(note, "srt")}>Subtitles (SRT)</button>}
                    <button onClick={() => api.printPage().catch((e) => setProblem(String(e)))}>PDF (print dialog)</button>
                  </div>
                </details>
                <button className="btn" onClick={() => askAbout(note.id)} disabled={silentMeeting}><Icon name="ask" />Ask</button>
                <button className="btn" onClick={() => rename(note)}>Rename</button>
                <button className="btn ghost" onClick={() => remove(note)} aria-label="Delete this note">Delete</button>
              </div>
            </div>
            {audioSrc && <audio ref={player} className="audio" controls src={audioSrc} onTimeUpdate={onTime} />}
            {speakers.length > 0 && <div className="chips" aria-label="Speakers">{speakers.map((sp) => <button key={sp} className="chip" onClick={() => renameSpeaker(sp)} title="Rename everywhere in this note">{sp}</button>)}<span className="note" style={{ margin: 0 }}>Click a name to rename</span></div>}
            {!silentMeeting && (note.summary
              ? <SummaryCard s={note.summary} jump={jump} again={summarize} remove={removeSummary} busy={summ?.id === note.id} />
              : <div className="sumcta">
                  <div><b><Icon name="spark" />Summary and action items</b>
                    <span>{summ?.id === note.id ? (summ.steps > 1 ? (summ.step < summ.steps - 1 ? `Summarizing part ${summ.step + 1} of ${summ.steps - 1}…` : "Putting the parts together…") : "Summarizing…")
                      : ai ? ai.detail : "Summaries need an AI engine."}</span></div>
                  {ai && !ai.ready ? <button className="btn" onClick={goSettings}>Set up</button>
                    : <button className="btn pri" onClick={summarize} disabled={!inApp || summ?.id === note.id}>{summ?.id === note.id ? "Working…" : "Summarize"}</button>}
                </div>)}
            {summErr && <div className="banner" style={{ marginTop: 8 }}>{summErr}</div>}
            <NotesFiles note={note} changed={(n) => setAll((x) => x.map((y) => (y.id === n.id ? n : y)))} fail={setProblem} />
            {note.segments.length > 0 && (note.summary || note.myNotes || note.attachments?.length) ? <h3 className="trh">Transcript</h3> : null}
            {silentMeeting && <div className="emptynote">
              <b>Nothing was transcribed.</b>
              <p>The recording was silent, which usually means Maatalu wasn't allowed to use the microphone. Check System Settings → Privacy & Security → Microphone (and Screen & System Audio Recording for the meeting's audio), then record again.</p>
            </div>}
            <div className="segs">{note.segments.map((s, i) => (
              <div className={`seg ${i === playing || i === lit ? "playing" : ""}`} key={i} id={`seg-${i}`}>
                <span className="ts">{s.endMs > 0 && note.source !== "dictation"
                  ? (audioSrc ? <button className="linkbtn" onClick={() => seek(i)} title="Play from here">{fmtTime(s.startMs)}</button> : fmtTime(s.startMs)) : ""}</span>
                <p>{s.speaker && <span className="spk" role="button" tabIndex={0} onClick={() => renameSpeaker(s.speaker!)} onKeyDown={(e) => e.key === "Enter" && renameSpeaker(s.speaker!)}>{s.speaker}</span>}{s.text}</p>
              </div>))}</div>
          </> : <p className="empty">Pick a note on the left to read it.</p>}
        </article>
      </div>
    </div>
  );
}
