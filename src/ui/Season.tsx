import { useEffect, useRef } from "react";
import { useStore } from "../lib/store";

/** One for each month, January first: what drifts across the window then. */
export const EFFECTS = ["frost", "hearts", "blossom", "rain", "petals", "sun", "fireworks", "fireflies", "leaves", "autumn", "fall", "snow"] as const;
export type Effect = (typeof EFFECTS)[number];
export type SeasonPick = Effect | "month" | "off";
export const EFFECT_NAMES: Record<Effect, string> = {
  frost: "Frost and sparkles", hearts: "Hearts", blossom: "Cherry blossom", rain: "Spring rain", petals: "Flower petals", sun: "Summer light",
  fireworks: "Fireworks", fireflies: "Fireflies", leaves: "First leaves", autumn: "Autumn leaves and bats", fall: "Falling leaves", snow: "Snow",
};
export const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
export const thisMonth = (): Effect => EFFECTS[new Date().getMonth()];

/** The effect showing now, or null when it's off or you've asked Windows for less motion. */
export const useEffectNow = (): Effect | null => {
  const pick = useStore((s) => s.prefs.season);
  if (pick === "off" || matchMedia("(prefers-reduced-motion: reduce)").matches) return null;
  return pick === "month" ? thisMonth() : pick;
};

// ---------------------------------------------------------------- the pictures each one is drawn with

