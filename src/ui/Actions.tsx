import { Check, ChevronLeft, ChevronRight, ExternalLink, FolderOpen, Gamepad2, Heart, LayoutGrid, Layers, List, Minimize2, Pencil, Play, Plus, RotateCw, ScanEye, Send, Tag, Trash2, X } from "lucide-react";
import { openCopies, revealCopy, useCopyOf } from "./Copies";
import { openDiscord } from "./Discord";
import { askRecycle } from "./Recycle";
import { askRename } from "./Rename";
import { useMemo, useState } from "react";
import { plural } from "../lib/format";
import {
  act, clearSelection, go, NO_FILTERS, openViewer, refreshCollections, selectAll, setFavourite, setFilters, setInCollection, setPrefs, SORT_LABELS, useStore, type Filters, type Sort,
} from "../lib/store";
import { Dot, MenuItem, NameDialog, Popover, Select, UNSORTED_COLOUR } from "./bits";

// ---------------------------------------------------------------- shared pickers

export function GamePicker({ ids, onDone }: { ids: number[]; onDone: () => void }) {
  const games = useStore((s) => s.games), byId = useStore((s) => s.byId);
  const current = new Set(ids.map((id) => byId.get(id)?.gameId ?? null));
  const pick = (id: number | null, name: string) => { void act("set_game", { ids, gameId: id }, `Moved ${plural(ids.length, "clip")} to ${name}`); onDone(); };
  return <>
    {games.filter((g) => g.enabled).map((g) => <MenuItem key={g.id} icon={<Dot colour={g.colour} />} checked={current.size === 1 && current.has(g.id)} onClick={() => pick(g.id, g.name)}>{g.name}</MenuItem>)}
    <MenuItem icon={<Dot colour={UNSORTED_COLOUR} />} checked={current.size === 1 && current.has(null)} onClick={() => pick(null, "Unsorted")}>Unsorted</MenuItem>
  </>;
}

export function CollectionPicker({ ids, onDone, onNew }: { ids: number[]; onDone: () => void; onNew: () => void }) {
  const collections = useStore((s) => s.collections);
  return <>
    {collections.map((c) => {
      const all = ids.every((id) => c.clips.includes(id));
      return <MenuItem key={c.id} checked={all} icon={<Layers size={14} />} onClick={() => { void setInCollection(c.id, ids, !all, all ? `Removed from ${c.name}` : `Added to ${c.name}`); onDone(); }}>{c.name}</MenuItem>;
    })}
    {collections.length > 0 && <div className="mx-2 my-1 border-t border-line" />}
    <MenuItem icon={<Plus size={14} />} onClick={onNew}>New collection…</MenuItem>
  </>;
}

export function useTagNames() {
  const clips = useStore((s) => s.clips);
  return useMemo(() => [...new Set(clips.flatMap((c) => c.tags))].sort((a, b) => a.localeCompare(b)), [clips]);
}

export type Ask = { kind: "tag" | "collection"; ids: number[]; /** What to suggest calling it. */ name?: string } | null;
export function AskDialogs({ ask, onClose }: { ask: Ask; onClose: () => void }) {
  const tags = useTagNames();
  if (!ask) return null;
  const n = plural(ask.ids.length, "clip");
  return ask.kind === "tag"
    ? <NameDialog title={`Tag ${n}`} label="Tag" action="Add tag" suggestions={tags} onClose={onClose} onSave={(name) => void act("add_tag", { ids: ask.ids, name }, `Tagged ${n}`)} />
    : <NameDialog title="New collection" label="Name" initial={ask.name} action="Create" onClose={onClose} onSave={async (name) => {
        const id = await act<number>("save_collection", { id: null, name });
        if (id == null) return;
        if (ask.ids.length) await setInCollection(id, ask.ids, true, `Added ${n} to ${name}`);
        else await refreshCollections();
      }} />;
}

// ---------------------------------------------------------------- right-click menu

