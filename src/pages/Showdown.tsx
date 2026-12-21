import { ArrowDown, ArrowLeft, ArrowRight, Layers, Maximize2, RotateCcw, Undo2, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { call, clipUrl, type Clip } from "../lib/api";
import { clock, date, plural } from "../lib/format";
import { nextPair, playable, ranking, topOf, TOP, type Pair, type Ranked, type ShowdownPick } from "../lib/pick";
import { act, go, openViewer, setPrefs, useStore } from "../lib/store";
import { AskDialogs, type Ask } from "../ui/Actions";
import { asking, Confirm, Dot, Empty, PageHead, Select } from "../ui/bits";
import { Best, Fav, GameLabel, previewFrom, stripUrl, thumbUrl, useTitle } from "../ui/ClipCard";

type From = "all" | "favourites" | "best";
/** How long the clip you picked is lit up before the next two arrive. */
const REVEAL_MS = 750;
/** Playing breaks off when Windows resets the graphics card. How often to pick it up again, and how long to wait first. */
const RETRIES = 3, RETRY_MS = 900;

/** Two clips at a time, you pick the better one, and your own top ten builds up from that. */
export function Showdown() {
  const clips = useStore((s) => s.clips), byId = useStore((s) => s.byId), games = useStore((s) => s.games), chosenFrom = useStore((s) => s.prefs.showdown);
  const hasBest = clips.some((c) => (c.best ?? 0) >= 3);
  // A game that has gone since you chose it, or best rounds when there are none, falls back to everything.
  const game = games.some((g) => g.id === chosenFrom.game) ? chosenFrom.game : "any", from: From = chosenFrom.from === "best" && !hasBest ? "all" : chosenFrom.from;
  const pool = useMemo(() => clips.filter((c) => playable(c) && (game === "any" || c.gameId === game) && (from === "all" || (from === "favourites" ? c.favourite : (c.best ?? 0) >= 3))).map((c) => c.id), [clips, game, from]);
  const inPool = useMemo(() => new Set(pool), [pool]);

  const [picks, setPicks] = useState<ShowdownPick[] | null>(null), [pair, setPair] = useState<Pair | null>(null), [error, setError] = useState("");
  const [won, setWon] = useState<{ side: 0 | 1; place: number } | null>(null), [past, setPast] = useState<{ id: number; pair: Pair }[]>([]);
  const [ask, setAsk] = useState<Ask>(null), [clearing, setClearing] = useState(false), busy = useRef(false);
  useEffect(() => { call<ShowdownPick[]>("showdown_picks").then(setPicks, (e) => setError(String(e))); }, []);
  // The first two, and two others when one of these leaves the pool: you chose a different game, or deleted it.
  useEffect(() => {
    if (picks) setPair((now) => (now && now.every((id) => inPool.has(id)) ? now : nextPair(pool, picks, null)));
  }, [picks == null, pool, inPool]);

  const ranked = useMemo(() => ranking(picks ?? [], inPool), [picks, inPool]), top = useMemo(() => topOf(ranked), [ranked]);

  const pick = useCallback(async (side: 0 | 1) => {
    if (!pair || !picks || busy.current) return;
    busy.current = true;
    const winner = pair[side], loser = pair[side === 0 ? 1 : 0];
    const place = topOf(ranking([...picks, { id: Infinity, winner, loser }], inPool)).findIndex((r) => r.id === winner) + 1;
    setWon({ side, place });
    const [id] = await Promise.all([act<number>("add_showdown_pick", { winner, loser }), new Promise((r) => setTimeout(r, REVEAL_MS))]);
    if (id != null) {
      const now = [...picks, { id, winner, loser }];
      setPicks(now);
      setPast((p) => [...p, { id, pair }]);
      setPair(nextPair(pool, now, pair));
    }
    setWon(null);
    busy.current = false;
  }, [pair, picks, pool, inPool]);
  const skip = useCallback(() => { if (pair && picks && !busy.current) setPair(nextPair(pool, picks, pair)); }, [pair, picks, pool]);
  const undo = useCallback(async () => {
    const last = past.at(-1);
    if (!last || busy.current) return;
    busy.current = true;
    if ((await act("undo_showdown_pick", { id: last.id })) !== undefined) {
      setPicks((p) => p!.filter((x) => x.id !== last.id));
      setPast((p) => p.slice(0, -1));
      if (last.pair.every((id) => inPool.has(id))) setPair(last.pair);
    }
    busy.current = false;
  }, [past, inPool]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.altKey || e.repeat || useStore.getState().viewer || asking() || (e.target as HTMLElement).closest?.("input:not([type=range]),textarea")) return;
      const run = e.ctrlKey ? (e.key.toLowerCase() === "z" ? () => void undo() : null) : { ArrowLeft: () => void pick(0), ArrowRight: () => void pick(1), ArrowDown: skip }[e.key];
      if (run) { e.preventDefault(); run(); }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [pick, skip, undo]);

  const setFrom = (p: Partial<typeof chosenFrom>) => setPrefs({ showdown: { game, from, ...p } });
  const gameName = game === "any" ? null : games.find((g) => g.id === game)!.name;
  const total = picks?.length ?? 0, met = ranked.length;
  const a = pair && byId.get(pair[0]), b = pair && byId.get(pair[1]);
  return (
    <div data-scroller className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Clip Showdown" sub={total ? `${plural(total, "pick")} so far. ${met.toLocaleString()} of ${plural(pool.length, "clip")} seen.` : "Which clip is better? Keep picking and your top 10 builds up."}>
        <Select<number | "any"> label="Game" value={game} active={game !== "any"} options={[{ value: "any", label: "All games" }, ...games.filter((g) => g.enabled).map((g) => ({ value: g.id, label: g.name, icon: <Dot colour={g.colour} /> }))]} onChange={(v) => setFrom({ game: v })} />
        <Select<From> label="Clips" value={from} active={from !== "all"} options={[{ value: "all", label: "Every clip" }, { value: "favourites", label: "Favourites" }, ...(hasBest ? [{ value: "best" as const, label: "3K or better" }] : [])]} onChange={(v) => setFrom({ from: v })} />
      </PageHead>

      {error ? <Empty title="Clip Showdown couldn't open">{error}</Empty> : !picks ? null : !a || !b ? (
        <div className="h-72"><Empty title={pool.length === 1 ? "Only one clip here" : "No clips here yet"}
          action={game !== "any" || from !== "all" ? <button className="btn" onClick={() => setPrefs({ showdown: { game: "any", from: "all" } })}>Use every clip</button> : <button className="btn" onClick={() => go({ page: "clips" })}>Browse clips</button>}>
          A showdown needs at least two clips{gameName ? ` from ${gameName}` : ""}{from === "favourites" ? " in your favourites" : ""}. Recordings of whole matches don't take part.</Empty></div>
      ) : <>
        <Arena key={pair.join()} clips={[a, b]} won={won} places={[a, b].map((c) => top.findIndex((r) => r.id === c.id) + 1) as Pair} fresh={[a, b].map((c) => !ranked.some((r) => r.id === c.id)) as [boolean, boolean]} onPick={(s) => void pick(s)} />
        <div className="mt-4 flex justify-center gap-2">
          <button className="btn backdrop-blur-md" onClick={skip} disabled={!!won}>Can't decide<Key><ArrowDown size={11} /></Key></button>
          <button className="btn backdrop-blur-md" onClick={() => void undo()} disabled={!past.length || !!won} title="Take back your last pick (Ctrl+Z)"><Undo2 size={15} />Undo</button>
        </div>
      </>}

      {picks && pool.length > 1 && (
        <section className="px-7 pt-7 pb-12">
          <div className="mb-3.5 flex min-h-8 flex-wrap items-center justify-between gap-3">
            <h2 className="h-sec">Your top {TOP}{gameName && ` in ${gameName}`}</h2>
            <div className="flex gap-2">
              {total > 0 && <button className="btn btn-ghost" onClick={() => setClearing(true)}><RotateCcw size={14} />Start over</button>}
              {top.length > 1 && <button className="btn" onClick={() => setAsk({ kind: "collection", ids: top.map((r) => r.id), name: freeName(`My top ${top.length}${gameName ? ` ${gameName}` : ""}`) })}><Layers size={15} />Save as collection</button>}
            </div>
          </div>
          <Board top={top} slots={Math.min(TOP, pool.length)} />
        </section>
      )}
      <AskDialogs ask={ask} onClose={() => setAsk(null)} />
      {clearing && <Confirm title="Start over?" action="Forget my picks" body={`This forgets all ${plural(total, "pick")}, for every game, and empties your top ${TOP}. Your clips and collections aren't touched.`} onClose={() => setClearing(false)}
        onYes={async () => { if ((await act("clear_showdown")) === undefined) return; setPicks([]); setPast([]); setPair(nextPair(pool, [], pair)); }} />}
    </div>
  );
}

