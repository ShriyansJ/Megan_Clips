import { listen } from "@tauri-apps/api/event";
import { useMemo } from "react";
import { create } from "zustand";
import { call, type AccountState, type AppInfo, type Clip, type ClippingInfo, type ClipSettings, type ClipStatus, type Collection, type CopyBatch, type Game, type QueueInfo, type SavedClip, type Settings } from "./api";
import { playable, shuffled } from "./pick";
import type { Scheme, SchemeBg } from "./tint";
import { bestLabel, bytes, clipLength, recordingLength } from "./format";
import type { SeasonPick } from "../ui/Season";

export type Page =
  | "overview" | "clipping" | "clip-keys" | "clip-saved" | "recordings" | "clip-settings" | "clips" | "games" | "game" | "favourites" | "recent" | "timeline" | "highlights" | "showdown" | "recap" | "year" | "search" | "similar"
  | "collections" | "collection" | "import" | "ai" | "storage" | "settings";
export type Route = { page: Page; id?: number };
export type SettingsTab = "general" | "library" | "look" | "megan" | "processing";
export type Sort = "newest" | "oldest" | "added" | "longest" | "shortest" | "largest" | "smallest" | "name" | "game" | "best";
export type Filters = { game: "any" | "unsorted" | number; date: "any" | "7" | "30" | "90" | "365"; length: "any" | "15" | "30" | "60" | "more"; favourites: boolean; review: boolean; tag: string | null; best: "any" | "3" | "4" | "5"; kind: "any" | "clips" | "recordings" };
export const NO_FILTERS: Filters = { game: "any", date: "any", length: "any", favourites: false, review: false, tag: null, best: "any", kind: "any" };
export type Toast = { id: number; text: string; tone: "ok" | "bad"; open?: () => void };
/** What a page shows behind itself: a picture, and the clip it came from if it can play. */
export type Scene = { src: string; clip?: Clip };
type Prefs = { layout: "grid" | "list"; sort: Sort; collapsed: boolean; volume: number; muted: boolean; /** Megan behind every page. */ wall: boolean; /** The theme takes its colour from her photo. */ tint: boolean; /** The opening as the window appears. */ intro: boolean; /** Her photo changes every few seconds. */ slides: boolean;
  /** The opening's photo: null for a different sharp one each time, a place in PHOTOS, or -1 for your own picture. */ introPick: number | null;
  /** MEGAN's copy of your own opening picture. */ introImage: string | null; /** Today's photo of Megan on Overview. */ daily: boolean;
  /** Minutes away before the screensaver, or 0 for never. */ saver: number; /** What drifts across the window: the month's, one in particular, or nothing. */ season: SeasonPick;
  /** The colours of buttons and highlights. */ scheme: Scheme; /** The colour of the backgrounds. */ schemeBg: SchemeBg; /** The Settings tab you were last on. */ settingsTab: SettingsTab;
  /** The sidebar's sections that are open. */ navOpen: string[];
  /** Surprise me plays only favourites. */ surpriseFavourites: boolean;
  /** Which clips Clip showdown puts up. */ showdown: { game: number | "any"; from: "all" | "favourites" | "best" } };

const PREFS = "megan.prefs";
const prefs = (): Prefs => {
  const base: Prefs = { layout: "grid", sort: "newest", collapsed: false, volume: 0.8, muted: false, wall: true, tint: true, intro: true, slides: true, introPick: null, introImage: null, daily: true, saver: 5, season: "month", scheme: "cherry", schemeBg: "tint", settingsTab: "general", navOpen: ["Library"], surpriseFavourites: false, showdown: { game: "any", from: "all" } };
  try { return { ...base, ...JSON.parse(localStorage.getItem(PREFS) ?? "{}") }; } catch { return base; }
};

