import { save } from "@tauri-apps/plugin-dialog";
import { Copy, Download } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "../lib/store";
import { Dialog } from "./bits";

/** What goes on a recap picture, for a month or a whole year. Every number comes from the recap itself. */
export type ShareData = {
  /** "November 2026" or "2026": names the window and the file. */ label: string;
  /** Small capitals above the title. */ eyebrow: string; /** "My November". */ title: string;
  /** Under the title: the dates, and whether they're still going. */ subtitle: string;
  appName: string; photo: { src: string; focus: string };
  figures: { value: string; label: string }[];
  pick: { heading: string; thumb: string | null; title: string; why: string; game: string; colour: string } | null;
  games: { name: string; colour: string; clips: number }[];
  /** A month shows a calendar of its days; a year, a bar for each month. Stories only. */
  chart: { title: string } & ({ kind: "days"; days: number[]; firstWeekday: number } | { kind: "months"; counts: number[]; labels: string[] });
  /** A line under the chart. */ facts: string[];
};

type Format = "square" | "story";
const SIZE: Record<Format, [number, number]> = { square: [1080, 1080], story: [1080, 1920] };
const DISPLAY = '"Unbounded Variable", "Geist Variable", sans-serif', SANS = '"Geist Variable", "Segoe UI", sans-serif';
const TEXT = "#f9f0ee", MUTED = "#d9c8c5", FAINT = "#b9a4a1", PANEL = "#1c1414";

const load = (src: string) => new Promise<HTMLImageElement | null>((done) => {
  const img = new Image();
  img.crossOrigin = "anonymous"; // the thumbnail comes from the asset protocol, which allows it, so the canvas stays exportable
  img.onload = () => done(img);
  img.onerror = () => done(null);
  img.src = src;
});

/** Cuts text to fit `width`, ending in an ellipsis, over at most `lines` lines. */
function wrap(g: CanvasRenderingContext2D, text: string, width: number, lines: number) {
  const words = text.split(/\s+/), out: string[] = [];
  let line = "";
  for (const w of words) {
    const next = line ? `${line} ${w}` : w;
    if (g.measureText(next).width <= width) { line = next; continue; }
    if (line) out.push(line);
    line = w;
    if (out.length === lines) break;
  }
  if (out.length < lines && line) out.push(line);
  if (out.length > lines || (out.length === lines && words.join(" ") !== out.join(" "))) {
    let last = out[lines - 1];
    while (last && g.measureText(`${last}…`).width > width) last = last.slice(0, -1);
    out.splice(lines - 1, out.length, `${last.trimEnd()}…`);
  }
  return out;
}

