import { Trash2 } from "lucide-react";
import { call } from "../lib/api";
import { plural } from "../lib/format";
import { toast, useStore } from "../lib/store";
import { Confirm } from "./bits";

type Recycled = { moved: number[]; kept: string[] };

/** Asks before moving clips to the Recycle Bin. */
export const askRecycle = (ids: number[]) => { if (ids.length) useStore.setState({ recycleAsk: ids, menu: null }); };

/** Moves clips to the Windows Recycle Bin. A clip being watched steps aside first, on to the next one in the list. */
async function recycle(ids: number[]) {
  const s = useStore.getState(), gone = new Set(ids);
  if (s.viewer && gone.has(s.viewer.id)) {
    const { list, id } = s.viewer, at = list.indexOf(id);
    const next = list.slice(at + 1).find((i) => !gone.has(i)) ?? list.slice(0, at).reverse().find((i) => !gone.has(i));
    useStore.setState({ viewer: next != null ? { ...s.viewer, id: next, at: undefined, list: list.filter((i) => !gone.has(i)) } : null });
  }
  let r: Recycled;
  try {
    r = await call<Recycled>("recycle_clips", { ids });
  } catch (e) {
    toast(String(e), "bad");
    return;
  }
  const moved = new Set(r.moved);
  useStore.setState((st) => ({ selected: new Set([...st.selected].filter((i) => !moved.has(i))), viewer: st.viewer && { ...st.viewer, list: st.viewer.list.filter((i) => !moved.has(i)) } }));
  if (r.moved.length) toast(`Moved ${plural(r.moved.length, "clip")} to the Recycle Bin`);
  if (r.kept.length) toast(r.kept.length === 1 ? `Kept ${r.kept[0]}` : `${plural(r.kept.length, "clip")} kept. ${r.kept[0]}`, "bad");
}

export function RecycleDialog() {
  const ids = useStore((s) => s.recycleAsk), first = useStore((s) => (s.recycleAsk ? s.byId.get(s.recycleAsk[0]) : undefined));
  if (!ids) return null;
  const close = () => useStore.setState({ recycleAsk: null });
  const one = ids.length === 1;
  return (
    <Confirm title={one ? "Move this clip to the Recycle Bin?" : `Move ${plural(ids.length, "clip")} to the Recycle Bin?`} action="Move to Recycle Bin" onClose={close} onYes={() => void recycle(ids)}
      body={<>{one && first ? <span className="break-all text-text">{first.name}.{first.ext}</span> : "They"} {one ? "leaves" : "leave"} your library and {one ? "goes" : "go"} to the Windows Recycle Bin. Put {one ? "it" : "them"} back from there and {one ? "it comes" : "they come"} back with {one ? "its" : "their"} tags, favourites and collections.</>} />
  );
}

/** The bin button on a clip. */
export function RecycleButton({ id, className = "", size = 15 }: { id: number; className?: string; size?: number }) {
  return (
    <button aria-label="Move to Recycle Bin" title="Move to Recycle Bin (Delete)" onClick={(e) => { e.stopPropagation(); askRecycle([id]); }} className={`grid place-items-center ${className}`}>
      <Trash2 size={size} />
    </button>
  );
}
