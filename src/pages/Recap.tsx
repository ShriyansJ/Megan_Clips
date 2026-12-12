import { CalendarHeart, ChevronLeft, ChevronRight, Play, Share2, X } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { call, type Clip, type Game } from "../lib/api";
import { bestLabel, bytes, clipTitle, clock, footage, plural } from "../lib/format";
import { go, openViewer, setWall, useGameMap, useStore } from "../lib/store";
import { Empty, gameColour, Select } from "../ui/bits";
import { useName } from "../ui/Brand";
import { ClipCard, GameLabel, thumbUrl } from "../ui/ClipCard";
import { PHOTOS } from "../ui/Photos";
import { ShareDialog, type ShareData } from "../ui/SharePicture";
import { isDesktop } from "./Games";

/** A month as one number, 202611 for November 2026, so it fits in a route. */
export type MonthKey = number;
export const monthOf = (ms: number): MonthKey => { const d = new Date(ms); return d.getFullYear() * 100 + d.getMonth() + 1; };
const first = (k: MonthKey) => new Date(Math.floor(k / 100), (k % 100) - 1, 1);
const before = (k: MonthKey): MonthKey => (k % 100 === 1 ? k - 89 : k - 1);
const daysIn = (k: MonthKey) => new Date(Math.floor(k / 100), k % 100, 0).getDate();
export const monthName = (k: MonthKey, year = false) => first(k).toLocaleDateString(undefined, year ? { month: "long", year: "numeric" } : { month: "long" });
export const hourName = (h: number) => new Date(2000, 0, 1, h).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
const dayName = (k: MonthKey, d: number) => new Date(Math.floor(k / 100), (k % 100) - 1, d).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });

/** The newest month with clips that you haven't opened the recap of yet, once it's over. */
const SEEN = "megan.recap-seen";
export function useRecapReady(): MonthKey | null {
  const clips = useStore((s) => s.clips), [seen, setSeen] = useState(() => Number(localStorage.getItem(SEEN) ?? 0));
  useEffect(() => { const f = () => setSeen(Number(localStorage.getItem(SEEN) ?? 0)); addEventListener("megan-recap-seen", f); return () => removeEventListener("megan-recap-seen", f); }, []);
  const last = before(monthOf(Date.now()));
  return last > seen && clips.some((c) => monthOf(c.recordedAt) === last) ? last : null;
}
export const markRecapSeen = (k: MonthKey) => {
  if (k > Number(localStorage.getItem(SEEN) ?? 0)) localStorage.setItem(SEEN, String(k));
  dispatchEvent(new Event("megan-recap-seen"));
};

/** Overview's nudge when last month's recap is ready. Goes once you've opened it or closed this. */
export function RecapReady() {
  const k = useRecapReady();
  if (!k) return null;
  return (
    <section aria-label="Monthly recap" className="mt-6 flex items-center gap-4 rounded-xl border border-line bg-[linear-gradient(100deg,color-mix(in_srgb,var(--color-accent-2)_22%,transparent),rgb(255_255_255/.03)_60%)] px-4 py-3">
      <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-accent-2/25 text-accent"><CalendarHeart size={20} /></span>
      <div className="min-w-0 flex-1"><p className="font-medium">Your {monthName(k)} recap is ready</p><p className="text-muted">Your clips, games and best rounds from last month.</p></div>
      <button className="btn btn-primary" onClick={() => go({ page: "recap", id: k })}>See your recap</button>
      <button className="btn btn-ghost btn-icon" aria-label="Not now" title="Not now" onClick={() => markRecapSeen(k)}><X size={16} /></button>
    </section>
  );
}

export type GameRow = { game: Game | null; clips: Clip[]; duration: number };
type Recap = {
  clips: Clip[]; duration: number; size: number; favourites: number; games: GameRow[]; days: Clip[][]; hours: number[];
  best: Clip[]; tiers: { label: string; count: number }[]; pick: { clip: Clip; why: string } | null; streak: number;
};

