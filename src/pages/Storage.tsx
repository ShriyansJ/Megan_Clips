import { Check, FolderOpen, ScanSearch, Square, Trash2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { call, type CacheInfo, type Clip, type ClipChecks } from "../lib/api";
import { bytes, clock, damage, date, plural } from "../lib/format";
import { act, openViewer, useStore } from "../lib/store";
import { Bar, Confirm, Empty, PageHead } from "../ui/bits";
import { Name } from "../ui/Brand";
import { ClipMedia, GameLabel, useTitle } from "../ui/ClipCard";
import { CopiesSection } from "../ui/Copies";
import { askRecycle } from "../ui/Recycle";
import { StorageByGame } from "./Overview";

/** Same length to the hundredth and the same recording time: almost certainly the same recording twice. */
function duplicates(clips: Clip[]) {
  const groups = new Map<string, Clip[]>();
  for (const c of clips) {
    if (c.duration == null) continue;
    const key = `${c.duration.toFixed(2)}|${Math.round(c.recordedAt / 1000)}`;
    groups.set(key, [...(groups.get(key) ?? []), c]);
  }
  return [...groups.values()].filter((g) => g.length > 1).map((g) => g.sort((a, b) => b.size - a.size));
}

/** `trouble` says what's wrong with it, around `at` seconds in. `onFine` is for saying it isn't really damaged. */
const FileRow = ({ clip, list, trouble, at, onFine }: { clip: Clip; list: number[]; trouble?: { text: string; detail: string | null }; at?: number; onFine?: () => void }) => {
  const title = useTitle(clip);
  return (
  <li className="num flex items-center gap-4 py-2">
    <button aria-label={`Open ${clip.name}`} onClick={() => openViewer(clip.id, list, at)} className="clip-media w-[92px] shrink-0 !rounded-md"><ClipMedia clip={clip} /></button>
    <div className="min-w-0 flex-1"><p className="truncate font-medium" title={clip.path}>{title.text}</p><p className="flex gap-2 text-[12.5px] text-muted"><GameLabel clip={clip} />{!title.dated && <span className="text-faint">{date(clip.recordedAt)}</span>}</p>{trouble && <p className="mt-0.5 text-[12.5px] text-warn" title={trouble.detail || undefined}>{trouble.text}</p>}</div>
    <span className="w-14 text-right text-muted">{clock(clip.duration)}</span><span className="w-20 text-right font-medium">{bytes(clip.size)}</span>
    {onFine && <button className="btn btn-ghost btn-icon" aria-label={`${clip.name} is fine, stop listing it`} title="It's fine, stop listing it" onClick={onFine}><Check size={15} /></button>}
    <button className="btn btn-ghost btn-icon" aria-label="Show in File Explorer" title="Show in File Explorer" onClick={() => void act("reveal_clip", { id: clip.id })}><FolderOpen size={15} /></button>
    <button className="btn btn-ghost btn-icon" aria-label={`Move ${clip.name} to the Recycle Bin`} title="Move to Recycle Bin" onClick={() => askRecycle([clip.id])}><Trash2 size={15} /></button>
  </li>
  );
};

/** Plays every clip through in the background, and lists any that are damaged. */
function ChecksSection() {
  const tick = useStore((s) => s.queueTick), byId = useStore((s) => s.byId);
  const [c, setC] = useState<ClipChecks | null>(null), [all, setAll] = useState(false);
  const load = useCallback(() => void call<ClipChecks>("checks_status").then(setC).catch(console.error), []);
  useEffect(load, [load, tick, byId]);
  const working = !!c && c.waiting > 0;
  useEffect(() => {
    if (!working) return;
    const t = setInterval(() => { if (!document.hidden) load(); }, 5000); // notices a game opening or closing
    return () => clearInterval(t);
  }, [working, load]);
  if (!c) return null;
  const check = (again: boolean) => void act("check_clips", { again }).then(load), left = c.total - c.checked;
  const found = c.problems.flatMap((p) => { const clip = byId.get(p.id); return clip ? [{ p, clip }] : []; }), ids = found.map((f) => f.clip.id);
  return (
    <section>
      <h2 className="h-sec">Damaged clips</h2>
      <p className="mb-3 text-muted">Plays every clip through in the background and lists any that won't open, stop early or break up. Clips are only read, never changed. A big library can take an hour or more: it pauses while you play, and carries on next time if you close MEGAN. Damage can't be repaired, and a glitch of a single frame can be missed.</p>
      {working ? (
        <div className="max-w-xl rounded-lg border border-line p-3">
          <p className="num mb-2 flex justify-between gap-3 text-muted">
            <span className="truncate">{c.paused ? "Waiting while you play, or while the queue is paused" : c.current ? `Checking ${c.current}` : "Starting"}</span>
            <span className="shrink-0">{(c.total - c.waiting).toLocaleString()} of {c.total.toLocaleString()}</span>
          </p>
          <Bar label="Checking clips" value={c.total ? (c.total - c.waiting) / c.total : 0} />
          <button className="btn mt-3" onClick={() => void act("stop_checks").then(load)}><Square size={14} />Stop</button>
        </div>
      ) : (
        <div className="flex flex-wrap items-center gap-3">
          {left > 0 && <button className="btn" onClick={() => check(false)}><ScanSearch size={15} />{c.checked ? `Check ${plural(left, "more clip")}` : `Check all ${plural(c.total, "clip")}`}</button>}
          {left === 0 && <button className="btn" onClick={() => check(true)}><ScanSearch size={15} />Check them all again</button>}
          {c.checked > 0 && <p className="num text-muted">{plural(c.checked, "clip")} checked{found.length ? `, ${found.length.toLocaleString()} to look at` : ", no damage found"}.</p>}
        </div>
      )}
      {found.length > 0 && <>
        <ul className="mt-4 divide-y divide-line">
          {found.slice(0, all ? undefined : 10).map(({ p, clip }) => (
            <FileRow key={clip.id} clip={clip} list={ids} at={Math.max(0, (p.at ?? 0) - 1)} trouble={{ text: damage(p), detail: p.detail }} onFine={() => void act("dismiss_check", { id: clip.id }).then(load)} />
          ))}
        </ul>
        {found.length > 10 && !all && <button className="btn mt-2" onClick={() => setAll(true)}>Show all {found.length.toLocaleString()}</button>}
      </>}
    </section>
  );
}

export function Storage() {
  const clips = useStore((s) => s.clips);
  const [cache, setCache] = useState<CacheInfo | null>(null), [confirm, setConfirm] = useState(false), [more, setMore] = useState(false);
  const load = useCallback(() => void call<CacheInfo>("cache_info").then(setCache).catch(console.error), []);
  useEffect(load, [load]);
  const largest = useMemo(() => [...clips].sort((a, b) => b.size - a.size).slice(0, more ? 50 : 8), [clips, more]);
  const dupes = useMemo(() => duplicates(clips), [clips]);
  const total = clips.reduce((n, c) => n + c.size, 0), spare = dupes.reduce((n, g) => n + g.slice(1).reduce((m, c) => m + c.size, 0), 0);
  if (!clips.length) return <><PageHead title="Storage Manager" /><Empty title="No clips to measure yet" /></>;
  const ids = largest.map((c) => c.id);
  const clear = async (what: string, done: string) => { await act("clear_cache", { what }, done); load(); };
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Storage Manager" sub={`${plural(clips.length, "clip")} using ${bytes(total)}${cache?.diskFree != null ? `, with ${bytes(cache.diskFree)} free on the drive` : ""}`} />
      <div className="max-w-[1100px] space-y-10 px-7 pb-16">
        <StorageByGame />
        <CopiesSection ids={clips.map((c) => c.id)} />
        <ChecksSection />
        {dupes.length > 0 && (
          <section>
            <h2 className="h-sec">Possible duplicates</h2>
            <p className="mb-2 text-muted">{plural(dupes.length, "recording")} saved more than once, using {bytes(spare)} extra. Click the bin beside any you don't want, and they go to the Recycle Bin.</p>
            <ul className="divide-y divide-line">{dupes.slice(0, 20).flatMap((g) => g.map((c) => <FileRow key={c.id} clip={c} list={g.map((x) => x.id)} />))}</ul>
          </section>
        )}
        <section>
          <h2 className="h-sec mb-1">Largest clips</h2>
          <ul className="divide-y divide-line">{largest.map((c) => <FileRow key={c.id} clip={c} list={ids} />)}</ul>
          {!more && clips.length > 8 && <button className="btn mt-3" onClick={() => setMore(true)}>Show top 50</button>}
        </section>
        {cache && (
          <section>
            <h2 className="h-sec"><Name />'s own files</h2>
            <p className="mb-2 text-muted">Kept apart from your clips and safe to clear.</p>
            <ul className="num divide-y divide-line">
              <li className="flex h-12 items-center gap-4"><span className="flex-1">Thumbnails and filmstrips</span><span className="text-muted">{bytes(cache.thumbnails)}</span><button className="btn" onClick={() => setConfirm(true)}>Rebuild</button></li>
              <li className="flex h-12 items-center gap-4"><span className="flex-1">Playback copies</span><span className="text-muted">{bytes(cache.playback)}</span><button className="btn" disabled={!cache.playback} onClick={() => void clear("playback", "Playback copies cleared")}>Clear</button></li>
              <li className="flex h-12 items-center gap-4"><span className="flex-1">AI model</span><span className="text-muted">{bytes(cache.model)}</span></li>
              {cache.ffmpeg > 0 && <li className="flex h-12 items-center gap-4"><span className="flex-1">FFmpeg</span><span className="text-muted">{bytes(cache.ffmpeg)}</span></li>}
              <li className="flex h-12 items-center gap-4"><span className="flex-1">Library database</span><span className="text-muted">{bytes(cache.database)}</span></li>
            </ul>
          </section>
        )}
      </div>
      {confirm && <Confirm title="Rebuild all thumbnails?" action="Rebuild" body="They are deleted and made again from your clips, which takes a few minutes." onClose={() => setConfirm(false)} onYes={() => void clear("thumbnails", "Rebuilding thumbnails")} />}
    </div>
  );
}
