import { ChevronLeft, ChevronRight, PartyPopper, Share2, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { Clip } from "../lib/api";
import { bestLabel, clipTitle, footage, plural } from "../lib/format";
import { go, openViewer, setWall, useGameMap, useStore } from "../lib/store";
import { Empty, gameColour, Select } from "../ui/bits";
import { useName } from "../ui/Brand";
import { ClipCard, thumbUrl } from "../ui/ClipCard";
import { PHOTOS } from "../ui/Photos";
import { ShareDialog, type ShareData } from "../ui/SharePicture";
import { bestOf, Figure, gameRowsOf, Games, Head, Hours, pickOf, Pick, streakOf, tierNote, tiersOf } from "./Recap";

const DAY = 86_400_000;
const yearOf = (ms: number) => new Date(ms).getFullYear();
const daysInYear = (y: number) => Math.round((Date.UTC(y + 1, 0, 1) - Date.UTC(y, 0, 1)) / DAY);
/** Day of the year, 0 for 1 January. */
const dayOf = (ms: number) => { const d = new Date(ms); return Math.round((Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) - Date.UTC(d.getFullYear(), 0, 1)) / DAY); };
const dateOf = (y: number, day: number) => new Date(y, 0, 1 + day);
const shortDay = (y: number, day: number) => dateOf(y, day).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });
const plainDay = (y: number, day: number) => dateOf(y, day).toLocaleDateString(undefined, { day: "numeric", month: "long" });
const monthShort = (m: number) => new Date(2000, m, 1).toLocaleDateString(undefined, { month: "short" });
const monthLong = (m: number) => new Date(2000, m, 1).toLocaleDateString(undefined, { month: "long" });

/** Each year has its own photo of Megan, always one of the sharpest. */
const SHARP = [1, 9, 10, 12, 13, 16, 17, 18, 19, 22, 24, 28, 29, 31, 32, 33, 40];
export const yearPhoto = (y: number) => SHARP[y % SHARP.length] - 1;

/** Which year's review Overview offers: this one through December, last year's through January. Gone once opened or closed. */
const SEEN = "megan.year-seen";
export function useYearReady(): number | null {
  const clips = useStore((s) => s.clips), [seen, setSeen] = useState(() => Number(localStorage.getItem(SEEN) ?? 0));
  useEffect(() => { const f = () => setSeen(Number(localStorage.getItem(SEEN) ?? 0)); addEventListener("megan-year-seen", f); return () => removeEventListener("megan-year-seen", f); }, []);
  const now = new Date(), y = now.getMonth() === 11 ? now.getFullYear() : now.getMonth() === 0 ? now.getFullYear() - 1 : null;
  return y != null && y > seen && clips.some((c) => yearOf(c.recordedAt) === y) ? y : null;
}
const markYearSeen = (y: number) => {
  if (y > Number(localStorage.getItem(SEEN) ?? 0)) localStorage.setItem(SEEN, String(y));
  dispatchEvent(new Event("megan-year-seen"));
};

export function YearReady() {
  const y = useYearReady();
  if (!y) return null;
  return (
    <section aria-label="Year in review" className="mt-6 flex items-center gap-4 rounded-xl border border-line bg-[linear-gradient(100deg,color-mix(in_srgb,var(--color-accent-2)_26%,transparent),rgb(255_255_255/.03)_60%)] px-4 py-3">
      <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-accent-2/25 text-accent"><PartyPopper size={20} /></span>
      <div className="min-w-0 flex-1"><p className="font-medium">Your {y} in clips is here</p><p className="text-muted">Your clip of the year, best month, best rounds and the games you played most.</p></div>
      <button className="btn btn-primary" onClick={() => go({ page: "year", id: y })}>See your year</button>
      <button className="btn btn-ghost btn-icon" aria-label="Not now" title="Not now" onClick={() => markYearSeen(y)}><X size={16} /></button>
    </section>
  );
}

function yearRecap(all: Clip[], y: number, games: ReturnType<typeof useGameMap>, upToDay?: number) {
  const clips = all.filter((c) => yearOf(c.recordedAt) === y && (upToDay == null || dayOf(c.recordedAt) <= upToDay)).sort((a, b) => a.recordedAt - b.recordedAt);
  const days: Clip[][] = Array.from({ length: daysInYear(y) }, () => []), months: Clip[][] = Array.from({ length: 12 }, () => []), hours = Array<number>(24).fill(0);
  for (const c of clips) {
    days[dayOf(c.recordedAt)].push(c);
    months[new Date(c.recordedAt).getMonth()].push(c);
    hours[new Date(c.recordedAt).getHours()]++;
  }
  // The longest run of days in a row, and where it ended.
  let streak = 0, run = 0, streakEnd = -1;
  days.forEach((d, i) => { run = d.length ? run + 1 : 0; if (run > streak) { streak = run; streakEnd = i; } });
  const best = bestOf(clips);
  return {
    clips, days, months, hours, best, tiers: tiersOf(best), pick: pickOf(clips, best), games: gameRowsOf(clips, games),
    streak: streakOf(days), streakEnd, duration: clips.reduce((n, c) => n + (c.duration ?? 0), 0),
    favourites: clips.filter((c) => c.favourite).length, active: days.filter((d) => d.length).length,
  };
}

