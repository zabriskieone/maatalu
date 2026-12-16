import { useEffect, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, inApp, type Check, type Modifier, type PasteMethod, type Settings, type SystemInfo } from "../api";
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
const PASTE: [PasteMethod, string][] = [["pasteRestore", "Paste, then restore my clipboard"], ["type", "Type the words out"], ["copyOnly", "Copy only"]];

export default function SettingsScreen({ settings, save, info }: { settings: Settings | null; save: (s: Settings) => void; info: SystemInfo | null }) {
  const [sec, setSec] = useState<Section>("general");
  const [listening, setListening] = useState(false);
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
        <Row t="Open Maatalu when I log in"><Switch label="Open at login" on={settings.openAtLogin} set={(v) => set({ openAtLogin: v })} /></Row>
        <Row t={info?.platform === "windows" ? "Show in the system tray" : "Show in the menu bar"} d="The red waveform sits next to the clock."><Switch label="Show icon" on={settings.showInMenuBar} set={(v) => set({ showInMenuBar: v })} /></Row>
        {info?.platform !== "windows" && <Row t="Show in the Dock" d="Off keeps Maatalu in the menu bar only."><Switch label="Show in Dock" on={settings.showInDock} set={(v) => set({ showInDock: v })} /></Row>}
      </Group>
      <Group t="Language">
        <Row t="Language I speak" d="Auto-detect works with Parakeet V3 and Whisper.">
          <select value={settings.language} onChange={(e) => set({ language: e.target.value })} aria-label="Language">
            {[["auto", "Detect automatically"], ["en", "English"], ["ta", "Tamil"], ["te", "Telugu"], ["hi", "Hindi"], ["es", "Spanish"], ["fr", "French"], ["de", "German"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select></Row>
      </Group>
      <p className="note">Open at login, the Dock and menu-bar switches and sounds arrive in the next build; everything else here takes effect straight away.</p>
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
      </Group>
    </>,
    models: <>
      <Group t="Speech to text">
        <Row t="Dictation model" d={info ? `Recommended here: ${info.recommendation.dictation}` : undefined}><span className="pill">{settings.dictationModel}</span></Row>
        <Row t="Meeting model" d="For meetings and imported recordings. Change it in Models."><span className="pill">{settings.meetingModel}</span></Row>
      </Group>
      <Group t="Summaries and Ask">
        <Row t="Engine" d="Used from 0.3. Cloud engines use your own key, kept in the Keychain or Windows Credential Manager.">
          <select value={settings.summaryEngine} onChange={(e) => set({ summaryEngine: e.target.value })} aria-label="Summary engine">
            {[["apple-intelligence", "Apple Intelligence"], ["qwen3.5-2b", "Qwen 3.5 2B (on this computer)"], ["anthropic", "Anthropic Claude (your key)"], ["openai", "OpenAI (your key)"], ["gemini", "Google Gemini (your key)"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select></Row>
      </Group>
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
        <Row t="Consent note" d="Shown before every recording."><span className="pill">Always</span></Row>
      </Group>
    </>,
    look: <Group t="Appearance">
      <Row t="Theme"><div className="tabs">{(["light", "dark", "automatic"] as const).map((t) => <button key={t} aria-pressed={settings.theme === t} onClick={() => set({ theme: t })}>{t[0].toUpperCase() + t.slice(1)}</button>)}</div></Row>
    </Group>,
    about: <Group t="Maatalu">
      <Row t="Version" d="Test build: dictation, import, the Library and meeting recording. Summaries and Ask come in 0.3."><span className="pill">{info?.version ?? "0.1.0"}</span></Row>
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
