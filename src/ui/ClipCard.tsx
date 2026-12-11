import { Check, CircleAlert, Heart, HelpCircle } from "lucide-react";
import { memo, useEffect, useRef, useState, type MouseEvent } from "react";
import { fileUrl, type Clip } from "../lib/api";
import { bestLabel, bytes, clipTitle, clock, date } from "../lib/format";
import { openViewer, select, setFavourite, useGameMap, useStore } from "../lib/store";
import { Dot, gameColour } from "./bits";

export const thumbUrl = (cache: string, key: string) => fileUrl(`${cache}\\thumbs\\${key}.jpg`);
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

/** A muted, looping player that lets go of the file as soon as it is gone. */
export function Preview({ path, from, onFail }: { path: string; from: number; onFail: () => void }) {
  const [playing, setPlaying] = useState(false);
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const v = ref.current!;
    v.src = fileUrl(path);
    v.currentTime = from;
    return () => { v.removeAttribute("src"); v.load(); };
  }, [path, from]);
  return (
    <video ref={ref} muted loop autoPlay playsInline disablePictureInPicture onPlaying={() => setPlaying(true)} onError={(e) => { if (e.currentTarget.src) onFail(); }}
      className={`absolute inset-0 size-full object-cover transition-opacity duration-200 ${playing ? "opacity-100" : "opacity-0"}`} />
  );
}

/** The thumbnail, with a live preview on hover. Falls back to the filmstrip if the format won't play. */
export function ClipMedia({ clip }: { clip: Clip }) {
  const cache = useStore((s) => s.info!.cacheDir), enabled = useStore((s) => s.info!.settings.hoverPreview);
  const [over, setOver] = useState(false), [noVideo, setNoVideo] = useState(false), [broken, setBroken] = useState(false);
  const timer = useRef(0);
  const key = clip.cacheKey;
  useEffect(() => setBroken(false), [key]);
  useEffect(() => () => clearTimeout(timer.current), []);
  return (
    <div className="absolute inset-0" onPointerEnter={() => { if (enabled && key) timer.current = window.setTimeout(() => setOver(true), 220); }}
      onPointerLeave={() => { clearTimeout(timer.current); setOver(false); }}>
      {key && !broken
        ? <img src={thumbUrl(cache, key)} alt="" loading="lazy" decoding="async" onError={() => setBroken(true)} className="size-full object-cover" />
        : <div className="grid size-full place-items-center text-xs text-faint">
            {clip.indexState === "failed" ? <span className="flex items-center gap-1.5 text-bad"><CircleAlert size={14} />Could not be read</span> : clip.indexState === "running" ? "Reading clip…" : "Waiting for thumbnail"}
          </div>}
      {over && !noVideo && <Preview path={clip.path} from={previewFrom(clip)} onFail={() => setNoVideo(true)} />}
      {over && noVideo && key && <div className="strip-anim absolute inset-0" style={{ backgroundImage: `url("${stripUrl(cache, key)}")` }} />}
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
        {clip.duration != null && <span className="chip-on-media num pointer-events-none absolute right-2 bottom-2">{clock(clip.duration)}</span>}
        {note ? <span className="chip-on-media num pointer-events-none absolute bottom-2 left-2">{note}</span> : <Best clip={clip} className="pointer-events-none absolute bottom-2 left-2" />}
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

export const LIST_COLS = "grid grid-cols-[92px_minmax(140px,1fr)_minmax(100px,170px)_56px_68px_96px_28px] items-center gap-4";
export const ClipRow = memo(function ClipRow({ clip, list }: { clip: Clip; list: number[] }) {
  const { selected, hasSelection, onClick, onContextMenu } = useClipEvents(clip, list), title = useTitle(clip);
  return (
    <div role="button" tabIndex={0} aria-label={`Open ${title.text}`} onClick={onClick} onContextMenu={onContextMenu}
      onKeyDown={(e) => { if (e.target === e.currentTarget && e.key === "Enter") openViewer(clip.id, list); }}
      className={`group num -mx-3 h-full rounded-lg px-3 text-[13px] focus-visible:outline-offset-[-2px] ${LIST_COLS} ${selected ? "bg-accent-soft" : "hover:bg-white/[0.04]"}`}>
      <div className="clip-media !rounded-md"><ClipMedia clip={clip} /><div className="absolute top-1 left-1"><Pick clip={clip} list={list} selected={selected} show={hasSelection} /></div></div>
      <div className="min-w-0">
        <p className="flex items-center gap-2 font-medium" title={`${clip.name}.${clip.ext}`}><span className="truncate">{title.text}</span><Best clip={clip} className="shrink-0" /></p>
        {clip.tags.length > 0 && <p className="truncate text-xs text-accent">{clip.tags.map((t) => `#${t}`).join("  ")}</p>}
      </div>
      <GameLabel clip={clip} />
      <span className="text-right text-muted">{clock(clip.duration)}</span>
      <span className="text-right text-muted">{bytes(clip.size)}</span>
      <span className="text-right text-muted">{date(clip.recordedAt)}</span>
      <Fav clip={clip} className={clip.favourite ? "" : `text-faint ${reveal}`} />
    </div>
  );
});