export function YearPage({ id }: { id?: number }) {
  const clips = useStore((s) => s.clips), games = useGameMap(), cache = useStore((s) => s.info!.cacheDir), appName = useName();
  const [sharing, setSharing] = useState<ShareData | null>(null);
  const years = useMemo(() => [...new Set(clips.map((c) => yearOf(c.recordedAt)))].sort((a, b) => b - a), [clips]);
  const now = new Date(), thisYear = now.getFullYear();
  // In January, last year is the one to look back on.
  const [y, setY] = useState<number | null>(() => (id && years.includes(id) ? id : now.getMonth() === 0 && years.includes(thisYear - 1) ? thisYear - 1 : years[0] ?? null));
  useEffect(() => { if (y != null) markYearSeen(y); }, [y]);
  useEffect(() => { setWall(y != null ? yearPhoto(y) : null); }, [y]);
  useEffect(() => () => setWall(null), []);

  const live = y === thisYear, today = dayOf(Date.now());
  const r = useMemo(() => (y ? yearRecap(clips, y, games) : null), [clips, y, games]);
  // A year that isn't over is compared with the same part of the one before.
  const p = useMemo(() => (y ? yearRecap(clips, y - 1, games, live ? today : undefined) : null), [clips, y, games, live, today]);
  if (!y || !r || !p) return <Empty title="Nothing to look back on yet">Once you have clips, each year gets its own review here.</Empty>;

  const at = years.indexOf(y), than = live ? `this point in ${y - 1}` : String(y - 1);
  const versus = (a: number, b: number, one: string, many?: string) => (!p.clips.length ? null : a === b ? `Same as ${than}` : `${plural(Math.abs(a - b), one, many)} ${a > b ? "more" : "fewer"} than ${than}`);
  const played = r.games.filter((g) => g.game && g.game.kind !== "other").length;
  const most = Math.max(...r.months.map((m) => m.length)), topMonth = r.months.findIndex((m) => m.length === most);
  const figures = [
    { value: r.clips.length.toLocaleString(), label: r.clips.length === 1 ? "clip" : "clips", change: versus(r.clips.length, p.clips.length, "clip") },
    { value: footage(r.duration), label: "of footage", change: !p.clips.length ? null : `${footage(p.duration)} in ${than.replace("this point in ", "the same part of ")}` },
    { value: String(played), label: played === 1 ? "game" : "games", change: r.games[0]?.game ? `Mostly ${r.games[0].game.name}` : null },
    ...(r.best.length ? [{ value: bestLabel(r.best[0].best)!, label: "best round", change: `${plural(r.best.length, "round")} with 3 or more kills` }] : []),
    { value: r.active.toLocaleString(), label: r.active === 1 ? "day with clips" : "days with clips", change: r.streak > 1 ? `Longest run ${r.streak} days in a row` : null },
    ...(r.favourites ? [{ value: r.favourites.toLocaleString(), label: r.favourites === 1 ? "favourite" : "favourites", change: null }] : []),
  ];

  const share = (): ShareData => {
    const pick = r.pick?.clip, game = pick?.gameId != null ? games.get(pick.gameId) : null;
    const busiest = Math.max(...r.days.map((d) => d.length)), busiestDay = r.days.findIndex((d) => d.length === busiest);
    return {
      label: String(y), eyebrow: "Year in review", title: `My ${y}`, appName,
      subtitle: live ? `${y}, so far` : `1 January to 31 December ${y}`,
      photo: PHOTOS[yearPhoto(y)],
      figures: figures.slice(0, 4).map(({ value, label }) => ({ value, label })),
      pick: pick && r.pick ? { heading: "Clip of the year", thumb: pick.cacheKey ? thumbUrl(cache, pick.cacheKey) : null, title: clipTitle(pick, game?.name).text, why: r.pick.why, game: game?.name ?? "Unsorted", colour: gameColour(game) } : null,
      games: r.games.map((x) => ({ name: x.game?.name ?? "Unsorted", colour: gameColour(x.game), clips: x.clips.length })),
      chart: { title: "Month by month", kind: "months", counts: r.months.map((m) => m.length), labels: Array.from({ length: 12 }, (_, m) => monthShort(m).slice(0, 1)) },
      facts: [plural(r.active, "day") + " with clips", ...(most ? [`best month ${monthLong(topMonth)}`] : []), ...(busiest ? [`busiest day ${plainDay(y, busiestDay)}`] : [])],
    };
  };

  return (
    <div data-scroller className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      {sharing && <ShareDialog data={sharing} onClose={() => setSharing(null)} />}
      <div className="px-7 pb-14">
        <header className="flex flex-wrap items-end justify-between gap-x-8 gap-y-4 pt-[clamp(56px,15vh,160px)] pb-7">
          <div className="min-w-0 animate-in" key={y}>
            <p className="flex items-center gap-2 font-medium text-accent"><PartyPopper size={16} />Year in Review</p>
            <h1 className="mt-1.5 font-display text-[clamp(34px,4.4vw,62px)] leading-[1.05] font-medium tracking-[-0.035em]">Your {y}</h1>
            <p className="num mt-2 text-text/80">{live ? `So far: 1 January to ${plainDay(y, today)}` : `1 January to 31 December ${y}`}{r.pick && `, with ${r.pick.why.replace(/^Your /, "your ").replace(/^A /, "a ")}`}</p>
          </div>
          <div className="flex items-center gap-1.5">
            <button className="btn mr-2 backdrop-blur-md" onClick={() => setSharing(share())}><Share2 size={15} />Share</button>
            <button className="btn btn-icon backdrop-blur-md" aria-label="Year before" title="Year before" disabled={at >= years.length - 1} onClick={() => setY(years[at + 1])}><ChevronLeft size={17} /></button>
            <Select label="Year" value={y} onChange={(v) => setY(v)} options={years.map((v) => ({ value: v, label: String(v) }))} className="backdrop-blur-md" />
            <button className="btn btn-icon backdrop-blur-md" aria-label="Year after" title="Year after" disabled={at <= 0} onClick={() => setY(years[at - 1])}><ChevronRight size={17} /></button>
          </div>
        </header>

        <div className="grid grid-cols-2 gap-3 min-[900px]:grid-cols-3 min-[1180px]:grid-cols-6">{figures.map((f) => <Figure key={f.label} {...f} />)}</div>

        {r.pick && <Pick pick={r.pick} list={r.clips.map((c) => c.id)} heading="Clip of the year" />}

        <Months y={y} months={r.months} upTo={live ? now.getMonth() : undefined} />
        <YearCalendar y={y} days={r.days} streak={r.streak} streakEnd={r.streakEnd} upTo={live ? today : undefined} />

        <div className="mt-10 grid gap-10 min-[1180px]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
          <Games rows={r.games} total={r.clips.length} />
          <div className="[&>section]:mt-0"><Hours hours={r.hours} /></div>
        </div>

        {r.best.length > 0 && (
          <section className="mt-10">
            <Head title="Best rounds of the year" note={tierNote(r.tiers)} />
            <div className="grid grid-cols-2 gap-[18px] min-[1180px]:grid-cols-4">{r.best.slice(0, 8).map((c) => <ClipCard key={c.id} clip={c} list={r.best.map((b) => b.id)} />)}</div>
          </section>
        )}
      </div>
    </div>
  );
}

