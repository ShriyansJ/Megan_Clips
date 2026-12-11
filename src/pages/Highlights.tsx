import { useMemo } from "react";
import type { Clip } from "../lib/api";
import { plural } from "../lib/format";
import { go, saveSettings, useStore } from "../lib/store";
import { Bar, Empty } from "../ui/bits";
import { Name } from "../ui/Brand";
import { useClipScene } from "../ui/Scene";
import { ClipPage } from "./Clips";

const TIERS: { key: string; title: string; fits: (n: number) => boolean }[] = [
  { key: "more", title: "Six or more", fits: (n) => n >= 6 },
  { key: "ace", title: "Aces", fits: (n) => n === 5 },
  { key: "4k", title: "4K", fits: (n) => n === 4 },
  { key: "3k", title: "3K", fits: (n) => n === 3 },
];

/** Best rounds first, newest first within each. */
const byTier = (clips: Clip[]) => TIERS.map((t) => ({ ...t, clips: clips.filter((c) => t.fits(c.best ?? 0)).sort((a, b) => b.recordedAt - a.recordedAt) }))
  .filter((t) => t.clips.length)
  .map((t) => ({ key: t.key, clips: t.clips, title: <h2 className="num flex items-baseline gap-2.5"><span className="h-sec">{t.title}</span><span className="text-muted">{plural(t.clips.length, "clip")}</span></h2> }));

export function HighlightProgress() {
  const q = useStore((s) => s.queue?.highlight), paused = useStore((s) => s.info!.settings.paused);
  const left = q ? q.queued + q.running : 0;
  if (!q || !left) return null;
  return (
    <div className="max-w-xl">
      <p className="num mb-2 text-muted">{paused ? "Paused" : "Looking through your Valorant clips"}: {q.done.toLocaleString()} of {(q.done + left).toLocaleString()}</p>
      <Bar label="Highlight search progress" value={q.done / (q.done + left)} />
    </div>
  );
}

export function Highlights() {
  const all = useStore((s) => s.clips), on = useStore((s) => s.info!.settings.findHighlights), busy = useStore((s) => !!s.queue && s.queue.highlight.queued + s.queue.highlight.running > 0);
  const clips = useMemo(() => all.filter((c) => (c.best ?? 0) >= 3), [all]);
  const top = useMemo(() => clips.reduce<Clip | null>((b, c) => (!b || c.best! > b.best! || (c.best === b.best && c.recordedAt > b.recordedAt) ? c : b), null), [clips]);
  useClipScene(top);
  const empty = !on
    ? <Empty title="Highlights are off" action={<button className="btn btn-primary" onClick={() => void saveSettings({ findHighlights: true })}>Find highlights</button>}><Name /> can read the kill feed in your Valorant clips and bring your best rounds here.</Empty>
    : busy ? <Empty title="Looking for your best rounds">They appear here as they're found.</Empty>
    : <Empty title="No multi-kills found" action={<button className="btn" onClick={() => go({ page: "games" })}>Open Game Library</button>}><Name /> reads the kill feed in clips sorted under Valorant. Rounds with three or more of your kills show up here.</Empty>;
  return <ClipPage tall={!!top} title="Highlights" clips={clips} hideGame group={byTier} empty={empty} above={busy && on ? <div className="px-7 pb-5"><HighlightProgress /></div> : undefined} />;
}
