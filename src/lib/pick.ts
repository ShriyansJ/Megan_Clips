import type { Clip } from "./api";

/** Something between 0 and 1, like Math.random. Tests bring their own. */
type Random = () => number;
const one = <T,>(from: T[], random: Random) => from[Math.floor(random() * from.length)];

/** The longest clip a hotkey saves. Anything longer is a recording, wherever it's kept. */
const LONGEST = 600;
/** Clips of a moment that are ready to play: what Surprise me and Clip showdown choose from. */
export const playable = (c: Clip) => !c.recording && c.cacheKey != null && (c.duration ?? 0) > 0 && c.duration! <= LONGEST;

export function shuffled<T>(list: T[], random: Random = Math.random): T[] {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

// ---------------------------------------------------------------- clip showdown

export type ShowdownPick = { id: number; winner: number; loser: number };
export type Pair = [number, number];
/** How many clips the ranking shows. */
export const TOP = 10;

/** How much a clip counts as having won, and lost, against an ordinary clip before you've picked at all. It keeps a clip
 *  that won its only showdown from sitting above one that has won nine out of ten. */
const HEAD_START = 0.5;

/**
 * How good each clip is, from every pick at once (a Bradley-Terry model). Beating a strong clip counts for more than
 * beating a weak one, and the order you picked in makes no difference.
 */
export function strengths(picks: ShowdownPick[]): Map<number, number> {
  const wins = new Map<number, number>(), met = new Map<number, Map<number, number>>();
  const meet = (a: number, b: number) => { const m = met.get(a) ?? new Map<number, number>(); m.set(b, (m.get(b) ?? 0) + 1); met.set(a, m); };
  for (const { winner, loser } of picks) {
    wins.set(winner, (wins.get(winner) ?? 0) + 1);
    meet(winner, loser); meet(loser, winner);
  }
  let now = new Map([...met.keys()].map((id) => [id, 1]));
  for (let round = 0; round < 200; round++) {
    let moved = 0;
    const next = new Map<number, number>();
    for (const [id, others] of met) {
      const p = now.get(id)!;
      let faced = (2 * HEAD_START) / (p + 1);
      for (const [other, times] of others) faced += times / (p + now.get(other)!);
      const q = ((wins.get(id) ?? 0) + HEAD_START) / faced;
      moved = Math.max(moved, Math.abs(q - p) / p);
      next.set(id, q);
    }
    now = next;
    if (moved < 1e-4) break;
  }
  return now;
}

export type Ranked = { id: number; wins: number; met: number };
/** Every clip of `pool` that has been in a showdown, best first. */
export function ranking(picks: ShowdownPick[], pool: Set<number>): Ranked[] {
  const by = strengths(picks), tally = new Map<number, Ranked>();
  const count = (id: number, won: boolean) => { const t = tally.get(id) ?? { id, wins: 0, met: 0 }; t.met++; if (won) t.wins++; tally.set(id, t); };
  for (const p of picks) { count(p.winner, true); count(p.loser, false); }
  return [...tally.values()].filter((t) => pool.has(t.id)).sort((a, b) => by.get(b.id)! - by.get(a.id)! || b.wins - a.wins || a.id - b.id);
}
/** The clips worth calling your best: a clip that has never won isn't one, however few there are. */
export const topOf = (ranked: Ranked[]) => ranked.filter((r) => r.wins > 0).slice(0, TOP);

/** The benefit of the doubt, for a clip you've judged only a few times, when choosing who's worth another look. Without it
 *  a good clip that met your very best first would never get a second chance. */
const DOUBT = 2;
/** Showdowns between clips you haven't seen before the ranking has anything to challenge. */
const WARM_UP = 8;
/**
 * The next two clips. Half the time it's one you haven't judged yet against one from your top ten, so good clips climb
 * quickly; otherwise two near each other at the top that have met least, which settles who goes where.
 */
export function nextPair(pool: number[], picks: ShowdownPick[], last: Pair | null, random: Random = Math.random): Pair | null {
  if (pool.length < 2) return null;
  const sides = (a: number, b: number): Pair => (random() < 0.5 ? [a, b] : [b, a]);
  if (pool.length === 2) return sides(pool[0], pool[1]);
  // The clips you just saw sit one out, when there are enough others.
  const rested = pool.length >= 4 && last ? pool.filter((id) => !last.includes(id)) : pool;
  const by = ranking(picks, new Set(rested)), ranked = by.map((r) => r.id), seen = new Set(ranked), fresh = rested.filter((id) => !seen.has(id));
  if (fresh.length >= 2 && ranked.length < WARM_UP) { const a = one(fresh, random); return sides(a, one(fresh.filter((id) => id !== a), random)); }
  if (fresh.length && ranked.length && (ranked.length < 2 || random() < 0.5)) return sides(one(fresh, random), one(ranked.slice(0, TOP), random));

  const met = new Map<string, number>(), key = (a: number, b: number) => (a < b ? `${a}|${b}` : `${b}|${a}`);
  for (const p of picks) { const k = key(p.winner, p.loser); met.set(k, (met.get(k) ?? 0) + 1); }
  const again = last && key(...last), how = strengths(picks);
  const hope = new Map(by.map((r) => [r.id, Math.log(how.get(r.id)!) + DOUBT / Math.sqrt(r.met)]));
  const top = [...ranked].sort((a, b) => hope.get(b)! - hope.get(a)!).slice(0, TOP + 2);
  const pairs = top.flatMap((a, i) => top.slice(i + 1).map((b, j) => ({ a, b, cost: (met.get(key(a, b)) ?? 0) * 4 + j })))
    .filter((p) => key(p.a, p.b) !== again);
  const least = Math.min(...pairs.map((p) => p.cost)), pick = one(pairs.filter((p) => p.cost <= least + 1), random);
  return sides(pick.a, pick.b);
}