/** Draws the recap: Megan behind it, darker where the words are, with a glassy sheen like the app. */
async function draw(data: ShareData, format: Format) {
  const [W, H] = SIZE[format], story = format === "story", P = 72;
  await Promise.all([document.fonts.load(`500 100px ${DISPLAY}`), document.fonts.load(`600 30px ${SANS}`), document.fonts.load(`400 30px ${SANS}`)]);
  const [photo, thumb] = await Promise.all([load(data.photo.src), data.pick?.thumb ? load(data.pick.thumb) : Promise.resolve(null)]);
  const canvas = document.createElement("canvas");
  canvas.width = W; canvas.height = H;
  const g = canvas.getContext("2d")!;
  // The app's accent right now, which follows the same photo of Megan, so the picture matches what you see.
  const ACCENT = getComputedStyle(document.documentElement).getPropertyValue("--color-accent").trim() || "#ff7a8c";
  g.fillStyle = "#100b0b"; g.fillRect(0, 0, W, H);

  if (photo) {
    const [fx, fy] = data.photo.focus.split(" ").map((v) => parseFloat(v) / 100);
    const s = Math.max(W / photo.width, H / photo.height) * 1.04, w = photo.width * s, h = photo.height * s;
    g.filter = "blur(4px) saturate(1.3)";
    g.drawImage(photo, (W - w) * fx, (H - h) * fy, w, h);
    g.filter = "none";
  }
  const shade = (x0: number, y0: number, x1: number, y1: number, stops: [number, string][]) => {
    const l = g.createLinearGradient(x0, y0, x1, y1);
    for (const [at, c] of stops) l.addColorStop(at, c);
    g.fillStyle = l; g.fillRect(0, 0, W, H);
  };
  shade(0, 0, W, 0, [[0, "rgb(16 11 11 / .42)"], [0.55, "rgb(16 11 11 / .14)"], [1, "rgb(16 11 11 / 0)"]]);
  shade(0, story ? H * 0.32 : H * 0.3, 0, H, [[0, "rgb(16 11 11 / 0)"], [0.5, "rgb(16 11 11 / .5)"], [1, "rgb(16 11 11 / .82)"]]);
  shade(0, 0, W * 0.55, H * 0.45, [[0, "rgb(255 255 255 / .2)"], [0.55, "rgb(255 255 255 / .04)"], [1, "rgb(255 255 255 / 0)"]]);
  shade(0, 0, W, H * 0.5, [[0.5, "rgb(255 255 255 / 0)"], [0.56, "rgb(255 255 255 / .07)"], [0.62, "rgb(255 255 255 / 0)"]]);

  const text = (t: string, x: number, y: number, font: string, colour: string, align: CanvasTextAlign = "left") => {
    g.font = font; g.fillStyle = colour; g.textAlign = align;
    g.shadowColor = "rgb(0 0 0 / .55)"; g.shadowBlur = 14; g.fillText(t, x, y); g.shadowBlur = 0;
  };
  const glass = (x: number, y: number, w: number, h: number, r = 22) => {
    g.beginPath(); g.roundRect(x, y, w, h, r);
    g.fillStyle = "rgb(20 12 12 / .5)"; g.fill();
    g.strokeStyle = "rgb(255 255 255 / .13)"; g.lineWidth = 2; g.stroke();
  };

  // Heading. A story leaves the top for her, as much of it as the rest of the picture allows.
  const n = data.figures.length, th = story ? 160 : 150, pickH = data.pick ? Math.round(((story ? 470 : 420) * 9) / 16) : 0;
  const c = data.chart, CELL = 50, CG = 8, COLUMN = 7 * (CELL + CG) - CG;
  const rows = c.kind === "days" ? Math.ceil((c.firstWeekday + c.days.length) / 7) : 0, chartH = c.kind === "days" ? rows * (CELL + CG) : 250;
  const tall = 116 + 54 + 40 + th + 56 + (data.pick ? pickH + 76 : 0) + 30 + chartH + 46;
  let y = story ? Math.min(760, H - 96 - tall) : 128;
  g.letterSpacing = "5px"; text(data.eyebrow.toUpperCase(), P, y, `600 28px ${SANS}`, ACCENT); g.letterSpacing = "0px";
  y += story ? 116 : 112;
  g.letterSpacing = "-3px";
  let big = story ? 118 : 104;
  g.font = `500 ${big}px ${DISPLAY}`;
  while (g.measureText(data.title).width > W - 2 * P && big > 60) g.font = `500 ${(big -= 2)}px ${DISPLAY}`;
  text(data.title, P, y, g.font, TEXT); g.letterSpacing = "0px";
  y += 54; text(data.subtitle, P, y, `400 32px ${SANS}`, MUTED);

  // The headline numbers.
  y += 40;
  const gap = 18, tw = (W - 2 * P - gap * (n - 1)) / n;
  data.figures.forEach((f, i) => {
    const x = P + i * (tw + gap);
    glass(x, y, tw, th);
    g.font = `500 ${n > 3 ? 50 : 56}px ${DISPLAY}`;
    let size = n > 3 ? 50 : 56;
    while (g.measureText(f.value).width > tw - 44 && size > 28) g.font = `500 ${(size -= 2)}px ${DISPLAY}`;
    text(f.value, x + 24, y + 76, g.font, TEXT);
    text(f.label, x + 24, y + 116, `400 26px ${SANS}`, MUTED);
  });
  y += th + (story ? 56 : 48);

  // Clip of the month, or of the year.
  if (data.pick) {
    const p = data.pick, tw2 = story ? 470 : 420, th2 = pickH;
    g.save(); g.beginPath(); g.roundRect(P, y, tw2, th2, 20); g.clip();
    if (thumb) {
      const s = Math.max(tw2 / thumb.width, th2 / thumb.height);
      g.drawImage(thumb, P + (tw2 - thumb.width * s) / 2, y + (th2 - thumb.height * s) / 2, thumb.width * s, thumb.height * s);
    } else { g.fillStyle = PANEL; g.fillRect(P, y, tw2, th2); }
    g.restore();
    g.beginPath(); g.roundRect(P, y, tw2, th2, 20); g.strokeStyle = "rgb(255 255 255 / .16)"; g.lineWidth = 2; g.stroke();
    const tx = P + tw2 + 36, room = W - P - tx;
    let ty = y + 40;
    text(p.heading, tx, ty, `600 26px ${SANS}`, ACCENT);
    g.font = `500 34px ${DISPLAY}`;
    for (const line of wrap(g, p.title, room, 3)) { ty += 50; text(line, tx, ty, `500 34px ${DISPLAY}`, TEXT); }
    ty += 46; text(p.why, tx, ty, `400 26px ${SANS}`, MUTED);
    ty += 40;
    g.beginPath(); g.arc(tx + 7, ty - 9, 7, 0, Math.PI * 2); g.fillStyle = p.colour; g.fill();
    text(p.game, tx + 24, ty, `400 26px ${SANS}`, MUTED);
    y += th2 + (story ? 76 : 52);
  }

  if (story) {
    // The chart on the left, what you played on the right, and a line about it underneath.
    const side = P + COLUMN + 56, room = W - P - side;
    text(c.title, P, y, `500 34px ${DISPLAY}`, TEXT);
    text("What I played", side, y, `500 34px ${DISPLAY}`, TEXT);
    y += 30;
    const heat = (n: number, most: number) => (n ? `color-mix(in oklab, ${ACCENT} ${Math.round(28 + 72 * (n / most))}%, ${PANEL})` : "rgb(255 255 255 / .08)");
    if (c.kind === "days") {
      const most = Math.max(1, ...c.days);
      c.days.forEach((count, i) => {
        const slot = c.firstWeekday + i, cx = P + (slot % 7) * (CELL + CG), cy = y + Math.floor(slot / 7) * (CELL + CG);
        g.beginPath(); g.roundRect(cx, cy, CELL, CELL, 9); g.fillStyle = heat(count, most); g.fill();
      });
    } else {
      // A bar for each month, the busiest in full colour, with its initial underneath.
      const most = Math.max(1, ...c.counts), pitch = (COLUMN + 8) / 12, bw = pitch - 8, area = chartH - 46;
      c.counts.forEach((count, i) => {
        const bh = count ? Math.max(10, (count / most) * area) : 4, bx = P + i * pitch;
        g.beginPath(); g.roundRect(bx, y + 10 + area - bh, bw, bh, [8, 8, 3, 3]); g.fillStyle = heat(count, most); g.fill();
        text(c.labels[i], bx + bw / 2, y + chartH - 2, `500 22px ${SANS}`, count === most ? TEXT : FAINT, "center");
      });
    }
    // As many games as fit beside the chart, and room for "363 clips" after the longest bar.
    const games = data.games.slice(0, Math.max(1, Math.min(5, Math.floor((chartH - 6) / 56)))), top = Math.max(1, ...games.map((x) => x.clips)), label = 170, count = 136, bar = room - label - count;
    games.forEach((x, i) => {
      const gy = y + 34 + i * 56;
      g.font = `500 27px ${SANS}`;
      text(wrap(g, x.name, label - 16, 1)[0], side, gy, g.font, TEXT);
      g.beginPath(); g.roundRect(side + label, gy - 19, Math.max(8, (x.clips / top) * bar), 18, [3, 9, 9, 3]); g.fillStyle = x.colour; g.fill();
      text(`${x.clips} ${x.clips === 1 ? "clip" : "clips"}`, W - P, gy, `400 25px ${SANS}`, MUTED, "right");
    });
    y += chartH + 38;
    text(data.facts.join("   ·   "), P, y, `400 26px ${SANS}`, MUTED);
  } else if (data.games.length) {
    // What you played.
    const games = data.games.slice(0, 3);
    const most = Math.max(...games.map((x) => x.clips)), label = 250, count = 150, bar = W - 2 * P - label - count;
    for (const x of games) {
      y += 50;
      g.font = `500 28px ${SANS}`;
      text(wrap(g, x.name, label - 20, 1)[0], P, y, `500 28px ${SANS}`, TEXT);
      g.beginPath(); g.roundRect(P + label, y - 20, Math.max(8, (x.clips / most) * bar), 18, [3, 9, 9, 3]); g.fillStyle = x.colour; g.fill();
      text(`${x.clips} ${x.clips === 1 ? "clip" : "clips"}`, W - P, y, `400 26px ${SANS}`, MUTED, "right");
    }
  }

  text(`Made with ${data.appName}`, W - P, H - 48, `500 24px ${SANS}`, FAINT, "right");
  return new Promise<Blob>((done, fail) => canvas.toBlob((b) => (b ? done(b) : fail(new Error("couldn't make the picture"))), "image/png"));
}

