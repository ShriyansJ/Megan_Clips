import { Check, Download, Pause, Play, RefreshCw, RotateCw, type LucideIcon } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { call, type JobStatus, type QueueItem } from "../lib/api";
import { ago, bytes, percent, plural, scanSummary, type Scanned } from "../lib/format";
import { act, openSettings, openViewer, saveSettings, toast, useGameMap, useStore } from "../lib/store";
import { Bar, Eye, PageHead, Popover, Select } from "../ui/bits";
import { GamePicker } from "../ui/Actions";
import { ClipMedia } from "../ui/ClipCard";
import { HighlightProgress } from "./Highlights";

const Figures = ({ items }: { items: [string, number, string?][] }) => (
  <dl className="num grid grid-cols-3 gap-y-5 min-[1100px]:grid-cols-6">
    {items.map(([label, n, tone]) => <div key={label} className="pr-4"><dd className={`font-display text-[21px] font-medium tracking-[-0.03em] ${n && tone ? tone : ""}`}>{n.toLocaleString()}</dd><dt className="mt-0.5 text-muted">{label}</dt></div>)}
  </dl>
);

function PauseButton() {
  const paused = useStore((s) => s.info!.settings.paused);
  return <button className="btn" onClick={() => void saveSettings({ paused: !paused })}>{paused ? <Play size={15} /> : <Pause size={15} />}{paused ? "Resume processing" : "Pause processing"}</button>;
}

function eta(left: number, perMinute: number) {
  if (!left || perMinute < 3) return "";
  const m = left / perMinute;
  return m < 1 ? ", under a minute left" : `, about ${plural(Math.round(m), "minute")} left`;
}

const STATUS: Record<JobStatus, { label: string; cls: string }> = {
  running: { label: "Working", cls: "text-accent" }, queued: { label: "Waiting", cls: "text-muted" }, done: { label: "Done", cls: "text-good" }, failed: { label: "Failed", cls: "text-bad" },
};

function Jobs({ kind }: { kind: "index" | "classify" | "highlight" }) {
  const tick = useStore((s) => s.queueTick), failed = useStore((s) => s.queue?.[kind].failed ?? 0), byId = useStore((s) => s.byId);
  const [status, setStatus] = useState<JobStatus | null>(null), [items, setItems] = useState<QueueItem[] | null>(null);
  useEffect(() => {
    let live = true;
    call<QueueItem[]>("queue_items", { kind, status }).then((i) => live && setItems(i)).catch(console.error);
    return () => { live = false; };
  }, [kind, status, tick]);
  return (
    <section className="mt-9">
      <div className="mb-2 flex items-center gap-2">
        <h2 className="h-sec flex-1">Jobs</h2>
        {failed > 0 && <button className="btn" onClick={() => void act("retry_jobs", { ids: null }, "Retrying failed jobs")}><RotateCw size={14} />Retry {failed.toLocaleString()} failed</button>}
        <Select<JobStatus | null> label="Status" value={status} onChange={setStatus} options={[{ value: null, label: "All jobs" }, ...(Object.keys(STATUS) as JobStatus[]).map((s) => ({ value: s, label: STATUS[s].label }))]} />
      </div>
      {items?.length === 0 && <p className="rounded-xl border border-line px-4 py-8 text-center text-muted">{status ? `No jobs are ${STATUS[status].label.toLowerCase()}.` : "No jobs yet."}</p>}
      <ul className="divide-y divide-line">
        {items?.map((j) => (
          <li key={j.id} className="num flex min-h-11 items-center gap-4 py-1.5">
            <span className={`flex w-20 shrink-0 items-center gap-2 ${STATUS[j.status].cls}`}><span className={`size-1.5 rounded-full bg-current ${j.status === "running" ? "animate-pulse" : ""}`} />{STATUS[j.status].label}</span>
            <div className="min-w-0 flex-1"><button className="block max-w-full truncate text-left hover:text-accent" onClick={() => byId.has(j.clipId) && openViewer(j.clipId, [j.clipId])}>{j.name || "(no name)"}</button>{j.error && <p className="selectable text-[12.5px] text-bad">{j.error}</p>}</div>
            {j.status === "failed" ? <button className="btn !h-7 !px-2.5 text-xs" onClick={() => void act("retry_jobs", { ids: [j.id] })}>Retry</button> : j.status === "done" && <span className="text-faint">{ago(j.at)}</span>}
          </li>
        ))}
      </ul>
      {items?.length === 200 && <p className="py-3 text-center text-faint">Showing the first 200 jobs</p>}
    </section>
  );
}

