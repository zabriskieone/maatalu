import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, fmtTime, inApp, noteText, onImport, type ImportProgress, type Note, type NoteSource, type Settings } from "../api";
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
  return `# ${n.title}\n\n_${KIND[n.source]} · ${when}${n.model ? ` · ${n.model}` : ""}_\n\n${body}\n`;
}

export default function Library({ settings, focus }: { settings: Settings | null; focus?: string | null }) {
  const [all, setAll] = useState<Note[]>([]);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<string | null>(null);
  const [imports, setImports] = useState<Record<string, ImportProgress>>({});
  const [copied, setCopied] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [audioSrc, setAudioSrc] = useState<string | null>(null);
  const [playing, setPlaying] = useState<number>(-1);
  const player = useRef<HTMLAudioElement>(null);

  const reload = () => inApp && api.libraryList().then((n) => { setAll(n); setSel((s) => s ?? n[0]?.id ?? null); });
  useEffect(() => { reload(); }, []);
  useEffect(() => { if (focus) { setSel(focus); reload(); } }, [focus]);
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
    return all.filter((n) => !t || n.title.toLowerCase().includes(t) || n.segments.some((s) => s.text.toLowerCase().includes(t)));
  }, [all, q]);
  const note = all.find((n) => n.id === sel) ?? null;
  // A kept meeting recording, for playback.
  useEffect(() => {
    setAudioSrc(null); setPlaying(-1);
    if (!note?.audio || !inApp) return;
    api.recordingPath(note.audio).then((p) => setAudioSrc(convertFileSrc(p))).catch(() => setAudioSrc(null));
  }, [note?.id, note?.audio]);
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
                <button className="btn" onClick={() => rename(note)}>Rename</button>
                <button className="btn ghost" onClick={() => remove(note)} aria-label="Delete this note">Delete</button>
              </div>
            </div>
            {audioSrc && <audio ref={player} className="audio" controls src={audioSrc} onTimeUpdate={onTime} />}
            {speakers.length > 0 && <div className="chips" aria-label="Speakers">{speakers.map((sp) => <button key={sp} className="chip" onClick={() => renameSpeaker(sp)} title="Rename everywhere in this note">{sp}</button>)}<span className="note" style={{ margin: 0 }}>Click a name to rename</span></div>}
            {silentMeeting && <div className="emptynote">
              <b>Nothing was transcribed.</b>
              <p>The recording was silent, which usually means Maatalu wasn't allowed to use the microphone. Check System Settings → Privacy & Security → Microphone (and Screen & System Audio Recording for the meeting's audio), then record again.</p>
            </div>}
            <div className="segs">{note.segments.map((s, i) => (
              <div className={`seg ${i === playing ? "playing" : ""}`} key={i}>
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
