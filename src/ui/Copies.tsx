import { Check, FolderOpen, Library, Minimize2, Square, TriangleAlert } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { call, type Clip } from "../lib/api";
import { bytes, plural } from "../lib/format";
import { act, go, refreshCopies, toast, useStore } from "../lib/store";
import { Bar, Dialog } from "./bits";
import { Name } from "./Brand";
import { Choice } from "./Discord";

/** Mbps for 1080p at 60 fps, the same choices as Clip Settings' compression. */
const STRENGTHS = [
  { mbps: 10, label: "A little", hint: "Looks the same" },
  { mbps: 6, label: "Standard", hint: "The best balance" },
  { mbps: 4, label: "A lot", hint: "Smallest files" },
];

const copiesOf = (n: number) => plural(n, "smaller copy", "smaller copies");

export const openCopies = (ids: number[]) => useStore.setState({ copyAsk: ids, menu: null });

/** Shows a smaller copy in File Explorer, selected. */
export const revealCopy = (path: string) => void act("reveal_copy", { path });

/** Where this clip's smaller copy is, if it has one that's still there. Looks again when a batch finishes another. */
export function useCopyOf(id: number | null) {
  const made = useStore((s) => s.copies?.done ?? 0);
  const [path, setPath] = useState<string | null>(null);
  useEffect(() => {
    setPath(null);
    if (id == null) return;
    let live = true;
    call<string | null>("copy_of", { id }).then((p) => live && setPath(p), () => {});
    return () => { live = false; };
  }, [id, made]);
  return path;
}

type CopyPlace = { folder: string; copies: number; bytes: number; newest: string };

/** About how big a copy comes out, by the same sum the copier uses, plus the sound. Never more than the original: those aren't kept. */
function estimate(c: Clip, mbps: number) {
  if (!c.duration || !c.width || !c.height) return c.size;
  const scale = Math.max(0.05, (c.width * c.height * (c.fps ?? 60)) / (1920 * 1080 * 60)) ** 0.75;
  return Math.min(c.size, ((Math.max(500_000, mbps * 1e6 * scale) + 160_000) / 8) * c.duration);
}

/** Asks how much smaller, then queues the copies. */
export function CopiesDialog() {
  const ids = useStore((s) => s.copyAsk), byId = useStore((s) => s.byId), whilePlaying = useStore((s) => !!s.info?.settings.workWhilePlaying);
  const [mbps, setMbps] = useState(() => Number(localStorage.getItem("copy-strength")) || 6);
  const [folder, setFolder] = useState<string | null>(null), [problem, setProblem] = useState<string | null>(null), [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!ids) return;
    setProblem(null);
    void call<string>("copies_folder").then(setFolder, (e) => setProblem(String(e)));
  }, [ids]);
  const clips = useMemo(() => (ids ?? []).map((id) => byId.get(id)).filter((c): c is Clip => !!c), [ids, byId]);
  if (!ids) return null;
  const close = () => useStore.setState({ copyAsk: null });
  const now = clips.reduce((n, c) => n + c.size, 0), after = clips.reduce((n, c) => n + estimate(c, mbps), 0);
  const which = clips.length === 1 ? <span className="text-text">{clips[0].name}</span> : <span className="text-text">{plural(clips.length, "clip")}</span>;
  const make = async () => {
    setBusy(true);
    localStorage.setItem("copy-strength", String(mbps));
    const r = await act<{ added: number; already: number }>("make_copies", { ids, strength: mbps });
    setBusy(false);
    if (!r) return;
    close();
    const already = r.already ? ` ${plural(r.already, "clip")} already had one.` : "";
    toast(r.added ? `Making ${copiesOf(r.added)}. You'll be told when they're ready.${already}` : `Nothing to do:${already || " those clips are gone."}`, r.added ? "ok" : "bad");
  };
  return (
    <Dialog title={clips.length === 1 ? "Make a smaller copy" : "Make smaller copies"} width={480} onClose={close}
      footer={<><button className="btn" onClick={close}>Cancel</button><button className="btn btn-primary" disabled={busy || !folder || !clips.length} onClick={() => void make()}><Minimize2 size={15} />{clips.length === 1 ? "Make copy" : "Make copies"}</button></>}>
      <p className="text-muted">Makes a smaller copy of {which}, {bytes(now)} now. Your originals stay exactly where they are and nothing is deleted. When it's done, <Name /> tells you where both are, so you can keep the originals or delete them.</p>
      <p className="mt-4 mb-2 font-medium">How much smaller</p>
      <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="How much smaller">
        {STRENGTHS.map((s) => <Choice key={s.mbps} on={mbps === s.mbps} onClick={() => setMbps(s.mbps)} title={s.label} hint={s.hint} disabled={busy} />)}
      </div>
      <div className="mt-4 space-y-1.5 rounded-lg bg-white/[0.04] px-3 py-2.5">
        {problem ? <p role="alert" className="flex gap-2 text-bad"><TriangleAlert size={15} className="mt-0.5 shrink-0" />{problem}</p> : <>
          {after < now * 0.95
            ? <p>About <span className="font-medium">{bytes(after)}</span> afterwards, saving about <span className="font-medium">{bytes(now - after)}</span>.</p>
            : <p className="text-warn">{clips.length === 1 ? "This looks" : "These look"} small already, so there may be little to save. Any copy that doesn't come out smaller is skipped.</p>}
          {folder && <p className="text-muted">Copies go in <span className="selectable break-all text-text">{folder}</span></p>}
        </>}
        <p className="text-xs text-faint">Made one at a time on your graphics card, {whilePlaying ? "carrying on while you play (you can change that in Settings)" : "and paused while you play"}.</p>
      </div>
    </Dialog>
  );
}