type RGB = [number, number, number];
const rgba = ([r, g, b]: RGB, a: number) => `rgba(${r},${g},${b},${a})`;
const SIZE = 64;
const sprite = (draw: (g: CanvasRenderingContext2D) => void) => {
  const c = document.createElement("canvas");
  c.width = c.height = SIZE;
  const g = c.getContext("2d")!;
  g.scale(SIZE, SIZE);
  draw(g);
  return c;
};
/** A soft round light: snow, fireflies, sparks. */
const glow = (c: RGB, core = 0.18) => sprite((g) => {
  const r = g.createRadialGradient(0.5, 0.5, 0, 0.5, 0.5, 0.5);
  r.addColorStop(0, rgba(c, 1)); r.addColorStop(core, rgba(c, 0.85)); r.addColorStop(core * 2.2, rgba(c, 0.25)); r.addColorStop(1, rgba(c, 0));
  g.fillStyle = r; g.fillRect(0, 0, 1, 1);
});
/** Out of focus summer light: a disc with a slightly brighter rim. */
const bokeh = (c: RGB) => sprite((g) => {
  const r = g.createRadialGradient(0.5, 0.5, 0, 0.5, 0.5, 0.48);
  r.addColorStop(0, rgba(c, 0.55)); r.addColorStop(0.8, rgba(c, 0.7)); r.addColorStop(0.93, rgba(c, 0.9)); r.addColorStop(1, rgba(c, 0));
  g.fillStyle = r; g.beginPath(); g.arc(0.5, 0.5, 0.48, 0, Math.PI * 2); g.fill();
});
const shape = (c: RGB, path: (g: CanvasRenderingContext2D) => void, light = 0.35) => sprite((g) => {
  const f = g.createLinearGradient(0, 0, 0.3, 1);
  f.addColorStop(0, rgba(c.map((v) => v + (255 - v) * light) as RGB, 1)); f.addColorStop(1, rgba(c, 1));
  g.fillStyle = f; g.beginPath(); path(g); g.closePath(); g.fill();
});
const heart = (c: RGB) => shape(c, (g) => {
  g.moveTo(0.5, 0.9); g.bezierCurveTo(0.12, 0.66, 0.02, 0.42, 0.13, 0.24); g.bezierCurveTo(0.25, 0.06, 0.45, 0.1, 0.5, 0.3);
  g.bezierCurveTo(0.55, 0.1, 0.75, 0.06, 0.87, 0.24); g.bezierCurveTo(0.98, 0.42, 0.88, 0.66, 0.5, 0.9);
});
/** A cherry blossom petal, with the little notch at its tip. */
const petal = (c: RGB) => shape(c, (g) => {
  g.moveTo(0.5, 0.15); g.lineTo(0.41, 0.04); g.bezierCurveTo(0.16, 0.14, 0.14, 0.68, 0.5, 0.96); g.bezierCurveTo(0.86, 0.68, 0.84, 0.14, 0.59, 0.04);
}, 0.5);
const leaf = (c: RGB) => sprite((g) => {
  const f = g.createLinearGradient(0, 0, 1, 1);
  f.addColorStop(0, rgba(c.map((v) => v + (255 - v) * 0.25) as RGB, 1)); f.addColorStop(1, rgba(c.map((v) => v * 0.75) as RGB, 1));
  g.fillStyle = f; g.beginPath(); g.moveTo(0.5, 0.03); g.bezierCurveTo(0.92, 0.28, 0.86, 0.72, 0.5, 0.88); g.bezierCurveTo(0.14, 0.72, 0.08, 0.28, 0.5, 0.03); g.fill();
  g.strokeStyle = rgba(c.map((v) => v * 0.6) as RGB, 0.9); g.lineWidth = 0.035; g.beginPath(); g.moveTo(0.5, 0.12); g.lineTo(0.5, 0.99); g.stroke();
});
const MAPLE = [[0.5, 0.02], [0.58, 0.2], [0.7, 0.13], [0.66, 0.34], [0.9, 0.25], [0.84, 0.42], [0.98, 0.48], [0.74, 0.6], [0.78, 0.7], [0.55, 0.66], [0.52, 0.98], [0.48, 0.98], [0.45, 0.66], [0.22, 0.7], [0.26, 0.6], [0.02, 0.48], [0.16, 0.42], [0.1, 0.25], [0.34, 0.34], [0.3, 0.13], [0.42, 0.2]];
const maple = (c: RGB) => shape(c, (g) => { g.moveTo(MAPLE[0][0], MAPLE[0][1]); for (const [x, y] of MAPLE.slice(1)) g.lineTo(x, y); }, 0.3);
/** A four-pointed twinkle. */
const spark = (c: RGB) => sprite((g) => {
  const r = g.createRadialGradient(0.5, 0.5, 0, 0.5, 0.5, 0.22);
  r.addColorStop(0, rgba(c, 0.9)); r.addColorStop(1, rgba(c, 0));
  g.fillStyle = r; g.fillRect(0, 0, 1, 1);
  g.fillStyle = rgba([255, 255, 255], 0.95); g.beginPath(); g.moveTo(0.5, 0);
  g.quadraticCurveTo(0.53, 0.47, 1, 0.5); g.quadraticCurveTo(0.53, 0.53, 0.5, 1); g.quadraticCurveTo(0.47, 0.53, 0, 0.5); g.quadraticCurveTo(0.47, 0.47, 0.5, 0); g.fill();
});
const bat = () => sprite((g) => {
  g.fillStyle = "rgba(24,12,22,0.92)"; g.beginPath(); g.moveTo(0.5, 0.42);
  g.quadraticCurveTo(0.38, 0.2, 0.02, 0.28); g.quadraticCurveTo(0.12, 0.34, 0.11, 0.46); g.quadraticCurveTo(0.2, 0.4, 0.27, 0.52); g.quadraticCurveTo(0.35, 0.45, 0.41, 0.58); g.quadraticCurveTo(0.46, 0.52, 0.5, 0.64);
  g.quadraticCurveTo(0.54, 0.52, 0.59, 0.58); g.quadraticCurveTo(0.65, 0.45, 0.73, 0.52); g.quadraticCurveTo(0.8, 0.4, 0.89, 0.46); g.quadraticCurveTo(0.88, 0.34, 0.98, 0.28); g.quadraticCurveTo(0.62, 0.2, 0.5, 0.42);
  g.fill(); g.beginPath(); g.arc(0.5, 0.44, 0.065, 0, Math.PI * 2); g.fill();
  g.beginPath(); g.moveTo(0.45, 0.42); g.lineTo(0.46, 0.33); g.lineTo(0.49, 0.4); g.moveTo(0.55, 0.42); g.lineTo(0.54, 0.33); g.lineTo(0.51, 0.4); g.fill();
});

// ---------------------------------------------------------------- how each kind of thing moves

type Kind = {
  sprites: HTMLCanvasElement[];
  /** How many per million square pixels of window, or a fixed number. */
  density: number; fixed?: number;
  size: [number, number]; alpha: [number, number];
  /** Pixels a second down (up when negative), and across. */
  fall: [number, number]; drift?: [number, number];
  /** How far it sways from side to side, in pixels, and how much the wind takes it. */
  sway?: [number, number]; windy?: number;
  spin?: number; flip?: boolean; twinkle?: boolean; glowing?: boolean;
  mode?: "fall" | "wander" | "fly";
};
type Effects = { kinds: Kind[]; fireworks?: boolean; wind?: (t: number) => number };