/** What was played, most clips first, with real games ahead of "other" and unsorted clips. */
export function gameRowsOf(clips: Clip[], games: Map<number, Game>): GameRow[] {
  const byGame = new Map<number | null, GameRow>();
  for (const c of clips) {
    const g = c.gameId != null && games.has(c.gameId) ? c.gameId : null;
    const row = byGame.get(g) ?? { game: g == null ? null : games.get(g)!, clips: [], duration: 0 };
    row.clips.push(c);
    row.duration += c.duration ?? 0;
    byGame.set(g, row);
  }
  const rank = (r: GameRow) => (r.game == null ? 2 : r.game.kind === "other" ? 1 : 0);
  return [...byGame.values()].sort((a, b) => rank(a) - rank(b) || b.clips.length - a.clips.length);
}

/** Rounds with three kills or more, best first. */
export const bestOf = (clips: Clip[]) => clips.filter((c) => (c.best ?? 0) >= 3).sort((a, b) => b.best! - a.best! || b.recordedAt - a.recordedAt);
export const tiersOf = (best: Clip[]) =>
  ([["Six or more", (n: number) => n >= 6], ["Aces", (n: number) => n === 5], ["4K", (n: number) => n === 4], ["3K", (n: number) => n === 3]] as const)
    .map(([label, fits]) => ({ label: label as string, count: best.filter((c) => fits(c.best!)).length })).filter((t) => t.count);
export const tierNote = (tiers: { label: string; count: number }[]) =>
  tiers.map((t) => (t.label === "Six or more" ? `${t.count} with six or more` : t.label === "Aces" ? plural(t.count, "ace") : `${t.count} ${t.label}`)).join(", ");

/** The one clip to show off: your best round if it's a 4K or better, else a favourite, a 3K, or your longest clip. */
export function pickOf(clips: Clip[], best = bestOf(clips)): { clip: Clip; why: string } | null {
  const showable = clips.filter((c) => c.cacheKey && !isDesktop(c));
  const top = best.find((c) => c.cacheKey), fav = [...showable].reverse().find((c) => c.favourite), long = showable.reduce<Clip | null>((b, c) => (!b || (c.duration ?? 0) > (b.duration ?? 0) ? c : b), null);
  return top && top.best! >= 4 ? { clip: top, why: top.best === 5 ? "Your ace" : `Your ${bestLabel(top.best)} round` }
    : fav ? { clip: fav, why: "A favourite of yours" } : top ? { clip: top, why: "Your 3K round" } : long ? { clip: long, why: "Your longest clip" } : null;
}

/** The most days in a row with clips. */
export const streakOf = (days: { length: number }[]) => { let streak = 0, run = 0; for (const d of days) { run = d.length ? run + 1 : 0; streak = Math.max(streak, run); } return streak; };

function recapOf(all: Clip[], k: MonthKey, games: Map<number, Game>, upToDay?: number): Recap {
  const clips = all.filter((c) => monthOf(c.recordedAt) === k && (upToDay == null || new Date(c.recordedAt).getDate() <= upToDay)).sort((a, b) => a.recordedAt - b.recordedAt);
  const days: Clip[][] = Array.from({ length: daysIn(k) }, () => []), hours = Array<number>(24).fill(0);
  for (const c of clips) {
    const d = new Date(c.recordedAt);
    days[d.getDate() - 1].push(c);
    hours[d.getHours()]++;
  }
  const best = bestOf(clips);
  return {
    clips, days, hours, best, pick: pickOf(clips, best), streak: streakOf(days),
    duration: clips.reduce((n, c) => n + (c.duration ?? 0), 0), size: clips.reduce((n, c) => n + c.size, 0), favourites: clips.filter((c) => c.favourite).length,
    games: gameRowsOf(clips, games), tiers: tiersOf(best),
  };
}

export const Head = ({ title, note }: { title: string; note?: ReactNode }) => (
  <div className="mb-3.5 flex flex-wrap items-baseline justify-between gap-x-4"><h2 className="h-sec">{title}</h2>{note && <p className="num text-muted">{note}</p>}</div>
);

