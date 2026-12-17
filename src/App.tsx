import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, inApp, onNavigate, type Settings, type SystemInfo, type Update } from "./api";
import { Icon, Logo } from "./icons";
import Dictate from "./screens/Dictate";
import Library from "./screens/Library";
import Meeting from "./screens/Meeting";
import Models from "./screens/Models";
import SettingsScreen from "./screens/Settings";
import Ask from "./screens/Ask";
import WhatsNew from "./WhatsNew";
import { RELEASES, cmpVersion } from "./releases";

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
  const [focusNote, setFocusNote] = useState<{ id: string; at?: number; n: number } | null>(null);
  const [askScope, setAskScope] = useState<string | null>(null);
  // n changes on every call, so opening the same note again still jumps.
  const openNote = (id: string, at?: number) => { setFocusNote((f) => ({ id, at, n: (f?.n ?? 0) + 1 })); setRoute("library"); };
  const askAbout = (id: string | null) => { setAskScope(id); setRoute("ask"); };
  const [settingsStart, setSettingsStart] = useState<string | undefined>();
  const goAi = () => { setSettingsStart("models"); setRoute("settings"); };
  // What's new: once after an update (not on a fresh install), and any time from Settings → About.
  const [news, setNews] = useState<{ since: string | null; history: boolean } | null>(null);
  const SEEN = "maatalu.seenVersion";
  const go = (where: string) => {
    setNews(null);
    if (where.startsWith("settings:")) { setSettingsStart(where.slice(9)); setRoute("settings"); } else { setSettingsStart(undefined); setRoute(where as Route); }
  };

  useEffect(() => {
    if (!inApp) return;
    api.getSettings().then(setSettings).catch((e) => setError(String(e)));
    api.systemInfo().then((i) => {
      setInfo(i);
      let seen: string | null = null;
      try { seen = localStorage.getItem(SEEN); localStorage.setItem(SEEN, i.version); } catch { /* private storage off */ }
      const known = RELEASES.some((r) => r.version === i.version);
      // Earlier versions didn't record what was seen; an existing install is treated as coming from 0.3.3.
      const since = seen ?? (i.firstRun ? null : "0.3.3");
      if (known && since && cmpVersion(i.version, since) > 0) setNews({ since, history: false });
    }).catch(() => {});
    const un = onNavigate((r) => setRoute(r as Route));
    return () => { un.then((f) => f()); };
  }, []);

  // A newer version, checked at most once a day when the setting is on. Only GitHub is asked.
  const [update, setUpdate] = useState<Update | null>(null);
  useEffect(() => {
    if (!inApp || !settings?.checkUpdates) return;
    const read = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };
    const last = Number(read("maatalu.updateChecked") ?? 0);
    if (Date.now() - last < 20 * 3600 * 1000) {
      try { const u = JSON.parse(read("maatalu.update") ?? "null") as Update | null; if (u && u.version !== read("maatalu.skip")) setUpdate(u); } catch { /* none kept */ }
      return;
    }
    const t = setTimeout(() => api.checkUpdate().then((u) => {
      try { localStorage.setItem("maatalu.updateChecked", String(Date.now())); localStorage.setItem("maatalu.update", JSON.stringify(u)); } catch { /* fine */ }
      if (u && u.version !== read("maatalu.skip")) setUpdate(u);
    }).catch(() => {}), 4000);
    return () => clearTimeout(t);
  }, [settings?.checkUpdates]);
  const later = () => { if (update) { try { localStorage.setItem("maatalu.skip", update.version); } catch { /* fine */ } } setUpdate(null); };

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
      onClick={(e) => { e.preventDefault(); setSettingsStart(undefined); setRoute(id); }}>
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
        {update && <div className="update" role="status"><Icon name="up" /><span><b>Maatalu {update.version}</b> is out.</span>
          <button className="btn pri" onClick={() => openUrl(update.download ?? update.page)}>Download</button>
          <button className="btn" onClick={() => openUrl(update.page)}>What's new</button>
          <button className="btn ghost" onClick={later}>Not now</button></div>}
        {route === "dictate" && <Dictate settings={settings} save={save} />}
        {route === "library" && <Library settings={settings} focus={focusNote} askAbout={askAbout} goSettings={goAi} />}
        {route === "meeting" && <Meeting settings={settings} save={save} openNote={openNote} />}
        {route === "ask" && <Ask scope={askScope} setScope={setAskScope} openNote={openNote} goSettings={goAi} />}
        {route === "models" && <Models info={info} settings={settings} save={save} />}
        {route === "settings" && <SettingsScreen settings={settings} save={save} info={info} start={settingsStart} showHistory={() => setNews({ since: null, history: true })} />}
        {news && info && <WhatsNew version={info.version} since={news.since} history={news.history} go={go} close={() => setNews(null)} />}
      </main>
    </div>
  );
}