/** A name no collection has yet. */
function freeName(name: string) {
  const taken = new Set(useStore.getState().collections.map((c) => c.name.toLowerCase()));
  for (let i = 1; ; i++) { const n = i === 1 ? name : `${name} (${i})`; if (!taken.has(n.toLowerCase())) return n; }
}

const Key = ({ children }: { children: ReactNode }) => <kbd className="grid h-5 min-w-5 place-items-center rounded-[5px] border border-line-2 bg-black/25 px-1 font-sans text-[11px] text-muted">{children}</kbd>;

/** The two clips. Only as wide as leaves room for the buttons under them, however big the window is. */
function Arena({ clips, won, places, fresh, onPick }: { clips: [Clip, Clip]; won: { side: 0 | 1; place: number } | null; places: Pair; fresh: [boolean, boolean]; onPick: (side: 0 | 1) => void }) {
  const [heard, setHeard] = useState<0 | 1 | null>(null), sides = [0, 1] as const;
  return (
    <div className="mx-auto w-full max-w-[calc((100vh-380px)*3.56+80px)] min-w-0 animate-in px-7">
      <div className="relative grid grid-cols-2 gap-6">
        {sides.map((s) => (
          <Side key={s} clip={clips[s]} name={s === 0 ? "left" : "right"} heard={heard === s} state={!won ? null : won.side === s ? "won" : "lost"} place={won?.place ?? 0} onHear={(on) => setHeard((h) => (on ? s : h === s ? null : h))} onPick={() => onPick(s)}
            chip={places[s] ? `Your #${places[s]}` : fresh[s] ? "New" : null} />
        ))}
        <span aria-hidden className={`pointer-events-none absolute inset-0 m-auto grid size-13 place-items-center rounded-full border-[3px] border-bg bg-accent-2 font-display text-[15px] font-semibold tracking-[-0.02em] text-white shadow-[0_6px_24px_rgb(0_0_0/.5)] transition-[opacity,scale] duration-200 ${won ? "scale-75 opacity-0" : ""}`}>vs</span>
      </div>
      <div className="mt-3 grid grid-cols-2 gap-6">{sides.map((s) => <Caption key={s} clip={clips[s]} side={s} disabled={!!won} onPick={() => onPick(s)} />)}</div>
    </div>
  );
}