export function ContextMenu() {
  const menu = useStore((s) => s.menu);
  const [ask, setAsk] = useState<Ask>(null);
  return <>
    {menu && <MenuBody key={`${menu.x},${menu.y},${menu.ids.join()}`} menu={menu} setAsk={setAsk} />}
    <AskDialogs ask={ask} onClose={() => setAsk(null)} />
  </>;
}

function MenuBody({ menu, setAsk }: { menu: NonNullable<ReturnType<typeof useStore.getState>["menu"]>; setAsk: (a: Ask) => void }) {
  const [panel, setPanel] = useState<"main" | "game" | "collection">("main");
  const clip = useStore((s) => s.byId.get(menu.ids[0]));
  const { ids } = menu, one = ids.length === 1;
  const review = useStore((s) => ids.filter((id) => s.byId.get(id)?.needsReview).length);
  const copy = useCopyOf(one ? ids[0] : null);
  const close = () => useStore.setState({ menu: null });
  if (!clip) return null;
  const line = <div className="mx-2 my-1 border-t border-line" />;
  const arrow = <ChevronRight size={14} />;
  const allFav = ids.every((id) => useStore.getState().byId.get(id)?.favourite);
  const run = (f: () => void) => () => { f(); close(); };
  return (
    <Popover at={menu} onClose={close} className="w-60">
      {panel !== "main" && <><MenuItem icon={<ChevronLeft size={14} />} onClick={() => setPanel("main")}>{panel === "game" ? "Set game" : "Add to collection"}</MenuItem>{line}</>}
      {panel === "game" && <GamePicker ids={ids} onDone={close} />}
      {panel === "collection" && <CollectionPicker ids={ids} onDone={close} onNew={run(() => setAsk({ kind: "collection", ids }))} />}
      {panel === "main" && <>
        {!one && <p className="px-2.5 pt-1 pb-1.5 text-xs text-faint">{plural(ids.length, "clip")} selected</p>}
        {one && <MenuItem icon={<Play size={14} />} onClick={run(() => openViewer(clip.id, [clip.id]))}>Open</MenuItem>}
        {one && <MenuItem icon={<Pencil size={14} />} hint="F2" onClick={run(() => askRename(clip.id))}>Rename…</MenuItem>}
        {review > 0 && <MenuItem icon={<Check size={14} />} onClick={run(() => void act("confirm_games", { ids }, "Confirmed"))}>{one ? `Confirm game` : `Confirm ${review} flagged`}</MenuItem>}
        <MenuItem icon={<Gamepad2 size={14} />} hint={arrow} onClick={() => setPanel("game")}>Set game</MenuItem>
        {line}
        <MenuItem icon={<Heart size={14} />} onClick={run(() => void setFavourite(ids, !allFav))}>{allFav ? "Remove from favourites" : "Add to favourites"}</MenuItem>
        <MenuItem icon={<Tag size={14} />} onClick={run(() => setAsk({ kind: "tag", ids }))}>Add tag…</MenuItem>
        <MenuItem icon={<Layers size={14} />} hint={arrow} onClick={() => setPanel("collection")}>Add to collection</MenuItem>
        {menu.collection != null && <MenuItem icon={<X size={14} />} onClick={run(() => void setInCollection(menu.collection!, ids, false, "Removed from collection"))}>Remove from collection</MenuItem>}
        {line}
        {one && <MenuItem icon={<ScanEye size={14} />} onClick={run(() => go({ page: "similar", id: clip.id }))}>Find similar clips</MenuItem>}
        {one && <MenuItem icon={<Send size={14} />} onClick={run(() => openDiscord(clip.id))}>Post on Discord…</MenuItem>}
        <MenuItem icon={<Minimize2 size={14} />} onClick={run(() => openCopies(ids))}>{one ? "Make a smaller copy…" : "Make smaller copies…"}</MenuItem>
        <MenuItem icon={<RotateCw size={14} />} onClick={run(() => void act("reanalyse", { ids }, `Queued ${plural(ids.length, "clip")} for AI`))}>Analyse again</MenuItem>
        {one && <>
          {line}
          <MenuItem icon={<FolderOpen size={14} />} onClick={run(() => void act("reveal_clip", { id: clip.id }))}>Show in File Explorer</MenuItem>
          {copy && <MenuItem icon={<Minimize2 size={14} />} onClick={run(() => revealCopy(copy))}>Show smaller copy</MenuItem>}
          <MenuItem icon={<ExternalLink size={14} />} onClick={run(() => void act("open_clip_externally", { id: clip.id }))}>Open in default player</MenuItem>
        </>}
        {line}
        <MenuItem icon={<Trash2 size={14} />} hint="Del" danger onClick={run(() => askRecycle(ids))}>Move to Recycle Bin</MenuItem>
      </>}
    </Popover>
  );
}

