import { useEffect, useRef, useState } from "react";
import { api, fmtTime, inApp, onMeeting, onSegment, type LiveSegment, type Levels, type MeetingState, type Settings } from "../api";
import { Icon } from "../icons";
import { NEARBY } from "./Settings";

const SOURCES: [Settings["meetingAudio"], string][] = [["both", "My microphone and the meeting's audio"], ["micOnly", "My microphone only (in-person meetings)"], ["systemOnly", "The meeting's audio only (a talk or webinar)"]];

function Meter({ label, on, level }: { label: string; on: boolean; level: number }) {
  return <div className="meter"><span>{label}</span>{on
    ? <span className="mbars" aria-hidden="true">{Array.from({ length: 12 }, (_, i) => <i key={i} className={i / 12 < level ? "on" : ""} />)}</span>
    : <span className="pill">Not recording</span>}</div>;
}

export default function Meeting({ settings, save, openNote }: { settings: Settings | null; save: (s: Settings) => void; openNote: (id: string) => void }) {
  const [title, setTitle] = useState("");
  const [agree, setAgree] = useState(false);
  const [status, setStatus] = useState<MeetingState | null>(null);
  const [lines, setLines] = useState<LiveSegment[]>([]);
  const [levels, setLevels] = useState<Levels | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [speakerModel, setSpeakerModel] = useState(true);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!inApp) return;
    api.hasSpeakerModel().then(setSpeakerModel);
    api.meetingLevels().then((l) => { if (l) { setLevels(l); setStatus((s) => s ?? { state: l.paused ? "paused" : "recording", mic: true, system: true }); } });
    const a = onMeeting((s) => { setStatus(s); if (s.state === "error") setProblem(s.message ?? "Something went wrong."); });
    const b = onSegment((seg) => setLines((x) => [...x, seg].sort((p, q) => p.startMs - q.startMs)));
    return () => { a.then((f) => f()); b.then((f) => f()); };
  }, []);
  const live = status?.state === "recording" || status?.state === "paused";
  useEffect(() => {
    if (!live) return;
    const t = setInterval(() => api.meetingLevels().then((l) => l && setLevels(l)), 120);
    return () => clearInterval(t);
  }, [live]);
  useEffect(() => { end.current?.scrollIntoView({ block: "nearest" }); }, [lines.length]);

  const start = async () => {
    setProblem(null); setLines([]); setLevels(null);
    try { await api.startMeeting(title, agree); } catch (e) { setProblem(String(e)); }
  };
  const paused = levels?.paused ?? status?.state === "paused";

  // Finished: point to the note.
  if (status?.state === "saved") return (
    <div className="wrap">
      <h1>Saved to your Library</h1>
      <p className="lede">{title || "Your meeting"} is written up{lines.length ? `, ${lines.length} passages` : ""}. Rename speakers, play it back or export it from the note.</p>
      <div className="row" style={{ gap: 10, marginTop: 18 }}>
        <button className="btn pri" onClick={() => status.noteId && openNote(status.noteId)}>Open the meeting</button>
        <button className="btn" onClick={() => { setStatus(null); setLines([]); setAgree(false); setTitle(""); }}>Record another</button>
      </div>
    </div>);

  if (live || status?.state === "finishing") return (
    <div className="wrap">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <span className="live">{status?.state === "finishing" ? <>Finishing</> : paused ? <>Paused</> : <><i />Recording</>}</span>
          <h1 style={{ marginTop: 6 }}>{title || "Meeting"}</h1>
        </div>
        <div className="big" aria-live="off">{fmtTime(levels?.elapsedMs ?? 0)}</div>
      </div>
      <div className="meters">
        <Meter label="You" on={!!status?.mic} level={levels?.mic ?? 0} />
        <Meter label="Meeting audio" on={!!status?.system} level={levels?.system ?? 0} />
      </div>
      {status?.systemProblem && <div className="banner">Only your microphone is being recorded. {status.systemProblem}</div>}
      {status?.message && status.state !== "finishing" && <div className="banner">{status.message}</div>}
      <section className="card livetx">
        {lines.length === 0 && <p className="note" style={{ marginTop: 0 }}>The transcript appears here every few seconds, after each pause in the conversation.</p>}
        <div className="tx">{lines.map((l, i) => (
          <div className="ln" key={i}><time>{fmtTime(l.startMs)}</time><div><b className={l.track === "mic" ? "you" : "them"}>{l.track === "mic" ? "You" : "Meeting"}</b><p>{l.text}</p></div></div>))}
          <div ref={end} /></div>
      </section>
      {status?.state === "finishing"
        ? <p className="note">{status.message ?? "Finishing…"} Keep Maatalu open until it's saved.</p>
        : <div className="row" style={{ justifyContent: "flex-end", gap: 10, marginTop: 14 }}>
            <button className="btn" onClick={() => api.pauseMeeting(!paused)}>{paused ? "Resume" : "Pause"}</button>
            <button className="btn pri" onClick={() => api.stopMeeting()}>Stop and save</button>
          </div>}
    </div>);

  return (
    <div className="wrap">
      <h1>Record a meeting</h1>
      <p className="lede">Your microphone and the other people's audio, written up as you talk, on this computer only.</p>
      <section className="card consent" role="group" aria-labelledby="ct">
        <span className="ico"><Icon name="dictate" /></span>
        <h2 id="ct">Before you record</h2>
        <p>Recording people can need their permission, and the rules differ by place. Please make sure everyone in this meeting knows it's being recorded and agrees.</p>
        <label className="chk"><input type="checkbox" checked={agree} onChange={(e) => setAgree(e.target.checked)} /><span>Everyone here knows and agrees</span></label>
      </section>
      <section className="card" style={{ marginTop: 14 }}>
        <label className="field"><span>Name</span><input className="tin" style={{ maxWidth: "none", width: "100%" }} placeholder="Weekly product sync" value={title} onChange={(e) => setTitle(e.target.value)} /></label>
        {settings && <>
          <label className="field"><span>Record</span>
            <select value={settings.meetingAudio} onChange={(e) => save({ ...settings, meetingAudio: e.target.value as Settings["meetingAudio"] })}>
              {SOURCES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></label>
          {settings.meetingAudio === "both" && <label className="field"><span>Voices near you</span>
            <select value={settings.nearbyVoices} onChange={(e) => save({ ...settings, nearbyVoices: e.target.value as Settings["nearbyVoices"] })}>
              {NEARBY.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></label>}
          <label className="chk"><input type="checkbox" checked={settings.keepMeetingAudio} onChange={(e) => save({ ...settings, keepMeetingAudio: e.target.checked })} /><span>Keep the recording so I can play it back (off keeps the transcript only)</span></label>
          <label className="chk"><input type="checkbox" checked={settings.labelSpeakers} onChange={(e) => save({ ...settings, labelSpeakers: e.target.checked })} /><span>Tell the other speakers apart{!speakerModel && " (download Streaming Sortformer or Nemotron 3 Diarization under Models → Speaker labels)"}</span></label>
        </>}
        <p className="note">Transcribed with your meeting model{settings ? ` (${settings.meetingModel})` : ""}, or your dictation model if that's the one downloaded. Only moments with speech are transcribed, so silence and room noise don't turn into words. Headphones give the cleanest transcript; without them, Maatalu removes the echo of the call from your microphone.</p>
      </section>
      {problem && <div className="banner">{problem}</div>}
      <div className="row" style={{ justifyContent: "flex-end", marginTop: 14 }}>
        <button className="btn pri" disabled={!agree || !inApp} onClick={start}><Icon name="dictate" />Start recording</button>
      </div>
    </div>);
}
