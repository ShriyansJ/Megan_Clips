import { ChevronRight, Play } from "lucide-react";
import { useMemo, useState, type ReactNode } from "react";
import { fileUrl, type Clip } from "../lib/api";
import { ago, bestLabel, bytes, clock, footage, plural } from "../lib/format";
import { go, openSettings, openViewer, useGameStats, useStore } from "../lib/store";
import { SelectionBar } from "../ui/Actions";
import { Bar, Empty, Eye, gameColour } from "../ui/bits";
import { ClipCard, Fav, GameLabel, thumbUrl, useTitle } from "../ui/ClipCard";
import { PHOTOS, PhotosViewer, SHARP } from "../ui/Photos";
import { useClipScene } from "../ui/Scene";
import { GameTile, isDesktop } from "./Games";
import { RecapReady } from "./Recap";
import { YearReady } from "./Year";

const Head = ({ title, to }: { title: string; to?: () => void }) => (
  <div className="mb-3 flex items-center justify-between">
    <h2 className="h-sec">{title}</h2>
    {to && <button className="btn btn-ghost !h-7 !px-2" onClick={to}>See all<ChevronRight size={14} /></button>}
  </div>
);

const Row = ({ clips }: { clips: Clip[] }) => {
  const ids = clips.map((c) => c.id);
  return <div className="grid grid-cols-2 gap-[18px] min-[1180px]:grid-cols-4">{clips.map((c) => <ClipCard key={c.id} clip={c} list={ids} />)}</div>;
};

type Pick = { clip: Clip; why: string };

/** The latest clip, then favourites and the newest big rounds. */
function usePicks(newest: Clip[]): Pick[] {
  return useMemo(() => {
    const ready = newest.filter((c) => c.cacheKey && !isDesktop(c)), latest = ready[0] ?? newest.find((c) => c.cacheKey);
    if (!latest) return [];
    const rest = [...ready.filter((c) => c.favourite).slice(0, 2), ...ready.filter((c) => (c.best ?? 0) >= 5)];
    const others = [...new Set(rest)].filter((c) => c !== latest).slice(0, 4);
    return [{ clip: latest, why: "Latest clip" }, ...others.map((c) => ({ clip: c, why: (c.best ?? 0) >= 5 ? (c.best === 5 ? "Ace" : `${bestLabel(c.best)} round`) : "Favourite" }))];
  }, [newest]);
}