/** In the sidebar while copies are being made. */
export function CopiesNow({ collapsed }: { collapsed: boolean }) {
  const b = useStore((s) => s.copies);
  const working = !!b && b.waiting > 0;
  useEffect(() => {
    if (!working) return;
    const t = setInterval(() => { if (!document.hidden) void refreshCopies(); }, 5000); // notices a game opening or closing
    return () => clearInterval(t);
  }, [working]);
  if (!b || !working) return null;
  const finished = b.total - b.waiting, text = b.paused ? "Smaller copies wait while you play" : "Making smaller copies";
  if (collapsed) return <button title={text} aria-label={text} onClick={() => go({ page: "storage" })} className="mx-2.5 mt-1 mb-1 grid h-9 place-items-center rounded-lg hover:bg-white/5"><Minimize2 size={16} className="text-accent" /></button>;
  return (
    <button onClick={() => go({ page: "storage" })} className="mx-2.5 mt-1 mb-1 rounded-lg p-2.5 text-left hover:bg-white/5">
      <span className="num mb-2 flex justify-between gap-2 text-xs text-muted"><span className="truncate">{text}</span><span className="shrink-0">{finished} of {b.total}</span></span>
      <Bar label="Smaller copies" value={b.total ? finished / b.total : 0} />
    </button>
  );
}

