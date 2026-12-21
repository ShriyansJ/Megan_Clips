import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Check, ChevronDown, ChevronLeft, ChevronRight, Dices, ExternalLink, FolderOpen, Heart, Layers, Maximize, Minimize, Minimize2, Pause, Play, Plus, RotateCw, ScanEye, Scissors, Send, SkipForward, StepBack, StepForward, Volume2, VolumeX, X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { call, clipUrl, fileUrl, type Clip, type ClipDetail } from "../lib/api";
import { bestLabel, bytes, clipTitle, clock, dateTime, percent } from "../lib/format";
import { act, closeViewer, go, openMade, setPrefs, stepViewer, surprise, toast, useGameMap, useStore } from "../lib/store";
import { openDiscord } from "./Discord";
import { AskDialogs, CollectionPicker, GamePicker, type Ask } from "./Actions";
import { asking, Bar, Dot, gameColour, Popover, Select } from "./bits";
import { Name } from "./Brand";
import { Fav } from "./ClipCard";
import { revealCopy, useCopyOf } from "./Copies";
import { askRecycle, RecycleButton } from "./Recycle";
import { askRename, RenameButton } from "./Rename";

/** Start a little before the kill, so you see it happen. */
const LEAD = 1.5;
/** A kill this long after the one before is in a new round, as the kill-feed reader counts them. */
const NEW_ROUND = 35;
/** Kills split into rounds, each kill keeping its place in the clip. */
export const roundsOf = (kills: number[]) => kills.reduce<{ at: number; n: number }[][]>((out, at, n) => {
  const last = out[out.length - 1];
  if (last && at - last[last.length - 1].at < NEW_ROUND) last.push({ at, n }); else out.push([{ at, n }]);
  return out;
}, []);
const SPEEDS = [0.1, 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2].map((v) => ({ value: v, label: `${v}×` }));
/** The part of a clip to keep, in seconds. */
type Range = { start: number; end: number };
/** The shortest part worth keeping, as the backend allows. */
const SHORTEST = 0.5;
const seconds = (s: number) => `${+s.toFixed(1)} ${s === 1 ? "second" : "seconds"}`;

export function Viewer() {
  const viewer = useStore((s) => s.viewer)!;
  const clip = useStore((s) => s.byId.get(viewer.id));
  const [detail, setDetail] = useState<ClipDetail | null>(null), games = useGameMap();
  const stamp = clip && `${clip.id}|${clip.cacheKey}|${clip.gameId}|${clip.gameSource}|${clip.confidence}|${clip.aiState}|${clip.indexState}`;
  const collections = useStore((s) => s.collections), seeker = useRef<((t: number) => void) | null>(null);
  useEffect(() => {
    let live = true;
    call<ClipDetail>("clip_detail", { id: viewer.id }).then(async (d) => {
      if (live) setDetail(d);
      if (!live || !d.strip || d.stripExact) return;
      const strip = await call<string>("refine_strip", { id: viewer.id });
      if (live) setDetail((now) => now && { ...now, strip, stripExact: true });
    }).catch(console.error);
    return () => { live = false; };
  }, [viewer.id, stamp, collections]);
  useEffect(() => setDetail(null), [viewer.id]);
  useEffect(() => { void call("watching", { id: viewer.id }).catch(console.error); }, [viewer.id]);
  useEffect(() => () => void call("watching", { id: null }).catch(console.error), []);
  useEffect(() => { if (!clip) closeViewer(); }, [clip]); // the file was removed while open

  // The page behind is hidden while a clip is open, so hand the keyboard back to where it was.
  const before = useRef(document.activeElement as HTMLElement | null);
  useEffect(() => () => { requestAnimationFrame(() => before.current?.focus?.({ preventScroll: true })); }, []);

  // Kept here rather than in the player, so going to another clip doesn't leave full screen.
  const [full, setFull] = useState(false);
  const fullscreen = useCallback((on: boolean) => { setFull(on); void getCurrentWindow().setFullscreen(on); }, []);
  useEffect(() => () => { void getCurrentWindow().isFullscreen().then((f) => { if (f) void getCurrentWindow().setFullscreen(false); }); }, []);

  const at = viewer.list.indexOf(viewer.id);
  if (!clip) return null;
  return (
    <section aria-label={`Viewing ${clip.name}`} className="absolute inset-0 z-30 flex animate-fade flex-col">
      <div className="flex items-center gap-3 px-5 pb-3">
        <button className="btn btn-ghost btn-icon" aria-label="Close" title="Close (Esc)" onClick={closeViewer}><X size={18} /></button>
        <h1 className="min-w-0 flex-1 truncate text-[15px] font-semibold" title={clip.path}>{clipTitle(clip, clip.gameId != null ? games.get(clip.gameId)?.name : null).text}</h1>
        {viewer.surprise && <SurpriseBar id={clip.id} />}
        {viewer.list.length > 1 && (
          <div className="num flex items-center gap-1 text-muted">
            <button className="btn btn-ghost btn-icon" aria-label="Previous clip" title="Previous (P)" disabled={at <= 0} onClick={() => stepViewer(-1)}><ChevronLeft size={18} /></button>
            <span>{(at + 1).toLocaleString()} of {viewer.list.length.toLocaleString()}</span>
            <button className="btn btn-ghost btn-icon" aria-label="Next clip" title="Next (N)" disabled={!viewer.surprise && at >= viewer.list.length - 1} onClick={() => stepViewer(1)}><ChevronRight size={18} /></button>
          </div>
        )}
        <RenameButton id={clip.id} size={16} className="btn btn-ghost btn-icon" />
        <Fav clip={clip} size={18} className="btn btn-ghost btn-icon" />
        <RecycleButton id={clip.id} size={17} className="btn btn-ghost btn-icon" />
      </div>
      <div className="flex min-h-0 flex-1 gap-5 px-5 pb-5">
        <Player key={clip.id} clip={clip} detail={detail} startAt={viewer.at} seeker={seeker} full={full} fullscreen={fullscreen} goesOn={!!viewer.surprise && viewer.list.length > 1} />
        <Info clip={clip} detail={detail} seek={(t) => seeker.current?.(t)} />
      </div>
    </section>
  );
}