const SNOW = (density: number): Kind => ({ sprites: [glow([255, 255, 255], 0.22), glow([235, 242, 255], 0.22)], density, size: [6, 19], alpha: [0.5, 1], fall: [26, 66], sway: [6, 22], glowing: true });
const LEAVES = (colours: RGB[], density: number, mapleToo: boolean): Kind => ({
  sprites: colours.flatMap((c) => (mapleToo ? [leaf(c), maple(c)] : [leaf(c)])), density, size: [19, 38], alpha: [0.75, 0.95],
  fall: [34, 70], drift: [-8, 22], sway: [18, 48], spin: 1.6, flip: true, windy: 1,
});
const PETALS = (colours: RGB[], density: number): Kind => ({ sprites: colours.map(petal), density, size: [13, 24], alpha: [0.7, 0.95], fall: [28, 58], drift: [14, 42], sway: [10, 30], spin: 1.4, flip: true, windy: 1 });

const build = (e: Effect): Effects => {
  switch (e) {
    case "frost": return { kinds: [SNOW(55), { sprites: [spark([255, 214, 120]), spark([255, 240, 205])], density: 15, size: [13, 28], alpha: [0.55, 1], fall: [5, 13], sway: [3, 8], twinkle: true, glowing: true }] };
    case "hearts": return { kinds: [{ sprites: [heart([255, 120, 170]), heart([238, 66, 108]), heart([255, 176, 204]), heart([214, 40, 82])], density: 14, size: [13, 30], alpha: [0.45, 0.8], fall: [-44, -18], sway: [8, 22], spin: 0.25 }] };
    case "blossom": return { kinds: [PETALS([[255, 183, 206], [255, 205, 222], [246, 160, 190], [255, 226, 236]], 40)], wind: (t) => 14 * Math.sin(t * 0.21) };
    case "rain": return { kinds: [{ sprites: [], density: 120, size: [16, 34], alpha: [0.14, 0.34], fall: [820, 1250], drift: [-150, -110] }] };
    case "petals": return { kinds: [PETALS([[205, 165, 255], [255, 226, 128], [255, 248, 240], [255, 178, 148], [255, 158, 196]], 32)], wind: (t) => 12 * Math.sin(t * 0.19) };
    case "sun": return { kinds: [
      { sprites: [bokeh([255, 196, 110]), bokeh([255, 160, 120]), bokeh([255, 222, 150]), bokeh([255, 140, 160])], density: 9, size: [36, 120], alpha: [0.07, 0.17], fall: [-16, -5], sway: [10, 30], glowing: true },
      { sprites: [glow([255, 236, 190], 0.25)], density: 26, size: [5, 12], alpha: [0.3, 0.8], fall: [-14, -4], sway: [6, 16], twinkle: true, glowing: true },
    ] };
    case "fireworks": return { kinds: [], fireworks: true };
    case "fireflies": return { kinds: [{ sprites: [glow([214, 255, 120], 0.12), glow([255, 236, 120], 0.12)], density: 14, size: [20, 36], alpha: [0.75, 1], fall: [14, 34], mode: "wander", glowing: true }] };
    case "leaves": return { kinds: [LEAVES([[132, 172, 72], [178, 196, 70], [222, 192, 66], [160, 184, 80]], 18, false)], wind: (t) => 16 * Math.sin(t * 0.17) };
    case "autumn": return { kinds: [LEAVES([[234, 118, 38], [206, 58, 38], [240, 168, 52], [222, 90, 30]], 22, true), { sprites: [bat()], density: 0, fixed: 3, size: [34, 56], alpha: [0.75, 0.95], fall: [70, 120], mode: "fly" }], wind: (t) => 20 * Math.sin(t * 0.15) };
    case "fall": return { kinds: [LEAVES([[150, 92, 48], [178, 80, 40], [128, 42, 34], [196, 128, 58]], 24, true)], wind: (t) => 34 + 30 * Math.sin(t * 0.23) + 18 * Math.sin(t * 0.61) };
    case "snow": return { kinds: [SNOW(110)] };
  }
};

type P = { k: Kind; img: HTMLCanvasElement | null; x: number; y: number; vx: number; vy: number; s: number; r: number; vr: number; a: number; ph: number; f: number; sw: number; wait: number };
const rnd = ([a, b]: [number, number]) => a + Math.random() * (b - a);

