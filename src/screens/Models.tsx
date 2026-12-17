import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, fmtSize, inApp, onProgress, type Accuracy, type AccuracySource, type CustomModel, type Kind, type ModelView, type Settings, type SystemInfo } from "../api";
import { Icon } from "../icons";

const KINDS: [Kind, string][] = [["speech", "Speech to text"], ["speakers", "Speaker labels"], ["helper", "Helpers"], ["summary", "Summaries on this computer"], ["cloud", "Cloud, with your key"]];
type Task = "meetings" | "english" | "otherLanguages";
const TASKS: [Task, string, string][] = [
  ["meetings", "Meetings", "AMI meeting recordings, cleaned"],
  ["english", "Everyday English", "Average of the leaderboard's English tests"],
  ["otherLanguages", "Other languages", "Average across its multilingual tests"],
];
const SORTS = [["rec", "Recommended"], ["accurate", "Most accurate in meetings"], ["small", "Smallest"]] as const;
/** Words right out of 100, from a word error rate. */
const right = (wer?: number | null) => (wer == null ? null : Math.max(0, Math.min(100, 100 - wer)));
const pct = (v: number) => `${Math.max(0, Math.min(100, ((v - 80) / 20) * 100))}%`;
const fmt = (v: number) => v.toFixed(1);

function Bars({ a, src }: { a: Accuracy | null | undefined; src: AccuracySource | null }) {
  if (!a) return <div className="acc none">No independent accuracy figure yet. The Open ASR Leaderboard hasn't measured this model.</div>;
  return (
    <div className="acc" aria-label="Accuracy">
      {TASKS.map(([k, l]) => {
        const v = right(a[k]);
        return (
          <div className="accrow" key={k}>
            <span className="acl">{l}</span>
            {v == null ? <span className="acn">Not measured</span>
              : <><span className="accbar" role="img" aria-label={`${fmt(v)} of 100 words right`}><i style={{ width: pct(v) }} /></span><span className="acv">{fmt(v)}</span></>}
          </div>
        );
      })}
      <div className="acsrc">Words right out of 100{a.measuredOnFullSize ? ", measured on the full-size model" : ""}. {src ? `Open ASR Leaderboard, read ${new Date(src.read + "T12:00:00").toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}` : "Open ASR Leaderboard"}</div>
    </div>
  );
}

function Chart({ models, settings, src, jump }: { models: ModelView[]; settings: Settings | null; src: AccuracySource | null; jump: (id: string) => void }) {
  const [task, setTask] = useState<Task>("meetings");
  const mine = new Set([settings?.dictationModel, settings?.meetingModel].filter(Boolean) as string[]);
  const ranked = models
    .filter((m) => m.kind === "speech" && right(m.accuracy?.[task]) != null && (!m.accuracy!.measuredOnFullSize || mine.has(m.id)))
    .map((m) => ({ m, v: right(m.accuracy![task])! }))
    .sort((x, y) => y.v - x.v);
  if (!ranked.length) return null;
  const rows: ({ kind: "row"; pos: number; m: ModelView; v: number } | { kind: "gap"; from: number; to: number })[] = [];
  let gap: number[] = [];
  const flush = () => { if (gap.length) rows.push({ kind: "gap", from: gap[0], to: gap[gap.length - 1] }); gap = []; };
  ranked.forEach(({ m, v }, i) => {
    if (i < 8 || mine.has(m.id)) { flush(); rows.push({ kind: "row", pos: i + 1, m, v }); } else gap.push(i + 1);
  });
  flush();
  const [, title, about] = TASKS.find(([k]) => k === task)!;
  return (
    <section className="card chart">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "flex-start", gap: 12 }}>
        <div><h2>{title}: words right out of 100</h2>
          <p className="note" style={{ margin: "2px 0 0" }}>{about}. Higher is better. Measured by the Open ASR Leaderboard on the original models; the copies Maatalu runs can score slightly differently on your Mac.</p></div>
        <div className="tabs small" role="group" aria-label="Task">
          {TASKS.map(([k, l]) => <button key={k} aria-pressed={task === k} onClick={() => setTask(k)}>{l}</button>)}
        </div>
      </div>
      <div className="axis" aria-hidden="true"><span className="ticks"><span>80</span><span>85</span><span>90</span><span>95</span><span>100</span></span></div>
      <div className="crows">
        {rows.map((r) => r.kind === "gap"
          ? <div className="cgap" key={`g${r.from}`}>{r.to - r.from + 1} more ({r.from === r.to ? r.from : `${r.from}–${r.to}`})</div>
          : <button className={`crow${mine.has(r.m.id) ? " mine" : ""}`} key={r.m.id} onClick={() => jump(r.m.id)} title="Show this model in the list">
              <span className="cpos">{r.pos}.</span><span className="cname">{r.m.name}
                {settings?.meetingModel === r.m.id && <span className="pill go">Your meeting model</span>}
                {settings?.dictationModel === r.m.id && <span className="pill go">Your dictation model</span>}
              </span>
              <span className="csize">{fmtSize(r.m.sizeBytes)}</span>
              <span className="accbar"><i style={{ width: pct(r.v) }} /></span>
              <span className="acv">{fmt(r.v)}</span>
            </button>)}
      </div>
      <p className="acsrc">Source: <button className="linkbtn" onClick={() => src && openUrl(src.url)}>{src?.source ?? "Open ASR Leaderboard"}</button>{src ? `, read ${new Date(src.read + "T12:00:00").toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" })}` : ""}. {ranked.length} models measured; the others haven't been tested there yet.</p>
    </section>
  );
}