/** Says that clips are playing at random, and lets you keep it to your favourites. */
function SurpriseBar({ id }: { id: number }) {
  const only = useStore((s) => s.prefs.surpriseFavourites), any = useStore((s) => s.clips.some((c) => c.favourite));
  return (
    <div className="flex items-center gap-2.5">
      <span className="flex items-center gap-1.5 text-accent"><Dices size={16} /><span className="hidden font-medium lg:inline">Surprise me</span></span>
      <button className="btn !h-8" aria-pressed={only && any} disabled={!any} title={any ? "Play only clips you've hearted" : "Heart some clips first"} onClick={() => { setPrefs({ surpriseFavourites: !only }); surprise(id); }}>
        <Heart size={14} fill={only && any ? "currentColor" : "none"} />Favourites only</button>
    </div>
  );
}

/** `goesOn` plays the next clip when this one ends, instead of starting it again. */
function Player({ clip, detail, startAt, seeker, full, fullscreen, goesOn }: {
  clip: Clip; detail: ClipDetail | null; startAt?: number; seeker: RefObject<((t: number) => void) | null>; full: boolean; fullscreen: (on: boolean) => void; goesOn: boolean;
}) {
  const video = useRef<HTMLVideoElement>(null), frame = useRef<HTMLDivElement>(null), idle = useRef(0), resume = useRef(startAt ?? 0);
  const opened = useRef(clip.size); // its file isn't replaced while it's open here
  /** False until a click starts on the video itself, so double-clicking a card to open it does not also pause and go fullscreen. */
  const pressed = useRef(false);
  const [src, setSrc] = useState(clip.path), [mode, setMode] = useState<"ok" | "converting" | "failed">("ok");
  const [playing, setPlaying] = useState(false), [time, setTime] = useState(startAt ?? 0), [length, setLength] = useState(clip.duration ?? 0);
  const [speed, setSpeed] = useState(1), [quiet, setQuiet] = useState(full), [progress, setProgress] = useState(0), [problem, setProblem] = useState("");
  const volume = useStore((s) => s.prefs.volume), muted = useStore((s) => s.prefs.muted);
  const [trim, setTrim] = useState<Range | null>(null), [saving, setSaving] = useState(false), trimRef = useRef<Range | null>(null);
  trimRef.current = trim;

  useEffect(() => {
    const v = video.current!;
    v.src = src === clip.path ? clipUrl(src, opened.current) : fileUrl(src);
    v.currentTime = resume.current;
    void v.play().catch(() => { /* autoplay refused: the play button still works */ });
    return () => { v.pause(); v.removeAttribute("src"); v.load(); };
  }, [src]);
  useEffect(() => { video.current!.volume = volume; video.current!.muted = muted; }, [volume, muted]);
  useEffect(() => { video.current!.playbackRate = speed; }, [speed, src]);

  // Smooth playhead while playing; `timeupdate` alone only ticks four times a second.
  useEffect(() => {
    if (!playing) return;
    let id = requestAnimationFrame(function tick() {
      const v = video.current, r = trimRef.current;
      if (v) {
        if (r && v.currentTime >= r.end) v.currentTime = r.start; // while trimming, play only the part being kept
        setTime(v.currentTime);
      }
      id = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(id);
  }, [playing]);

  const fail = async () => {
    if (src !== clip.path) { setMode("failed"); return; }
    resume.current = video.current?.currentTime || resume.current;
    setMode("converting");
    const off = await listen<[number, number]>("proxy", (e) => e.payload[0] === clip.id && setProgress(e.payload[1]));
    try { setSrc(await call<string>("make_playable", { id: clip.id })); setMode("ok"); } catch (e) { setProblem(String(e)); setMode("failed"); }
    off();
  };

  const seek = useCallback((t: number) => {
    const v = video.current;
    if (!v) return;
    const to = Math.max(0, Math.min(t, (v.duration || length) - 0.001));
    v.currentTime = to;
    setTime(to);
  }, [length]);
  useEffect(() => { seeker.current = seek; return () => { seeker.current = null; }; }, [seek, seeker]);
  /** The next kill, going round to the first after the last. */
  const nextMoment = useCallback(() => {
    const starts = clip.moments.map((m) => Math.max(0, m - LEAD)), now = video.current?.currentTime ?? 0;
    if (starts.length) seek(starts.find((m) => m > now + 0.25) ?? starts[0]);
  }, [clip.moments, seek]);
  /** The kill before the one playing, going round to the last from the first. A second's grace, so it doesn't keep landing on the same one. */
  const lastMoment = useCallback(() => {
    const starts = clip.moments.map((m) => Math.max(0, m - LEAD)), now = video.current?.currentTime ?? 0;
    if (starts.length) seek([...starts].reverse().find((m) => m < now - 1) ?? starts[starts.length - 1]);
  }, [clip.moments, seek]);
  const rounds = roundsOf(clip.moments), biggest = Math.max(0, ...rounds.map((r) => r.length));
  const toggle = useCallback(() => {
    const v = video.current!, r = trimRef.current;
    if (!v.paused) return v.pause();
    if (r && (v.currentTime < r.start || v.currentTime >= r.end - 0.05)) v.currentTime = r.start;
    void v.play();
  }, []);
  const discord = useCallback(() => { video.current?.pause(); const r = trimRef.current; openDiscord(clip.id, r ? [r.start, r.end] : null); }, [clip.id]);
  const toggleTrim = useCallback(() => setTrim((r) => (r ? null : length > SHORTEST ? { start: 0, end: length } : null)), [length]);
  const mark = useCallback((edge: keyof Range) => {
    const t = video.current!.currentTime;
    setTrim((r) => r && (edge === "start" ? { ...r, start: Math.min(t, r.end - SHORTEST) } : { ...r, end: Math.max(t, r.start + SHORTEST) }));
  }, []);
  const saveTrim = async () => {
    const r = trimRef.current;
    if (!r) return;
    setSaving(true);
    try {
      const path = await call<string>("trim_clip", { id: clip.id, start: r.start, end: r.end });
      setTrim(null);
      toast(`Saved a trimmed copy (${seconds(r.end - r.start)})`, "ok", () => openMade(path));
    } catch (e) {
      toast(String(e), "bad");
    } finally {
      setSaving(false);
    }
  };
  const nudge = useCallback((frames: number) => { video.current!.pause(); seek(video.current!.currentTime + frames / (clip.fps || 60)); }, [seek, clip.fps]);
  /** Moves on, unless you're in the middle of something with this clip: then it plays again. */
  const ended = () => {
    if (!trimRef.current && !asking()) return stepViewer(1);
    seek(trimRef.current?.start ?? 0);
    void video.current!.play();
  };

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || (e.target as HTMLElement).closest?.("input:not([type=range]),textarea,[role=dialog]")) return;
      const v = video.current!, p = useStore.getState().prefs;
      const actions: Record<string, () => void> = {
        " ": toggle, k: toggle, ArrowLeft: () => seek(v.currentTime - 5), ArrowRight: () => seek(v.currentTime + 5), j: () => seek(v.currentTime - 10), l: () => seek(v.currentTime + 10),
        ",": () => nudge(-1), ".": () => nudge(1), m: () => setPrefs({ muted: !p.muted }), f: () => fullscreen(!full), n: () => stepViewer(1), p: () => stepViewer(-1), h: () => (e.shiftKey ? lastMoment() : nextMoment()),
        ArrowUp: () => setPrefs({ volume: Math.min(1, p.volume + 0.05), muted: false }), ArrowDown: () => setPrefs({ volume: Math.max(0, p.volume - 0.05) }),
        Home: () => seek(0), Escape: () => (trimRef.current ? setTrim(null) : full ? fullscreen(false) : closeViewer()),
        t: toggleTrim, i: () => mark("start"), o: () => mark("end"), d: discord, Delete: () => askRecycle([clip.id]), F2: () => askRename(clip.id),
      };
      const run = actions[e.key.length === 1 ? e.key.toLowerCase() : e.key];
      if (run) { e.preventDefault(); run(); }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [toggle, seek, nudge, fullscreen, full, nextMoment, lastMoment, toggleTrim, mark, discord]);

  const wake = () => { setQuiet(false); clearTimeout(idle.current); idle.current = window.setTimeout(() => setQuiet(true), 2200); };
  useEffect(() => () => clearTimeout(idle.current), []);
  const hide = full && quiet && playing;
  const button = "grid size-9 place-items-center rounded-lg text-text/85 hover:bg-white/10 hover:text-text shrink-0";
  return (
    <div className="@container flex min-w-0 flex-1 flex-col gap-3">
      {/* A flex column so a clip taller than 16:9 shrinks to fit, instead of pushing the controls off the screen. */}
      <div className="relative flex min-h-0 flex-col">
      {!full && <LiveGlow video={video} playing={playing} />}
      <div ref={frame} onPointerMove={wake} className={`${full ? "fixed inset-0 z-[70]" : "relative min-h-0 overflow-hidden rounded-xl"} flex flex-col bg-black ${hide ? "cursor-none" : ""}`}>
        <div className={`relative min-h-0 ${full ? "flex-1" : ""}`} style={full ? undefined : { aspectRatio: `${clip.width || 16} / ${clip.height || 9}` }}>
          <video ref={video} loop={!goesOn} playsInline disablePictureInPicture className="absolute inset-0 size-full object-contain" onClick={(e) => { if (e.detail === 1) pressed.current = true; if (pressed.current) toggle(); }} onDoubleClick={() => { if (pressed.current) fullscreen(!full); }}
            onEnded={ended} onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
            onLoadedMetadata={(e) => { if (isFinite(e.currentTarget.duration)) setLength(e.currentTarget.duration); if (!e.currentTarget.videoWidth) void fail(); }}
            onError={(e) => { if (e.currentTarget.getAttribute("src")) void fail(); }} />
          {mode !== "ok" && (
            <div className="absolute inset-0 grid place-items-center bg-black p-8 text-center">
              {mode === "converting"
                ? <div className="w-72"><p className="mb-1 font-medium">Preparing this clip for playback</p><p className="mb-4 text-muted">Its format can't be played directly, so <Name /> is making a temporary copy. The original is not touched.</p><Bar label="Converting" value={progress} /></div>
                : <div className="max-w-sm"><p className="mb-1 font-medium">This clip can't be played here</p><p className="mb-4 text-muted">{problem}</p><button className="btn" onClick={() => void act("open_clip_externally", { id: clip.id })}><ExternalLink size={15} />Open in default player</button></div>}
            </div>
          )}
        </div>
        <div className={`flex items-center gap-1 bg-[color-mix(in_srgb,var(--color-bg)_82%,black)] px-3 py-2 transition-opacity ${full ? "absolute inset-x-0 bottom-0 bg-black/80" : ""} ${hide ? "opacity-0" : ""}`}>
          <button className={button} aria-label={playing ? "Pause" : "Play"} title="Play or pause (Space)" onClick={toggle}>{playing ? <Pause size={19} fill="currentColor" strokeWidth={0} /> : <Play size={19} fill="currentColor" strokeWidth={0} />}</button>
          <button className={button} aria-label="Previous frame" title="Back one frame ( , )" onClick={() => nudge(-1)}><StepBack size={16} /></button>
          <button className={button} aria-label="Next frame" title="Forward one frame ( . )" onClick={() => nudge(1)}><StepForward size={16} /></button>
          {clip.moments.length > 0 && <button className={button} aria-label="Next kill" title="Next kill (H), previous kill (Shift+H)" onClick={nextMoment}><SkipForward size={16} /></button>}
          <button className={`${button} ${trim ? "!bg-accent-soft !text-accent" : ""}`} aria-label="Trim" aria-pressed={!!trim} title="Trim (T)" onClick={toggleTrim}><Scissors size={16} /></button>
          <button className={button} aria-label="Post on Discord" title={trim ? "Post the trimmed part on Discord (D)" : "Post on Discord (D)"} onClick={discord}><Send size={16} /></button>
          <span className="num mx-2 shrink-0 text-[13px] text-muted"><span className="text-text">{clock(time, true)}</span><span className="hidden @md:inline"> / {clock(length, true)}</span></span>
          <div className="relative mx-1 flex min-w-16 flex-1 items-center">
          <input type="range" aria-label="Seek" className="range relative" min={0} max={length || 1} step={0.01} value={Math.min(time, length || 1)} tabIndex={-1}
            style={{ "--v": `${(time / (length || 1)) * 100}%` } as CSSProperties} onChange={(e) => seek(Number(e.target.value))} />
          {length > 0 && rounds.map((r) => r.map((k) => <Tick key={k.n} at={k.at / length} label={`Kill ${k.n + 1}`} time={k.at} big={r.length === biggest && biggest >= 3} onClick={() => seek(Math.max(0, k.at - LEAD))} />))}</div>
          <button className={button} aria-label={muted ? "Unmute" : "Mute"} title="Mute (M)" onClick={() => setPrefs({ muted: !muted })}>{muted || volume === 0 ? <VolumeX size={17} /> : <Volume2 size={17} />}</button>
          <input type="range" aria-label="Volume" className="range hidden !w-20 shrink-0 @lg:block" min={0} max={1} step={0.01} value={muted ? 0 : volume} tabIndex={-1}
            style={{ "--v": `${(muted ? 0 : volume) * 100}%` } as CSSProperties} onChange={(e) => setPrefs({ volume: Number(e.target.value), muted: false })} />
          <Select label="Playback speed" value={speed} options={SPEEDS} onChange={setSpeed} className="btn-ghost !h-8 !px-2" />
          <button className={button} aria-label={full ? "Exit full screen" : "Full screen"} title="Full screen (F)" onClick={() => fullscreen(!full)}>{full ? <Minimize size={17} /> : <Maximize size={17} />}</button>
        </div>
      </div>
      </div>
      <Filmstrip detail={detail} moments={clip.moments} time={time} length={length} seek={seek} range={trim} onRange={(r) => { video.current?.pause(); setTrim(r); }} />
      {trim && <TrimBar range={trim} saving={saving} onMark={mark} onSave={() => void saveTrim()} onCancel={() => setTrim(null)} />}
    </div>
  );
}

/** The video's own colours spilling out around the player, following what's on screen. Drawn at 32 × 18 a few times
 *  a second; each frame is laid over the last at partial strength, so the light drifts instead of flickering. */
function LiveGlow({ video, playing }: { video: RefObject<HTMLVideoElement | null>; playing: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const v = video.current, g = ref.current?.getContext("2d");
    if (!v || !g) return;
    const draw = (strength: number) => {
      if (v.readyState < 2 || document.hidden) return;
      g.globalAlpha = strength;
      g.drawImage(v, 0, 0, 32, 18);
    };
    const now = () => draw(1);
    v.addEventListener("seeked", now);
    v.addEventListener("loadeddata", now);
    now();
    const t = playing ? setInterval(() => draw(0.35), 120) : 0;
    return () => { clearInterval(t); v.removeEventListener("seeked", now); v.removeEventListener("loadeddata", now); };
  }, [video, playing]);
  return <canvas ref={ref} width={32} height={18} aria-hidden className="live-glow pointer-events-none absolute -top-[10%] -left-[6%] h-[120%] w-[112%]" />;
}