// ---------------------------------------------------------------- multi-select bar

export function SelectionBar({ all }: { all: number[] }) {
  const selected = useStore((s) => s.selected);
  const [pop, setPop] = useState<{ kind: "game" | "collection"; x: number; y: number } | null>(null), [ask, setAsk] = useState<Ask>(null);
  const ids = useMemo(() => [...selected], [selected]);
  const allFav = useStore((s) => ids.length > 0 && ids.every((id) => s.byId.get(id)?.favourite));
  const open = (kind: "game" | "collection") => (e: React.MouseEvent) => { const r = e.currentTarget.getBoundingClientRect(); setPop({ kind, x: r.left, y: r.top - 320 }); };
  return <>
    {ids.length > 0 && (
      <div className="absolute inset-x-0 bottom-5 z-20 flex justify-center px-6">
        <div role="toolbar" aria-label="Selected clips" className="pop flex animate-in flex-wrap items-center gap-1 p-1.5 pl-4">
          <span className="num mr-2 font-medium">{ids.length.toLocaleString()} selected</span>
          <button className="btn btn-ghost" onClick={open("game")}><Gamepad2 size={15} />Set game</button>
          <button className="btn btn-ghost" onClick={() => setAsk({ kind: "tag", ids })}><Tag size={15} />Tag</button>
          <button className="btn btn-ghost" onClick={open("collection")}><Layers size={15} />Collect</button>
          <button className="btn btn-ghost" onClick={() => openCopies(ids)}><Minimize2 size={15} />Make smaller</button>
          <button className="btn btn-ghost" onClick={() => void setFavourite(ids, !allFav)}><Heart size={15} fill={allFav ? "currentColor" : "none"} />{allFav ? "Unfavourite" : "Favourite"}</button>
          <button className="btn btn-ghost" onClick={() => askRecycle(ids)}><Trash2 size={15} />Delete</button>
          {ids.length < all.length && <button className="btn btn-ghost" onClick={() => selectAll(all)}>Select all</button>}
          <button className="btn btn-ghost btn-icon" aria-label="Clear selection" onClick={clearSelection}><X size={16} /></button>
        </div>
      </div>
    )}
    {pop && (
      <Popover at={pop} onClose={() => setPop(null)} className="w-56">
        {pop.kind === "game" ? <GamePicker ids={ids} onDone={() => { setPop(null); clearSelection(); }} />
          : <CollectionPicker ids={ids} onDone={() => setPop(null)} onNew={() => { setPop(null); setAsk({ kind: "collection", ids }); }} />}
      </Popover>
    )}
    <AskDialogs ask={ask} onClose={() => setAsk(null)} />
  </>;
}

// ---------------------------------------------------------------- filters and view options

const sorts = (Object.keys(SORT_LABELS) as Sort[]).map((value) => ({ value, label: SORT_LABELS[value] }));
const dates: { value: Filters["date"]; label: string }[] = [
  { value: "any", label: "Any date" }, { value: "7", label: "Past 7 days" }, { value: "30", label: "Past 30 days" }, { value: "90", label: "Past 3 months" }, { value: "365", label: "Past year" },
];
const lengths: { value: Filters["length"]; label: string }[] = [
  { value: "any", label: "Any length" }, { value: "15", label: "Under 15 s" }, { value: "30", label: "15 to 30 s" }, { value: "60", label: "30 to 60 s" }, { value: "more", label: "Over 1 min" },
];

