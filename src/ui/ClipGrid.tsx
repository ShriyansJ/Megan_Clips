import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Clip } from "../lib/api";
import { askRecycle } from "./Recycle";
import { askRename } from "./Rename";
import { clearSelection, selectAll, useStore } from "../lib/store";
import { ClipCard, ClipRow, LIST_COLS } from "./ClipCard";

export type Section = { key: string; title?: ReactNode; clips: Clip[] };
type Row = { key: string; title?: ReactNode; clips?: Clip[] };
const GAP = 18, PAD = 28, MIN = 236, CAPTION = 52;

/** Virtualised, so ten thousand clips scroll like ten. Optional headings split it into sections. */
export function ClipGrid({ sections, header, scrollTo }: { sections: Section[]; header?: ReactNode; scrollTo?: string | null }) {
  const grid = useStore((s) => s.prefs.layout === "grid");
  const scroller = useRef<HTMLDivElement>(null), top = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0), [margin, setMargin] = useState(0);
  useLayoutEffect(() => {
    const measure = () => { setWidth(scroller.current!.clientWidth - PAD * 2); setMargin(top.current!.offsetHeight); };
    measure();
    const o = new ResizeObserver(measure);
    o.observe(scroller.current!);
    o.observe(top.current!);
    return () => o.disconnect();
  }, []);

  const columns = grid ? Math.max(1, Math.floor((width + GAP) / (MIN + GAP))) : 1;
  const card = (width - GAP * (columns - 1)) / columns;
  const rowHeight = grid ? Math.round((card * 9) / 16) + CAPTION + GAP : 64;
  const ids = useMemo(() => sections.flatMap((s) => s.clips.map((c) => c.id)), [sections]);
  const rows = useMemo(() => {
    const out: Row[] = [];
    for (const s of sections) {
      if (s.title) out.push({ title: s.title, key: s.key });
      for (let i = 0; i < s.clips.length; i += columns) out.push({ clips: s.clips.slice(i, i + columns), key: `${s.key}:${s.clips[i].id}` });
    }
    return out;
  }, [sections, columns]);

  const v = useVirtualizer({
    count: width > 0 ? rows.length : 0, getScrollElement: () => scroller.current, overscan: 3, scrollMargin: margin,
    estimateSize: (i) => (rows[i].clips ? rowHeight : 46), getItemKey: (i) => rows[i].key,
  });
  useLayoutEffect(() => v.measure(), [rowHeight, rows]);
  useEffect(() => {
    const i = scrollTo ? rows.findIndex((r) => r.key === scrollTo) : -1;
    if (i >= 0) v.scrollToIndex(i, { align: "start" });
  }, [scrollTo]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (useStore.getState().viewer || (e.target as HTMLElement).closest?.("input,textarea,[role=dialog]")) return;
      if (e.ctrlKey && e.key === "a") { e.preventDefault(); selectAll(ids); }
      if (e.key === "Escape") clearSelection();
      if (e.key === "Delete" && useStore.getState().selected.size) askRecycle([...useStore.getState().selected]);
      if (e.key === "F2" && useStore.getState().selected.size === 1) { e.preventDefault(); askRename([...useStore.getState().selected][0]); }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [ids]);

  return (
    <div ref={scroller} data-scroller className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <div ref={top}>
        {header}
        {!grid && rows.length > 0 && (
          <div className={`mx-7 mb-1 text-xs text-faint ${LIST_COLS}`}>
            <span /><span>Name</span><span>Game</span><span className="text-right">Length</span><span className="text-right">Size</span><span className="text-right">Date</span><span />
          </div>
        )}
      </div>
      <div className="relative mb-20" style={{ height: v.getTotalSize() }}>
        {v.getVirtualItems().map((item) => {
          const row = rows[item.index];
          return (
            <div key={item.key} className="absolute inset-x-7 top-0" style={{ height: item.size, transform: `translateY(${item.start - margin}px)` }}>
              {!row.clips ? <div className="flex h-full items-end pb-3">{row.title}</div>
                : grid ? <div className="grid" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`, gap: GAP }}>{row.clips.map((c) => <ClipCard key={c.id} clip={c} list={ids} />)}</div>
                : <ClipRow clip={row.clips[0]} list={ids} />}
            </div>
          );
        })}
      </div>
    </div>
  );
}
