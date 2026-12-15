import { Sparkles } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from "react";
import { call, type Clip, type Match } from "../lib/api";
import { bytes, footage, plural } from "../lib/format";
import { go, NO_FILTERS, openSettings, saveSettings, setQuery, useStore, useVisible } from "../lib/store";
import { FilterBar, isFiltered, SelectionBar } from "../ui/Actions";
import { Empty, PageHead, Select } from "../ui/bits";
import { Name } from "../ui/Brand";
import { ClipCard, thumbUrl } from "../ui/ClipCard";
import { ClipGrid, type Section } from "../ui/ClipGrid";
import { isDesktop } from "./Games";

export const totals = (clips: Clip[]) =>
  `${plural(clips.length, "clip")}, ${footage(clips.reduce((n, c) => n + (c.duration ?? 0), 0))}, ${bytes(clips.reduce((n, c) => n + c.size, 0))}`;

/** A filterable page of clips. Every clip list in MEGAN is this with a different starting set. */
export function ClipPage({ title, clips, empty, actions, above, hideGame, hideFavourites, hideKind, group, tall }: {
  title: ReactNode; clips: Clip[]; empty: ReactNode; actions?: ReactNode; above?: ReactNode; hideGame?: boolean; hideFavourites?: boolean; hideKind?: boolean; tall?: boolean; group?: (c: Clip[]) => Section[];
}) {
  const visible = useVisible(clips), filtered = useStore((s) => s.query !== "" || isFiltered(s.filters));
  const sections = useMemo(() => (group ? group(visible) : [{ key: "all", clips: visible }]), [visible, group]);
  const ids = useMemo(() => visible.map((c) => c.id), [visible]);
  const head = <>
    <PageHead tall={tall} title={title} sub={clips.length > 0 && (filtered ? `${visible.length.toLocaleString()} of ${plural(clips.length, "clip")}` : totals(clips))}>{actions}</PageHead>
    {above}
    {clips.length > 0 && <FilterBar hideGame={hideGame} hideFavourites={hideFavourites} hideSort={!!group} hideKind={hideKind} />}
  </>;
  if (!visible.length) {
    return (
      <div data-scroller className="flex h-full flex-col overflow-y-auto">{head}
        <div className="min-h-64 flex-1">{clips.length === 0 ? empty : <Empty title="No clips match" action={<button className="btn" onClick={() => { useStore.setState({ filters: NO_FILTERS }); setQuery(""); }}>Clear search and filters</button>}>Try a shorter search or fewer filters.</Empty>}</div>
      </div>
    );
  }
  return <><ClipGrid header={head} sections={sections} /><SelectionBar all={ids} /></>;
}

