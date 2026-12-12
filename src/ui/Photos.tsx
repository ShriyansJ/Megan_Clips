import { ChevronLeft, ChevronRight, Pause, Play, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import p1 from "../assets/sign-in-1.jpg";
import p2 from "../assets/sign-in-2.jpg";
import p3 from "../assets/sign-in-3.jpg";
import p4 from "../assets/sign-in-4.jpg";
import p5 from "../assets/sign-in-5.jpg";
import p6 from "../assets/sign-in-6.jpg";
import p7 from "../assets/sign-in-7.jpg";
import p8 from "../assets/sign-in-8.jpg";
import p9 from "../assets/sign-in-9.jpg";
import p10 from "../assets/sign-in-10.jpg";
import p11 from "../assets/sign-in-11.jpg";
import p12 from "../assets/sign-in-12.jpg";

/** Photos of Megan, each with the point to keep in view when it's cropped to fit. */
export const PHOTOS = [
  { src: p1, focus: "46% 28%" }, { src: p2, focus: "50% 36%" }, { src: p3, focus: "44% 38%" },
  { src: p4, focus: "52% 42%" }, { src: p5, focus: "45% 18%" }, { src: p6, focus: "58% 30%" },
  { src: p7, focus: "33% 26%" }, { src: p8, focus: "50% 45%" }, { src: p9, focus: "53% 22%" },
  { src: p10, focus: "52% 32%" }, { src: p11, focus: "54% 40%" }, { src: p12, focus: "49% 35%" },
];

const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Which photo is showing. Moves on by itself every `ms` while `playing`; going back or forward by hand restarts the wait. */
export function useSlideshow(start: number | (() => number), ms: number, playing = true) {
  const [at, setAt] = useState(start);
  useEffect(() => {
    if (!playing || still()) return;
    const t = setTimeout(() => setAt((i) => (i + 1) % PHOTOS.length), ms);
    return () => clearTimeout(t);
  }, [at, ms, playing]);
  const step = useCallback((by: number) => setAt((i) => (i + by + PHOTOS.length) % PHOTOS.length), []);
  return { at, step, show: setAt };
}

/** Round arrow for going back or forward through the photos. `small` sits in a row beside the dots. */
export const Arrow = ({ back, small, onClick, className = "" }: { back?: boolean; small?: boolean; onClick: () => void; className?: string }) => (
  <button type="button" aria-label={back ? "Previous photo" : "Next photo"} onClick={onClick}
    className={`grid shrink-0 place-items-center rounded-full bg-black/45 text-white/90 backdrop-blur-sm transition hover:bg-black/70 hover:text-white ${small ? "size-6" : "size-10"} ${className}`}>
    {back ? <ChevronLeft size={small ? 14 : 22} /> : <ChevronRight size={small ? 14 : 22} />}
  </button>
);

/** One dot per photo. Click a dot to jump to it. */
export const Dots = ({ at, onPick }: { at: number; onPick: (i: number) => void }) => (
  <div className="flex flex-wrap gap-1.5">
    {PHOTOS.map((p, i) => (
      <button key={p.src} type="button" aria-label={`Photo ${i + 1}`} aria-current={i === at} onClick={() => onPick(i)} className="grid h-3 place-items-center">
        <span className={`h-1 rounded-full transition-all duration-500 ${i === at ? "w-6 bg-white/85" : "w-1.5 bg-white/30 hover:bg-white/60"}`} />
      </button>
    ))}
  </div>
);

/** Every photo of Megan, whole and large, one at a time. Arrows or the arrow keys go through them; it also plays as a slideshow. */
export function PhotosViewer({ onClose }: { onClose: () => void }) {
  const [playing, setPlaying] = useState(true);
  const { at, step, show } = useSlideshow(0, 5000, playing);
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
      {PHOTOS.map((p, i) => (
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