/** When a batch is finished: what was saved, and where the copies and the originals are. */
export function CopiesReport() {
  const b = useStore((s) => s.copies);
  if (!b || b.waiting > 0 || !b.total || b.seen) return null;
  const done = () => void act("dismiss_copies", { batch: b.id }).then(refreshCopies);
  const addToLibrary = () => void act("add_copies_to_library", { batch: b.id }, "Copies added to your library").then(refreshCopies);
  return (
    <Dialog title={b.done ? "Your smaller copies are ready" : "No smaller copies were made"} width={520} onClose={done}
      footer={<>{b.done > 0 && !b.inLibrary && <button className="btn" onClick={addToLibrary}><Library size={15} />Add copies to library</button>}<button className="btn btn-primary" onClick={done}>Done</button></>}>
      {b.done > 0 && (
        <div className="flex items-start gap-3">
          <span className="grid size-9 shrink-0 place-items-center rounded-full bg-good/15 text-good"><Check size={18} /></span>
          <p className="pt-1.5">Made {copiesOf(b.done)}: <span className="num font-medium">{bytes(b.before)}</span> down to <span className="num font-medium">{bytes(b.after)}</span>, saving <span className="num font-medium">{bytes(b.before - b.after)}</span>.</p>
        </div>
      )}
      <div className="mt-4 space-y-3">
        {b.done > 0 && (
          <Place title="Smaller copies" path={b.folder} onShow={() => void act("show_copies", { batch: b.id })} />
        )}
        <div>
          <p className="font-medium">Originals</p>
          <p className="text-xs text-muted">Still where they were, untouched.</p>
          {b.originals.map(([folder, clip]) => <Place key={folder} path={folder} onShow={() => void act("reveal_clip", { id: clip })} />)}
        </div>
      </div>
      {b.skipped > 0 && <p className="mt-4 text-muted">{plural(b.skipped, "clip was", "clips were")} already about as small as {b.skipped === 1 ? "it" : "they"} can be, so no copy was made.</p>}
      {b.failed > 0 && (
        <div className="mt-4 text-bad">
          <p className="flex gap-2"><TriangleAlert size={15} className="mt-0.5 shrink-0" />{plural(b.failed, "clip")} couldn't be copied:</p>
          <ul className="mt-1 ml-6 list-disc text-xs">{b.problems.map(([name, why]) => <li key={name} className="break-all">{name}: {why}</li>)}</ul>
        </div>
      )}
      {b.done > 0 && <p className="mt-4 rounded-lg bg-white/[0.04] px-3 py-2.5 text-muted">Watch a few copies first. If you're happy with them, move the originals to the Recycle Bin to free up the space: point at a clip and click the bin, or select several and press Delete. Or keep both.{!b.inLibrary && " If you delete the originals, add the copies to your library so the clips stay here."}</p>}
      {b.done > 0 && <p className="mt-3 text-xs text-faint">To find them again later, open Storage Manager, or right-click a clip and choose Show smaller copy.</p>}
    </Dialog>
  );
}

function Place({ title, path, onShow }: { title?: string; path: string; onShow: () => void }) {
  return (
    <div className="mt-1.5 flex items-center gap-3">
      <div className="min-w-0 flex-1">
        {title && <p className="font-medium">{title}</p>}
        <p className="selectable text-xs break-all text-muted">{path}</p>
      </div>
      <button className="btn shrink-0" onClick={onShow}><FolderOpen size={15} />Show</button>
    </div>
  );
}

/** On the Storage page: start a batch for every clip, or follow the one being made. */
export function CopiesSection({ ids }: { ids: number[] }) {
  const b = useStore((s) => s.copies);
  const working = !!b && b.waiting > 0;
  const [places, setPlaces] = useState<CopyPlace[]>([]);
  useEffect(() => { void call<CopyPlace[]>("copy_places").then(setPlaces, () => {}); }, [b?.id, b?.done]);
  return (
    <section>
      <h2 className="h-sec">Make clips smaller</h2>
      <p className="mb-3 text-muted">Makes smaller copies on your graphics card, in their own folder, without touching the originals. You choose which to keep afterwards. You can also right-click any clips and choose <span className="text-text">Make smaller copies</span>.</p>
      {working ? (
        <div className="max-w-xl rounded-lg border border-line p-3">
          <p className="num mb-2 flex justify-between gap-3 text-muted">
            <span className="truncate">{b.paused ? "Waiting while you play" : b.current ? `Making ${b.current}` : "Starting"}</span>
            <span className="shrink-0">{b.total - b.waiting} of {b.total}</span>
          </p>
          <Bar label="Smaller copies" value={b.total ? (b.total - b.waiting) / b.total : 0} />
          <button className="btn mt-3" onClick={() => void act("stop_copies", undefined, "Stopping after the copy being made now").then(refreshCopies)}><Square size={14} />Stop</button>
        </div>
      ) : (
        <div className="flex flex-wrap items-center gap-3">
          <button className="btn" disabled={!ids.length} onClick={() => openCopies(ids)}><Minimize2 size={15} />Make smaller copies of all {plural(ids.length, "clip")}…</button>
        </div>
      )}
      {places.length > 0 && (
        <div className="mt-5 max-w-2xl">
          <p className="font-medium">Your smaller copies</p>
          <p className="text-muted">{places.length === 1 ? "They're" : "They're in these folders,"} kept apart from your originals{places.length === 1 ? " in this folder" : ""}.</p>
          <ul className="mt-2 divide-y divide-line rounded-lg border border-line">
            {places.map((p) => (
              <li key={p.folder} className="flex items-center gap-3 px-3 py-2.5">
                <div className="min-w-0 flex-1">
                  <p className="selectable font-medium break-all">{p.folder}</p>
                  <p className="num text-xs text-muted">{copiesOf(p.copies)}, {bytes(p.bytes)}</p>
                </div>
                <button className="btn shrink-0" onClick={() => revealCopy(p.newest)}><FolderOpen size={15} />Open folder</button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
