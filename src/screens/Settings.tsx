import { useEffect, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, inApp, type AiStatus, type Check, type Modifier, type PasteMethod, type Settings, type SystemInfo } from "../api";
import { Icon } from "../icons";

const SECTIONS = [["general", "General", "settings"], ["dictation", "Dictation", "dictate"], ["models", "Models and AI", "models"],
  ["privacy", "Privacy and storage", "lock"], ["look", "Appearance", "sun"], ["about", "About", "info"]] as const;
type Section = (typeof SECTIONS)[number][0];

const Row = ({ t, d, children }: { t: string; d?: ReactNode; children: ReactNode }) => (
  <div className="srow"><div><b>{t}</b>{d && <span>{d}</span>}</div><div className="sctl">{children}</div></div>
);
const Group = ({ t, children }: { t: string; children: ReactNode }) => <section className="sgrp"><h3>{t}</h3><div className="sbox">{children}</div></section>;
const Switch = ({ on, set, label }: { on: boolean; set: (v: boolean) => void; label: string }) => (
  <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => set(!on)} />
);
const ENGINES: [string, string, boolean][] = [
  ["apple-intelligence", "Apple Intelligence (on this Mac)", true], ["local", "Local model server (Ollama, LM Studio)", false],
  ["anthropic", "Claude by Anthropic (your key)", false], ["openai", "OpenAI (your key)", false], ["gemini", "Google Gemini (your key)", false],
  ["off", "Off", false],
];
const MODEL_HINT: Record<string, string> = { openai: "Model name from your OpenAI account", gemini: "Model name from Google AI Studio", local: "e.g. llama3.2 or qwen3" };
const PROVIDER: Record<string, string> = { anthropic: "Anthropic", openai: "OpenAI", gemini: "Google" };

/** Saves a text field when you leave it, not on every key. */
const Text = ({ value, save, placeholder, label }: { value: string; save: (v: string) => void; placeholder?: string; label: string }) => {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  return <input className="tin" aria-label={label} value={v} placeholder={placeholder} onChange={(e) => setV(e.target.value)}
    onBlur={() => v !== value && save(v.trim())} onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()} />;
};

function AiGroup({ settings, set, info }: { settings: Settings; set: (p: Partial<Settings>) => void; info: SystemInfo | null }) {
  const [st, setSt] = useState<AiStatus | null>(null);
  const [key, setKey] = useState("");
  const [test, setTest] = useState<{ ok: boolean; text: string } | null>(null);
  const [testing, setTesting] = useState(false);
  const e = settings.summaryEngine;
  useEffect(() => { setTest(null); if (inApp) api.aiStatus().then(setSt).catch(() => {}); }, [e, settings.aiModels, settings.localUrl]);
  const model = settings.aiModels[e] ?? "";
  const setModel = (m: string) => set({ aiModels: { ...settings.aiModels, [e]: m } });
  const saveKey = async (k: string) => { try { setSt(await api.setApiKey(e, k)); setKey(""); setTest(null); } catch (err) { setTest({ ok: false, text: String(err) }); } };
  const runTest = async () => { setTesting(true); try { setTest({ ok: true, text: await api.testAi() }); } catch (err) { setTest({ ok: false, text: String(err) }); } setTesting(false); };
  const cloud = e in PROVIDER;
  return (
    <Group t="Summaries and Ask">
      <Row t="AI engine" d="Writes meeting summaries and answers questions in Ask.">
        <select value={e} onChange={(ev) => set({ summaryEngine: ev.target.value })} aria-label="AI engine">
          {ENGINES.filter(([, , mac]) => !mac || info?.platform !== "windows").map(([v, l]) => <option key={v} value={v}>{l}</option>)}
        </select></Row>
      {st && <Row t={st.ready ? "Ready" : "Not ready yet"} d={st.detail}>
        {st.ready ? <button className="btn sm" onClick={runTest} disabled={testing}>{testing ? "Testing…" : "Test"}</button> : <span className="pill red">Needs setup</span>}</Row>}
      {test && <div className={`aitest ${test.ok ? "ok" : ""}`}>{test.text}</div>}
      {e === "anthropic" && st && <Row t="Model" d="US dollars per million tokens, in / out, paid to Anthropic. A one-hour meeting is about 9,000 words, so one Opus summary costs roughly 10 cents.">
        <select value={model || st.claudeModels[0]?.[0]} onChange={(ev) => setModel(ev.target.value)} aria-label="Claude model">
          {st.claudeModels.map(([id, l]) => <option key={id} value={id}>{l}</option>)}</select></Row>}
      {(e === "openai" || e === "gemini" || e === "local") && <Row t="Model" d={MODEL_HINT[e]}><Text label="Model name" value={model} save={setModel} placeholder={e === "local" ? "llama3.2" : "Model name"} /></Row>}
      {e === "local" && <Row t="Server address" d="Ollama's is http://localhost:11434/v1; LM Studio's is http://localhost:1234/v1."><Text label="Server address" value={settings.localUrl} save={(v) => set({ localUrl: v || "http://localhost:11434/v1" })} /></Row>}
      {cloud && st && <Row t={`${PROVIDER[e]} API key`} d={st.hasKey[e] ? `Saved in your ${info?.platform === "windows" ? "Windows Credential Manager" : "Keychain"}, not in Maatalu's files.` : `Create one in your ${PROVIDER[e]} developer account, then paste it here.`}>
        {st.hasKey[e]
          ? <div className="keyrow"><span className="pill go"><Icon name="lock" />Saved</span><button className="btn sm ghost" onClick={() => saveKey("")}>Remove</button></div>
          : <div className="keyrow"><input className="tin" type="password" autoComplete="off" aria-label="API key" placeholder="Paste key" value={key} onChange={(ev) => setKey(ev.target.value)} onKeyDown={(ev) => ev.key === "Enter" && key.trim() && saveKey(key)} />
              <button className="btn sm pri" onClick={() => saveKey(key)} disabled={!key.trim()}>Save</button></div>}</Row>}
      <Row t="What leaves your computer" d={cloud
        ? `Only the transcript you summarise, or the passages a question is answered from, go to ${PROVIDER[e]}. Recordings never do.`
        : "Nothing. Apple Intelligence and local models run on this computer."}>
        <span className={`pill ${cloud ? "" : "go"}`}>{cloud ? "Text only" : "Nothing"}</span></Row>
    </Group>
  );
}

