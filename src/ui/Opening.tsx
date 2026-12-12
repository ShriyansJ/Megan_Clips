import { useEffect, useState } from "react";
import { useStore } from "../lib/store";
import { Eye } from "./bits";
import { introPhoto, wallPhoto } from "./Scene";

/** How long the opening runs, matching the animations in styles.css. */
const LENGTH = 2800, SKIP = 220;

/** Plays the opening again, to see a newly chosen photo. */
export const playOpening = () => dispatchEvent(new Event("megan-play-opening"));

/** MEGAN opening: the cherry eye opens, the photo chosen for it (or the day's) spreads out from it, then softens into
 *  the background as the app appears. Once each time the window opens. A click or any key skips it. */
export function Opening() {
  const on = useStore((s) => s.prefs.intro);
  const [phase, setPhase] = useState<"play" | "skip" | "gone">(() => (on && !matchMedia("(prefers-reduced-motion: reduce)").matches ? "play" : "gone"));
  const [run, setRun] = useState(0);
  useEffect(() => {
    const again = () => { setRun((r) => r + 1); setPhase("play"); };
    addEventListener("megan-play-opening", again);
    return () => removeEventListener("megan-play-opening", again);
  }, []);
  useEffect(() => {
    if (phase === "gone") return;
    const t = setTimeout(() => setPhase("gone"), phase === "skip" ? SKIP : LENGTH);
    if (phase === "skip") return () => clearTimeout(t);
    const skip = () => setPhase("skip");
    addEventListener("keydown", skip, { once: true });
    return () => { clearTimeout(t); removeEventListener("keydown", skip); };
  }, [phase, run]);
  if (phase === "gone") return null;
  const photo = wallPhoto(introPhoto());
  return (
    <div key={run} aria-hidden className={`intro fixed inset-0 z-[200] overflow-hidden bg-bg ${phase === "skip" ? "intro-skip" : ""}`} onPointerDown={() => setPhase("skip")}>
      <img src={photo.src} alt="" className="intro-photo absolute inset-0 size-full object-cover" style={{ objectPosition: photo.focus }} />
      <div className="intro-eye absolute inset-0 grid place-items-center"><Eye size={132} /></div>
    </div>
  );
}
