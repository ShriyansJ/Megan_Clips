import { Check, CircleAlert, Heart, HelpCircle } from "lucide-react";
import { memo, useEffect, useRef, useState, type MouseEvent, type PointerEvent } from "react";
import { clipUrl, fileUrl, type Clip } from "../lib/api";
import { bestLabel, bytes, clipTitle, clock, date } from "../lib/format";
import { openViewer, select, setFavourite, useGameMap, useStore } from "../lib/store";
import { Dot, gameColour } from "./bits";
import { RecycleButton } from "./Recycle";

export const thumbUrl = (cache: string, key: string) => fileUrl(`${cache}\\thumbs\\${key}.jpg`);
/** Frames in each filmstrip, side by side in one picture. The same as `STRIP_FRAMES` in media.rs. */
export const STRIP_FRAMES = 10;
export const stripUrl = (cache: string, key: string) => fileUrl(`${cache}\\strips\\${key}.jpg`);

export function useTitle(clip: Clip) {
  const games = useGameMap();
  return clipTitle(clip, clip.gameId != null ? games.get(clip.gameId)?.name : null);
}

export function GameLabel({ clip }: { clip: Clip }) {
  const games = useGameMap();
  const game = clip.gameId != null ? games.get(clip.gameId) : null;
  if (!game && clip.gameSource == null) {
    const text = { failed: "AI failed", running: "Analysing…", queued: "AI pending", done: "Not analysed", none: "Not analysed" }[clip.aiState];
    return <span className="truncate text-faint">{text}</span>;
  }
  return (
    <span className="flex min-w-0 items-center gap-1.5" title={clip.needsReview ? "The AI is not certain. Right-click to confirm or change it." : undefined}>
      <Dot colour={gameColour(game)} />
      <span className="truncate">{game?.name ?? "Unsorted"}</span>
      {clip.needsReview && <HelpCircle size={12} aria-label="Needs review" className="shrink-0 text-warn" />}
    </span>
  );
}

/** Previews of a good round start just before its first kill instead of with the run-up. */
export const previewFrom = (c: Clip) => ((c.best ?? 0) >= 3 && c.moments.length ? Math.max(0, c.moments[0] - 1.5) : 0);

/** Multi-kill badge, only for rounds worth pointing out. */
export function Best({ clip, className = "" }: { clip: Clip; className?: string }) {
  const label = bestLabel(clip.best);
  return label && <span title={`${clip.best! > 6 ? "Seven or more" : clip.best} kills in one round`} className={`chip-on-media num font-semibold ${clip.best! >= 5 ? "!bg-gold !text-[#2a1e05]" : "!text-gold"} ${className}`}>{label}</span>;
}

/** Marks a recording, a whole match, apart from clips of a moment. */
export const RecChip = ({ className = "" }: { className?: string }) => (
  <span title="A recording" className={`chip-on-media flex items-center gap-1.5 font-medium ${className}`}><span aria-hidden className="size-1.5 rounded-full bg-rec" />Recording</span>
);

/** A muted, looping player that lets go of the file as soon as it is gone. `scrub`, a share of the clip, moves it there. */
export function Preview({ path, size, from, onFail, scrub }: { path: string; size: number; from: number; onFail: () => void; scrub?: number | null }) {
  const [playing, setPlaying] = useState(false);
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const v = ref.current!;
    v.src = clipUrl(path, size);
    v.currentTime = from;
    return () => { v.removeAttribute("src"); v.load(); };
  }, [path, size, from]);
  useEffect(() => {
    const v = ref.current!;
    if (scrub != null && v.duration && !v.seeking) v.currentTime = scrub * v.duration;
  }, [scrub]);
  return (
    <video ref={ref} muted loop autoPlay playsInline disablePictureInPicture onPlaying={() => setPlaying(true)} onError={(e) => { if (e.currentTarget.src) onFail(); }}
      className={`absolute inset-0 size-full object-cover transition-opacity duration-200 ${playing ? "opacity-100" : "opacity-0"}`} />
  );
}

/** Sideways movement before pointing at a card counts as scrubbing rather than just arriving. */
const SCRUB_AFTER_PX = 10;
/** After the pointer rests this long, the live preview carries on from the scrubbed moment. */
const SCRUB_REST_MS = 650;

/** The thumbnail, with a live preview on hover. Moving sideways across it scrubs through the clip using its filmstrip,
 *  then the preview plays on from there. Falls back to the filmstrip if the format won't play. */