export const NEARBY: [Settings["nearbyVoices"], string][] = [["keep", "Keep them"], ["gentle", "Leave out far quieter voices"], ["standard", "Leave out quieter voices"], ["strict", "Leave out any quieter voice"]];
const PASTE: [PasteMethod, string][] = [["pasteRestore", "Paste, then restore my clipboard"], ["type", "Type the words out"], ["copyOnly", "Copy only"]];

export default function SettingsScreen({ settings, save, info, start, showHistory }: { settings: Settings | null; save: (s: Settings) => void; info: SystemInfo | null; start?: string; showHistory: () => void }) {
  const [sec, setSec] = useState<Section>((SECTIONS.find((s) => s[0] === start)?.[0] as Section) ?? "general");
  useEffect(() => { const s = SECTIONS.find((x) => x[0] === start)?.[0] as Section | undefined; if (s) setSec(s); }, [start]);
  const [listening, setListening] = useState(false);
  const [upd, setUpd] = useState<ReactNode | null>(null);
  const checkNow = async () => {
    setUpd("Checking…");
    try {
      const u = await api.checkUpdate();
      setUpd(u ? <>Maatalu {u.version} is out. <button className="linkbtn" onClick={() => openUrl(u.download ?? u.page)}>Download it</button></> : "You have the latest version.");
    } catch (e) { setUpd(String(e)); }
  };
  const [check, setCheck] = useState<Check | null>(null);
  const [keys, setKeys] = useState("");

  useEffect(() => { if (settings && inApp) { api.displayShortcut(settings.shortcut).then(setKeys); api.checkShortcut(settings.shortcut).then(setCheck); } }, [settings?.shortcut]);
  useEffect(() => {
    if (!listening || !settings) return;
    const down = async (e: KeyboardEvent) => {
      e.preventDefault();
      if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
      const mods: Modifier[] = [];
      if (e.ctrlKey) mods.push("control"); if (e.altKey) mods.push("option"); if (e.shiftKey) mods.push("shift"); if (e.metaKey) mods.push("command");
      const shortcut = { modifiers: mods, key: e.code };
      setListening(false);
      const c = await api.checkShortcut(shortcut);
      setCheck(c);
      if (c.ok) save({ ...settings, shortcut });
      else setKeys(await api.displayShortcut(shortcut));
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  }, [listening, settings]);

  if (!settings) return <div className="wrap"><h1>Settings</h1><p className="lede">Open Maatalu to change settings.</p></div>;
  const set = (p: Partial<Settings>) => save({ ...settings, ...p });
  const apps = Object.entries(settings.paste.apps);

  const pane: Record<Section, ReactNode> = {
    general: <>
      <Group t="Start up">
        <Row t="Open Maatalu when I log in" d="It starts quietly in the menu bar, ready for your shortcut."><Switch label="Open at login" on={settings.openAtLogin} set={(v) => set({ openAtLogin: v })} /></Row>
        <Row t={info?.platform === "windows" ? "Show in the system tray" : "Show in the menu bar"} d="The red waveform sits next to the clock."><Switch label="Show icon" on={settings.showInMenuBar} set={(v) => set({ showInMenuBar: v })} /></Row>
        {info?.platform !== "windows" && <Row t="Keep Maatalu in the Dock" d="Off, its icon appears in the Dock only while this window is open."><Switch label="Keep in Dock" on={settings.dockIcon} set={(v) => set({ dockIcon: v })} /></Row>}
      </Group>
      <Group t="Language">
        <Row t="Language I speak" d="Auto-detect works with Parakeet V3 and Whisper.">
          <select value={settings.language} onChange={(e) => set({ language: e.target.value })} aria-label="Language">
            {[["auto", "Detect automatically"], ["en", "English"], ["ta", "Tamil"], ["te", "Telugu"], ["hi", "Hindi"], ["es", "Spanish"], ["fr", "French"], ["de", "German"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select></Row>
      </Group>
      <p className="note">Closing the window keeps Maatalu running in the menu bar so your shortcut still works. Quit from the menu-bar icon or with ⌘Q.</p>
    </>,
    dictation: <>
      <Group t="Shortcut">
        <Row t="Dictation shortcut" d="Click, then press the keys you want. Maatalu checks them as you press.">
          <div className={`keybox ${listening ? "listen" : ""}`} tabIndex={0} role="button" onClick={() => setListening(true)} onKeyDown={(e) => { if (!listening && e.key === "Enter") setListening(true); }}>
            {listening ? <b>Press keys…</b> : keys.split(" ").map((k, i) => <span key={i} className="kbd">{k}</span>)}
          </div></Row>
        {check && !listening && <Row t={check.ok ? "Works" : "Can't use that"} d={check.problem ?? check.note ?? "No conflicts found."}>{check.ok ? <span className="pill go">OK</span> : <span className="pill red">Pick another</span>}</Row>}
        <Row t="How it works" d={settings.mode === "hold" ? "Hold while you speak; let go to paste." : "Tap to start, tap again to stop."}>
          <div className="tabs"><button aria-pressed={settings.mode === "hold"} onClick={() => set({ mode: "hold" })}>Hold</button><button aria-pressed={settings.mode === "toggle"} onClick={() => set({ mode: "toggle" })}>Toggle</button></div></Row>
      </Group>
      <Group t="Pasting">
        <Row t="Everywhere" d="How words reach the app you're in.">
          <select value={settings.paste.default} onChange={(e) => set({ paste: { ...settings.paste, default: e.target.value as PasteMethod } })} aria-label="Default paste">
            {PASTE.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></Row>
        {apps.map(([app, m]) => (
          <Row key={app} t={app} d="Set for this app">
            <select value={m} onChange={(e) => set({ paste: { ...settings.paste, apps: { ...settings.paste.apps, [app]: e.target.value as PasteMethod } } })} aria-label={app}>
              {PASTE.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></Row>))}
        <Row t="Password fields" d="Maatalu never types into them; the text stays on the clipboard."><span className="pill">Always</span></Row>
      </Group>
      <Group t="Clean-up">
        <Row t="Remove filler words" d="“um”, “uh”, “erm”."><Switch label="Remove fillers" on={settings.cleanup.removeFillers} set={(v) => set({ cleanup: { ...settings.cleanup, removeFillers: v } })} /></Row>
        <Row t="Fix punctuation and capitals"><Switch label="Fix punctuation" on={settings.cleanup.fixPunctuation} set={(v) => set({ cleanup: { ...settings.cleanup, fixPunctuation: v } })} /></Row>
        <Row t="Sounds" d="A soft tick when listening starts and stops."><Switch label="Sounds" on={settings.sounds} set={(v) => set({ sounds: v })} /></Row>
        <Row t="Listening pill" d="A small pill at the bottom of the screen while Maatalu listens and writes. It never takes focus from your app."><Switch label="Listening pill" on={settings.listeningPill} set={(v) => set({ listeningPill: v })} /></Row>
      </Group>
    </>,
    models: <>
      <Group t="Speech to text">
        <Row t="Dictation model" d={info ? `Recommended here: ${info.recommendation.dictation}` : undefined}><span className="pill">{settings.dictationModel}</span></Row>
        <Row t="Meeting model" d="For meetings and imported recordings. Change it in Models."><span className="pill">{settings.meetingModel}</span></Row>
      </Group>
      <AiGroup settings={settings} set={set} info={info} />
    </>,
    privacy: <>
      <Group t="History">
        <Row t="Keep dictations for" d="Older ones are deleted when Maatalu starts.">
          <select value={settings.keepHistoryDays} onChange={(e) => set({ keepHistoryDays: Number(e.target.value) })} aria-label="Keep history">
            {[[30, "30 days"], [90, "90 days"], [365, "1 year"], [0, "Forever"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select></Row>
        <Row t="Usage data" d="Maatalu sends none."><span className="pill go">Off</span></Row>
      </Group>
      <Group t="Meetings">
        <Row t="Keep meeting recordings" d="Off keeps transcripts only. On lets you play a meeting back from any line."><Switch label="Keep recordings" on={settings.keepMeetingAudio} set={(v) => set({ keepMeetingAudio: v })} /></Row>
        <Row t="Tell speakers apart" d="Uses a speaker-labelling model from Models, on this computer."><Switch label="Label speakers" on={settings.labelSpeakers} set={(v) => set({ labelSpeakers: v })} /></Row>
        <Row t="Voices near you" d="In a call, leave out voices on your microphone that are much quieter than yours, such as people talking nearby. People on the call are never left out.">
          <select value={settings.nearbyVoices} onChange={(e) => set({ nearbyVoices: e.target.value as Settings["nearbyVoices"] })} aria-label="Voices near you">
            {NEARBY.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select></Row>
        <Row t="Consent note" d="Shown before every recording."><span className="pill">Always</span></Row>
      </Group>
    </>,
    look: <Group t="Appearance">
      <Row t="Theme"><div className="tabs">{(["light", "dark", "automatic"] as const).map((t) => <button key={t} aria-pressed={settings.theme === t} onClick={() => set({ theme: t })}>{t[0].toUpperCase() + t.slice(1)}</button>)}</div></Row>
    </Group>,
    about: <Group t="Maatalu">
      <Row t="Version" d="Dictation, meetings, the Library, summaries, Ask, and your own notes and files."><span style={{ display: "flex", gap: 10, alignItems: "center" }}><button className="btn" onClick={showHistory}>What's new</button><span className="pill">{info?.version ?? "0.1.0"}</span></span></Row>
      <Row t="Check for updates" d={upd ?? "Once a day, Maatalu asks GitHub for the latest version number. Nothing about you or your notes is sent."}>
        <span style={{ display: "flex", gap: 10, alignItems: "center" }}><button className="btn" onClick={checkNow} disabled={!inApp || upd === "Checking…"}>Check now</button>
          <Switch label="Check for updates" on={settings.checkUpdates} set={(v) => set({ checkUpdates: v })} /></span></Row>
      <Row t="Made by Zabriskie Labs" d="Small, private apps that are free to use. zabriskielabs.com"><button className="btn" onClick={() => openUrl("https://zabriskielabs.com")}>Visit</button></Row>
      <Row t="Open source" d="MIT licence. Free, with no ads and no account."><button className="btn" onClick={() => openUrl("https://github.com/zabriskieone/maatalu")}>GitHub</button></Row>
      <Row t="Send feedback" d="The Zabriskie Labs form."><button className="btn" onClick={() => openUrl(`https://zabriskielabs.com/contact?topic=feedback&app=maatalu&v=${info?.version ?? "0.1.0"}`)}>Open form</button></Row>
    </Group>,
  };

  return (
    <div className="setwrap">
      <nav className="snav" aria-label="Settings sections">
        <h1 style={{ fontSize: 26, padding: "0 10px 12px" }}>Settings</h1>
        {SECTIONS.map(([id, l, ic]) => <button key={id} aria-current={sec === id ? "page" : "false"} onClick={() => setSec(id)}><Icon name={ic} />{l}</button>)}
      </nav>
      <select className="snav-m" aria-label="Settings section" value={sec} onChange={(e) => setSec(e.target.value as Section)}>
        {SECTIONS.map(([id, l]) => <option key={id} value={id}>{l}</option>)}</select>
      <div className="spane"><h2 className="sh">{SECTIONS.find((s) => s[0] === sec)![1]}</h2>{pane[sec]}</div>
    </div>
  );
}