/** A picture of a month's recap to post: square for a feed or Discord, tall for a story. Copy it or save it. */
export function ShareDialog({ data, onClose }: { data: ShareData; onClose: () => void }) {
  const [format, setFormat] = useState<Format>("square"), [url, setUrl] = useState<string | null>(null), [busy, setBusy] = useState(false);
  const blob = useRef<Blob | null>(null);
  useEffect(() => {
    let live = true, made: string | null = null;
    setUrl(null);
    void draw(data, format).then((b) => { if (!live) return; blob.current = b; made = URL.createObjectURL(b); setUrl(made); }, (e) => toast(String(e), "bad"));
    return () => { live = false; if (made) URL.revokeObjectURL(made); };
  }, [data, format]);
  const name = `${data.appName} ${data.label}`;
  const deliver = async (dest: string | null) => {
    if (!blob.current) return;
    setBusy(true);
    try {
      const bytes = new Uint8Array(await blob.current.arrayBuffer());
      const headers: Record<string, string> = dest ? { dest: encodeURIComponent(dest) } : { name: encodeURIComponent(name) };
      // Raw bytes, not JSON: a picture is a couple of megabytes.
      await invoke("save_picture", bytes, { headers });
      toast(dest ? "Picture saved" : "Picture copied. Press Ctrl+V in Discord to post it.");
      if (!dest) onClose();
    } catch (e) {
      toast(String(e), "bad");
    } finally { setBusy(false); }
  };
  const saveAs = async () => {
    const dest = await save({ title: "Save the picture", defaultPath: `${name}.png`, filters: [{ name: "PNG picture", extensions: ["png"] }] });
    if (dest) await deliver(dest);
  };
  return (
    <Dialog title={`Share ${data.label}`} onClose={onClose} width={720}
      footer={<>
        <button className="btn" disabled={!url || busy} onClick={() => void saveAs()}><Download size={15} />Save picture…</button>
        <button className="btn btn-primary" disabled={!url || busy} onClick={() => void deliver(null)}><Copy size={15} />Copy for Discord</button>
      </>}>
      <div className="flex items-start gap-5">
        <div className="flex h-[min(56vh,460px)] min-w-0 flex-1 items-center justify-center rounded-xl bg-black/40 p-3">
          {url ? <img src={url} alt={`Your ${data.label} recap as a picture`} className="max-h-[calc(min(56vh,460px)-24px)] max-w-full rounded-lg shadow-[0_10px_40px_rgb(0_0_0/.5)]" /> : <p className="text-muted">Making the picture…</p>}
        </div>
        <div className="w-40 shrink-0">
          <p className="mb-2 text-muted">Shape</p>
          <div className="flex flex-col gap-1.5">
            <button className="btn justify-start" aria-pressed={format === "square"} onClick={() => setFormat("square")}>Square</button>
            <button className="btn justify-start" aria-pressed={format === "story"} onClick={() => setFormat("story")}>Story</button>
          </div>
          <p className="mt-3 text-[12.5px] text-faint">{format === "square" ? "For a post, or to drop in a Discord chat." : "Tall, for an Instagram or TikTok story."}</p>
        </div>
      </div>
    </Dialog>
  );
}