export function ClipMedia({ clip }: { clip: Clip }) {
  const cache = useStore((s) => s.info!.cacheDir), enabled = useStore((s) => s.info!.settings.hoverPreview);
  const [over, setOver] = useState(false), [noVideo, setNoVideo] = useState(false), [broken, setBroken] = useState(false);
  const [scrub, setScrub] = useState<number | null>(null), [moving, setMoving] = useState(false);
  const timer = useRef(0), rest = useRef(0), entered = useRef<number | null>(null);
  const key = clip.cacheKey;
  const live = over && !noVideo;
  useEffect(() => setBroken(false), [key]);
  useEffect(() => () => { clearTimeout(timer.current); clearTimeout(rest.current); }, []);
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (!key || e.pointerType === "touch") return;
    const r = e.currentTarget.getBoundingClientRect();
    if (entered.current == null) entered.current = e.clientX;
    if (scrub == null && Math.abs(e.clientX - entered.current) < SCRUB_AFTER_PX) return;
    setScrub(Math.max(0, Math.min(0.999, (e.clientX - r.left) / r.width)));
    setMoving(true);
    clearTimeout(rest.current);
    rest.current = window.setTimeout(() => setMoving(false), SCRUB_REST_MS);
  };
  const frame = scrub == null ? 0 : Math.floor(scrub * STRIP_FRAMES);
  return (
    <div className="absolute inset-0" onPointerMove={move}
      onPointerEnter={() => { if (enabled && key) timer.current = window.setTimeout(() => setOver(true), 220); }}
      onPointerLeave={() => { clearTimeout(timer.current); clearTimeout(rest.current); setOver(false); setScrub(null); setMoving(false); entered.current = null; }}>
      {key && !broken
        ? <img src={thumbUrl(cache, key)} alt="" loading="lazy" decoding="async" onError={() => setBroken(true)} className="size-full object-cover" />
        : <div className="grid size-full place-items-center text-xs text-faint">
            {clip.indexState === "failed" ? <span className="flex items-center gap-1.5 text-bad"><CircleAlert size={14} />Could not be read</span> : clip.indexState === "running" ? "Reading clip…" : "Waiting for thumbnail"}
          </div>}
      {live && <Preview path={clip.path} size={clip.size} from={previewFrom(clip)} onFail={() => setNoVideo(true)} scrub={scrub} />}
      {over && noVideo && key && scrub == null && <div className="strip-anim absolute inset-0" style={{ backgroundImage: `url("${stripUrl(cache, key)}")` }} />}
      {scrub != null && key && (moving || !live) && (
        <div className="absolute inset-0" style={{ backgroundImage: `url("${stripUrl(cache, key)}")`, backgroundSize: `${STRIP_FRAMES * 100}% 100%`, backgroundPosition: `${(frame / (STRIP_FRAMES - 1)) * 100}% 50%` }} />
      )}
      {scrub != null && (
        <div aria-hidden className="pointer-events-none absolute inset-x-[4%] bottom-[4%] h-1 overflow-hidden rounded-full bg-black/65 shadow-[0_0_0_1px_rgb(0_0_0/.35)]">
          <div className="h-full rounded-full bg-accent" style={{ width: `${scrub * 100}%` }} />
        </div>
      )}
    </div>
  );
}

function useClipEvents(clip: Clip, list: number[]) {
  const hasSelection = useStore((s) => s.selected.size > 0), selected = useStore((s) => s.selected.has(clip.id));
  return {
    selected, hasSelection,
    onClick: (e: MouseEvent) => {
      if (e.shiftKey) select(clip.id, list, "range");
      else if (e.ctrlKey || hasSelection) select(clip.id, list, "toggle");
      else openViewer(clip.id, list);
    },
    onContextMenu: (e: MouseEvent) => {
      e.preventDefault();
      const s = useStore.getState();
      const ids = s.selected.has(clip.id) ? [...s.selected] : [clip.id];
      useStore.setState({ menu: { x: e.clientX, y: e.clientY, ids, collection: s.route.page === "collection" ? s.route.id : undefined } });
    },
  };
}

function Pick({ clip, list, selected, show }: { clip: Clip; list: number[]; selected: boolean; show: boolean }) {
  return (
    <button role="checkbox" aria-checked={selected} aria-label={`Select ${clip.name}`}
      onClick={(e) => { e.stopPropagation(); select(clip.id, list, e.shiftKey ? "range" : "toggle"); }}
      className={`grid size-[22px] place-items-center rounded-md border transition-opacity ${selected ? "border-transparent bg-accent-2 text-white" : "border-white/50 bg-black/45 text-transparent hover:border-white"} ${selected || show ? "opacity-100" : "opacity-0 group-hover:opacity-100 focus-visible:opacity-100"}`}>
      <Check size={14} strokeWidth={3} />
    </button>
  );
}

export function Fav({ clip, className = "", size = 16 }: { clip: Clip; className?: string; size?: number }) {
  return (
    <button aria-pressed={clip.favourite} aria-label={clip.favourite ? "Remove from favourites" : "Add to favourites"}
      onClick={(e) => { e.stopPropagation(); void setFavourite([clip.id], !clip.favourite); }} className={`grid place-items-center ${className}`}>
      <Heart size={size} fill={clip.favourite ? "currentColor" : "none"} className={`transition-transform active:scale-75 ${clip.favourite ? "text-accent" : ""}`} />
    </button>
  );
}