type State = {
  ready: boolean; fatal: string | null; info: AppInfo | null; account: AccountState | null;
  clips: Clip[]; byId: Map<number, Clip>; games: Game[]; collections: Collection[]; queue: QueueInfo | null; queueTick: number;
  route: Route; history: Route[]; query: string; filters: Filters; prefs: Prefs;
  selected: Set<number>; anchor: number | null;
  viewer: { id: number; list: number[]; at?: number; /** Playing at random, one after another. */ surprise?: boolean } | null;
  /** The clip being made into a copy for Discord, and the part of it, if a part was chosen. */
  discord: { id: number; range: [number, number] | null } | null;
  /** Clips waiting to be asked how much smaller to make their copies. */
  copyAsk: number[] | null;
  /** The newest batch of smaller copies. */
  copies: CopyBatch | null;
  menu: { x: number; y: number; ids: number[]; collection?: number } | null;
  toasts: Toast[];
  scene: Scene | null;
  /** A page's own photo of Megan, by its place in PHOTOS, in place of the one behind every page. */
  wall: number | null;
  /** Where the slideshow behind the pages is, or null before it has moved. */
  slide: number | null;
  clipping: ClipStatus | null;
  /** Clips waiting to be confirmed for the Recycle Bin. */
  recycleAsk: number[] | null;
  /** The clip being renamed. */ renameAsk: number | null;
  /** The screensaver is showing. */
  saver: boolean;
  /** A game, or anything fullscreen, is in front, so nothing moves for nothing. */
  gaming: boolean;
};

export const useStore = create<State>(() => ({
  ready: false, fatal: null, info: null, account: null, clips: [], byId: new Map(), games: [], collections: [], queue: null, queueTick: 0,
  route: { page: "overview" }, history: [], query: "", filters: NO_FILTERS, prefs: prefs(),
  selected: new Set(), anchor: null, viewer: null, discord: null, copyAsk: null, copies: null, menu: null, toasts: [], scene: null, wall: null, slide: null, clipping: null, recycleAsk: null, renameAsk: null, saver: false, gaming: false,
}));
const { setState: set, getState: get } = useStore;

// ---------------------------------------------------------------- loading and live updates

const index = (clips: Clip[]) => ({ clips, byId: new Map(clips.map((c) => [c.id, c])) });

async function reload() {
  const [clips, games, collections] = await Promise.all([call<Clip[]>("list_clips", { ids: null }), call<Game[]>("list_games"), call<Collection[]>("list_collections")]);
  set((s) => {
    const next = index(clips);
    return { ...next, games, collections, selected: new Set([...s.selected].filter((id) => next.byId.has(id))) };
  });
}

async function patch(ids: number[]) {
  const fresh = new Map((await call<Clip[]>("list_clips", { ids })).map((c) => [c.id, c]));
  const asked = new Set(ids);
  set((s) => {
    const seen = new Set<number>();
    const clips = s.clips.flatMap((c) => {
      if (!asked.has(c.id)) return [c];
      seen.add(c.id);
      const f = fresh.get(c.id);
      return f ? [f] : [];
    });
    for (const [id, c] of fresh) if (!seen.has(id)) clips.push(c);
    return index(clips);
  });
}

export const refreshInfo = async () => set({ info: await call<AppInfo>("app_info") });
const refreshQueue = async () => {
  const [queue, copies] = await Promise.all([call<QueueInfo>("queue_info"), call<CopyBatch | null>("copies_status")]);
  set((s) => ({ queue, copies, queueTick: s.queueTick + 1 }));
};
export const refreshCopies = async () => set({ copies: await call<CopyBatch | null>("copies_status") });
export const refreshCollections = async () => set({ collections: await call<Collection[]>("list_collections") });

/** Runs at most one at a time and once more if asked again meanwhile, so bursts of events stay cheap. */
function coalesce(fn: () => Promise<void>) {
  let running = false, again = false;
  return async () => {
    if (running) { again = true; return; }
    running = true;
    do { again = false; try { await fn(); } catch (e) { console.error(e); } } while (again);
    running = false;
  };
}

let started = false;
/** Asks whether you're signed in. Until you are, nothing else in the library can be read. */
export async function checkAccount() {
  try {
    const account = await call<AccountState>("account_state");
    set({ account });
    return account;
  } catch (e) {
    set({ fatal: String(e) });
    return null;
  }
}