export function Clips() {
  const clips = useStore((s) => s.clips), scanning = useStore((s) => s.info!.scan.running);
  return <ClipPage title="All Clips" clips={clips} empty={scanning ? <Empty title="Looking through your folder">Clips appear here as they are found.</Empty>
    : <Empty title="No clips found" action={<button className="btn" onClick={() => openSettings("library")}>Manage folders</button>}>The folders you added don't contain any video files <Name /> can read.</Empty>} />;
}

export function Favourites() {
  const all = useStore((s) => s.clips);
  const clips = useMemo(() => all.filter((c) => c.favourite), [all]);
  return <ClipPage title="Favourites" clips={clips} hideFavourites empty={<Empty title="No favourites yet" action={<button className="btn" onClick={() => go({ page: "clips" })}>Browse clips</button>}>Use the heart on any clip to keep it here.</Empty>} />;
}

const dayKey = (ms: number) => new Date(ms).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" });
const heading = (title: string, n: number) => <h2 className="num flex items-baseline gap-2.5"><span className="h-sec">{title}</span><span className="text-muted">{plural(n, "clip")}</span></h2>;

function groupBy(clips: Clip[], when: (c: Clip) => number, label: (ms: number) => string): Section[] {
  const out: (Section & { label: string })[] = [];
  for (const c of [...clips].sort((a, b) => when(b) - when(a) || b.recordedAt - a.recordedAt)) {
    const l = label(when(c));
    if (out.at(-1)?.label !== l) out.push({ key: l, label: l, clips: [] });
    out.at(-1)!.clips.push(c);
  }
  return out.map((s) => ({ ...s, title: heading(s.label, s.clips.length) }));
}

const byAdded = (clips: Clip[]) => groupBy(clips, (c) => c.addedAt, (ms) => `Added ${dayKey(ms)}`);
export function Recent() {
  const all = useStore((s) => s.clips);
  const clips = useMemo(() => [...all].sort((a, b) => b.addedAt - a.addedAt || b.recordedAt - a.recordedAt).slice(0, 500), [all]);
  return <ClipPage title="Recently Added" clips={clips} group={byAdded} empty={<Empty title="Nothing added yet">New recordings show up here on their own.</Empty>} />;
}

// ---------------------------------------------------------------- timeline

const monthKey = (ms: number) => new Date(ms).toLocaleDateString(undefined, { month: "long", year: "numeric" });
const byMonth = (clips: Clip[]) => groupBy(clips, (c) => c.recordedAt, monthKey);

export function Timeline() {
  const clips = useStore((s) => s.clips), visible = useVisible(clips);
  const [jump, setJump] = useState<string | null>(null);
  const sections = useMemo(() => byMonth(visible), [visible]);
  const ids = useMemo(() => sections.flatMap((s) => s.clips.map((c) => c.id)), [sections]);
  const months = useMemo(() => [...sections].reverse(), [sections]);
  const most = Math.max(1, ...months.map((m) => m.clips.length));
  if (!clips.length) return <><PageHead title="Timeline" /><Empty title="Nothing to show yet">Your clips are laid out here by the month they were recorded.</Empty></>;
  const header = <>
    <PageHead title="Timeline" sub={`${plural(visible.length, "clip")} over ${plural(months.length, "month")}`} />
    <div className="mx-7 mb-5 flex h-[104px] items-stretch gap-1 overflow-x-auto">
      {months.map((m) => {
        const d = new Date(m.clips[0].recordedAt);
        return (
          <button key={m.key} title={`${m.key}: ${plural(m.clips.length, "clip")}`} aria-label={`Jump to ${m.key}, ${plural(m.clips.length, "clip")}`} onClick={() => { setJump(null); requestAnimationFrame(() => setJump(m.key)); }}
            className="group flex min-w-9 flex-1 flex-col justify-end gap-1.5 text-center text-[11.5px] text-faint focus-visible:outline-offset-[-2px]">
            <span className="num opacity-0 group-hover:opacity-100">{m.clips.length}</span>
            <span className="mx-auto w-full max-w-14 rounded-t-[5px] rounded-b-[2px] bg-[linear-gradient(to_top,color-mix(in_srgb,var(--color-accent-2)_35%,transparent),var(--color-accent))] opacity-80 transition-opacity group-hover:opacity-100" style={{ height: `${Math.max(3, (m.clips.length / most) * 52)}px` }} />
            <span className="truncate group-hover:text-text">{d.toLocaleDateString(undefined, { month: "short" })}{d.getMonth() === 0 || m === months[0] ? ` ${String(d.getFullYear()).slice(2)}` : ""}</span>
          </button>
        );
      })}
    </div>
    <FilterBar hideSort />
  </>;
  return <><ClipGrid header={header} sections={sections} scrollTo={jump} />{!visible.length && <div className="absolute inset-x-0 bottom-0 h-1/2"><Empty title="No clips match" /></div>}<SelectionBar all={ids} /></>;
}

// ---------------------------------------------------------------- AI search and similar clips

/** Explains what is missing when a feature needs the model, instead of showing empty results. */
export function NeedsModel({ children, title }: { children?: ReactNode; title: string }) {
  const model = useStore((s) => s.info!.model), analysed = useStore((s) => s.queue?.classify.done ?? 0), auto = useStore((s) => s.info!.settings.autoCategorise);
  if (model.state !== "ready") return <Empty title={title} action={<button className="btn btn-primary" onClick={() => go({ page: "ai" })}>Set up AI</button>}>This needs <Name />'s AI model, which runs entirely on your PC and isn't installed yet.</Empty>;
  if (!analysed) return <Empty title="No clips analysed yet" action={auto ? undefined : <button className="btn btn-primary" onClick={() => void saveSettings({ autoCategorise: true })}>Turn on AI categorisation</button>}>{auto ? "Come back once the AI has worked through a few clips." : "Automatic categorisation is off, so the AI hasn't looked at anything."}</Empty>;
  return <>{children}</>;
}

function Results({ matches, note }: { matches: Match[]; note: (m: Match) => string | undefined }) {
  const byId = useStore((s) => s.byId);
  const shown = matches.filter((m) => byId.has(m.id)), ids = useMemo(() => shown.map((m) => m.id), [matches, byId]);
  return <>
    <div className="grid grid-cols-[repeat(auto-fill,minmax(236px,1fr))] gap-[18px] px-7 pb-24">
      {shown.map((m) => <ClipCard key={m.id} clip={byId.get(m.id)!} list={ids} at={m.at || undefined} note={note(m)} />)}
    </div>
    <SelectionBar all={ids} />
  </>;
}

/** Your newest clips, faintly, behind an empty search: these are the pictures it looks through. */
function Wall() {
  const clips = useStore((s) => s.clips), cache = useStore((s) => s.info!.cacheDir);
  const keys = useMemo(() => clips.filter((c) => c.cacheKey && !isDesktop(c)).sort((a, b) => b.recordedAt - a.recordedAt).slice(0, 48).map((c) => c.cacheKey!), [clips]);
  return (
    <div aria-hidden className="wall pointer-events-none absolute inset-0 overflow-hidden">
      <div className="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-3 p-3">{keys.map((k) => <img key={k} src={thumbUrl(cache, k)} alt="" loading="lazy" className="aspect-video w-full rounded-xl object-cover" />)}</div>
    </div>
  );
}

const IDEAS = ["night city", "driving a car", "snowy mountain", "inventory screen", "Discord call", "dark hallway", "golf course"];
let lastSearch: { q: string; matches: Match[] } | null = null;
export function Search() {
  const [q, setQ] = useState(lastSearch?.q ?? ""), [matches, setMatches] = useState<Match[] | null>(lastSearch?.matches ?? null), [busy, setBusy] = useState(false), [error, setError] = useState("");
  const run = async (text: string) => {
    if (!text.trim()) return;
    setQ(text); setBusy(true); setError("");
    try { const m = await call<Match[]>("search_clips", { query: text }); lastSearch = { q: text, matches: m }; setMatches(m); } catch (e) { setError(String(e)); }
    setBusy(false);
  };
  const idle = !matches && !busy && !error;
  return (
    <div className={`relative h-full overflow-y-auto [scrollbar-gutter:stable] ${idle ? "flex flex-col" : ""}`}>
      {idle && <Wall />}
      <div className={idle ? "relative my-auto pb-[8vh] text-center [&>header]:justify-center" : ""}>
      <PageHead title="AI Search" sub="Describe what was on screen. The AI looks at the pictures, not the filenames." />
      <NeedsModel title="Search by what's in the clip">
        <form className={`flex gap-2 px-7 pb-4 ${idle ? "justify-center" : ""}`} onSubmit={(e: FormEvent) => { e.preventDefault(); void run(q); }}>
          <input autoFocus value={q} onChange={(e) => setQ(e.target.value)} aria-label="Describe a moment" placeholder="A sniper scope on a desert map" className="field !h-11 w-full max-w-xl !px-4 text-[15px]" />
          <button className="btn btn-primary !h-11 !px-5" disabled={busy || !q.trim()}><Sparkles size={16} />{busy ? "Searching…" : "Search"}</button>
        </form>
        <div className={`flex flex-wrap gap-1.5 px-7 pb-6 ${idle ? "justify-center" : ""}`}>{IDEAS.map((i) => <button key={i} className="btn !h-7 !px-2.5 text-xs !text-muted" onClick={() => void run(i)}>{i}</button>)}</div>
        {error && <p className="px-7 pb-4 text-bad">{error}</p>}
        {matches && <>
          <p className="px-7 pb-3 text-muted">Closest matches first. Opening one jumps to the moment that matched.</p>
          <Results matches={matches} note={(m) => (m.onScreen ? "Text on screen" : undefined)} />
        </>}
      </NeedsModel>
      </div>
    </div>
  );
}

export function Similar({ id }: { id?: number }) {
  const clips = useStore((s) => s.clips), target = useStore((s) => (id != null ? s.byId.get(id) : undefined));
  const [matches, setMatches] = useState<Match[] | null>(null), [error, setError] = useState(""), [from, setFrom] = useState<"fav" | "new">("new");
  useEffect(() => {
    setMatches(null); setError("");
    if (id != null) call<Match[]>("similar_clips", { id }).then(setMatches, (e) => setError(String(e)));
  }, [id]);
  const starts = useMemo(() => clips.filter((c) => c.aiState === "done" && (from === "new" || c.favourite)).sort((a, b) => b.recordedAt - a.recordedAt).slice(0, 24), [clips, from]);
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Similar Clips" sub={target ? "Ranked by how alike the footage looks" : "Pick a clip to find others that look like it"}>
        {target ? <button className="btn" onClick={() => go({ page: "similar" })}>Pick another clip</button>
          : <Select label="Show" value={from} options={[{ value: "new", label: "Newest clips" }, { value: "fav", label: "Favourites" }]} onChange={setFrom} />}
      </PageHead>
      <NeedsModel title="Find clips that look alike">
        {target ? <>
          <div className="px-7 pb-7"><div className="max-w-[400px]"><ClipCard clip={target} list={[target.id]} /></div></div>
          {error ? <p className="px-7 text-muted">{error.charAt(0).toUpperCase() + error.slice(1)}.</p>
            : matches && <><h2 className="h-sec px-7 pb-3">Most alike</h2><Results matches={matches} note={(m) => `${Math.round(m.score * 100)}% alike`} /></>}
        </> : starts.length ? (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(236px,1fr))] gap-[18px] px-7 pb-10">
            {starts.map((c) => (
              <div key={c.id} className="relative"><div inert><ClipCard clip={c} list={[]} /></div>
                <button aria-label={`Find clips like ${c.name}`} onClick={() => go({ page: "similar", id: c.id })} className="absolute inset-0 rounded-[10px] hover:bg-accent/10" /></div>
            ))}
          </div>
        ) : <Empty title={from === "fav" ? "No analysed favourites" : "No clips yet"} />}
      </NeedsModel>
    </div>
  );
}
