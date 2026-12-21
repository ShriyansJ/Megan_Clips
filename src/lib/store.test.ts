import { beforeEach, describe, expect, it } from "vitest";
import type { Clip } from "./api";
import { back, filterClips, go, NO_FILTERS, openViewer, select, setFilters, setPrefs, setQuery, sortClips, stepViewer, surprise, useStore, type Filters } from "./store";

const DAY = 86400_000;
let next = 1;
const clip = (p: Partial<Clip> = {}): Clip => ({
  id: next++, path: "", name: "clip", ext: "mp4", size: 0, mtime: 0, addedAt: 0, recordedAt: Date.now(), duration: 30,
  width: null, height: null, fps: null, sourceTitle: null, gameId: null, gameSource: null, confidence: null, needsReview: false,
  favourite: false, tags: [], cacheKey: null, indexState: "done", aiState: "none", best: null, moments: [], recording: false, ...p,
});
const games: Record<number, string> = { 1: "Valorant", 2: "Counter-Strike 2" };
const gameName = (id: number | null) => (id == null ? "unsorted" : games[id] ?? "");
const ids = (clips: Clip[]) => clips.map((c) => c.id);
const run = (clips: Clip[], f: Partial<Filters> = {}, query = "") => ids(filterClips(clips, query, { ...NO_FILTERS, ...f }, gameName));

describe("filterClips", () => {
  const val = clip({ gameId: 1, name: "ace on bind", best: 5, favourite: true, duration: 12 });
  const cs = clip({ gameId: 2, name: "spray transfer", tags: ["funny"], duration: 45, needsReview: true });
  const none = clip({ name: "desktop", duration: 90, recordedAt: Date.now() - 40 * DAY });
  const all = [val, cs, none];

  it("lets everything through with no filters", () => {
    expect(run(all)).toEqual(ids(all));
  });
  it("filters by game, and by clips with no game", () => {
    expect(run(all, { game: 2 })).toEqual([cs.id]);
    expect(run(all, { game: "unsorted" })).toEqual([none.id]);
  });
  it("filters by favourites, review, tag and kills", () => {
    expect(run(all, { favourites: true })).toEqual([val.id]);
    expect(run(all, { review: true })).toEqual([cs.id]);
    expect(run(all, { tag: "funny" })).toEqual([cs.id]);
    expect(run(all, { best: "4" })).toEqual([val.id]);
  });
  it("filters by how long ago", () => {
    expect(run(all, { date: "30" })).toEqual([val.id, cs.id]);
  });
  it("puts each length in exactly one bucket", () => {
    expect(run(all, { length: "15" })).toEqual([val.id]);
    expect(run(all, { length: "60" })).toEqual([cs.id]);
    expect(run(all, { length: "more" })).toEqual([none.id]);
    const edges = [clip({ duration: 15 }), clip({ duration: 30.5 }), clip({ duration: 31 }), clip({ duration: 60 })];
    const buckets = (["15", "30", "60", "more"] as const).map((length) => run(edges, { length }));
    expect(buckets.flat().sort()).toEqual(ids(edges).sort());
  });
  it("keeps clips and recordings apart when asked", () => {
    const rec = clip({ recording: true });
    expect(run([...all, rec], { kind: "recordings" })).toEqual([rec.id]);
    expect(run([...all, rec], { kind: "clips" })).toEqual(ids(all));
    expect(run([...all, rec])).toEqual([...ids(all), rec.id]);
  });
  it("searches names, games, tags and kill labels, needing every word", () => {
    expect(run(all, {}, "valorant")).toEqual([val.id]);
    expect(run(all, {}, "FUNNY spray")).toEqual([cs.id]);
    expect(run(all, {}, "ace")).toEqual([val.id]);
    expect(run(all, {}, "5k")).toEqual([val.id]);
    expect(run(all, {}, "spray valorant")).toEqual([]);
  });
});

describe("selecting clips", () => {
  const list = [10, 11, 12, 13, 14];
  beforeEach(() => useStore.setState({ selected: new Set(), anchor: null }));
  const selected = () => [...useStore.getState().selected].sort();

  it("toggles one clip at a time", () => {
    select(11, list, "toggle");
    select(13, list, "toggle");
    expect(selected()).toEqual([11, 13]);
    select(11, list, "toggle");
    expect(selected()).toEqual([13]);
  });
  it("selects a range from the last clip clicked, in either direction", () => {
    select(13, list, "toggle");
    select(11, list, "range");
    expect(selected()).toEqual([11, 12, 13]);
  });
  it("treats a range with nothing clicked yet as one click", () => {
    select(12, list, "range");
    expect(selected()).toEqual([12]);
  });
});