/** Locks MEGAN again. Reloading clears everything the window had loaded. */
export async function signOut() {
  await act("sign_out");
  location.reload();
}

export async function start() {
  if (started) return;
  started = true;
  const info = coalesce(refreshInfo), queue = coalesce(refreshQueue), library = coalesce(reload);
  try {
    await listen("app", info);
    await listen("queue", queue);
    await listen("library", library);
    await listen<number[]>("clips", (e) => void patch(e.payload).catch(console.error));
    await listen<ClipStatus>("recorder", (e) => set({ clipping: e.payload }));
    void call("watching", { id: null }).catch(console.error); // a reload closes the viewer without it saying so
    await listen<SavedClip>("clip-saved", (e) => saved(e.payload));
    await Promise.all([refreshInfo(), reload(), refreshQueue(), call<ClippingInfo>("clipping_info").then((i) => set({ clipping: i.status }))]);
    set({ ready: true });
  } catch (e) {
    set({ fatal: String(e) });
  }
}

// ---------------------------------------------------------------- actions

let toastId = 0;
/** Tells you about a clip you just saved. Clicking it opens the clip, once the library has it. */
function saved(s: SavedClip) {
  if (!s.path) return toast(s.error ?? "The clip could not be saved", "bad");
  const sized = s.shrinking ? "" : ` (${bytes(s.bytes)})`; // not its final size yet
  if (s.recording) return toast(`Recording saved: ${recordingLength(s.seconds)} of ${s.name === "Screen" ? "your screen" : s.name}${sized}`, "ok", () => openMade(s.path!));
  toast(`Saved the last ${clipLength(Math.round(s.seconds))}${s.name === "Screen" ? "" : ` of ${s.name}`}${sized}`, "ok", () => openMade(s.path!));
}

/** Opens a clip MEGAN just made, if the library has found it yet, on the page that lists what you've made. */
export function openMade(path: string) {
  const clip = get().clips.find((c) => c.path.toLowerCase() === path.toLowerCase());
  go({ page: "clip-saved" });
  if (clip) openViewer(clip.id, [clip.id]);
}

export function toast(text: string, tone: Toast["tone"] = "ok", open?: () => void) {
  const id = ++toastId;
  set((s) => ({ toasts: [...s.toasts.slice(-2), { id, text, tone, open }] }));
  setTimeout(() => dismiss(id), tone === "bad" || open ? 7000 : 3200);
}
export const dismiss = (id: number) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));

/** Runs a backend action and tells the user if it fails. Resolves to undefined on failure. */
export async function act<T = void>(cmd: string, args?: Record<string, unknown>, done?: string): Promise<T | undefined> {
  try {
    const r = await call<T>(cmd, args);
    if (done) toast(done);
    return r;
  } catch (e) {
    const text = String(e);
    toast(text.charAt(0).toUpperCase() + text.slice(1), "bad");
    return undefined;
  }
}