function spawn(k: Kind, w: number, h: number, first: boolean): P {
  const s = rnd(k.size), near = (s - k.size[0]) / (k.size[1] - k.size[0] || 1), speed = 0.65 + 0.6 * near;
  const p: P = {
    k, img: k.sprites.length ? k.sprites[Math.floor(Math.random() * k.sprites.length)] : null, s, a: rnd(k.alpha),
    x: Math.random() * w, y: 0, vx: (k.drift ? rnd(k.drift) : 0) * speed, vy: rnd(k.fall) * speed,
    r: Math.random() * Math.PI * 2, vr: (Math.random() * 2 - 1) * (k.spin ?? 0), ph: Math.random() * 100, f: 0.4 + Math.random() * 0.9, sw: k.sway ? rnd(k.sway) : 0, wait: 0,
  };
  const m = s + 30;
  if (k.mode === "wander") p.y = h * (0.25 + Math.random() * 0.75);
  else if (k.mode === "fly") {
    const left = Math.random() < 0.5;
    p.x = left ? -m : w + m; p.vx = (left ? 1 : -1) * Math.abs(p.vy); p.y = h * (0.06 + Math.random() * 0.5); p.wait = first ? Math.random() * 6 : 4 + Math.random() * 12;
  } else p.y = first ? Math.random() * h : p.vy > 0 ? -m - Math.random() * 40 : h + m + Math.random() * 40;
  return p;
}

type Spark = { x: number; y: number; vx: number; vy: number; life: number; max: number; img: HTMLCanvasElement; s: number };
type Rocket = { x: number; y: number; vy: number; c: number };
const FIREWORK: RGB[] = [[255, 204, 96], [255, 110, 170], [255, 84, 96], [184, 136, 255], [120, 220, 255], [255, 246, 228], [140, 255, 170]];