/** A bar for each month. Click one for that month's recap. */
function Months({ y, months, upTo }: { y: number; months: Clip[][]; upTo?: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const most = Math.max(1, ...months.map((m) => m.length)), top = months.findIndex((m) => m.length === most);
  const shown = hover ?? top, m = months[shown];
  return (
    <section className="mt-10">
      <Head title="Month by month" note={months[top].length ? <>Best month <span className="text-text">{monthLong(top)}</span>, {plural(months[top].length, "clip")}</> : null} />
      <div className="flex items-end gap-6">
        <div className="min-w-0 flex-1">
          <div className="flex h-36 items-end gap-2" onMouseLeave={() => setHover(null)}>
            {months.map((list, i) => {
              const n = list.length, future = upTo != null && i > upTo;
              return (
                <button key={i} disabled={!n} aria-label={`${monthLong(i)}: ${plural(n, "clip")}. Open its recap`} onMouseEnter={() => setHover(i)} onFocus={() => setHover(i)}
                  onClick={() => go({ page: "recap", id: y * 100 + i + 1 })} className={`flex h-full flex-1 items-end ${future ? "opacity-40" : ""}`}>
                  <span className={`w-full rounded-t-[6px] rounded-b-[2px] transition-opacity ${hover != null && hover !== i ? "opacity-55" : ""}`}
                    style={{ height: n ? `${Math.max(4, (n / most) * 100)}%` : "3px", background: n ? `color-mix(in oklab, var(--color-accent) ${Math.round(40 + 60 * (n / most))}%, var(--color-panel))` : "rgb(255 255 255 / .08)" }} />
                </button>
              );
            })}
          </div>
          <div className="mt-1.5 flex gap-2 text-center text-[11.5px] text-faint">{months.map((_, i) => <span key={i} className={`flex-1 ${i === shown ? "text-text" : ""}`}>{monthShort(i)}</span>)}</div>
        </div>
        <div className="num w-44 shrink-0 pb-5" aria-live="polite">
          <p className="text-faint">{hover == null ? "Best month" : "This month"}</p>
          <p className="mt-0.5 font-display text-[22px] font-medium">{monthLong(shown)}</p>
          <p className="text-muted">{plural(m.length, "clip")}{m.length > 0 && `, ${footage(m.reduce((n, c) => n + (c.duration ?? 0), 0))}`}</p>
          {m.length > 0 && <p className="mt-2 text-[12.5px] text-faint">Click a month for its recap</p>}
        </div>
      </div>
    </section>
  );
}

/** Every day of the year, a week to a column, brighter for more clips. Click a day to watch it. */
function YearCalendar({ y, days, streak, streakEnd, upTo }: { y: number; days: Clip[][]; streak: number; streakEnd: number; upTo?: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const most = Math.max(1, ...days.map((d) => d.length)), busiest = days.findIndex((d) => d.length === most);
  const lead = (dateOf(y, 0).getDay() + 6) % 7, weeks = Math.ceil((lead + days.length) / 7);
  const starts = Array.from({ length: 12 }, (_, m) => Math.floor((lead + dayOf(new Date(y, m, 1).getTime())) / 7));
  const names = Array.from({ length: 7 }, (_, i) => new Date(2024, 0, 1 + i).toLocaleDateString(undefined, { weekday: "short" }));
  const shown = hover ?? busiest, d = days[shown];
  const run = streak > 1 ? `, longest run ${streak} days, ${plainDay(y, streakEnd - streak + 1)} to ${plainDay(y, streakEnd)}` : "";
  return (
    <section className="mt-10">
      <Head title="Day by day" note={`${plural(days.filter((x) => x.length).length, "day")} with clips${run}`} />
      <div className="flex flex-wrap items-start gap-x-8 gap-y-4">
        <div className="max-w-full overflow-x-auto pb-1">
          <div className="grid gap-[3px] text-[11px] text-faint" style={{ gridTemplateColumns: `28px repeat(${weeks}, 13px)` }}>
            <span />
            {Array.from({ length: weeks }, (_, w) => { const m = starts.indexOf(w); return <span key={w} className="h-4 overflow-visible whitespace-nowrap">{m >= 0 ? monthShort(m) : ""}</span>; })}
          </div>
          <div className="grid grid-flow-col gap-[3px]" style={{ gridTemplateRows: "repeat(7, 13px)", gridTemplateColumns: `28px repeat(${weeks}, 13px)` }} onMouseLeave={() => setHover(null)}>
            {names.map((n, i) => <span key={n} className="text-[10.5px] leading-[13px] text-faint">{i % 2 === 0 ? n.slice(0, 3) : ""}</span>)}
            {Array.from({ length: lead }, (_, i) => <span key={`x${i}`} />)}
            {days.map((list, i) => {
              const n = list.length, future = upTo != null && i > upTo;
              return (
                <button key={i} disabled={!n} onMouseEnter={() => setHover(i)} onFocus={() => setHover(i)} onClick={() => openViewer(list[0].id, list.map((c) => c.id))}
                  aria-label={`${shortDay(y, i)}: ${plural(n, "clip")}`}
                  className={`size-[13px] rounded-[3px] transition-transform ${n ? "hover:scale-125" : ""} ${shown === i && n ? "ring-2 ring-text" : ""} ${future ? "opacity-30" : ""}`}
                  style={{ background: n ? `color-mix(in oklab, var(--color-accent) ${Math.round(28 + 72 * (n / most))}%, var(--color-panel))` : "rgb(255 255 255 / .05)" }} />
              );
            })}
          </div>
        </div>
        <div className="num min-w-40 pt-5" aria-live="polite">
          {d?.length ? <>
            <p className="text-faint">{hover == null ? "Busiest day" : "This day"}</p>
            <p className="mt-0.5 font-display text-[22px] leading-tight font-medium tracking-[-0.02em]">{shortDay(y, shown)}</p>
            <p className="mt-1 text-muted">{plural(d.length, "clip")}, {footage(d.reduce((n, c) => n + (c.duration ?? 0), 0))}</p>
            <p className="mt-3 text-[12.5px] text-faint">Click a day to watch its clips</p>
          </> : <p className="text-faint">No clips this day</p>}
        </div>
      </div>
    </section>
  );
}