export function go(route: Route) {
  const { route: now, history } = get();
  const same = now.page === route.page && now.id === route.id;
  set({ route, history: same ? history : [...history.slice(-30), now], viewer: null, selected: new Set(), anchor: null, menu: null, ...(same ? {} : { filters: NO_FILTERS, query: "" }) });
}
export function back() {
  const { history } = get();
  const last = history.at(-1);
  if (last) set({ route: last, history: history.slice(0, -1), selected: new Set(), filters: NO_FILTERS, query: "" });
}
/** Settings, open on one tab. */
export const openSettings = (tab: SettingsTab) => { setPrefs({ settingsTab: tab }); go({ page: "settings" }); };
export function setPrefs(p: Partial<Prefs>) {
  const next = { ...get().prefs, ...p };
  set({ prefs: next });
  try { localStorage.setItem(PREFS, JSON.stringify(next)); } catch { /* preferences are optional */ }
}
/** Searching from a page without a clip list jumps to All Clips. */
const SEARCHABLE: Page[] = ["clips", "game", "favourites", "recent", "timeline", "collection", "highlights"];
export function setQuery(query: string) {
  if (query && !SEARCHABLE.includes(get().route.page)) go({ page: "clips" });
  set({ query });
}
export const setFilters = (f: Partial<Filters>) => set((s) => ({ filters: { ...s.filters, ...f } }));
export const openViewer = (id: number, list: number[], at?: number) => set({ viewer: { id, list, at }, menu: null });
/** Random clips back to back, each once before any comes round again. `first` keeps the clip that's playing. */
export function surprise(first?: number) {
  const { clips, prefs } = get(), all = clips.filter(playable), favourites = all.filter((c) => c.favourite);
  const from = prefs.surpriseFavourites && favourites.length ? favourites : all;
  const rest = shuffled(from.map((c) => c.id).filter((id) => id !== first)), list = first != null ? [first, ...rest] : rest;
  if (!list.length) return toast("There are no clips to play yet", "bad");
  set({ viewer: { id: list[0], list, surprise: true }, menu: null });
}
/** Moves the viewer along its list. Surprise me shuffles again after the last clip. */
export function stepViewer(by: number) {
  const { viewer } = get();
  if (!viewer) return;
  const next = viewer.list[viewer.list.indexOf(viewer.id) + by];
  if (next != null) return set({ viewer: { ...viewer, id: next, at: undefined } });
  if (!viewer.surprise || by < 0) return;
  surprise();
  const again = get().viewer!; // not the clip that just played, straight away
  if (again.id === viewer.id && again.list.length > 1) set({ viewer: { ...again, id: again.list[1], list: [...again.list.slice(1), again.id] } });
}
export const closeViewer = () => set({ viewer: null });
export const setScene = (scene: Scene | null) => set({ scene });
export const setWall = (wall: number | null) => set({ wall });
export const setSlide = (slide: number) => set({ slide });
export const clearSelection = () => set({ selected: new Set(), anchor: null });

export function select(id: number, list: number[], mode: "toggle" | "range") {
  set((s) => {
    const selected = new Set(s.selected);
    if (mode === "range" && s.anchor != null) {
      const a = list.indexOf(s.anchor), b = list.indexOf(id);
      if (a >= 0 && b >= 0) {
        for (const x of list.slice(Math.min(a, b), Math.max(a, b) + 1)) selected.add(x);
        return { selected };
      }
    }
    if (!selected.delete(id)) selected.add(id);
    return { selected, anchor: id };
  });
}
export const selectAll = (list: number[]) => set({ selected: new Set(list) });

export async function saveSettings(p: Partial<Settings>) {
  const info = get().info;
  if (!info) return;
  const settings = { ...info.settings, ...p };
  set({ info: { ...info, settings } }); // respond at once; the backend confirms or corrects it
  await act("save_settings", { settings });
  await refreshInfo();
}
export const saveClipSettings = async (p: Partial<ClipSettings>) => { const info = get().info; if (info) await saveSettings({ clip: { ...info.settings.clip, ...p } }); };
export async function setFavourite(ids: number[], on: boolean) {
  await act("set_favourite", { ids, on });
}
export async function setInCollection(id: number, clipIds: number[], on: boolean, done?: string) {
  await act("set_in_collection", { id, clipIds, on }, done);
  await refreshCollections();
}

// ---------------------------------------------------------------- derived data