/** A kill on the seek bar: click it to watch from just before. Kills in your best round stand taller. The bar's thumb
 *  is 13px wide, so its travel is inset by half of that. */
const Tick = ({ at, label, time, big, onClick }: { at: number; label: string; time: number; big: boolean; onClick: () => void }) => (
  <button tabIndex={-1} aria-label={`${label} at ${clock(time)}`} onClick={onClick} className="group absolute -top-[9px] z-10 grid h-[12px] w-[13px] -translate-x-1/2 place-items-end justify-center"
    style={{ left: `calc(6.5px + (100% - 13px) * ${at})` }}>
    <span className={`w-[4px] rounded-full bg-gold shadow-[0_0_0_1px_rgb(0_0_0/.45)] transition-[height,width] group-hover:w-[6px] ${big ? "h-[10px] group-hover:h-[12px]" : "h-[7px] group-hover:h-[10px]"}`} />
    <span className="num pointer-events-none absolute bottom-[calc(100%+6px)] left-1/2 hidden -translate-x-1/2 rounded-md bg-black/90 px-2 py-1 text-[11.5px] whitespace-nowrap text-text shadow-lg group-hover:block">{label}<span className="text-muted"> · {clock(time)}</span></span>
  </button>
);

function Filmstrip({ detail, moments, time, length, seek, range, onRange }: {
  detail: ClipDetail | null; moments: number[]; time: number; length: number; seek: (t: number) => void; range?: Range | null; onRange?: (r: Range) => void;
}) {
  const times = detail?.stripTimes ?? [];
  const ref = useRef<HTMLDivElement>(null);
  const at = (x: number) => { const r = ref.current!.getBoundingClientRect(); return Math.max(0, Math.min(length, ((x - r.left) / r.width) * length)); };
  const pct = (t: number) => `${(t / (length || 1)) * 100}%`;
  const strip = detail?.strip && times.length > 0;
  if (!strip && !range) return <div className="aspect-[160/9] w-full shrink-0 rounded-lg bg-panel" />;
  /** One end of the part being kept: drag it, or use the arrow keys (Shift for whole seconds). */
  const handle = (edge: keyof Range) => {
    const move = (t: number) => {
      const r = range!, next = edge === "start" ? { ...r, start: Math.max(0, Math.min(t, r.end - SHORTEST)) } : { ...r, end: Math.min(length, Math.max(t, r.start + SHORTEST)) };
      onRange?.(next);
      seek(next[edge]);
    };
    return (
      <div role="slider" tabIndex={0} aria-label={edge === "start" ? "Trim start" : "Trim end"} aria-valuemin={0} aria-valuemax={length} aria-valuenow={range![edge]} aria-valuetext={clock(range![edge], true)}
        onPointerDown={(e) => { e.stopPropagation(); e.currentTarget.setPointerCapture(e.pointerId); }} onPointerMove={(e) => { if (e.buttons === 1) { e.stopPropagation(); move(at(e.clientX)); } }}
        onKeyDown={(e) => { const d = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0; if (d) { e.preventDefault(); e.stopPropagation(); move(range![edge] + d * (e.shiftKey ? 1 : 0.1)); } }}
        className="group absolute inset-y-0 z-10 w-4 -translate-x-1/2 cursor-ew-resize touch-none focus-visible:outline-none" style={{ left: pct(range![edge]) }}>
        <span className="absolute inset-y-0 left-1/2 w-[5px] -translate-x-1/2 rounded-full bg-accent shadow-[0_0_0_1px_rgb(0_0_0/.55)] group-hover:w-[7px] group-focus-visible:w-[7px]" />
        <span className="absolute top-1/2 left-1/2 h-4 w-[3px] -translate-1/2 rounded-full bg-white/90" />
      </div>
    );
  };
  return (
    <div ref={ref} aria-label="Filmstrip" onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); seek(at(e.clientX)); }} onPointerMove={(e) => e.buttons === 1 && seek(at(e.clientX))}
      className={`relative flex aspect-[160/9] w-full shrink-0 touch-none overflow-hidden rounded-lg ${strip ? "" : "bg-panel"}`}>
      {strip && times.map((t, i) => (
        <div key={i} title={clock(t)} className="h-full flex-1 border-r border-black/60 bg-center opacity-85 transition-opacity last:border-0 hover:opacity-100"
          style={{ backgroundImage: `url("${fileUrl(detail!.strip!)}")`, backgroundSize: `${times.length * 100}% 100%`, backgroundPosition: `${(i / (times.length - 1)) * 100}% 50%` }} />
      ))}
      {moments.map((m, i) => <span key={i} aria-hidden className="pointer-events-none absolute inset-y-0 w-[2px] -translate-x-1/2 bg-gold/55" style={{ left: pct(m) }}><span className="absolute -left-[2px] top-0 h-2.5 w-[6px] rounded-b-full bg-gold" /></span>)}
      {range && <>
        <div aria-hidden className="pointer-events-none absolute inset-y-0 left-0 bg-black/70" style={{ width: pct(range.start) }} />
        <div aria-hidden className="pointer-events-none absolute inset-y-0 right-0 bg-black/70" style={{ left: pct(range.end) }} />
        <div aria-hidden className="pointer-events-none absolute inset-y-0 border-y-2 border-accent" style={{ left: pct(range.start), width: `calc(${pct(range.end)} - ${pct(range.start)})` }} />
        {handle("start")}{handle("end")}
      </>}
      <div className="pointer-events-none absolute inset-y-0 w-[3px] -translate-x-1/2 rounded-full bg-white shadow-[0_0_0_1px_rgb(0_0_0/.5)]" style={{ left: pct(time) }} />
    </div>
  );
}

