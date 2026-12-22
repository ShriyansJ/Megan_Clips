import { ChevronLeft, ChevronRight, Pause, Play, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
/** Every sign-in-N.jpg in assets, by N. */
const FILES = Object.fromEntries(
  Object.entries(import.meta.glob<string>("../assets/sign-in-*.jpg", { eager: true, import: "default" })).map(([path, src]) => [Number(/(\d+)\.jpg$/.exec(path)![1]), src]),
);

/** The middle of her face in each photo, as percentages across and down it. The opening aims for it. */
const FACES = [
  [42, 30], [50, 21], [46, 38], [46, 50], [40, 19], [58, 38], [32, 32], [45, 50], [50, 19], [51, 29],
  [46, 37], [45, 36], [52, 21], [46, 37], [66, 28], [54, 17], [54, 42], [40, 30], [42, 18], [44, 25],
  [52, 34], [54, 36], [51, 33], [70, 25], [35, 33], [47, 19], [50, 13], [25, 23], [50, 27], [52, 39],
  [49, 41], [47, 21], [60, 12], [52, 21], [53, 38], [34, 32], [42, 32], [50, 45], [54, 17], [38, 30],
];

/** Photos of Megan, each with the point to keep in view when it's cropped to fit. */
export const PHOTOS = ([
  "46% 28%", "50% 36%", "44% 38%", "52% 42%", "45% 18%", "58% 30%", "33% 26%", "50% 45%", "53% 22%", "52% 32%",
  "54% 40%", "49% 35%", "50% 22%", "45% 35%", "48% 28%", "50% 12%", "50% 38%", "45% 25%", "45% 20%", "42% 22%",
  "55% 30%", "55% 30%", "40% 27%", "65% 25%", "34% 28%", "50% 15%", "45% 15%", "22% 28%", "52% 30%", "50% 34%",
  "50% 30%", "48% 30%", "55% 25%", "45% 22%", "62% 30%", "44% 32%", "45% 35%", "50% 40%", "50% 15%", "55% 25%",
]).map((focus, i) => ({ src: FILES[i + 1], focus, face: FACES[i] }));

/** The photos sharp enough to fill the sign-in screen. The rest are too small or soft at that size, but look fine behind the app. */
export const SHARP = [1, 9, 10, 12, 13, 16, 17, 18, 19, 22, 24, 28, 29, 31, 32, 33, 40].map((n) => n - 1);
export const SIGN_IN_PHOTOS = SHARP.map((i) => PHOTOS[i]);

/** Whether photo `i` of `count` is showing or next to the one that is: the only ones worth keeping in the page. */
export const nearby = (i: number, at: number, count = PHOTOS.length) => { const d = Math.abs(i - at); return d <= 1 || d === count - 1; };

const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Which photo is showing. Moves on by itself every `ms` while `playing`; going back or forward by hand restarts the wait. */
export function useSlideshow(start: number | (() => number), ms: number, playing = true, count = PHOTOS.length) {
  const [at, setAt] = useState(start);
  useEffect(() => {
    if (!playing || still()) return;
    const t = setTimeout(() => setAt((i) => (i + 1) % count), ms);
    return () => clearTimeout(t);
  }, [at, ms, playing, count]);
  const step = useCallback((by: number) => setAt((i) => (i + by + count) % count), [count]);
  return { at, step, show: setAt };
}

/** Round arrow for going back or forward through the photos. `small` sits in a row beside the dots. */
export const Arrow = ({ back, small, onClick, className = "" }: { back?: boolean; small?: boolean; onClick: () => void; className?: string }) => (
  <button type="button" aria-label={back ? "Previous photo" : "Next photo"} onClick={onClick}
    className={`grid shrink-0 place-items-center rounded-full bg-black/45 text-white/90 backdrop-blur-sm transition hover:bg-black/70 hover:text-white ${small ? "size-6" : "size-10"} ${className}`}>
    {back ? <ChevronLeft size={small ? 14 : 22} /> : <ChevronRight size={small ? 14 : 22} />}
  </button>
);

/** One dot per photo. Click a dot to jump to it. Left out once there are too many to fit; the arrows do the job then. */
export const Dots = ({ at, onPick }: { at: number; onPick: (i: number) => void }) => PHOTOS.length > 14 ? null : (
  <div className="flex flex-wrap gap-1.5">
    {PHOTOS.map((p, i) => (
      <button key={p.src} type="button" aria-label={`Photo ${i + 1}`} aria-current={i === at} onClick={() => onPick(i)} className="grid h-3 place-items-center">
        <span className={`h-1 rounded-full transition-all duration-500 ${i === at ? "w-6 bg-white/85" : "w-1.5 bg-white/30 hover:bg-white/60"}`} />
      </button>
    ))}
  </div>
);

/** Every photo of Megan, whole and large, one at a time. Arrows or the arrow keys go through them; it also plays as a slideshow. */
export function PhotosViewer({ onClose, start = 0, autoplay = true }: { onClose: () => void; /** Opens on this photo. */ start?: number; autoplay?: boolean }) {
  const [playing, setPlaying] = useState(autoplay);
  const { at, step, show } = useSlideshow(start, 5000, playing);
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    ref.current?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") close.current();
      else if (e.key === "ArrowLeft") step(-1);
      else if (e.key === "ArrowRight") step(1);
      else if (e.key === " " && !(e.target instanceof HTMLButtonElement)) setPlaying((p) => !p);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    addEventListener("keydown", key, true);
    return () => { removeEventListener("keydown", key, true); before?.focus?.(); };
  }, [step]);
  return createPortal(
    <div ref={ref} tabIndex={-1} role="dialog" aria-modal aria-label="Photos of Megan" className="fixed inset-0 z-40 animate-fade bg-black/95 outline-none">
      {PHOTOS.map((p, i) => nearby(i, at) && (
        <img key={p.src} src={p.src} alt={`Megan, photo ${i + 1} of ${PHOTOS.length}`} aria-hidden={i !== at} draggable={false}
          className={`pointer-events-none absolute inset-x-20 inset-y-16 m-auto max-h-[calc(100%-8rem)] max-w-[calc(100%-10rem)] rounded-lg object-contain transition-opacity duration-700 select-none ${i === at ? "opacity-100" : "opacity-0"}`} />
      ))}
      <div className="absolute inset-x-0 top-0 flex items-center justify-between px-5 py-4">
        <p className="text-white/70"><span className="font-medium text-white">Megan</span> · {at + 1} of {PHOTOS.length}</p>
        <div className="flex gap-2">
          <button type="button" className="btn btn-ghost btn-icon !text-white/80 hover:!text-white" aria-label={playing ? "Pause slideshow" : "Play slideshow"} onClick={() => setPlaying(!playing)}>{playing ? <Pause size={17} /> : <Play size={17} />}</button>
          <button type="button" className="btn btn-ghost btn-icon !text-white/80 hover:!text-white" aria-label="Close" onClick={onClose}><X size={18} /></button>
        </div>
      </div>
      <Arrow back onClick={() => step(-1)} className="absolute top-1/2 left-5 -translate-y-1/2 !bg-white/10 hover:!bg-white/20" />
      <Arrow onClick={() => step(1)} className="absolute top-1/2 right-5 -translate-y-1/2 !bg-white/10 hover:!bg-white/20" />
      <div className="absolute inset-x-0 bottom-5 flex justify-center"><Dots at={at} onPick={show} /></div>
    </div>,
    document.body,
  );
}