describe("moving between pages", () => {
  beforeEach(() => useStore.setState({ route: { page: "overview" }, history: [], query: "", filters: NO_FILTERS }));

  it("remembers where you were, and goes back", () => {
    go({ page: "games" });
    go({ page: "game", id: 3 });
    expect(useStore.getState().history).toEqual([{ page: "overview" }, { page: "games" }]);
    back();
    expect(useStore.getState().route).toEqual({ page: "games" });
  });
  it("doesn't add the page you're already on to the history", () => {
    go({ page: "clips" });
    go({ page: "clips" });
    expect(useStore.getState().history).toEqual([{ page: "overview" }]);
  });
  it("starts a new page without the last page's search and filters", () => {
    go({ page: "clips" });
    setQuery("ace");
    setFilters({ favourites: true });
    go({ page: "favourites" });
    expect(useStore.getState()).toMatchObject({ query: "", filters: NO_FILTERS });
  });
  it("jumps to All Clips when you search from a page without clips", () => {
    go({ page: "settings" });
    setQuery("ace");
    expect(useStore.getState()).toMatchObject({ route: { page: "clips" }, query: "ace" });
  });
});

describe("sortClips", () => {
  const a = clip({ gameId: 2, recordedAt: 3, addedAt: 10, size: 5 }), b = clip({ gameId: 1, recordedAt: 1, addedAt: 30, size: 9 });
  const c = clip({ gameId: null, recordedAt: 2, addedAt: 20, size: 1 }), d = clip({ gameId: 1, recordedAt: 4, addedAt: 5, size: 3 });
  const order = (sort: Parameters<typeof sortClips>[1]) => ids(sortClips([a, b, c, d], sort, gameName));
  it("orders by date taken, date added and size", () => {
    expect(order("newest")).toEqual(ids([d, a, c, b]));
    expect(order("oldest")).toEqual(ids([b, c, a, d]));
    expect(order("added")).toEqual(ids([b, c, a, d]));
    expect(order("largest")).toEqual(ids([b, a, d, c]));
    expect(order("smallest")).toEqual(ids([c, d, a, b]));
  });
  it("orders by game A to Z, newest first within each, unsorted last", () => {
    expect(order("game")).toEqual(ids([a, d, b, c])); // Counter-Strike 2, then Valorant, then unsorted
  });
});

describe("Surprise me", () => {
  const ready = (p: Partial<Clip> = {}) => clip({ cacheKey: "k", ...p });
  const hearted = [ready({ favourite: true }), ready({ favourite: true })], plain = [ready(), ready(), ready()], match = ready({ recording: true });
  const viewer = () => useStore.getState().viewer!;
  beforeEach(() => { useStore.setState({ clips: [...hearted, ...plain, match], viewer: null }); setPrefs({ surpriseFavourites: false }); });

  it("plays every clip once, without recordings, before any comes round again", () => {
    surprise();
    const seen = [viewer().id];
    for (let i = 1; i < 5; i++) { stepViewer(1); seen.push(viewer().id); }
    expect([...seen].sort()).toEqual(ids([...hearted, ...plain]).sort());
    stepViewer(1);
    expect(viewer().id).not.toBe(seen[4]);
    expect(viewer().list).toHaveLength(5);
    expect(viewer().surprise).toBe(true);
  });
  it("keeps to favourites when asked, and to everything when there are none", () => {
    setPrefs({ surpriseFavourites: true });
    surprise(plain[0].id);
    expect(viewer().id).toBe(plain[0].id); // the clip that's playing carries on
    expect(viewer().list.slice(1).sort()).toEqual(ids(hearted).sort());
    useStore.setState({ clips: plain });
    surprise();
    expect(viewer().list).toHaveLength(3);
  });
  it("leaves other lists stopping at their ends", () => {
    openViewer(plain[1].id, ids(plain));
    stepViewer(1); stepViewer(1);
    expect(viewer().id).toBe(plain[2].id);
  });
});
