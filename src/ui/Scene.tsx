import { useEffect, useRef, useState } from "react";
import { fileUrl, type Clip } from "../lib/api";
import { setScene, setSlide, useStore, type Scene } from "../lib/store";
import { Preview, previewFrom, thumbUrl } from "./ClipCard";
import { applyTint, photoHue, tintFor } from "../lib/tint";
import { PHOTOS, SHARP } from "./Photos";

/** What a clip looks like behind a page. */
export const useClipScene = (clip: Clip | null | undefined, image?: string | null) => {
  const cache = useStore((s) => s.info!.cacheDir), key = clip?.cacheKey;
  const src = image ? fileUrl(image) : clip && key ? thumbUrl(cache, key) : null;
  useEffect(() => {
    setScene(src ? { src, clip: image ? undefined : clip ?? undefined } : null);
  }, [src, clip?.id]);
  useEffect(() => () => setScene(null), []);
};

/** The picture's colours as soft light. Drawn at 32 × 18, so stretching it does nearly all of the blurring for free. */
export function Glow({ src, className = "" }: { src: string | null; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const g = ref.current!.getContext("2d")!;
    if (!src) { g.clearRect(0, 0, 32, 18); return; }
    const img = new Image();
    img.onload = () => { g.clearRect(0, 0, 32, 18); g.drawImage(img, 0, 0, 32, 18); };
    img.src = src;
    return () => { img.onload = null; };
  }, [src]);
  return <canvas ref={ref} width={32} height={18} aria-hidden className={`glow pointer-events-none absolute inset-0 size-full ${className}`} />;
}

/** The photo you chose for the opening, -1 for your own picture, or null to let MEGAN pick. */
const chosen = () => {
  const { introPick, introImage } = useStore.getState().prefs;
  return introPick === -1 ? (introImage ? -1 : null) : introPick != null && introPick >= 0 && introPick < PHOTOS.length ? introPick : null;
};

/** The first photo when MEGAN opens: the one you chose, or else a different sharp one each time, because the opening
 *  shows it unblurred. The slideshow goes on through all of them after that. */
export const OPENED = chosen() ?? (() => {
  const n = (Number(localStorage.getItem("megan.first-photo") ?? -1) + 1) % SHARP.length;
  localStorage.setItem("megan.first-photo", String(n));
  return SHARP[n];
})();

/** What the opening shows if it plays again now: your choice as it is now, or else the photo it opened with. */
export const introPhoto = () => chosen() ?? OPENED;

/** A photo behind the window by its place in PHOTOS, or your own opening picture for -1. */
export const wallPhoto = (i: number): { src: string; focus: string; face?: number[] } => {
  const own = useStore.getState().prefs.introImage;
  return i === -1 && own ? { src: fileUrl(own), focus: "50% 50%" } : PHOTOS[((i % PHOTOS.length) + PHOTOS.length) % PHOTOS.length];
};

/** Which photo of Megan is behind the window right now, or null with the background turned off. A page's own photo wins. */
export const useWallPhoto = () => {
  const own = useStore((s) => s.wall), on = useStore((s) => s.prefs.wall), slide = useStore((s) => s.slide);
  return on ? own ?? slide ?? OPENED : null;
};

/** Moves the background on to another photo every 10 to 15 seconds: never one of the last few, and only once the next
 *  one is ready to draw, so it never pops in half-loaded. Rests while the window is hidden. */
function useSlideshow(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const recent = [useStore.getState().slide ?? OPENED];
    let t = 0, live = true;
    const next = () => {
      t = window.setTimeout(() => {
        if (document.hidden) return next();
        const choices = PHOTOS.map((_, i) => i).filter((i) => !recent.includes(i));
        const n = choices[Math.floor(Math.random() * choices.length)];
        const img = new Image();
        img.src = PHOTOS[n].src;
        void img.decode().catch(() => {}).then(() => {
          if (!live) return;
          setSlide(n);
          recent.push(n);
          if (recent.length > 8) recent.shift();
          next();
        });
      }, 10_000 + Math.random() * 5_000);
    };
    next();
    return () => { live = false; clearTimeout(t); };
  }, [on]);
}