const FILTERS = [["all", "All"], ["rec", "Recommended"], ["here", "Runs in 0.1"], ["en", "English only"], ["multi", "Many languages"], ["live", "Live"], ["small", "Under 500 MB"]] as const;

export default function Models({ info, settings, save }: { info: SystemInfo | null; settings: Settings | null; save: (s: Settings) => void }) {
  const [models, setModels] = useState<ModelView[]>([]);
  const [kind, setKind] = useState<Kind>("speech");
  const [filter, setFilter] = useState<(typeof FILTERS)[number][0]>("all");
  const [q, setQ] = useState("");
  const [progress, setProgress] = useState<Record<string, number>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [custom, setCustom] = useState<CustomModel[]>([]);
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [sort, setSort] = useState<(typeof SORTS)[number][0]>("rec");
  const [src, setSrc] = useState<AccuracySource | null>(null);
  const [flash, setFlash] = useState<string | null>(null);
  const load = () => { if (inApp) { api.listModels().then(setModels); api.customModels().then(setCustom); } };
  useEffect(() => { if (inApp) api.accuracySource().then(setSrc).catch(() => {}); }, []);
  const jump = (id: string) => {
    setFilter("all"); setQ("");
    setTimeout(() => { document.getElementById(`m-${id}`)?.scrollIntoView({ behavior: "smooth", block: "center" }); setFlash(id); setTimeout(() => setFlash(null), 1600); }, 60);
  };

  useEffect(() => { load(); }, []);
  useEffect(() => {
    if (!inApp) return;
    const un = onProgress((p) => {
      if (p.error) { setErrors((e) => ({ ...e, [p.id]: p.error! })); setProgress(({ [p.id]: _, ...rest }) => rest); return; }
      if (p.done) { setProgress(({ [p.id]: _, ...rest }) => rest); load(); return; }
      setProgress((x) => ({ ...x, [p.id]: p.total ? Math.round((p.received / p.total) * 100) : 0 }));
    });
    return () => { un.then((f) => f()); };
  }, []);

  const rec = new Set(info ? [info.recommendation.dictation, info.recommendation.meetings, info.recommendation.summaries] : []);
  const shown = useMemo(() => {
    const term = q.trim().toLowerCase();
    let L = models.filter((m) => m.kind === kind && (!term || `${m.name} ${m.family} ${m.description} ${m.languages.join(" ")}`.toLowerCase().includes(term)));
    const F: Record<string, (m: ModelView) => boolean> = {
      rec: (m) => m.recommended || rec.has(m.id), here: (m) => m.runsHere, en: (m) => m.languages.length === 1 && m.languages[0] === "en",
      multi: (m) => m.languages.length >= 10 || m.languages.includes("multi"), live: (m) => m.live, small: (m) => m.sizeBytes > 0 && m.sizeBytes < 5e8,
    };
    if (kind === "speech" && F[filter]) L = L.filter(F[filter]);
    if (kind === "speech" && sort === "accurate") return L.sort((a, b) => (right(b.accuracy?.meetings) ?? -1) - (right(a.accuracy?.meetings) ?? -1) || a.name.localeCompare(b.name));
    if (sort === "small") return L.sort((a, b) => (a.sizeBytes || Infinity) - (b.sizeBytes || Infinity) || a.name.localeCompare(b.name));
    return L.sort((a, b) => Number(rec.has(b.id)) - Number(rec.has(a.id)) || Number(b.installed) - Number(a.installed) || Number(b.curated) - Number(a.curated) || a.name.localeCompare(b.name));
  }, [models, kind, filter, q, info, sort]);

  const get = async (id: string) => {
    setErrors(({ [id]: _, ...rest }) => rest);
    setProgress((x) => ({ ...x, [id]: 0 }));
    try { await api.downloadModel(id); } catch (e) { setErrors((x) => ({ ...x, [id]: String(e) })); setProgress(({ [id]: _, ...rest }) => rest); }
  };
  const use = (id: string) => { if (settings) { save({ ...settings, dictationModel: id }); setTimeout(() => api.preloadModel(), 300); } };
  const useForMeetings = (id: string) => settings && save({ ...settings, meetingModel: id });
  const importOwn = async () => {
    setImportError(null);
    const picked = await open({ multiple: false, title: "Import a speech model", filters: [{ name: "GGUF speech model", extensions: ["gguf"] }] });
    if (!picked || Array.isArray(picked)) return;
    setImporting(true);
    try { const id = await api.importModel(picked); load(); if (settings && !custom.length) use(id); } catch (e) { setImportError(String(e)); }
    setImporting(false);
  };

  return (
    <div className="wrap">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "flex-end" }}>
        <div><h1>Models</h1><p className="lede">Speech, speaker and summary models that run on this computer, plus cloud AI with your own key.{info ? ` Picked for this computer: ${info.appleSilicon ? "Apple silicon" : info.platform === "mac" ? "Intel Mac" : "Windows PC"}, ${Math.round(info.memoryGb)} GB memory.` : ""}</p></div>
        <button className="btn" onClick={importOwn} disabled={!inApp || importing}>{importing ? "Checking the model…" : "Import your own model…"}</button>
      </div>
      {importError && <div className="banner">{importError}</div>}
      {custom.length > 0 && <section className="card" style={{ marginTop: 14 }}>
        <h2>Your models</h2>
        <p className="note" style={{ marginTop: 0 }}>Speech models you brought yourself, in GGUF format. They stay on this computer.</p>
        <div className="mtable">{custom.map((c) => (
          <div className="mrow" key={c.id}>
            <div><b>{c.name}</b>
              {settings?.dictationModel === c.id && <> <span className="pill go">Dictation model</span></>}
              {settings?.meetingModel === c.id && <> <span className="pill go">Meetings and imports</span></>}</div>
            <div className="msize">{fmtSize(c.sizeBytes)}</div>
            <div className="mact" style={{ gap: 6 }}>
              {settings?.dictationModel !== c.id && <button className="btn" onClick={() => use(c.id)}>Use for dictation</button>}
              {settings?.meetingModel !== c.id && <button className="btn" onClick={() => useForMeetings(c.id)}>Meetings</button>}
              <button className="btn" onClick={async () => { await api.deleteCustomModel(c.id); load(); }}>Remove</button>
            </div>
          </div>))}</div>
      </section>}
      <div className="mbar">
        <div className="tabs" role="group" aria-label="Kind">
          {KINDS.map(([k, l]) => <button key={k} aria-pressed={kind === k} onClick={() => { setKind(k); setFilter("all"); }}>{l} <span className="n">{models.filter((m) => m.kind === k).length}</span></button>)}
        </div>
        <label className="msearch"><Icon name="search" /><input placeholder="Search by name, family or language" value={q} onChange={(e) => setQ(e.target.value)} /></label>
      </div>
      {kind === "speech" && <Chart models={models} settings={settings} src={src} jump={jump} />}
      {kind === "speech" && <div className="row" style={{ marginTop: 10 }}><span className="lbl">Show</span>
        {FILTERS.map(([k, l]) => <button key={k} className="chip" aria-pressed={filter === k} onClick={() => setFilter(k)}>{l}</button>)}</div>}
      <div className="row" style={{ marginTop: 8 }}><span className="lbl">Sort by</span>
        {SORTS.filter(([k]) => k !== "accurate" || kind === "speech").map(([k, l]) => <button key={k} className="chip" aria-pressed={sort === k} onClick={() => setSort(k)}>{l}</button>)}</div>
      <p className="count">{shown.length} {shown.length === 1 ? "model" : "models"}</p>
      <div className="mtable" role="table">
        {shown.map((m) => {
          const p = progress[m.id];
          return (
            <div className={`mrow${flash === m.id ? " flash" : ""}`} role="row" key={m.id} id={`m-${m.id}`}>
              <div>
                <b>{m.name}</b>{(rec.has(m.id) || m.recommended) && <> <span className="pill red">Recommended</span></>}
                {settings?.dictationModel === m.id && <> <span className="pill go">Dictation model</span></>}
                {settings?.meetingModel === m.id && <> <span className="pill go">Meetings and imports</span></>}
                <span className="sub">{m.description}</span>
                <span className="tags">
                  {m.family && <span className="pill">{m.family}</span>}
                  {m.parameters && <span className="pill">{m.parameters} parameters</span>}
                  {m.languages.length > 0 && !m.languages.includes("multi") && <span className="pill">{m.languages.length === 1 ? "1 language" : `${m.languages.length} languages`}</span>}
                  {m.live && <span className="pill">Live</span>}{m.speakers && <span className="pill">Speakers</span>}{m.translate && <span className="pill">Translate</span>}
                  {!m.runsHere && m.kind === "speech" && <span className="pill">Runs in a later version</span>}
                </span>
                {m.kind === "speech" && <Bars a={m.accuracy} src={src} />}
                {errors[m.id] && <div className="err">{errors[m.id]}</div>}
              </div>
              <div className="msize">{fmtSize(m.sizeBytes)}</div>
              <div className="mact">
                {m.kind === "cloud" ? <span className="pill">Your key · 0.3</span>
                  : m.installed ? (m.kind === "speech" && m.runsHere
                    ? <span className="row" style={{ gap: 6 }}>
                        {settings?.dictationModel !== m.id ? <button className="btn" onClick={() => use(m.id)}>Use for dictation</button> : <span className="pill go"><Icon name="check" size={14} />Ready</span>}
                        {settings?.meetingModel !== m.id && <button className="btn" title="Used for meetings and imported recordings" onClick={() => useForMeetings(m.id)}>Meetings</button>}
                      </span>
                    : <span className="pill go"><Icon name="check" size={14} />Ready</span>)
                  : p !== undefined ? <span className="prog" title={`${p}%`}><i style={{ width: `${p}%` }} /></span>
                  : m.download ? <button className="btn" onClick={() => get(m.id)}><Icon name="download" />Get</button>
                  : <span className="pill">Later</span>}
              </div>
            </div>
          );
        })}
      </div>
      <p className="note">Models download straight from Hugging Face and are checked against their SHA-256 when one is listed. Each keeps its own licence, shown in its details.</p>
    </div>
  );
}