/** Where the kept part starts and ends, and saving it as a new clip. */
function TrimBar({ range, saving, onMark, onSave, onCancel }: { range: Range; saving: boolean; onMark: (edge: keyof Range) => void; onSave: () => void; onCancel: () => void }) {
  const end = (edge: keyof Range, label: string, key: string) => (
    <div className="flex items-center gap-2">
      <span className="text-muted">{label}</span><span className="num min-w-14 font-medium">{clock(range[edge], true)}</span>
      <button className="btn !h-8 !px-2.5 text-xs" title={`Set the ${label.toLowerCase()} to where the video is now (${key})`} onClick={() => onMark(edge)}>Set here</button>
    </div>
  );
  return (
    <div className="flex flex-wrap items-center gap-x-5 gap-y-2 rounded-xl border border-line bg-white/[0.03] px-4 py-2.5">
      {end("start", "Start", "I")}{end("end", "End", "O")}
      <span className="num text-muted">Keeps {seconds(range.end - range.start)}</span>
      <span className="flex-1" />
      <span className="hidden text-faint @5xl:inline">Your original isn't changed</span>
      <button className="btn !h-9" onClick={onCancel} disabled={saving}>Cancel</button>
      <button className="btn btn-primary !h-9 !px-4" onClick={onSave} disabled={saving}><Scissors size={15} />{saving ? "Saving…" : "Save trimmed copy"}</button>
    </div>
  );
}