function Spotlight({ picks, list }: { picks: Pick[]; list: number[] }) {
  const hero = useStore((s) => s.info!.settings.heroImage), cache = useStore((s) => s.info!.cacheDir);
  const [id, setId] = useState<number | null>(null);
  const at = Math.max(0, picks.findIndex((p) => p.clip.id === id)), { clip, why } = picks[at], title = useTitle(clip);
  useClipScene(clip, at === 0 ? hero : null);
  return (
    <section aria-label="Spotlight" className="flex min-h-[clamp(300px,55vh,560px)] flex-col justify-end pb-7">
      <div className="flex items-end justify-between gap-8">
        <div key={clip.id} className="max-w-[760px] min-w-0 animate-in">
          <p className={`font-medium ${(clip.best ?? 0) >= 5 ? "text-gold" : "text-text/80"}`}>{why}</p>
          <h1 className="num mt-1.5 line-clamp-2 font-display text-[clamp(28px,3.9vw,54px)] leading-[1.08] font-medium tracking-[-0.035em] text-balance">{title.text}</h1>
          <p className="num mt-3 flex items-center gap-3 text-text/75"><GameLabel clip={clip} /><span>{ago(clip.recordedAt)}</span><span>{clock(clip.duration)}</span></p>
        </div>
        <MeganToday />
      </div>
      <div className="mt-6 flex flex-wrap items-end justify-between gap-x-8 gap-y-5">
        <div className="flex gap-2.5">
          <button className="btn btn-primary !h-11 !rounded-xl !px-6 text-[15px]" onClick={() => openViewer(clip.id, list)}><Play size={16} fill="currentColor" strokeWidth={0} />Play</button>
          <Fav clip={clip} size={18} className="btn !size-11 !rounded-xl !p-0 backdrop-blur-md" />
        </div>
        {picks.length > 1 && (
          <div role="group" aria-label="Choose what plays here" className="flex gap-2.5">
            {picks.map((p, i) => (
              <button key={p.clip.id} aria-pressed={i === at} aria-label={`Show ${p.why.toLowerCase()}`} title={p.why} onClick={() => setId(p.clip.id)}
                className={`clip-media clip-edge w-[clamp(84px,9vw,132px)] !rounded-[9px] transition-opacity ${i === at ? "ring-2 ring-white" : "opacity-65 hover:opacity-100"}`}>
                <img src={i === 0 && hero ? fileUrl(hero) : thumbUrl(cache, p.clip.cacheKey!)} alt="" className="size-full object-cover" />
              </button>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}

/** Today's photo of Megan, sharp, beside the latest clip. A different sharp one each day: 7 and 17 have no common
 *  factor, so all of them come round once every 17 days. Click it to look through every photo, starting from this one. */
function MeganToday() {
  const on = useStore((s) => s.prefs.daily), [open, setOpen] = useState(false);
  if (!on) return null;
  const d = new Date(), day = Math.floor(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000);
  const i = SHARP[(day * 7) % SHARP.length], p = PHOTOS[i];
  return <>
    <button onClick={() => setOpen(true)} aria-label="Today's photo of Megan. Open the photos" title="See all the photos of Megan"
      className="group relative mb-1 hidden aspect-[3/4] w-[clamp(170px,15vw,230px)] shrink-0 animate-in overflow-hidden rounded-2xl shadow-[0_18px_50px_rgb(0_0_0/.55)] min-[1100px]:block">
      <img src={p.src} alt="" className="absolute inset-0 size-full object-cover transition-transform duration-700 group-hover:scale-[1.04]" style={{ objectPosition: p.focus }} />
      <span aria-hidden className="megan-gloss absolute inset-0 opacity-60 transition-opacity group-hover:opacity-90" />
      <span className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 via-black/35 to-transparent px-3.5 pt-12 pb-3 text-left">
        <span className="block text-[11.5px] font-semibold tracking-[0.14em] text-white/80 uppercase">Megan today</span>
        <span className="mt-0.5 block text-[13px] text-white/90">{d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}</span>
      </span>
    </button>
    {open && <PhotosViewer start={i} autoplay={false} onClose={() => setOpen(false)} />}
  </>;
}

export function Overview() {
  const clips = useStore((s) => s.clips), scanning = useStore((s) => s.info!.scan.running);
  const stats = useGameStats();
  const newest = useMemo(() => [...clips].sort((a, b) => b.recordedAt - a.recordedAt), [clips]);
  const favourites = useMemo(() => newest.filter((c) => c.favourite), [newest]);
  const best = useMemo(() => newest.filter((c) => (c.best ?? 0) >= 4).sort((a, b) => b.best! - a.best! || b.recordedAt - a.recordedAt), [newest]);
  const picks = usePicks(newest);
  if (!clips.length) return <Empty title={scanning ? "Looking through your folder" : "Your library is empty"}>{scanning ? "Clips appear here as they are found." : "No video files were found in the folders you added."}</Empty>;
  const recent = newest.filter((c) => c !== picks[0]?.clip).slice(0, 8);
  const games = stats.filter((s) => s.game && s.game.kind !== "other" && s.clips.length);
  const figures: [string, string][] = [
    [clips.length.toLocaleString(), clips.length === 1 ? "clip" : "clips"], [footage(clips.reduce((n, c) => n + (c.duration ?? 0), 0)), "of footage"], [bytes(clips.reduce((n, c) => n + c.size, 0)), "stored"],
    [String(games.length), games.length === 1 ? "game" : "games"], ...(favourites.length ? [[favourites.length.toLocaleString(), favourites.length === 1 ? "favourite" : "favourites"] as [string, string]] : []),
  ];
  return (
    <div data-scroller className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <div className="px-7 pb-12">
        {picks.length > 0 && <Spotlight picks={picks} list={newest.map((c) => c.id)} />}
        <p className="num flex flex-wrap gap-x-7 gap-y-1 text-[14.5px] text-muted">{figures.map(([n, what]) => <span key={what}><span className="font-semibold text-text">{n}</span> {what}</span>)}</p>

        <Progress />
        <YearReady />
        <RecapReady />
        {best.length > 0 && <section className="mt-8"><Head title="Your best rounds" to={() => go({ page: "highlights" })} /><Row clips={best.slice(0, 4)} /></section>}
        <section className="mt-9"><Head title="Recent clips" to={() => go({ page: "clips" })} /><Row clips={recent} /></section>
        {favourites.length > 0 && <section className="mt-9"><Head title="Favourites" to={() => go({ page: "favourites" })} /><Row clips={favourites.slice(0, 4)} /></section>}
        {games.length > 0 && (
          <section className="mt-9"><Head title="Your games" to={() => go({ page: "games" })} />
            <div className="grid grid-cols-2 gap-[18px] min-[1180px]:grid-cols-4">{games.slice(0, 4).map((s) => <GameTile key={s.game!.id} stats={s} />)}</div>
          </section>
        )}
        <section className="mt-9">
          <Head title="Storage by game" to={() => go({ page: "storage" })} />
          <StorageByGame />
        </section>
      </div>
      <SelectionBar all={recent.map((c) => c.id)} />
    </div>
  );
}

/** Only appears when there is something to say: work in progress, missing setup, or clips to review. */
function Progress() {
  const q = useStore((s) => s.queue), info = useStore((s) => s.info!);
  if (!q) return null;
  const line = (text: ReactNode, action: string, to: "ai" | "import" | "settings", value?: number, busy = false) => (
    <section aria-label="Processing" className="mt-6 flex items-center gap-4 rounded-xl border border-line bg-panel px-4 py-3">
      <Eye size={30} busy={busy} className="shrink-0" />
      <div className="num min-w-0 flex-1"><p>{text}</p>{value != null && <div className="mt-2 max-w-xl"><Bar label="Progress" value={value} /></div>}</div>
      <button className="btn" onClick={() => (to === "settings" ? openSettings("processing") : go({ page: to }))}>{action}</button>
    </section>
  );
  const indexing = q.index.queued + q.index.running, thinking = q.classify.queued + q.classify.running, paused = info.settings.paused;
  if (!info.ffmpeg) return line("FFmpeg wasn't found, so thumbnails and details can't be read.", "Fix in Settings", "settings");
  if (indexing) return line(`${paused ? "Import paused" : "Importing"}: ${q.index.done.toLocaleString()} of ${plural(q.discovered, "clip")} ready`, "View queue", "import", q.index.done / q.discovered, !paused);
  if (thinking && info.model.state === "ready") return line(`${paused ? "AI paused" : "Recognising games"}: ${q.classify.done.toLocaleString()} of ${plural(q.classify.done + thinking, "clip")} analysed`, "View progress", "ai", q.classify.done / (q.classify.done + thinking), !paused);
  if (info.model.state === "downloading") return line("Downloading the AI model", "View", "ai", info.model.done / info.model.total, true);
  if (info.model.state !== "ready") return line("AI recognition is pending. Install the model to sort clips by game automatically.", "Set up AI", "ai");
  if (q.needsReview) return line(`${plural(q.needsReview, "clip")} could use a second look. The AI picked a game but wasn't certain.`, "Review", "ai");
  return null;
}

/** One bar split by game. Small games are grouped so every segment stays visible. */
export function StorageByGame() {
  const stats = useGameStats();
  const used = stats.filter((s) => s.size > 0).sort((a, b) => b.size - a.size), total = used.reduce((n, s) => n + s.size, 0) || 1;
  return (
    <div>
      <div className="flex h-7 gap-[3px] overflow-hidden rounded-lg" role="img" aria-label={used.map((s) => `${s.game?.name ?? "Unsorted"} ${bytes(s.size)}`).join(", ")}>
        {used.map((s) => <div key={s.game?.id ?? "none"} title={`${s.game?.name ?? "Unsorted"}: ${bytes(s.size)}`} className="min-w-1 rounded-[3px]" style={{ flexGrow: s.size, flexBasis: 0, background: gameColour(s.game) }} />)}
      </div>
      <ul className="num mt-4 grid grid-cols-2 gap-x-10 gap-y-0.5 min-[1180px]:grid-cols-3">
        {used.map((s) => (
          <li key={s.game?.id ?? "none"}><button className="flex w-full items-center gap-2.5 rounded-md py-1.5 text-left hover:text-accent" onClick={() => go({ page: "game", id: s.game?.id })}>
            <span className="size-2.5 shrink-0 rounded-[3px]" style={{ background: gameColour(s.game) }} /><span className="min-w-0 flex-1 truncate">{s.game?.name ?? "Unsorted"}</span>
            <span className="text-muted">{bytes(s.size)}</span><span className="w-10 text-right text-faint">{s.size / total < 0.01 ? "<1" : Math.round((s.size / total) * 100)}%</span></button></li>
        ))}
      </ul>
    </div>
  );
}