/** A headline number and how it compares with the month before. */
export function Figure({ value, label, change }: { value: string; label: string; change?: string | null }) {
  return (
    <div className="card !border-white/10 !bg-white/[0.06] px-4 py-3.5 backdrop-blur-md">
      <p className="num font-display text-[28px] leading-none font-medium tracking-[-0.03em]">{value}</p>
      <p className="mt-1.5 text-muted">{label}</p>
      {change && <p className="num mt-2 text-[12.5px] text-faint">{change}</p>}
    </div>
  );
}

export function RecapPage({ id }: { id?: number }) {
  const clips = useStore((s) => s.clips), games = useGameMap(), cache = useStore((s) => s.info!.cacheDir), appName = useName();
  const [sharing, setSharing] = useState<ShareData | null>(null);
  const months = useMemo(() => [...new Set(clips.map((c) => monthOf(c.recordedAt)))].sort((a, b) => b - a), [clips]);
  const now = monthOf(Date.now());
  // Opens on the last month that's over; this month so far is one step to the right.
  const [k, setK] = useState<MonthKey | null>(() => (id && months.includes(id) ? id : months.find((m) => m < monthOf(Date.now())) ?? months[0] ?? null));
  useEffect(() => { if (k != null && k < now) markRecapSeen(k); }, [k]);
  const [saved, setSaved] = useState<[number, number, number][]>([]);
  useEffect(() => { void call<[number, number, number][]>("copy_savings").then(setSaved, () => {}); }, []);

  const live = k === now, today = new Date().getDate();
  const r = useMemo(() => (k ? recapOf(clips, k, games) : null), [clips, k, games]);
  // A month that isn't over is compared with the same days of the one before, so it isn't always behind.
  const p = useMemo(() => (k ? recapOf(clips, before(k), games, live ? today : undefined) : null), [clips, k, games, live, today]);
  // Each month has its own photo of Megan behind it, the same one every time you come back to it.
  useEffect(() => { setWall(k ? (k % 100) - 1 : null); }, [k]);
  useEffect(() => () => setWall(null), []);
  if (!k || !r || !p) return <Empty title="Nothing to recap yet">Once you have clips, each month gets its own recap here.</Empty>;

  const at = months.indexOf(k), was = monthName(before(k)), than = live ? `this point in ${was}` : was;
  const change = (now: number, then: number, show: (n: number) => string) =>
    !p.clips.length ? (live ? null : `None in ${was}`) : show(now) === show(then) ? `About the same as ${than}` : `${show(Math.abs(now - then))} ${now > then ? "more" : "less"} than ${than}`;
  const count = (now: number, then: number, one: string) =>
    !p.clips.length ? (live ? null : `None in ${was}`) : now === then ? `Same as ${than}` : `${plural(Math.abs(now - then), one)} ${now > then ? "more" : "fewer"} than ${than}`;
  const played = r.games.filter((g) => g.game && g.game.kind !== "other").length, playedBefore = p.games.filter((g) => g.game && g.game.kind !== "other").length;
  const copies = saved.filter(([at]) => monthOf(at) === k), freed = copies.reduce((n, [, a, b]) => n + Math.max(0, a - b), 0);
  const figures = [
    { value: r.clips.length.toLocaleString(), label: r.clips.length === 1 ? "clip" : "clips", change: count(r.clips.length, p.clips.length, "clip") },
    { value: footage(r.duration), label: "of footage", change: change(r.duration, p.duration, footage) },
    { value: String(played), label: played === 1 ? "game" : "games", change: count(played, playedBefore, "game") },
    ...(r.best.length ? [{ value: bestLabel(r.best[0].best)!, label: "best round", change: `${plural(r.best.length, "round")} with 3 or more kills` }] : []),
    ...(r.favourites ? [{ value: r.favourites.toLocaleString(), label: r.favourites === 1 ? "favourite" : "favourites", change: null }] : []),
    ...(copies.length ? [{ value: bytes(freed), label: "freed by smaller copies", change: `From ${plural(copies.length, "copy", "copies")}` }] : []),
  ];

  // A snapshot of this month for the picture, so it isn't redrawn while the dialog is open.
  const share = (): ShareData => {
    const pick = r.pick?.clip, game = pick?.gameId != null ? games.get(pick.gameId) : null, most = Math.max(...r.days.map((d) => d.length));
    const active = r.days.filter((d) => d.length).length;
    return {
      label: monthName(k, true), eyebrow: "Monthly recap", title: `My ${monthName(k)}`, appName,
      subtitle: live ? `${monthName(k, true)}, so far` : monthName(k, true),
      photo: PHOTOS[((k % 100) - 1) % PHOTOS.length],
      figures: figures.slice(0, 4).map(({ value, label }) => ({ value, label })),
      pick: pick && r.pick ? { heading: "Clip of the month", thumb: pick.cacheKey ? thumbUrl(cache, pick.cacheKey) : null, title: clipTitle(pick, game?.name).text, why: r.pick.why, game: game?.name ?? "Unsorted", colour: gameColour(game) } : null,
      games: r.games.map((x) => ({ name: x.game?.name ?? "Unsorted", colour: gameColour(x.game), clips: x.clips.length })),
      chart: { title: "Day by day", kind: "days", days: r.days.map((d) => d.length), firstWeekday: (first(k).getDay() + 6) % 7 },
      facts: [plural(active, "day") + " with clips", ...(most ? [`busiest ${dayName(k, r.days.findIndex((d) => d.length === most) + 1)}`] : []), ...(r.streak > 1 ? [`${r.streak} days in a row`] : [])],
    };
  };

  return (
    <div data-scroller className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      {sharing && <ShareDialog data={sharing} onClose={() => setSharing(null)} />}
      <div className="px-7 pb-14">
        <header className="flex flex-wrap items-end justify-between gap-x-8 gap-y-4 pt-[clamp(56px,15vh,160px)] pb-7">
          <div className="min-w-0 animate-in" key={k}>
            <p className="flex items-center gap-2 font-medium text-accent"><CalendarHeart size={16} />Monthly Recap</p>
            <h1 className="mt-1.5 font-display text-[clamp(34px,4.4vw,62px)] leading-[1.05] font-medium tracking-[-0.035em]">Your {monthName(k, Math.floor(k / 100) !== new Date().getFullYear())}</h1>
            <p className="num mt-2 text-text/80">{live ? `So far: 1 to ${today} ${monthName(k)}` : `1 to ${daysIn(k)} ${monthName(k, true)}`}{r.pick && `, with ${r.pick.why.replace(/^Your /, "your ").replace(/^A /, "a ")}`}</p>
          </div>
          <div className="flex items-center gap-1.5">
            <button className="btn mr-2 backdrop-blur-md" onClick={() => setSharing(share())}><Share2 size={15} />Share</button>
            <button className="btn btn-icon backdrop-blur-md" aria-label="Month before" title="Month before" disabled={at >= months.length - 1} onClick={() => setK(months[at + 1])}><ChevronLeft size={17} /></button>
            <Select label="Month" value={k} onChange={(v) => setK(v)} options={months.map((m) => ({ value: m, label: monthName(m, true) }))} className="backdrop-blur-md" />
            <button className="btn btn-icon backdrop-blur-md" aria-label="Month after" title="Month after" disabled={at <= 0} onClick={() => setK(months[at - 1])}><ChevronRight size={17} /></button>
          </div>
        </header>

        <div className="grid grid-cols-2 gap-3 min-[900px]:grid-cols-3 min-[1180px]:grid-cols-6">{figures.map((f) => <Figure key={f.label} {...f} />)}</div>

        {r.pick && <Pick pick={r.pick} list={r.clips.map((c) => c.id)} />}

        <div className="mt-10 grid gap-10 min-[1180px]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
          <Calendar k={k} days={r.days} streak={r.streak} upTo={live ? today : undefined} />
          <Games rows={r.games} total={r.clips.length} />
        </div>

        <Hours hours={r.hours} />

        {r.best.length > 0 && (
          <section className="mt-10">
            <Head title="Best rounds" note={tierNote(r.tiers)} />
            <div className="grid grid-cols-2 gap-[18px] min-[1180px]:grid-cols-4">{r.best.slice(0, 4).map((c) => <ClipCard key={c.id} clip={c} list={r.best.map((b) => b.id)} />)}</div>
          </section>
        )}

        <div className="mt-10 flex justify-center">
          <button className="btn" onClick={() => go({ page: "timeline" })}>See all {plural(r.clips.length, "clip")} from {monthName(k)} in Timeline<ChevronRight size={14} /></button>
        </div>
      </div>
    </div>
  );
}

