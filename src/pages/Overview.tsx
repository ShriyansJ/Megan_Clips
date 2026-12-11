import { ChevronRight, Play } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import { fileUrl, type Clip } from "../lib/api";
import { ago, bytes, clock, footage, plural } from "../lib/format";
import { go, openViewer, useGameStats, useStore } from "../lib/store";
import { SelectionBar } from "../ui/Actions";
import { Bar, Empty, Eye, gameColour } from "../ui/bits";
import { ClipCard, ClipMedia, GameLabel } from "../ui/ClipCard";
import { Cover, isDesktop } from "./Games";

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

export function Overview() {
  const clips = useStore((s) => s.clips), hero = useStore((s) => s.info!.settings.heroImage), scanning = useStore((s) => s.info!.scan.running);
  const stats = useGameStats();
  const newest = useMemo(() => [...clips].sort((a, b) => b.recordedAt - a.recordedAt), [clips]);
  const favourites = useMemo(() => newest.filter((c) => c.favourite), [newest]);
  const best = useMemo(() => newest.filter((c) => (c.best ?? 0) >= 4).sort((a, b) => b.best! - a.best! || b.recordedAt - a.recordedAt), [newest]);
  const lead = newest.find((c) => c.cacheKey && !isDesktop(c)) ?? newest.find((c) => c.cacheKey);
  if (!clips.length) return <Empty title={scanning ? "Looking through your folder" : "Your library is empty"}>{scanning ? "Clips appear here as they are found." : "No video files were found in the folders you added."}</Empty>;
  const recent = newest.filter((c) => c !== lead).slice(0, 8);
  const games = stats.filter((s) => s.game && s.game.kind !== "other" && s.clips.length);
  const size = clips.reduce((n, c) => n + c.size, 0);
  const figures: [string, string][] = [
    ["Clips", clips.length.toLocaleString()], ["Footage", footage(clips.reduce((n, c) => n + (c.duration ?? 0), 0))], ["Storage", bytes(size)],
    ["Games", String(games.length)], ["Favourites", favourites.length.toLocaleString()],
  ];
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <div className="px-7 pt-1 pb-12">
        {lead && (
          <section aria-label="Latest clip" className="relative h-[clamp(280px,44vh,440px)] overflow-hidden rounded-2xl bg-panel">
            {hero ? <img src={fileUrl(hero)} alt="" className="absolute inset-0 size-full object-cover" /> : <ClipMedia clip={lead} live />}
            <div className="pointer-events-none absolute inset-0 bg-[linear-gradient(to_top,rgb(12_11_15/.92),rgb(12_11_15/.25)_55%,transparent)]" />
            <div className="absolute inset-x-7 bottom-6 flex items-end justify-between gap-6">
              <div className="min-w-0">
                <p className="text-muted">Latest clip, {ago(lead.recordedAt)}</p>
                <h1 className="mt-1 line-clamp-2 font-display text-[clamp(20px,2.3vw,30px)] leading-[1.15] font-medium tracking-[-0.025em]">{lead.name}</h1>
                <p className="num mt-2 flex items-center gap-3 text-muted"><GameLabel clip={lead} /><span>{clock(lead.duration)}</span></p>
              </div>
              <button className="btn btn-primary !h-11 !rounded-xl !px-5 text-[15px]" onClick={() => openViewer(lead.id, newest.map((c) => c.id))}><Play size={16} fill="currentColor" strokeWidth={0} />Play</button>
            </div>
          </section>
        )}

        <dl className="num flex flex-wrap gap-x-12 gap-y-4 border-b border-line px-1 pt-6 pb-6">
          {figures.map(([k, v]) => <div key={k}><dd className="font-display text-[22px] leading-tight font-medium tracking-[-0.03em]">{v}</dd><dt className="mt-1 text-muted">{k}</dt></div>)}
        </dl>

        <Progress />
        <section className="mt-8"><Head title="Recent clips" to={() => go({ page: "clips" })} /><Row clips={recent} /></section>
        {best.length > 0 && <section className="mt-9"><Head title="Your best rounds" to={() => go({ page: "highlights" })} /><Row clips={best.slice(0, 4)} /></section>}
        {favourites.length > 0 && <section className="mt-9"><Head title="Favourites" to={() => go({ page: "favourites" })} /><Row clips={favourites.slice(0, 4)} /></section>}

        <section className="mt-9">
          <Head title="Storage by game" to={() => go({ page: "storage" })} />
          <StorageByGame />
        </section>
        {games.length > 0 && (
          <section className="mt-9"><Head title="Your games" to={() => go({ page: "games" })} />
            <div className="grid grid-cols-2 gap-[18px] min-[1180px]:grid-cols-4">
              {games.slice(0, 4).map((s) => (
                <button key={s.game!.id} onClick={() => go({ page: "game", id: s.game!.id })} className="clip-media group text-left"><Cover stats={s} className="transition-transform duration-500 ease-out group-hover:scale-[1.035]" />
                  <span className="absolute inset-0 bg-[linear-gradient(to_top,rgb(12_11_15/.88),transparent_65%)]" />
                  <span className="absolute inset-x-3.5 bottom-3"><span className="block truncate font-display text-[14px] font-medium">{s.game!.name}</span><span className="num text-[12.5px] text-muted">{plural(s.clips.length, "clip")}</span></span></button>
              ))}
            </div>
          </section>
        )}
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
      <button className="btn" onClick={() => go({ page: to })}>{action}</button>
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
