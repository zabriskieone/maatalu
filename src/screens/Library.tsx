import { useEffect, useState } from "react";
import { api, inApp, type Dictation } from "../api";
import { Icon } from "../icons";

export default function Library() {
  const [all, setAll] = useState<Dictation[]>([]);
  const [q, setQ] = useState("");
  useEffect(() => { if (inApp) api.recentDictations(500).then(setAll); }, []);
  const shown = all.filter((d) => !q || d.text.toLowerCase().includes(q.toLowerCase()));
  return (
    <div className="wrap">
      <h1>Library</h1>
      <p className="lede">Every dictation, searchable. Meetings join them in 0.2. Nothing is uploaded.</p>
      <label className="msearch" style={{ marginTop: 18 }}><Icon name="search" /><input placeholder="Search your dictations" value={q} onChange={(e) => setQ(e.target.value)} /></label>
      <div className="list" style={{ marginTop: 14 }}>
        {shown.map((d) => (
          <div className="item" key={d.id}><span className="ico"><Icon name="dictate" /></span>
            <span><b>{d.app || "Dictation"}</b><span>{d.text}</span></span>
            <span className="meta">{new Date(d.at * 1000).toLocaleDateString()}</span></div>
        ))}
        {!shown.length && <p className="empty">{all.length ? "Nothing matches." : "No dictations yet."}</p>}
      </div>
    </div>
  );
}