const Page = ({ children }: { children: ReactNode }) => <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">{children}</div>;

export function ImportQueue() {
  const q = useStore((s) => s.queue), info = useStore((s) => s.info!);
  if (!q) return null;
  const left = q.index.queued + q.index.running;
  return (
    <Page>
      <PageHead title="Import Queue" sub="Reading details and making thumbnails. Your original files are never changed.">
        <ScanButton /><PauseButton />
      </PageHead>
      <div className="px-7 pb-16">
        <Figures items={[["Files discovered", q.discovered], ["Indexed", q.index.done], ["Waiting", q.index.queued], ["Working", q.index.running], ["Failed", q.index.failed, "text-bad"]]} />
        {left > 0 && <div className="mt-6"><p className="num mb-2 text-muted">{info.settings.paused ? "Paused" : `${q.perMinute} clips in the last minute${eta(left, q.perMinute)}`}</p><Bar label="Import progress" value={q.index.done / (q.discovered || 1)} /></div>}
        {!info.ffmpeg && <p className="mt-6 rounded-xl bg-bad/10 p-4 text-bad">FFmpeg wasn't found, so clips can't be read. <button className="underline" onClick={() => openSettings("processing")}>Fix this in Settings</button></p>}
        {info.scan.error && <p className="mt-6 rounded-xl bg-bad/10 p-4 text-bad">The last scan stopped early: {info.scan.error}</p>}
        <Jobs kind="index" />
      </div>
    </Page>
  );
}

// ---------------------------------------------------------------- AI

export function ModelCard() {
  const info = useStore((s) => s.info!), m = info.model;
  const text = {
    missing: "Not installed. It's a one-time 610 MB download from Hugging Face. After that everything runs on this PC and no clip, frame or filename ever leaves it.",
    downloading: "Downloading. Clips will be recognised as soon as it finishes.",
    ready: m.state === "ready" ? (m.device ? `Installed and running on your ${m.device}.` : "Installed. It loads when there is a clip to look at.") : "",
    failed: m.state === "failed" ? `Not available: ${m.message}` : "",
  }[m.state];
  return (
    <div className="card flex items-center gap-4 p-4">
      <Eye size={40} busy={m.state === "downloading"} className="shrink-0" />
      <div className="min-w-0 flex-1">
        <p className="font-medium">{info.modelName}</p><p className={`mt-0.5 ${m.state === "failed" ? "text-bad" : "text-muted"}`}>{text}</p>
        {m.state === "downloading" && <div className="num mt-3"><Bar label="Model download" value={m.done / m.total} /><p className="mt-1.5 text-xs text-faint">{bytes(m.done)} of {bytes(m.total)}</p></div>}
        {info.ocrError && <p className="mt-1 text-warn">On-screen text reading is off: {info.ocrError}</p>}
      </div>
      {m.state === "downloading" ? <button className="btn" onClick={() => void act("cancel_model_download")}>Cancel</button>
        : m.state !== "ready" && <button className="btn btn-primary" onClick={() => void act("download_model")}><Download size={15} />{m.state === "failed" ? "Try again" : "Install model"}</button>}
    </div>
  );
}