function Side({ clip, name, heard, state, place, chip, onHear, onPick }: { clip: Clip; name: string; heard: boolean; state: "won" | "lost" | null; place: number; chip: string | null; onHear: (on: boolean) => void; onPick: () => void }) {
  const video = useRef<HTMLVideoElement>(null), cache = useStore((s) => s.info!.cacheDir);
  const volume = useStore((s) => s.prefs.volume), muted = useStore((s) => s.prefs.muted), resting = useStore((s) => s.viewer != null || s.saver || s.gaming);
  const [time, setTime] = useState(0), [length, setLength] = useState(clip.duration ?? 0), [noVideo, setNoVideo] = useState(false);
  const retried = useRef(0), retry = useRef(0);
  const audible = heard && !muted && !resting;
  useEffect(() => {
    const v = video.current!;
    v.src = clipUrl(clip.path, clip.size);
    v.currentTime = previewFrom(clip);
    return () => { clearTimeout(retry.current); v.removeAttribute("src"); v.load(); };
  }, [clip.id]);
  const failed = () => {
    const v = video.current!;
    if (!v.getAttribute("src")) return;
    if (v.error?.code !== MediaError.MEDIA_ERR_DECODE || retried.current >= RETRIES) return setNoVideo(true);
    const at = v.currentTime;
    retried.current++;
    retry.current = window.setTimeout(() => {
      v.load();
      v.currentTime = at;
      const s = useStore.getState();
      if (!s.viewer && !s.saver && !s.gaming) void v.play().catch(() => { /* failing again comes back here */ });
    }, RETRY_MS);
  };
  useEffect(() => { const v = video.current!; v.volume = volume; v.muted = !audible; }, [volume, audible]);
  useEffect(() => { const v = video.current!; if (resting) v.pause(); else void v.play().catch(() => { /* replaced before it could start */ }); }, [resting]);
  const Sound = audible ? Volume2 : VolumeX;
  return (
    <div onPointerEnter={() => onHear(true)} onPointerLeave={() => onHear(false)}
      className={`clip-media !bg-black transition-[opacity,scale,box-shadow] duration-300 ${state === "won" ? "z-10 scale-[1.015] shadow-[0_0_0_3px_var(--color-accent),0_12px_60px_-6px_color-mix(in_srgb,var(--color-accent-2)_75%,transparent)]" : state === "lost" ? "scale-[0.97] opacity-30" : "clip-edge"}`}>
      <button aria-label={`Pick the ${name} clip, ${clip.name}`} onClick={onPick} className="absolute inset-0 rounded-[inherit] focus-visible:outline-offset-[-3px]">
        <img src={thumbUrl(cache, clip.cacheKey!)} alt="" className="absolute inset-0 size-full object-contain" />
        <video ref={video} muted loop playsInline disablePictureInPicture className={`absolute inset-0 size-full object-contain ${noVideo ? "hidden" : ""}`} onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
          onLoadedMetadata={(e) => { if (isFinite(e.currentTarget.duration)) setLength(e.currentTarget.duration); if (!e.currentTarget.videoWidth) setNoVideo(true); }} onError={failed} />
        {noVideo && <span className="strip-anim absolute inset-0" style={{ backgroundImage: `url("${stripUrl(cache, clip.cacheKey!)}")` }} />}
      </button>
      <div className="pointer-events-none absolute top-2.5 left-2.5 flex gap-1.5">{chip && <span className="chip-on-media num font-semibold">{chip}</span>}<Best clip={clip} /></div>
      {!noVideo && <div className="absolute inset-x-0 bottom-0 flex items-center gap-2.5 bg-gradient-to-t from-black/75 to-transparent px-3 pt-7 pb-2 text-white">
        <input type="range" aria-label={`Seek in the ${name} clip`} className="range" tabIndex={-1} min={0} max={length || 1} step={0.01} value={Math.min(time, length || 1)} style={{ "--v": `${(time / (length || 1)) * 100}%` } as CSSProperties}
          onChange={(e) => { const t = Number(e.target.value); video.current!.currentTime = t; setTime(t); }} />
        <span className="num shrink-0 text-xs">{clock(time)} / {clock(length)}</span>
        <button aria-label={muted ? "Unmute" : "Mute"} title={muted ? "Unmute" : "You hear the clip you point at. Click to mute both."} onClick={() => setPrefs({ muted: !muted })} className="grid size-7 shrink-0 place-items-center rounded-md hover:bg-white/15"><Sound size={16} /></button>
      </div>}
      {state === "won" && <div className="pointer-events-none absolute inset-0 grid animate-pop place-items-center bg-black/35">
        <span className="num rounded-full bg-accent-2 px-5 py-2 font-display text-[17px] font-medium tracking-[-0.02em] text-white shadow-[0_8px_30px_rgb(0_0_0/.5)]">{place ? `Now your #${place}` : "Better one"}</span></div>}
    </div>
  );
}