// ---------------------------------------------------------------- information panel

const Field = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="flex justify-between gap-4 py-[5px]"><dt className="shrink-0 text-muted">{label}</dt><dd className="num selectable min-w-0 text-right break-words">{children}</dd></div>
);
const CODECS: Record<string, string> = { hevc: "H.265", h264: "H.264", av1: "AV1", vp9: "VP9", aac: "AAC", opus: "Opus", mp3: "MP3" };
const codec = (c: string | null) => (c ? CODECS[c] ?? c.toUpperCase() : "None");

/** Your kills, by round when there's more than one, with the biggest round in honey. */
function KillList({ kills, seek }: { kills: number[]; seek: (t: number) => void }) {
  const rounds = roundsOf(kills), biggest = Math.max(...rounds.map((r) => r.length));
  const chip = (k: { at: number; n: number }, gold: boolean) => (
    <button key={k.n} className={`btn num !h-7 !px-2.5 text-xs ${gold ? "!border-gold/35 !text-gold" : ""}`} aria-label={`Go to kill ${k.n + 1} at ${clock(k.at)}`} onClick={() => seek(Math.max(0, k.at - LEAD))}>{clock(k.at)}</button>
  );
  if (rounds.length === 1) return <div className="flex flex-wrap gap-1.5">{rounds[0].map((k) => chip(k, false))}</div>;
  return (
    <ol className="space-y-2">
      {rounds.map((r, i) => {
        const gold = r.length === biggest && biggest >= 3;
        return (
          <li key={i}>
            <p className={`mb-1 text-[12.5px] ${gold ? "text-gold" : "text-faint"}`}>Round {i + 1} · {r.length === 1 ? "1 kill" : `${r.length} kills`}</p>
            <div className="flex flex-wrap gap-1.5">{r.map((k) => chip(k, gold))}</div>
          </li>
        );
      })}
    </ol>
  );
}