function Review() {
  const clips = useStore((s) => s.clips), games = useGameMap();
  const [pop, setPop] = useState<{ id: number; x: number; y: number } | null>(null);
  const flagged = useMemo(() => clips.filter((c) => c.needsReview).sort((a, b) => (b.confidence ?? 0) - (a.confidence ?? 0)), [clips]);
  if (!flagged.length) return null;
  const ids = flagged.map((c) => c.id);
  return (
    <section className="mt-9">
      <div className="mb-3 flex items-end justify-between gap-4">
        <div><h2 className="h-sec">Needs your review</h2><p className="text-muted">The AI picked a game but wasn't certain. Every answer helps it with clips that look similar.</p></div>
        <button className="btn" onClick={() => void act("confirm_games", { ids }, `Confirmed ${plural(ids.length, "clip")}`)}><Check size={15} />Confirm all {flagged.length.toLocaleString()}</button>
      </div>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-[18px]">
        {flagged.slice(0, 24).map((c) => (
          <article key={c.id} className="card overflow-hidden">
            <button aria-label={`Open ${c.name}`} className="clip-media block w-full !rounded-none" onClick={() => openViewer(c.id, ids)}><ClipMedia clip={c} /></button>
            <div className="p-3">
              <p className="num flex justify-between gap-2"><span className="truncate font-medium">{games.get(c.gameId!)?.name}?</span><span className="text-warn">{percent(c.confidence ?? 0)}</span></p>
              <p className="truncate text-[12.5px] text-faint">{c.name}</p>
              <div className="mt-2.5 grid grid-cols-2 gap-2">
                <button className="btn" onClick={() => void act("confirm_games", { ids: [c.id] })}><Check size={14} />Yes</button>
                <button className="btn" aria-haspopup="menu" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setPop({ id: c.id, x: r.left, y: r.bottom + 6 }); }}>Change</button>
              </div>
            </div>
          </article>
        ))}
      </div>
      {flagged.length > 24 && <p className="num mt-3 text-faint">{(flagged.length - 24).toLocaleString()} more after these</p>}
      {pop && <Popover at={pop} onClose={() => setPop(null)} className="w-52"><GamePicker ids={[pop.id]} onDone={() => setPop(null)} /></Popover>}
    </section>
  );
}

export function AiProcessing() {
  const q = useStore((s) => s.queue), info = useStore((s) => s.info!);
  if (!q) return null;
  const left = q.classify.queued + q.classify.running, total = left + q.classify.done, ready = info.model.state === "ready";
  return (
    <Page>
      <PageHead title="AI Processing" sub="Recognises the game in each clip from its picture, on-screen text and file details."><PauseButton /></PageHead>
      <div className="px-7 pb-16">
        <ModelCard />
        <div className="mt-8"><Figures items={[["Analysed", q.classify.done], ["Waiting for AI", left], ["Categorised", q.categorised], ["Needs review", q.needsReview, "text-warn"], ["Unsorted", q.unsorted], ["Failed", q.classify.failed, "text-bad"]]} /></div>
        {left > 0 && <div className="mt-6"><p className="num mb-2 text-muted">{!ready ? "Pending until the model is installed" : info.settings.paused ? "Paused" : `${q.perMinute} clips in the last minute${eta(left, q.perMinute)}`}</p><Bar label="AI progress" value={q.classify.done / (total || 1)} /></div>}
        {!info.settings.autoCategorise && <p className="mt-6 text-muted">Automatic categorisation is off, so new clips aren't sent to the AI. <button className="text-accent hover:underline" onClick={() => void saveSettings({ autoCategorise: true })}>Turn it on</button></p>}
        <Review />
        {(q.highlight.queued + q.highlight.running > 0 || q.highlight.failed > 0) && (
          <section className="mt-9"><h2 className="h-sec mb-3">Highlights</h2><HighlightProgress />
            {q.highlight.failed > 0 && <p className="mt-3 flex items-center gap-3 text-bad">{plural(q.highlight.failed, "clip")} could not be searched for highlights.<button className="btn" onClick={() => void act("retry_jobs", { ids: null }, "Retrying failed jobs")}><RotateCw size={14} />Retry</button></p>}
          </section>
        )}
        <Jobs kind="classify" />
      </div>
    </Page>
  );
}

/** Scans the clips folders and says what it found. A scan usually takes a moment, so "Scanning…" stays up long enough
 *  to see, and the result always shows. */
export function ScanButton({ icon: Icon = RefreshCw }: { icon?: LucideIcon }) {
  const running = useStore((s) => !!s.info?.scan.running), [busy, setBusy] = useState(false);
  const scan = async () => {
    setBusy(true);
    const started = Date.now();
    const found = await act<Scanned>("rescan");
    await new Promise((r) => setTimeout(r, Math.max(0, 700 - (Date.now() - started))));
    setBusy(false);
    if (found) toast(scanSummary(found));
  };
  const on = busy || running;
  return <button className="btn" disabled={on} onClick={() => void scan()}><Icon size={15} className={on ? "animate-spin" : ""} />{on ? "Scanning…" : "Scan now"}</button>;
}