export function Pick({ pick, list, heading = "Clip of the month" }: { pick: { clip: Clip; why: string }; list: number[]; heading?: string }) {
  const games = useGameMap(), { clip } = pick, title = clipTitle(clip, clip.gameId != null ? games.get(clip.gameId)?.name : null);
  return (
    <section aria-label={heading} className="mt-10 grid items-center gap-x-8 gap-y-4 min-[900px]:grid-cols-[minmax(0,520px)_minmax(0,1fr)]">
      <ClipCard clip={clip} list={list} />
      <div className="min-w-0">
        <p className={`font-medium ${(clip.best ?? 0) >= 5 ? "text-gold" : "text-accent"}`}>{heading}</p>
        <h2 className="num mt-1 line-clamp-2 font-display text-[clamp(22px,2.4vw,32px)] leading-[1.12] font-medium tracking-[-0.03em]">{title.text}</h2>
        <p className="num mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-muted"><span>{pick.why}</span><GameLabel clip={clip} /><span>{clock(clip.duration)}</span></p>
        <button className="btn btn-primary mt-5 !h-10 !rounded-xl !px-5" onClick={() => openViewer(clip.id, list, (clip.best ?? 0) >= 3 && clip.moments.length ? Math.max(0, clip.moments[0] - 1.5) : undefined)}><Play size={15} fill="currentColor" strokeWidth={0} />Play</button>
      </div>
    </section>
  );
}