function Caption({ clip, side, disabled, onPick }: { clip: Clip; side: 0 | 1; disabled: boolean; onPick: () => void }) {
  const title = useTitle(clip);
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2">
      <div className="min-w-[130px] flex-1">
        <p className="num truncate text-[14.5px] font-medium" title={`${clip.name}.${clip.ext}`}>{title.text}</p>
        <p className="num mt-0.5 flex items-center gap-2 text-[12.5px] text-muted"><GameLabel clip={clip} />{!title.dated && <span className="shrink-0 text-faint">{date(clip.recordedAt)}</span>}</p>
      </div>
      <div className="flex items-center gap-1">
        <Fav clip={clip} className="btn btn-ghost btn-icon" />
        <button className="btn btn-ghost btn-icon" aria-label={`Open ${title.text}`} title="Open in the viewer" onClick={() => openViewer(clip.id, [clip.id])}><Maximize2 size={15} /></button>
        <button className="btn ml-1" disabled={disabled} onClick={onPick}>{side === 0 && <Key><ArrowLeft size={11} /></Key>}This one{side === 1 && <Key><ArrowRight size={11} /></Key>}</button>
      </div>
    </div>
  );
}

/** Your best clips in order, with a numbered place for each one still to come. */
function Board({ top, slots }: { top: Ranked[]; slots: number }) {
  const list = top.map((r) => r.id);
  return (
    <ol className="grid grid-cols-3 gap-x-[18px] gap-y-5 min-[1100px]:grid-cols-5">
      {Array.from({ length: slots }, (_, i) => (top[i] ? <Placed key={top[i].id} place={i + 1} ranked={top[i]} list={list} />
        : <li key={`empty-${i}`} aria-hidden className="grid aspect-video place-items-center rounded-xl border border-dashed border-line-2 bg-bg/45 font-display text-[22px] text-faint">{i + 1}</li>))}
    </ol>
  );
}

