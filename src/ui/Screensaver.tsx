import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { call } from "../lib/api";
import { useStore } from "../lib/store";
import { Eye } from "./bits";
import { useName } from "./Brand";
import { PHOTOS, SHARP } from "./Photos";
import { Season, useEffectNow } from "./Season";

/** Shows the screensaver now, from the button in Settings. */
export const showScreensaver = () => useStore.setState({ saver: true });
/** Set while the screensaver has made the window fullscreen, so it's put back even if MEGAN reloads or closes meanwhile. */
const FULL = "megan.saver-full";
const hide = () => useStore.setState({ saver: false });

/** Asks Windows every few seconds how long since anyone touched the PC, and whether a game is in front. After the time
 *  you chose, with no game and no clip open, the screensaver comes up; any input anywhere takes it away again. */
function useAway() {
  const minutes = useStore((s) => s.prefs.saver);
  useEffect(() => {
    let t = 0, live = true, before = 0;
    const tick = async () => {
      const [idle, game] = await call<[number, boolean]>("idle").catch(() => [0, false] as [number, boolean]);
      if (!live) return;
      const s = useStore.getState();
      if (s.gaming !== game) useStore.setState({ gaming: game });
      if (s.saver) { if (game || idle + 0.5 < before) hide(); }
      else if (minutes > 0 && !game && idle >= minutes * 60 && !s.viewer && !document.hidden) showScreensaver();
      before = idle;
      t = window.setTimeout(() => void tick(), useStore.getState().saver ? 1000 : 10_000);
    };
    void tick();
    // Polls fast as soon as it shows, wherever it came from.
    const off = useStore.subscribe((s, p) => { if (s.saver && !p.saver) { clearTimeout(t); before = 0; t = window.setTimeout(() => void tick(), 1500); } });
    return () => { live = false; clearTimeout(t); off(); };
  }, [minutes]);
}

const shuffled = () => {
  const l = [...SHARP];
  for (let i = l.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [l[i], l[j]] = [l[j], l[i]]; }
  return l;
};

function Clock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let t = 0;
    const next = () => { t = window.setTimeout(() => { setNow(new Date()); next(); }, 1000 - (Date.now() % 1000) + 20); };
    next();
    return () => clearTimeout(t);
  }, []);
  return (
    <div className="saver-clock absolute bottom-[8vh] left-[6vw]">
      <p className="num text-[clamp(64px,10vw,168px)] leading-none font-extralight tracking-tight">{now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}</p>
      <p className="mt-3 text-[clamp(17px,1.7vw,28px)] font-light opacity-85">{now.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}</p>
    </div>
  );
}

/** Megan's photos as large as they go, slowly drifting closer, with the time and the season's effect over them. */
function Saver() {
  const name = useName(), effect = useEffectNow();
  const order = useRef(shuffled()), [at, setAt] = useState(0), [layers, setLayers] = useState<number[]>([0]);
  const ours = useRef(false);
  useEffect(() => {
    // Fills the screen if MEGAN is the window in front; otherwise it stays the size it was.
    const win = getCurrentWindow();
    if (document.hasFocus()) void win.isFullscreen().then((f) => { if (!f) { ours.current = true; localStorage.setItem(FULL, "1"); void win.setFullscreen(true); } });
    const t = setInterval(() => setAt((n) => n + 1), 9000);
    // Anything you do in the window brings MEGAN back: a key, a click, the wheel, or the mouse moving more than a jitter.
    const since = performance.now();
    let from: [number, number] | null = null;
    const back = () => { if (performance.now() - since > 1200) hide(); };
    const move = (e: PointerEvent) => {
      if (!from) { from = [e.clientX, e.clientY]; return; }
      if (Math.hypot(e.clientX - from[0], e.clientY - from[1]) > 8) back();
    };
    addEventListener("pointermove", move);
    for (const ev of ["keydown", "pointerdown", "wheel"]) addEventListener(ev, back, true);
    return () => {
      clearInterval(t);
      removeEventListener("pointermove", move);
      for (const ev of ["keydown", "pointerdown", "wheel"]) removeEventListener(ev, back, true);
      if (ours.current) { localStorage.removeItem(FULL); void win.setFullscreen(false); }
    };
  }, []);
  useEffect(() => {
    if (at === 0) return;
    const img = new Image();
    img.src = PHOTOS[order.current[at % order.current.length]].src;
    let live = true, t = 0;
    void img.decode().catch(() => {}).then(() => {
      if (!live) return;
      setLayers((l) => [...l.slice(-1), at]);
      t = window.setTimeout(() => live && setLayers([at]), 2200);
    });
    return () => { live = false; clearTimeout(t); };
  }, [at]);
  return (
    <div className="saver fixed inset-0 z-[150] cursor-none overflow-hidden bg-black text-white" role="dialog" aria-label="Screensaver">
      {layers.map((n, i) => {
        const p = PHOTOS[order.current[n % order.current.length]];
        return (
          <img key={n} src={p.src} alt="" className={`saver-photo absolute inset-0 size-full object-cover ${i > 0 ? "saver-in" : ""} ${n % 2 ? "saver-photo-b" : ""}`}
            style={{ objectPosition: p.focus, transformOrigin: p.focus }} />
        );
      })}
      <div className="saver-shade absolute inset-0" />
      {effect && <Season effect={effect} />}
      <div className="absolute top-[5vh] left-[6vw] flex items-center gap-3 opacity-80"><Eye size={30} /><span className="text-lg font-semibold tracking-wide">{name}</span></div>
      <Clock />
      <p className="saver-hint absolute right-[6vw] bottom-[8vh] text-sm opacity-0">Move the mouse to come back</p>
    </div>
  );
}

export function Screensaver() {
  useAway();
  useEffect(() => { if (localStorage.getItem(FULL)) { localStorage.removeItem(FULL); void getCurrentWindow().setFullscreen(false); } }, []);
  const on = useStore((s) => s.saver);
  return on ? <Saver /> : null;
}