const reveal = "opacity-0 group-hover:opacity-100 focus-visible:opacity-100";

/** `at` opens the clip at a moment; `note` explains why it is being shown. */
export const ClipCard = memo(function ClipCard({ clip, list, note, at }: { clip: Clip; list: number[]; note?: string; at?: number }) {
  const { selected, hasSelection, onClick, onContextMenu } = useClipEvents(clip, list), title = useTitle(clip);
  return (
    <article className="group min-w-0" onContextMenu={onContextMenu}>
      <div role="button" tabIndex={0} aria-label={`Open ${title.text}`}
        onClick={(e) => (at != null && !hasSelection && !e.ctrlKey && !e.shiftKey ? openViewer(clip.id, list, at) : onClick(e))}
        onKeyDown={(e) => { if (e.target === e.currentTarget && e.key === "Enter") openViewer(clip.id, list, at); }}
        className={`clip-media clip-edge ring-offset-2 ring-offset-bg ${selected ? "ring-2 ring-accent" : ""}`}>
        <div className="absolute inset-0 transition-transform duration-500 ease-out group-hover:scale-[1.04]"><ClipMedia clip={clip} /></div>
        <div className="absolute top-2 left-2"><Pick clip={clip} list={list} selected={selected} show={hasSelection} /></div>
        <Fav clip={clip} className={`chip-on-media absolute top-2 right-2 size-7 !p-0 transition-opacity hover:bg-black ${clip.favourite ? "" : reveal}`} />
        {!hasSelection && <RecycleButton id={clip.id} size={14} className={`chip-on-media absolute top-2 right-10 size-7 !p-0 transition-opacity hover:bg-black ${reveal}`} />}
        {clip.duration != null && <span className="chip-on-media num pointer-events-none absolute right-2 bottom-2">{clock(clip.duration)}</span>}
        <div className="pointer-events-none absolute bottom-2 left-2 flex items-center gap-1.5">
          {clip.recording && <RecChip />}
          {note ? <span className="chip-on-media num">{note}</span> : <Best clip={clip} />}
        </div>
      </div>
      <p className="num mt-2.5 truncate font-medium" title={`${clip.name}.${clip.ext}`}>{title.text}</p>
      <div className="num mt-0.5 flex items-center gap-2 text-[12.5px] text-muted">
        <GameLabel clip={clip} />
        {!title.dated && <span className="shrink-0 text-faint">{date(clip.recordedAt)}</span>}
        {clip.tags.length > 0 && <span className="min-w-0 truncate text-accent" title={clip.tags.join(", ")}>#{clip.tags[0]}{clip.tags.length > 1 && ` +${clip.tags.length - 1}`}</span>}
      </div>
    </article>
  );
});

export const LIST_COLS = "grid grid-cols-[92px_minmax(140px,1fr)_minmax(100px,170px)_56px_68px_96px_60px] items-center gap-4";
export const ClipRow = memo(function ClipRow({ clip, list }: { clip: Clip; list: number[] }) {
  const { selected, hasSelection, onClick, onContextMenu } = useClipEvents(clip, list), title = useTitle(clip);
  return (
    <div role="button" tabIndex={0} aria-label={`Open ${title.text}`} onClick={onClick} onContextMenu={onContextMenu}
      onKeyDown={(e) => { if (e.target === e.currentTarget && e.key === "Enter") openViewer(clip.id, list); }}
      className={`group num -mx-3 h-full rounded-lg px-3 text-[13px] focus-visible:outline-offset-[-2px] ${LIST_COLS} ${selected ? "bg-accent-soft" : "hover:bg-white/[0.04]"}`}>
      <div className="clip-media !rounded-md"><ClipMedia clip={clip} /><div className="absolute top-1 left-1"><Pick clip={clip} list={list} selected={selected} show={hasSelection} /></div></div>
      <div className="min-w-0">
        <p className="flex items-center gap-2 font-medium" title={`${clip.name}.${clip.ext}`}><span className="truncate">{title.text}</span>{clip.recording && <RecChip className="shrink-0" />}<Best clip={clip} className="shrink-0" /></p>
        {clip.tags.length > 0 && <p className="truncate text-xs text-accent">{clip.tags.map((t) => `#${t}`).join("  ")}</p>}
      </div>
      <GameLabel clip={clip} />
      <span className="text-right text-muted">{clock(clip.duration)}</span>
      <span className="text-right text-muted">{bytes(clip.size)}</span>
      <span className="text-right text-muted">{date(clip.recordedAt)}</span>
      <div className="flex items-center justify-end gap-3">
        {!hasSelection && <RecycleButton id={clip.id} className={`text-faint hover:text-text ${reveal}`} />}
        <Fav clip={clip} className={clip.favourite ? "" : `text-faint ${reveal}`} />
      </div>
    </div>
  );
});
