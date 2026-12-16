import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, fmtSize, inApp, onProgress, SOURCE, type CustomModel, type Kind, type ModelView, type Settings, type SystemInfo } from "../api";
import { Icon } from "../icons";

const KINDS: [Kind, string][] = [["speech", "Speech to text"], ["speakers", "Speaker labels"], ["helper", "Helpers"], ["summary", "Summaries on this computer"], ["cloud", "Cloud, with your key"]];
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
  const load = () => { if (inApp) { api.listModels().then(setModels); api.customModels().then(setCustom); } };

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
    return L.sort((a, b) => Number(rec.has(b.id)) - Number(rec.has(a.id)) || Number(b.installed) - Number(a.installed) || Number(b.curated) - Number(a.curated) || a.name.localeCompare(b.name));
  }, [models, kind, filter, q, info]);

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
        <div><h1>Models</h1><p className="lede">Every model Handy and Meetily offer, in one place.{info ? ` Picked for this computer: ${info.appleSilicon ? "Apple silicon" : info.platform === "mac" ? "Intel Mac" : "Windows PC"}, ${Math.round(info.memoryGb)} GB memory.` : ""}</p></div>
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
      {kind === "speech" && <div className="row" style={{ marginTop: 10 }}><span className="lbl">Show</span>
        {FILTERS.map(([k, l]) => <button key={k} className="chip" aria-pressed={filter === k} onClick={() => setFilter(k)}>{l}</button>)}</div>}
      <p className="count">{shown.length} {shown.length === 1 ? "model" : "models"}</p>
      <div className="mtable" role="table">
        {shown.map((m) => {
          const p = progress[m.id];
          return (
            <div className="mrow" role="row" key={m.id}>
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
                  {m.sources.map((s) => <span key={s} className="pill src">{SOURCE[s] ?? s}</span>)}
                </span>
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
      <p className="note">Sources: Handy's model catalogue (@handy-computer/models 0.5.0) and Meetily's model lists, both MIT licensed. Downloads come straight from Hugging Face and are checked against their SHA-256 when the catalogue lists one.</p>
    </div>
  );
}
