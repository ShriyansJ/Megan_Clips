import type { Clip, ClipProblem } from "./api";

export const plural = (n: number, one: string, many = one + "s") => `${n.toLocaleString()} ${n === 1 ? one : many}`;
/** "30 seconds", "2 minutes": how long a clip reaches back. */
export const clipLength = (s: number) => {
  const m = Math.floor(s / 60), r = s % 60;
  return r === 0 && m > 0 ? plural(m, "minute") : m < 2 ? plural(s, "second") : `${m} min ${r} s`;
};

export function bytes(n: number) {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let i = -1;
  do { n /= 1024; i++; } while (n >= 1023.5 && i < units.length - 1);
  return `${n.toFixed(n < 10 && i > 0 ? 1 : 0)} ${units[i]}`;
}

export function clock(s: number | null | undefined, tenths = false) {
  if (s == null || !isFinite(s)) return "–:––";
  const whole = tenths ? Math.floor(s) : Math.round(s);
  const h = Math.floor(whole / 3600), m = Math.floor((whole % 3600) / 60), sec = whole % 60;
  const base = h ? `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}` : `${m}:${String(sec).padStart(2, "0")}`;
  return tenths ? `${base}.${Math.floor((s % 1) * 10)}` : base;
}

/** "45 seconds", "12 minutes", "1 h 20 min": how long a recording is. The same words as the card in the corner. */
export function recordingLength(s: number) {
  if (s < 600) return clipLength(Math.round(s));
  const m = Math.round(s / 60);
  return m < 60 ? plural(m, "minute") : m % 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m / 60} h`;
}

/** What's wrong with a damaged clip, in a sentence. */
export function damage({ problem, at }: Pick<ClipProblem, "problem" | "at">) {
  switch (problem) {
    case "unreadable": return "Can't be played. The file is incomplete, or the recording was cut off.";
    case "short": return `Stops at ${clock(at)}. The rest of the file is missing or damaged.`;
    case "picture": return `The picture breaks up around ${clock(at)}.`;
    case "sound": return `The sound breaks up around ${clock(at)}.`;
    case "glitch": return `The picture may break up around ${clock(at)}. An older version could spoil a clip saved soon after another.`;
    case "unchecked": return "Couldn't be checked.";
  }
}

export function footage(s: number) {
  const h = s / 3600;
  return h >= 1 ? `${h.toFixed(h < 10 ? 1 : 0)} h` : `${Math.round(s / 60)} min`;
}

const day = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const full = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
export const date = (ms: number) => day.format(ms);
export const dateTime = (ms: number) => full.format(ms);

const STAMP = /\s*\d{4}-\d{2}-\d{2}[ _]\d{2}-\d{2}-\d{2}\s*/;
const tidy = (s: string) => s.replace(/\s+/g, " ").trim();

/**
 * A readable title for a file. Names you typed are kept. Names your recorder made become the window they came from,
 * or the date and time when that window is just the game already shown under the clip. The file keeps its own name.
 */
export function clipTitle(c: Clip, game?: string | null): { text: string; dated: boolean } {
  const name = c.name.replace(/[\s_-]*\bcompressed$/i, ""), stamp = STAMP.exec(name);
  if (!stamp && tidy(name)) return { text: tidy(name), dated: false };
  // Windows swaps : / | for _ in filenames, and games put their version in the window title.
  const from = stamp ? tidy(name.slice(0, stamp.index).replace(/[®™\uFFFD]/g, "").replace(/(\S)_ /g, "$1: ").replace(/ _ /g, ", ").replace(/[\s:,]+\(?v?\d+(\.\d+)+.*$/, "")) : "";
  return from && from.toLowerCase() !== game?.toLowerCase() ? { text: from, dated: false } : { text: dateTime(c.recordedAt), dated: true };
}

export function ago(ms: number | null) {
  if (!ms) return "never";
  const s = (Date.now() - ms) / 1000;
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return plural(Math.floor(s / 3600), "hour") + " ago";
  if (s < 86400 * 7) return plural(Math.floor(s / 86400), "day") + " ago";
  return date(ms);
}

/** What players call it. Five is the whole enemy team; past six the badge only gives a lower bound. */
export const bestLabel = (n: number | null) => (n == null || n < 3 ? null : n === 5 ? "Ace" : n > 6 ? "7K+" : `${n}K`);

export const percent = (n: number) => `${Math.floor(n * 100)}%`;

/** What a scan of the clips folders found. */
export type Scanned = { added: number; changed: number; gone: number; folders: number };
/** What Scan now says afterwards. A scan with nothing new takes a moment, so without this it looks like nothing happened. */
export function scanSummary(r: Scanned) {
  if (r.folders === 0) return "No clips folders could be scanned. Check them in Settings → Library.";
  const found = [
    r.added ? `found ${plural(r.added, "new clip")}` : "no new clips",
    ...(r.changed ? [`${plural(r.changed, "clip")} changed`] : []),
    ...(r.gone ? [`${plural(r.gone, "clip")} missing`] : []),
  ];
  return `Scanned ${plural(r.folders, "folder")}: ${found.join(", ")}.`;
}