function Info({ clip, detail, seek }: { clip: Clip; detail: ClipDetail | null; seek: (t: number) => void }) {
  const games = useGameMap(), collections = useStore((s) => s.collections);
  const [pop, setPop] = useState<{ kind: "game" | "collection"; x: number; y: number } | null>(null), [ask, setAsk] = useState<Ask>(null);
  const copy = useCopyOf(clip.id);
  const game = clip.gameId != null ? games.get(clip.gameId) : null;
  const open = (kind: "game" | "collection") => (e: React.MouseEvent) => { const r = e.currentTarget.getBoundingClientRect(); setPop({ kind, x: r.left, y: r.bottom + 6 }); };
  const inside = collections.filter((c) => detail?.collections.includes(c.id));
  return (
    <aside aria-label="Clip information" className="w-[260px] shrink-0 space-y-5 lg:w-[300px] overflow-y-auto pr-1">
      <div>
        <h2 className="mb-2 font-medium text-muted">Game</h2>
        <button className="btn !h-10 w-full" aria-haspopup="menu" onClick={open("game")}>
          <Dot colour={gameColour(game)} /><span className="min-w-0 flex-1 truncate text-left">{game?.name ?? (clip.gameSource ? "Unsorted" : "Not recognised yet")}</span><ChevronDown size={15} className="opacity-60" />
        </button>
        <Recognition clip={clip} detail={detail} />
      </div>

      {clip.moments.length > 0 && (
        <div>
          <h2 className="mb-2 flex items-baseline justify-between font-medium text-muted">Your kills{bestLabel(clip.best) && <span className="font-semibold text-gold">{bestLabel(clip.best)}</span>}</h2>
          <KillList kills={clip.moments} seek={seek} />
          {clip.best! > clip.moments.length && clip.best! <= 6 && <p className="mt-2 text-[12.5px] text-faint">{clip.best! - clip.moments.length} more before this recording starts.</p>}
        </div>
      )}

      <div>
        <h2 className="mb-2 font-medium text-muted">Tags</h2>
        <div className="flex flex-wrap gap-1.5">
          {clip.tags.map((t) => (
            <span key={t} className="flex h-7 max-w-full items-center gap-1 rounded-md bg-accent-soft pr-1 pl-2.5 text-accent-ink"><span className="truncate">{t}</span>
              <button aria-label={`Remove tag ${t}`} className="grid size-5 shrink-0 place-items-center rounded hover:bg-white/10" onClick={() => void act("remove_tag", { ids: [clip.id], name: t })}><X size={12} /></button></span>
          ))}
          <button className="btn !h-7 !px-2 text-xs" onClick={() => setAsk({ kind: "tag", ids: [clip.id] })}><Plus size={13} />Add tag</button>
        </div>
      </div>

      <div>
        <h2 className="mb-2 font-medium text-muted">Collections</h2>
        <div className="flex flex-wrap gap-1.5">
          {inside.map((c) => <button key={c.id} className="btn !h-7 max-w-full !px-2.5 text-xs" onClick={() => go({ page: "collection", id: c.id })}><Layers size={13} /><span className="truncate">{c.name}</span></button>)}
          <button className="btn !h-7 !px-2 text-xs" onClick={open("collection")}><Plus size={13} />Add to collection</button>
        </div>
      </div>

      <div>
        <h2 className="mb-1 font-medium text-muted">Details</h2>
        <dl className="divide-y divide-line">
          <Field label="Filename">{clip.path.split(/[\\/]/).pop()}</Field>
          <Field label="Duration">{clock(clip.duration, true)}</Field>
          <Field label="Resolution">{clip.width ? `${clip.width} × ${clip.height}` : "Unknown"}</Field>
          <Field label="Frame rate">{clip.fps ? `${+clip.fps.toFixed(2)} fps` : "Unknown"}</Field>
          <Field label="Size">{bytes(clip.size)}</Field>
          <Field label="Format">{clip.ext.toUpperCase()}{detail && `, ${codec(detail.videoCodec)}`}</Field>
          {detail?.bitrate && <Field label="Bitrate">{(detail.bitrate / 1e6).toFixed(1)} Mbps</Field>}
          {detail && <Field label="Audio">{codec(detail.audioCodec)}{(detail.audioTracks ?? 0) > 1 && `, ${detail.audioTracks} tracks`}</Field>}
          <Field label="Date">{dateTime(clip.recordedAt)}</Field>
          {clip.sourceTitle && <Field label="Recorded from">{clip.sourceTitle}</Field>}
        </dl>
      </div>
      {detail?.indexError && <p className="rounded-lg bg-bad/10 p-3 text-bad">{detail.indexError}</p>}

      <div className="grid gap-1.5">
        <button className="btn !justify-start" onClick={() => go({ page: "similar", id: clip.id })}><ScanEye size={15} />Find similar clips</button>
        <button className="btn !justify-start" onClick={() => void act("reveal_clip", { id: clip.id })}><FolderOpen size={15} />Show in File Explorer</button>
        {copy && <button className="btn !justify-start" title={copy} onClick={() => revealCopy(copy)}><Minimize2 size={15} />Show smaller copy</button>}
      </div>
      {pop && (
        <Popover at={pop} onClose={() => setPop(null)} className="w-[280px]">
          {pop.kind === "game" ? <GamePicker ids={[clip.id]} onDone={() => setPop(null)} /> : <CollectionPicker ids={[clip.id]} onDone={() => setPop(null)} onNew={() => { setPop(null); setAsk({ kind: "collection", ids: [clip.id] }); }} />}
        </Popover>
      )}
      <AskDialogs ask={ask} onClose={() => setAsk(null)} />
    </aside>
  );
}