/** Things drifting across the window for the time of year, drawn on a canvas that covers whatever holds it. */
export function Season({ effect, paused = false, className = "" }: { effect: Effect; paused?: boolean; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const gaming = useStore((s) => s.gaming);
  const stopped = paused || gaming;
  useEffect(() => {
    if (stopped) return;
    const canvas = ref.current!, g = canvas.getContext("2d")!;
    const fx = build(effect), glows = FIREWORK.map((c) => glow(c, 0.22)), trail = glow([255, 226, 180], 0.2);
    let w = 0, h = 0, dpr = 1, ps: P[] = [], sparks: Spark[] = [], rockets: Rocket[] = [], nextRocket = 0.6, raf = 0, last = 0, t = 0, first = true;
    const fit = () => {
      dpr = Math.min(devicePixelRatio || 1, 1.5);
      w = canvas.clientWidth; h = canvas.clientHeight;
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
      for (const k of fx.kinds) {
        const want = k.fixed ?? Math.round((k.density * w * h) / 1e6), have = ps.filter((p) => p.k === k);
        if (have.length > want) { const drop = new Set(have.slice(want)); ps = ps.filter((p) => !drop.has(p)); }
        for (let i = have.length; i < want; i++) ps.push(spawn(k, w, h, first));
      }
      first = false;
    };
    const burst = (x: number, y: number) => {
      const two = Math.random() < 0.35, a = Math.floor(Math.random() * FIREWORK.length), b = (a + 1 + Math.floor(Math.random() * (FIREWORK.length - 1))) % FIREWORK.length;
      const n = 64 + Math.floor(Math.random() * 40), base = (90 + Math.random() * 90) * Math.min(1.4, Math.max(0.7, h / 1000)), ring = Math.random() < 0.4;
      for (let i = 0; i < n; i++) {
        const ang = (i / n) * Math.PI * 2 + Math.random() * 0.08, sp = base * (ring ? 0.92 + Math.random() * 0.12 : 0.25 + 0.75 * Math.sqrt(Math.random()));
        const max = 1.3 + Math.random() * 0.9;
        sparks.push({ x, y, vx: Math.cos(ang) * sp, vy: Math.sin(ang) * sp, life: max, max, img: glows[two && i % 2 ? b : a], s: 9 + Math.random() * 7 });
      }
    };
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      if (document.hidden) { last = 0; return; }
      if (last && now - last < 1000 / 62) return;
      const dt = last ? Math.min(0.05, (now - last) / 1000) : 0;
      last = now; t += dt;
      const wind = fx.wind?.(t) ?? 0;
      g.setTransform(1, 0, 0, 1, 0, 0);
      g.clearRect(0, 0, canvas.width, canvas.height);
      for (let i = 0; i < ps.length; i++) {
        let p = ps[i];
        const k = p.k, m = p.s + 30;
        p.ph += dt * p.f;
        if (k.mode === "wander") {
          p.r += (Math.random() - 0.5) * 3 * dt + (p.y < h * 0.2 ? 0.6 * dt * Math.sign(Math.cos(p.r) || 1) : 0);
          p.x += Math.cos(p.r) * p.vy * dt; p.y += Math.sin(p.r) * p.vy * dt;
          if (p.x < -m) p.x = w + m; else if (p.x > w + m) p.x = -m;
          if (p.y < -m) p.y = h + m; else if (p.y > h + m) p.y = h * 0.3;
        } else if (k.mode === "fly") {
          if (p.wait > 0) { p.wait -= dt; continue; }
          p.x += p.vx * dt; p.y += Math.sin(p.ph * 2.2) * 28 * dt;
          if (p.x < -m - 10 || p.x > w + m + 10) { ps[i] = p = spawn(k, w, h, false); continue; }
        } else {
          p.x += (p.vx + wind * (k.windy ?? 0) + Math.cos(p.ph * 2) * p.sw) * dt; p.y += p.vy * dt; p.r += p.vr * dt;
          if (p.x < -m) p.x += w + 2 * m; else if (p.x > w + m) p.x -= w + 2 * m;
          if ((p.vy > 0 && p.y > h + m) || (p.vy < 0 && p.y < -m)) { ps[i] = p = spawn(k, w, h, false); }
        }
        g.globalCompositeOperation = k.glowing ? "lighter" : "source-over";
        if (!p.img) {
          // Rain: a thin streak along the way it's falling.
          g.globalAlpha = p.a; g.strokeStyle = "rgb(205,220,255)"; g.lineWidth = dpr;
          const len = p.s / Math.hypot(p.vx, p.vy);
          g.beginPath(); g.moveTo(p.x * dpr, p.y * dpr); g.lineTo((p.x - p.vx * len) * dpr, (p.y - p.vy * len) * dpr); g.stroke();
          continue;
        }
        let alpha = p.a;
        if (k.twinkle) alpha *= 0.3 + 0.7 * (0.5 + 0.5 * Math.sin(p.ph * 2.6));
        if (k.mode === "wander") alpha *= Math.max(0.06, Math.sin(p.ph * 1.7)) ** 2;
        if (k.fall[0] < 0) alpha *= Math.min(1, Math.max(0, p.y / (h * 0.25)));
        g.globalAlpha = alpha;
        const sx = (k.flip ? Math.cos(p.ph * 1.6) : 1) * dpr, sy = (k.mode === "fly" ? 0.35 + 0.65 * Math.abs(Math.sin(p.ph * 9)) : 1) * dpr;
        const rot = k.mode === "fly" ? Math.sin(p.ph * 2.2) * 0.15 : k.spin ? p.r : 0, c = Math.cos(rot), s = Math.sin(rot);
        g.setTransform(c * sx, s * sx, -s * sy, c * sy, p.x * dpr, p.y * dpr);
        g.drawImage(p.img, -p.s / 2, -p.s / 2, p.s, p.s);
        g.setTransform(1, 0, 0, 1, 0, 0);
      }
      if (fx.fireworks) {
        nextRocket -= dt;
        if (nextRocket <= 0) {
          const top = h * (0.12 + Math.random() * 0.3), y = h + 10;
          rockets.push({ x: w * (0.12 + Math.random() * 0.76), y, vy: -Math.sqrt(2 * 170 * (y - top)), c: 0 });
          nextRocket = 1.1 + Math.random() * 2;
        }
        g.globalCompositeOperation = "lighter";
        rockets = rockets.filter((r) => {
          r.y += r.vy * dt; r.vy += 170 * dt;
          sparks.push({ x: r.x + (Math.random() - 0.5) * 2, y: r.y, vx: (Math.random() - 0.5) * 12, vy: 20 + Math.random() * 20, life: 0.45, max: 0.45, img: trail, s: 5 });
          if (r.vy < -30) return true;
          burst(r.x, r.y);
          return false;
        });
        sparks = sparks.filter((p) => {
          p.life -= dt;
          if (p.life <= 0) return false;
          const drag = 1 - 1.3 * dt;
          p.vx *= drag; p.vy = p.vy * drag + 55 * dt; p.x += p.vx * dt; p.y += p.vy * dt;
          const f = p.life / p.max;
          g.globalAlpha = f ** 1.3 * (f < 0.35 ? 0.55 + 0.45 * Math.sin(p.life * 40) : 1);
          const s = p.s * (0.6 + 0.4 * f);
          g.drawImage(p.img, (p.x - s / 2) * dpr, (p.y - s / 2) * dpr, s * dpr, s * dpr);
          return true;
        });
      }
      g.globalAlpha = 1;
    };
    fit();
    const watch = new ResizeObserver(fit);
    watch.observe(canvas);
    raf = requestAnimationFrame(frame);
    return () => { cancelAnimationFrame(raf); watch.disconnect(); g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, canvas.width, canvas.height); };
  }, [effect, stopped]);
  return <canvas ref={ref} aria-hidden data-season={effect} className={`pointer-events-none absolute inset-0 size-full animate-[fade_1.2s_ease-out] ${className}`} />;
}
