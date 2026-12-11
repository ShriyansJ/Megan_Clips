export const plural = (n: number, one: string, many = one + "s") => `${n.toLocaleString()} ${n === 1 ? one : many}`;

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

export function footage(s: number) {
  const h = s / 3600;
  return h >= 1 ? `${h.toFixed(h < 10 ? 1 : 0)} h` : `${Math.round(s / 60)} min`;
}

const day = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const full = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
export const date = (ms: number) => day.format(ms);
export const dateTime = (ms: number) => full.format(ms);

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
