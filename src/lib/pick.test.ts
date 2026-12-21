import { describe, expect, it } from "vitest";
import type { Clip } from "./api";
import { nextPair, playable, ranking, shuffled, topOf, type Pair, type ShowdownPick } from "./pick";

/** The same "random" numbers every time. */
const seeded = (seed = 1) => () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
const won = (...pairs: [number, number][]): ShowdownPick[] => pairs.map(([winner, loser], i) => ({ id: i + 1, winner, loser }));
const ids = (n: number) => Array.from({ length: n }, (_, i) => i + 1);
const order = (picks: ShowdownPick[], pool = ids(50)) => ranking(picks, new Set(pool)).map((r) => r.id);

describe("playable", () => {
  const clip = (p: Partial<Clip>) => ({ recording: false, cacheKey: "k", duration: 30, ...p }) as Clip;
  it("takes clips, and leaves out recordings and clips that aren't ready", () => {
    expect(playable(clip({}))).toBe(true);
    expect(playable(clip({ recording: true }))).toBe(false);
    expect(playable(clip({ duration: 2400 }))).toBe(false); // a whole match kept in an ordinary folder
    expect(playable(clip({ cacheKey: null }))).toBe(false);
    expect(playable(clip({ duration: null }))).toBe(false);
  });
});

describe("shuffled", () => {
  it("keeps every clip once and leaves the list it was given alone", () => {
    const list = ids(200), out = shuffled(list, seeded());
    expect(out).not.toEqual(list);
    expect([...out].sort((a, b) => a - b)).toEqual(ids(200));
    expect(list).toEqual(ids(200));
  });
});

describe("ranking", () => {
  it("puts the clip you picked first", () => {
    expect(order(won([2, 1]))).toEqual([2, 1]);
  });
  it("follows a chain of picks, in whatever order they were made", () => {
    expect(order(won([1, 2], [2, 3], [3, 4]))).toEqual([1, 2, 3, 4]);
    expect(order(won([3, 4], [1, 2], [2, 3]))).toEqual([1, 2, 3, 4]);
  });
  it("counts beating a good clip for more than beating a weak one", () => {
    // 1 is strong and 9 is weak. 5 beat the strong one, 6 the weak one.
    expect(order(won([1, 2], [1, 3], [1, 4], [2, 9], [3, 9], [5, 1], [6, 9])).indexOf(5)).toBeLessThan(order(won([1, 2], [1, 3], [1, 4], [2, 9], [3, 9], [5, 1], [6, 9])).indexOf(6));
  });
  it("doesn't put one lucky win above a long good run", () => {
    const picks = won(...ids(9).map((i): [number, number] => [20, i]), [10, 20], [21, 11]);
    expect(order(picks).indexOf(20)).toBeLessThan(order(picks).indexOf(21));
  });
  it("only lists clips in the pool, and only winners as your best", () => {
    const picks = won([1, 2], [2, 3], [4, 5]);
    expect(order(picks, [1, 2, 3])).toEqual([1, 2, 3]);
    expect(topOf(ranking(picks, new Set(ids(5)))).map((r) => r.id).sort()).toEqual([1, 2, 4]);
    expect(topOf(ranking(won(...ids(30).map((i): [number, number] => [i, 40])), new Set(ids(40))))).toHaveLength(10);
  });
});

describe("nextPair", () => {
  it("needs two clips", () => {
    expect(nextPair([], [], null)).toBeNull();
    expect(nextPair([1], [], null)).toBeNull();
    expect(nextPair([1, 2], [], [1, 2])!.sort()).toEqual([1, 2]);
  });

  for (const size of [3, 4, 5, 12, 60]) it(`gives two different clips from a pool of ${size}, and not the same two again`, () => {
    const random = seeded(size), pool = ids(size), picks: ShowdownPick[] = [];
    let last: Pair | null = null;
    for (let i = 0; i < 300; i++) {
      const pair: Pair = nextPair(pool, picks, last, random)!;
      expect(pair[0]).not.toBe(pair[1]);
      expect(pool).toContain(pair[0]);
      expect(pool).toContain(pair[1]);
      if (last) expect([...pair].sort()).not.toEqual([...last].sort());
      if (last && size >= 4) expect(pair.some((id) => last!.includes(id))).toBe(false);
      picks.push({ id: i + 1, winner: Math.min(...pair), loser: Math.max(...pair) });
      last = pair;
    }
  });

  it("finds your real top ten without showing you everything against everything", () => {
    // Someone whose favourite is clip 1, then 2, and so on, always picking the better one.
    const random = seeded(7), pool = ids(60), picks: ShowdownPick[] = [];
    let last: Pair | null = null;
    for (let i = 0; i < 200; i++) {
      last = nextPair(pool, picks, last, random)!;
      picks.push({ id: i + 1, winner: Math.min(...last), loser: Math.max(...last) });
    }
    const top = topOf(ranking(picks, new Set(pool))).map((r) => r.id);
    expect(top.slice(0, 3)).toEqual([1, 2, 3]);
    expect(top.filter((id) => id <= 10).length).toBeGreaterThanOrEqual(8);
  });
});