/** One square per day, brighter for more clips. Click a day to watch its clips. */
function Calendar({ k, days, streak, upTo }: { k: MonthKey; days: Clip[][]; streak: number; upTo?: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const most = Math.max(1, ...days.map((d) => d.length)), busiest = days.findIndex((d) => d.length === most);
  const lead = (first(k).getDay() + 6) % 7; // Monday first
  const names = Array.from({ length: 7 }, (_, i) => new Date(2024, 0, 1 + i).toLocaleDateString(undefined, { weekday: "narrow" }));
  const active = days.filter((d) => d.length).length;
  const shown = hover ?? busiest, d = days[shown];
  return (
    <section>
      <Head title="Day by day" note={`${plural(active, "day")} with clips${streak > 1 ? `, longest run ${streak} days in a row` : ""}`} />
      <div className="flex gap-6">
        <div className="w-full max-w-[340px] shrink-0">
          <div className="grid grid-cols-7 gap-1.5 text-center text-[11.5px] text-faint">{names.map((n, i) => <span key={i}>{n}</span>)}</div>
          <div className="mt-1.5 grid grid-cols-7 gap-1.5" onMouseLeave={() => setHover(null)}>
            {Array.from({ length: lead }, (_, i) => <span key={`x${i}`} />)}
            {days.map((list, i) => {
              const future = upTo != null && i + 1 > upTo, n = list.length;
              return (
                <button key={i} disabled={!n} onMouseEnter={() => setHover(i)} onFocus={() => setHover(i)} onClick={() => openViewer(list[0].id, list.map((c) => c.id))}
                  aria-label={`${dayName(k, i + 1)}: ${plural(n, "clip")}`}
                  className={`num relative aspect-square rounded-md text-[11px] transition-transform ${n ? "hover:scale-110" : ""} ${shown === i && n ? "ring-2 ring-text" : ""} ${future ? "opacity-40" : ""}`}
                  style={{ background: n ? `color-mix(in oklab, var(--color-accent) ${Math.round(28 + 72 * (n / most))}%, var(--color-panel))` : "rgb(255 255 255 / .045)" }}>
                  <span className={`absolute top-1 left-1.5 ${!n ? "text-faint" : n / most > 0.55 ? "font-medium text-bg" : "font-medium text-text"}`}>{i + 1}</span>
                </button>
              );
            })}
          </div>
          <div className="mt-3 flex items-center gap-1.5 text-[11.5px] text-faint" aria-hidden>
            Fewer{[0.28, 0.52, 0.76, 1].map((f) => <span key={f} className="size-3 rounded-[3px]" style={{ background: `color-mix(in oklab, var(--color-accent) ${f * 100}%, var(--color-panel))` }} />)}More
          </div>
        </div>
        <div className="num min-w-0 pt-6" aria-live="polite">
          {d?.length ? <>
            <p className="text-faint">{hover == null ? "Busiest day" : "This day"}</p>
            <p className="mt-0.5 font-display text-[22px] leading-tight font-medium tracking-[-0.02em]">{dayName(k, shown + 1)}</p>
            <p className="mt-1 text-muted">{plural(d.length, "clip")}, {footage(d.reduce((n, c) => n + (c.duration ?? 0), 0))}</p>
            <p className="mt-3 text-[12.5px] text-faint">Click a day to watch its clips</p>
          </> : <p className="text-faint">No clips this day</p>}
        </div>
      </div>
    </section>
  );
}

/** What you played, longest bar first. Each game keeps its own colour from the Game Library. */
export function Games({ rows, total }: { rows: GameRow[]; total: number }) {
  const most = Math.max(1, ...rows.map((r) => r.clips.length)), lead = rows.find((r) => r.game && r.game.kind !== "other");
  return (
    <section>
      <Head title="What you played" note={lead && `Mostly ${lead.game!.name}, ${Math.round((lead.clips.length / total) * 100)}% of your clips`} />
      <ul className="space-y-1">
        {rows.slice(0, 7).map((r) => (
          <li key={r.game?.id ?? "none"}>
            <button className="group grid w-full grid-cols-[minmax(90px,150px)_minmax(0,1fr)_auto] items-center gap-3 rounded-md py-1.5 text-left" onClick={() => go({ page: "game", id: r.game?.id })}>
              <span className="truncate group-hover:text-accent">{r.game?.name ?? "Unsorted"}</span>
              <span className="h-3 rounded-r-[4px] rounded-l-[2px]" style={{ width: `${Math.max(2, (r.clips.length / most) * 100)}%`, background: gameColour(r.game) }} />
              <span className="num text-right text-muted">{plural(r.clips.length, "clip")}<span className="text-faint">, {footage(r.duration)}</span></span>
            </button>
          </li>
        ))}
      </ul>
      {rows.length > 7 && <p className="num mt-2 text-faint">And {plural(rows.length - 7, "more game")}</p>}
    </section>
  );
}

/** When in the day your clips were recorded. */
export function Hours({ hours }: { hours: number[] }) {
  const [hover, setHover] = useState<number | null>(null);
  const most = Math.max(1, ...hours), peak = hours.indexOf(most);
  const h = hover ?? peak;
  return (
    <section className="mt-10">
      <Head title="When you clip" note={<>Most often around <span className="text-text">{hourName(peak)}</span></>} />
      <div className="flex items-end gap-6">
        <div className="min-w-0 flex-1">
          <div className="flex h-28 items-end gap-[3px]" onMouseLeave={() => setHover(null)}>
            {hours.map((n, i) => (
              <button key={i} aria-label={`${hourName(i)}: ${plural(n, "clip")}`} onMouseEnter={() => setHover(i)} onFocus={() => setHover(i)} className="flex h-full flex-1 items-end">
                <span className={`w-full rounded-t-[4px] rounded-b-[1px] transition-opacity ${hover != null && hover !== i ? "opacity-55" : ""}`}
                  style={{ height: n ? `${Math.max(4, (n / most) * 100)}%` : "2px", background: n ? "var(--color-accent)" : "rgb(255 255 255 / .08)" }} />
              </button>
            ))}
          </div>
          <div className="mt-1.5 grid grid-cols-4 text-[11.5px] text-faint">{[0, 6, 12, 18].map((i) => <span key={i}>{hourName(i)}</span>)}</div>
        </div>
        <div className="num w-36 shrink-0 pb-5"><p className="text-faint">{hover == null ? "Busiest hour" : "This hour"}</p><p className="mt-0.5 font-display text-[22px] font-medium">{hourName(h)}</p><p className="text-muted">{plural(hours[h], "clip")}</p></div>
      </div>
    </section>
  );
}