const kinds: { value: Filters["kind"]; label: string }[] = [
  { value: "any", label: "Clips and recordings" }, { value: "clips", label: "Only clips" }, { value: "recordings", label: "Only recordings" },
];

const kills: { value: Filters["best"]; label: string }[] = [
  { value: "any", label: "Any round" }, { value: "3", label: "3K or better" }, { value: "4", label: "4K or better" }, { value: "5", label: "Ace or better" },
];

export const isFiltered = (f: Filters) => JSON.stringify(f) !== JSON.stringify(NO_FILTERS);

export function FilterBar({ hideGame, hideFavourites, hideSort, hideKind }: { hideGame?: boolean; hideFavourites?: boolean; hideSort?: boolean; hideKind?: boolean }) {
  const f = useStore((s) => s.filters), games = useStore((s) => s.games), sort = useStore((s) => s.prefs.sort), layout = useStore((s) => s.prefs.layout);
  const tags = useTagNames(), hasBest = useStore((s) => s.clips.some((c) => (c.best ?? 0) >= 3)), hasRecordings = useStore((s) => s.clips.some((c) => c.recording));
  const gameOptions: { value: Filters["game"]; label: string; icon?: React.ReactNode }[] = [
    { value: "any", label: "All games" }, ...games.filter((g) => g.enabled).map((g) => ({ value: g.id, label: g.name, icon: <Dot colour={g.colour} /> })),
    { value: "unsorted", label: "Unsorted", icon: <Dot colour={UNSORTED_COLOUR} /> },
  ];
  return (
    <div className="flex flex-wrap items-center gap-2 px-7 pb-5">
      {!hideKind && (hasRecordings || f.kind !== "any") && <Select label="Clips or recordings" value={f.kind} active={f.kind !== "any"} options={kinds} onChange={(kind) => setFilters({ kind })} className="w-48" />}
      {!hideGame && <Select<Filters["game"]> label="Game" value={f.game} active={f.game !== "any"} options={gameOptions} onChange={(game) => setFilters({ game })} />}
      <Select label="Date" value={f.date} active={f.date !== "any"} options={dates} onChange={(date) => setFilters({ date })} />
      <Select label="Length" value={f.length} active={f.length !== "any"} options={lengths} onChange={(length) => setFilters({ length })} />
      {(hasBest || f.best !== "any") && <Select label="Kills" value={f.best} active={f.best !== "any"} options={kills} onChange={(best) => setFilters({ best })} />}
      {(tags.length > 0 || f.tag) && <Select<string | null> label="Tag" value={f.tag} active={f.tag != null} options={[{ value: null, label: "Any tag" }, ...tags.map((t) => ({ value: t, label: t }))]} onChange={(tag) => setFilters({ tag })} />}
      {!hideFavourites && <button className="btn" aria-pressed={f.favourites} onClick={() => setFilters({ favourites: !f.favourites })}><Heart size={14} fill={f.favourites ? "currentColor" : "none"} />Favourites</button>}
      {isFiltered(f) && <button className="btn btn-ghost" onClick={() => setFilters(NO_FILTERS)}>Clear filters</button>}
      <div className="ml-auto flex items-center gap-2">
        {!hideSort && <Select label="Sort" value={sort} options={hasBest ? sorts : sorts.filter((s) => s.value !== "best")} onChange={(v) => setPrefs({ sort: v })} className="w-36" />}
        <div role="group" aria-label="Layout" className="flex rounded-lg border border-line bg-panel p-[2px]">
          {([["grid", LayoutGrid, "Grid"], ["list", List, "List"]] as const).map(([k, Icon, name]) => (
            <button key={k} aria-label={name} title={name} aria-pressed={layout === k} onClick={() => setPrefs({ layout: k })} className={`grid h-[26px] w-8 place-items-center rounded-md ${layout === k ? "bg-white/10 text-text" : "text-faint hover:text-text"}`}><Icon size={15} /></button>
          ))}
        </div>
      </div>
    </div>
  );
}
