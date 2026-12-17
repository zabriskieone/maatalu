import { useEffect, useRef, useState } from "react";
import { api, onDictation, type DictationEvent } from "./api";

/** The floating listening pill: its own small window that never takes focus. */
export default function Pill() {
  const [e, setE] = useState<DictationEvent | null>(null);
  const [levels, setLevels] = useState<number[]>(Array(14).fill(0));
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    document.documentElement.classList.add("pillpage");
    const un = onDictation(setE);
    return () => { un.then((f) => f()); };
  }, []);
  // The pill only appears once listening starts, so it counts as listening until told otherwise.
  const state = e?.state ?? "listening";
  useEffect(() => {
    window.clearInterval(timer.current);
    if (state !== "listening") return;
    timer.current = window.setInterval(() => {
      api.micLevel().then((l) => setLevels((x) => [...x.slice(1), Math.min(1, l * 1.3)])).catch(() => {});
    }, 70);
    return () => window.clearInterval(timer.current);
  }, [state]);

  const label = state === "listening" ? "Listening"
    : state === "transcribing" ? "Writing it down…"
    : state === "error" ? (e?.message ?? "Something went wrong")
    : e?.message ? e.message
    : e?.outcome === "pasted" || e?.outcome === "typed" ? (e.app ? `Added to ${e.app}` : "Done")
    : "Done";
  return (
    <div className={`pill-wrap ${state}`} role="status" aria-live="polite">
      <span className="pill-dot" aria-hidden="true" />
      {state === "listening"
        ? <span className="pill-bars" aria-hidden="true">{levels.map((l, i) => <i key={i} style={{ height: `${4 + l * 22}px` }} />)}</span>
        : state === "transcribing" ? <span className="pill-spin" aria-hidden="true" /> : null}
      <span className="pill-text" title={label}>{label}</span>
    </div>
  );
}