/** A photo of Megan, lightly blurred and glossy, behind the whole window. Fades in and from one photo to the next. */
export function MeganWall() {
  const at = useWallPhoto(), tint = useStore((s) => s.prefs.tint), slides = useStore((s) => s.prefs.slides && s.prefs.wall);
  useSlideshow(slides);
  // The photo before stays underneath while the next fades in over it, so they cross rather than dip to dark.
  const [layers, setLayers] = useState<number[]>([]);
  useEffect(() => {
    if (at == null) { setLayers([]); return; }
    setLayers((l) => (l[l.length - 1] === at ? l : [...l.slice(-1), at]));
    const t = setTimeout(() => setLayers([at]), 1700);
    return () => clearTimeout(t);
  }, [at]);
  // The theme's colour follows the photo: pink for a pink one, blue for a blue one. Cherry without one.
  const src = at == null ? null : wallPhoto(at).src;
  useEffect(() => {
    if (!src || !tint) { applyTint(null); return; }
    let live = true;
    void photoHue(src).then((h) => { if (live) applyTint(h == null ? null : tintFor(h)); });
    return () => { live = false; };
  }, [src, tint]);
  if (at == null) return null;
  return (
    <div aria-hidden className="pointer-events-none absolute inset-0 animate-[fade_0.8s_ease-out] overflow-hidden">
      {layers.map((i, n) => {
        const p = wallPhoto(i);
        return <img key={p.src} src={p.src} alt="" className={`megan-wall absolute inset-0 size-full object-cover ${n > 0 ? "animate-[fade_1.6s_ease-in-out]" : ""}`} style={{ objectPosition: p.focus }} />;
      })}
      <div className="megan-tint absolute inset-0" />
      <div className="megan-gloss absolute inset-0" />
    </div>
  );
}

/** Light from the page's picture, behind the whole window. Pages without one keep a trace of the last. */
export function Ambient() {
  const scene = useStore((s) => s.scene), [last, setLast] = useState<string | null>(null);
  useEffect(() => { if (scene) setLast(scene.src); }, [scene]);
  return <>
    <Glow src={scene?.src ?? last} className={`transition-opacity duration-700 ${scene ? "opacity-40" : "opacity-15"}`} />
    <div aria-hidden className="cherry-light pointer-events-none absolute inset-0" />
  </>;
}

/** The same light, around an open clip. Sits behind the top bar so the window buttons stay in reach. */
export function ViewerLight() {
  const cache = useStore((s) => s.info!.cacheDir), key = useStore((s) => (s.viewer ? s.byId.get(s.viewer.id)?.cacheKey : null));
  return <div className="absolute inset-0 animate-fade overflow-hidden bg-bg"><Glow src={key ? thumbUrl(cache, key) : null} className="opacity-45" /></div>;
}

/** The page's picture itself, full width behind the title. It dims as you scroll, and its video stops when nobody can see it. */
export function Backdrop() {
  const scene = useStore((s) => s.scene), enabled = useStore((s) => s.info!.settings.hoverPreview), viewing = useStore((s) => s.viewer != null);
  const box = useRef<HTMLDivElement>(null);
  const [layers, setLayers] = useState<Scene[]>([]), [away, setAway] = useState(false), [hidden, setHidden] = useState(document.hidden);
  useEffect(() => {
    setLayers((l) => (scene ? [...l.slice(-1), scene] : []));
    if (!scene) return;
    const t = setTimeout(() => setLayers([scene]), 700);
    return () => clearTimeout(t);
  }, [scene]);
  useEffect(() => {
    const place = (y: number) => { const f = Math.min(1, y / 340); if (box.current) box.current.style.opacity = String(1 - f * 0.92); setAway(f >= 1); };
    const scroll = (e: Event) => { const t = e.target as HTMLElement; if (t.matches?.("main [data-scroller]")) place(t.scrollTop); };
    const vis = () => setHidden(document.hidden);
    place(0);
    addEventListener("scroll", scroll, true);
    document.addEventListener("visibilitychange", vis);
    return () => { removeEventListener("scroll", scroll, true); document.removeEventListener("visibilitychange", vis); };
  }, [scene == null]);
  const live = enabled && !viewing && !away && !hidden;
  return (
    <div ref={box} aria-hidden className="backdrop pointer-events-none absolute inset-x-0 top-0 h-[min(68vh,680px)] overflow-hidden">
      {layers.map((s, i) => (
        <div key={s.src} className="absolute inset-0 animate-[fade_0.6s_ease-out]">
          <img src={s.src} alt="" className="absolute inset-0 size-full object-cover" />
          {live && s.clip && i === layers.length - 1 && <Preview path={s.clip.path} size={s.clip.size} from={previewFrom(s.clip)} onFail={() => {}} />}
        </div>
      ))}
      <div className="absolute inset-0 bg-[linear-gradient(to_right,rgb(16_11_11/.82),rgb(16_11_11/.45)_45%,rgb(16_11_11/.1)_80%),linear-gradient(to_bottom,rgb(16_11_11/.66),transparent_20%),linear-gradient(to_top,rgb(16_11_11/.75),transparent_60%)]" />
    </div>
  );
}