function Placed({ place, ranked, list }: { place: number; ranked: Ranked; list: number[] }) {
  const clip = useStore((s) => s.byId.get(ranked.id)), cache = useStore((s) => s.info!.cacheDir);
  return clip ? <PlacedClip clip={clip} place={place} ranked={ranked} list={list} thumb={thumbUrl(cache, clip.cacheKey!)} /> : null;
}

function PlacedClip({ clip, place, ranked, list, thumb }: { clip: Clip; place: number; ranked: Ranked; list: number[]; thumb: string }) {
  const title = useTitle(clip);
  return (
    <li className="min-w-0 animate-in">
      <button className="group block w-full text-left" aria-label={`Open your number ${place}, ${title.text}`} onClick={() => openViewer(clip.id, list)}>
        <span className="clip-media clip-edge block">
          <img src={thumb} alt="" className="size-full object-cover transition-transform duration-500 ease-out group-hover:scale-[1.04]" />
          <span className="absolute inset-0 bg-gradient-to-tr from-black/75 via-black/10 to-transparent" />
          <span className={`num absolute bottom-1.5 left-3 font-display leading-none font-semibold tracking-[-0.05em] [text-shadow:0_2px_12px_rgb(0_0_0/.7)] ${place === 1 ? "text-[44px] text-accent" : "text-[32px] text-white"}`}>{place}</span>
        </span>
        <span className="num mt-2 block truncate font-medium">{title.text}</span>
        <span className="num mt-0.5 flex items-center gap-2 text-[12.5px] text-muted"><GameLabel clip={clip} /><span className="shrink-0 text-faint">Won {ranked.wins} of {ranked.met}</span></span>
      </button>
    </li>
  );
}
