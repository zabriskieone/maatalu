import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, inApp, onNavigate, type Settings, type SystemInfo } from "./api";
import { Icon, Logo } from "./icons";
import Dictate from "./screens/Dictate";
import Library from "./screens/Library";
import Meeting from "./screens/Meeting";
import Models from "./screens/Models";
import SettingsScreen from "./screens/Settings";
import Soon from "./screens/Soon";

const NAV = [
  ["dictate", "Dictate"], ["library", "Library"], ["meeting", "Meeting"], ["ask", "Ask"],
] as const;
const SETUP = [["models", "Models"], ["settings", "Settings"]] as const;
export type Route = (typeof NAV)[number][0] | (typeof SETUP)[number][0];

export default function App() {
  const [route, setRoute] = useState<Route>("dictate");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [info, setInfo] = useState<SystemInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [focusNote, setFocusNote] = useState<string | null>(null);
  const openNote = (id: string) => { setFocusNote(id); setRoute("library"); };

  useEffect(() => {
    if (!inApp) return;
    api.getSettings().then(setSettings).catch((e) => setError(String(e)));
    api.systemInfo().then(setInfo).catch(() => {});
    const un = onNavigate((r) => setRoute(r as Route));
    return () => { un.then((f) => f()); };
  }, []);

  // Light, dark or follow the system.
  useEffect(() => {
    const t = settings?.theme;
    if (!t || t === "automatic") document.documentElement.removeAttribute("data-theme");
    else document.documentElement.dataset.theme = t;
  }, [settings?.theme]);

  const save = async (next: Settings) => {
    setSettings(next);
    try { await api.saveSettings(next); setError(null); } catch (e) { setError(String(e)); }
  };

  const link = (id: Route, label: string) => (
    <a key={id} className="nav" href={`#${id}`} aria-current={route === id ? "page" : "false"}
      onClick={(e) => { e.preventDefault(); setRoute(id); }}>
      <Icon name={id} /><span>{label}</span>
    </a>
  );

  return (
    <div className="app">
      <nav className="side" aria-label="Sections">
        <div className="brand"><Logo /><span>Maatalu<button className="by" onClick={() => openUrl("https://zabriskielabs.com")} title="zabriskielabs.com">by Zabriskie Labs</button></span></div>
        <button className="rec" onClick={() => setRoute("meeting")}><i />Record meeting</button>
        {NAV.map(([id, l]) => link(id, l))}
        <div className="grp">Set up</div>
        {SETUP.map(([id, l]) => link(id, l))}
        <div className="sidefoot"><b>● On this computer</b><br />Nothing leaves your computer unless you choose a cloud AI.</div>
      </nav>
      <main id="view">
        {!inApp && <div className="wrap"><div className="banner">This is the interface on its own. Run it inside Maatalu (npm run tauri dev) to use your settings and models.</div></div>}
        {error && <div className="wrap" style={{ paddingBottom: 0 }}><div className="banner">{error}</div></div>}
        {route === "dictate" && <Dictate settings={settings} save={save} />}
        {route === "library" && <Library settings={settings} focus={focusNote} />}
        {route === "meeting" && <Meeting settings={settings} save={save} openNote={openNote} />}
        {route === "ask" && <Soon title="Ask your meetings" release="0.3" text="Ask questions of everything you've recorded and get answers that quote the moment they came from. Summaries and action items arrive with it." />}
        {route === "models" && <Models info={info} settings={settings} save={save} />}
        {route === "settings" && <SettingsScreen settings={settings} save={save} info={info} />}
      </main>
    </div>
  );
}
