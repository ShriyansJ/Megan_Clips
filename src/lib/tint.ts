/** MEGAN's accent colours, taken from the photo of Megan behind the window.
 *
 *  The photo is read at 64 × 64. Each pixel is turned into OKLCH, so "how colourful" and "which colour" are what a
 *  person sees rather than raw RGB. Grey, near-black and near-white pixels say nothing about the photo's colour and
 *  skin would make every photo orange, so they're left out. The most common hue that's left becomes the theme.
 *  Lightness and strength are fixed, so text stays as easy to read as with the cherry theme. */

export type Tint = { accent: string; accent2: string; soft: string; ink: string; press: string };

/** Cherry, the theme without a photo. */
export const CHERRY_HUE = 14;

const lin = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
/** sRGB bytes to OKLCH: lightness 0 to 1, chroma, hue in degrees. */
export function oklch(r: number, g: number, b: number): [number, number, number] {
  const R = lin(r / 255), G = lin(g / 255), B = lin(b / 255);
  const l = Math.cbrt(0.4122214708 * R + 0.5363325363 * G + 0.0514459929 * B);
  const m = Math.cbrt(0.2119034982 * R + 0.6806995451 * G + 0.1073969566 * B);
  const s = Math.cbrt(0.0883024619 * R + 0.2817188376 * G + 0.6299787005 * B);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [L, Math.hypot(a, bb), ((Math.atan2(bb, a) * 180) / Math.PI + 360) % 360];
}

/** The photo's main colour as a hue, or null when it hasn't got one (a grey or black and white photo). */
export function hueOf(rgba: Uint8ClampedArray): number | null {
  const BINS = 36, hist = new Float64Array(BINS);
  let total = 0, counted = 0;
  for (let i = 0; i < rgba.length; i += 4) {
    const [L, C, H] = oklch(rgba[i], rgba[i + 1], rgba[i + 2]);
    counted++;
    if (C < 0.04 || L < 0.2 || L > 0.93) continue; // grey, shadow or highlight
    if (H > 18 && H < 88 && C < 0.16) continue; // skin, and warm light on it
    const w = C * C;
    hist[Math.floor(H / (360 / BINS)) % BINS] += w;
    total += w;
  }
  if (!counted || total / counted < 0.00006) return null;
  // Smooth over neighbouring bins, so a colour split across a boundary still wins, then average around the winner.
  let top = 0, topW = -1;
  for (let i = 0; i < BINS; i++) {
    const w = hist[(i + BINS - 1) % BINS] + 2 * hist[i] + hist[(i + 1) % BINS];
    if (w > topW) { topW = w; top = i; }
  }
  let x = 0, y = 0;
  for (let d = -2; d <= 2; d++) {
    const i = (top + d + BINS) % BINS, h = ((i + 0.5) * 360) / BINS;
    x += hist[i] * Math.cos((h * Math.PI) / 180); y += hist[i] * Math.sin((h * Math.PI) / 180);
  }
  return ((Math.atan2(y, x) * 180) / Math.PI + 360) % 360;
}

/** Keeps the theme apart from the colours that mean something else: honey for best rounds, orange for problems,
 *  yellow for warnings and green for done. A warm photo gets cherry, a green one a teal. */
export function safeHue(h: number) {
  if (h > 32 && h < 112) return CHERRY_HUE;
  if (h >= 135 && h < 178) return 186;
  return h;
}

export const tintFor = (h: number): Tint => ({
  accent: `oklch(0.76 0.145 ${h.toFixed(1)})`,
  accent2: `oklch(0.57 0.2 ${h.toFixed(1)})`,
  press: `oklch(0.5 0.185 ${h.toFixed(1)})`,
  ink: `oklch(0.86 0.075 ${h.toFixed(1)})`,
  soft: `oklch(0.76 0.145 ${h.toFixed(1)} / 0.14)`,
});

const known = new Map<string, Promise<number | null>>();
/** The hue to theme a photo with, worked out once per photo. */
export function photoHue(src: string): Promise<number | null> {
  let p = known.get(src);
  if (!p) {
    p = new Promise((done) => {
      const img = new Image();
      img.crossOrigin = "anonymous"; // your own pictures come from the asset protocol, which allows it, so the pixels can be read
      img.onload = () => {
        try {
          const c = document.createElement("canvas");
          c.width = c.height = 64;
          const g = c.getContext("2d", { willReadFrequently: true })!;
          g.drawImage(img, 0, 0, 64, 64);
          const h = hueOf(g.getImageData(0, 0, 64, 64).data);
          done(h == null ? null : safeHue(h));
        } catch { done(null); }
      };
      img.onerror = () => done(null);
      img.src = src;
    });
    known.set(src, p);
  }
  return p;
}

const VARS: [keyof Tint, string][] = [["accent", "--color-accent"], ["accent2", "--color-accent-2"], ["soft", "--color-accent-soft"], ["ink", "--color-accent-ink"], ["press", "--color-accent-press"]];
/** Puts a tint on the whole window, or goes back to cherry with null. */
export function applyTint(t: Tint | null) {
  const s = document.documentElement.style;
  for (const [k, v] of VARS) (t ? s.setProperty(v, t[k]) : s.removeProperty(v));
}