const SORTS: Record<Exclude<Sort, "game">, (a: Clip, b: Clip) => number> = {
  newest: (a, b) => b.recordedAt - a.recordedAt,
  oldest: (a, b) => a.recordedAt - b.recordedAt,
  added: (a, b) => b.addedAt - a.addedAt || b.recordedAt - a.recordedAt,
  longest: (a, b) => (b.duration ?? 0) - (a.duration ?? 0),
  shortest: (a, b) => (a.duration ?? Infinity) - (b.duration ?? Infinity),
  largest: (a, b) => b.size - a.size,
  smallest: (a, b) => a.size - b.size,
  name: (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" }),
  best: (a, b) => (b.best ?? 0) - (a.best ?? 0) || b.recordedAt - a.recordedAt,
};
export const SORT_LABELS: Record<Sort, string> = {
  newest: "Newest first", oldest: "Oldest first", added: "Recently added", longest: "Longest", shortest: "Shortest", largest: "Largest file", smallest: "Smallest file", name: "Name", game: "Game", best: "Most kills",
};

/** Puts clips in the order chosen, in place. By game is A to Z, newest first within each, with unsorted clips last. */
export function sortClips(clips: Clip[], sort: Sort, gameName: (id: number | null) => string) {
  if (sort !== "game") return clips.sort(SORTS[sort] ?? SORTS.newest);
  const name = (c: Clip) => (c.gameId == null ? null : gameName(c.gameId));
  return clips.sort((a, b) => {
    const [x, y] = [name(a), name(b)];
    return (x == null ? 1 : 0) - (y == null ? 1 : 0) || (x ?? "").localeCompare(y ?? "", undefined, { sensitivity: "base" }) || b.recordedAt - a.recordedAt;
  });
}

export function filterClips(clips: Clip[], query: string, f: Filters, gameName: (id: number | null) => string) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const since = f.date === "any" ? -Infinity : Date.now() - Number(f.date) * 86400_000;
  return clips.filter((c) => {
    if (f.game === "unsorted" ? c.gameId != null : f.game !== "any" && c.gameId !== f.game) return false;
    if (f.favourites && !c.favourite) return false;
    if (f.review && !c.needsReview) return false;
    if (f.tag && !c.tags.includes(f.tag)) return false;
    if (f.best !== "any" && (c.best ?? 0) < Number(f.best)) return false;
    if (f.kind !== "any" && c.recording !== (f.kind === "recordings")) return false;
    if (c.recordedAt < since) return false;
    const d = c.duration ?? 0;
    if (f.length === "15" && d >= 15) return false;
    if (f.length === "30" && (d < 15 || d >= 31)) return false;
    if (f.length === "60" && (d < 31 || d >= 60)) return false;
    if (f.length === "more" && d < 60) return false;
    if (!words.length) return true;
    const hay = `${c.name} ${gameName(c.gameId)} ${c.tags.join(" ")} ${c.sourceTitle ?? ""} ${bestLabel(c.best) ?? ""}${c.best === 5 ? " 5k" : ""}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

export function useGameMap() {
  const games = useStore((s) => s.games);
  return useMemo(() => new Map(games.map((g) => [g.id, g])), [games]);
}

/** Applies the current search, filters and sort to a page's clips. */
export function useVisible(clips: Clip[]) {
  const query = useStore((s) => s.query), filters = useStore((s) => s.filters), sort = useStore((s) => s.prefs.sort);
  const games = useGameMap();
  return useMemo(
    () => { const name = (id: number | null) => (id == null ? "unsorted" : games.get(id)?.name ?? ""); return sortClips(filterClips(clips, query, filters, name), sort, name); },
    [clips, query, filters, sort, games],
  );
}

export type GameStats = { game: Game | null; clips: Clip[]; size: number; duration: number; latest: Clip | null };
/** Per-game totals, biggest first. `game: null` is Unsorted. */
export function useGameStats(): GameStats[] {
  const clips = useStore((s) => s.clips), games = useStore((s) => s.games);
  return useMemo(() => {
    const groups = new Map<number | null, GameStats>(games.map((g) => [g.id, { game: g, clips: [], size: 0, duration: 0, latest: null }]));
    groups.set(null, { game: null, clips: [], size: 0, duration: 0, latest: null });
    for (const c of clips) {
      const g = groups.get(c.gameId) ?? groups.get(null)!;
      g.clips.push(c);
      g.size += c.size;
      g.duration += c.duration ?? 0;
      if (!g.latest || c.recordedAt > g.latest.recordedAt) g.latest = c;
    }
    const rank = (g: GameStats) => (g.game == null ? 2 : g.game.kind === "other" ? 1 : 0);
    return [...groups.values()].sort((a, b) => rank(a) - rank(b) || b.clips.length - a.clips.length);
  }, [clips, games]);
}