/** What the AI concluded and why. Says so plainly when it has not run. */
function Recognition({ clip, detail }: { clip: Clip; detail: ClipDetail | null }) {
  const [open, setOpen] = useState(false);
  const model = useStore((s) => s.info!.model.state), games = useGameMap();
  const p = detail?.prediction;
  const again = <button className="btn btn-ghost btn-icon !size-7" aria-label="Analyse again" title="Analyse again" onClick={() => void act("reanalyse", { ids: [clip.id] })}><RotateCw size={13} /></button>;
  if (clip.aiState === "running" || clip.aiState === "queued") {
    return <p className="mt-2 text-muted">{model === "ready" ? (clip.aiState === "running" ? "The AI is looking at this clip now." : "Waiting for AI recognition.") : "AI recognition is pending: the model is not installed."}</p>;
  }
  if (detail?.aiError) return <div className="mt-2 flex items-start gap-2 text-bad"><span className="flex-1">AI recognition failed: {detail.aiError}</span>{again}</div>;
  if (!p) return detail ? <div className="mt-2 flex items-center justify-between text-muted"><span>The AI has not looked at this clip.</span>{again}</div> : null;
  const best = p.evidence[0], agrees = p.gameId === clip.gameId, name = p.gameId != null ? games.get(p.gameId)?.name ?? best?.name : best?.name;
  return (
    <div className="mt-2.5">
      <div className="flex items-center gap-2">
        <p className="num flex-1 text-muted">
          {clip.gameSource === "manual" ? (agrees ? "Set by you. The AI agrees." : `Set by you. The AI guessed ${name}.`)
            : clip.gameId == null ? `Best guess is ${name}, at ${percent(p.confidence)}` : `AI confidence ${percent(p.confidence)}`}
        </p>
        {again}
      </div>
      {clip.gameSource !== "manual" && <Bar label="AI confidence" value={p.confidence} />}
      {clip.needsReview && (
        <div className="mt-3 rounded-lg bg-warn/10 p-3">
          <p>The AI isn't certain. Is this {game(clip, games)}?</p>
          <button className="btn mt-2.5 !h-8" onClick={() => void act("confirm_games", { ids: [clip.id] }, "Confirmed")}><Check size={14} />Yes, that's right</button>
        </div>
      )}
      {best && <button className="mt-2 text-accent hover:underline" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Hide reasons" : "Why?"}</button>}
      {open && (
        <ul className="num mt-2 space-y-3">
          {p.evidence.filter((e, i) => i === 0 || e.score > 0.02).map((e) => (
            <li key={e.gameId}>
              <div className="flex justify-between font-medium"><span>{e.name}</span><span>{percent(e.score)}</span></div>
              <ul className="mt-0.5 text-[12.5px] text-muted">
                <li>Vision: {percent(e.vision)} match across sampled frames</li>
                {e.textHits.length > 0 && <li>On-screen text: {e.textHits.join(", ")}</li>}
                {e.metadataHit && <li>File: {e.metadataHit}</li>}
                {e.corrections > 0 && <li>Looks like clips you sorted here</li>}
              </ul>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
const game = (c: Clip, games: Map<number, { name: string }>) => (c.gameId != null ? games.get(c.gameId)?.name : null) ?? "right";
