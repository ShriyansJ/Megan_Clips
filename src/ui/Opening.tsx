import { useEffect, useRef, useState } from "react";
import { aim, letters, lids, nameSize, pupil } from "../lib/opening";
import { useStore } from "../lib/store";
import { useName } from "./Brand";
import { introPhoto, wallPhoto } from "./Scene";

const OUT = "cubic-bezier(.2,.8,.2,1)", SOFT = "cubic-bezier(.65,0,.25,1)", DIVE = "cubic-bezier(.62,0,.3,1)";
/** When each part begins, in milliseconds. The first two overlap, so it's one move and not a row of steps. */
const NAME = 1480, HANDOFF = 2440;
/** The longest to wait for the photo to load, and for your library, before going on without. */
const PHOTO_WAIT = 700, APP_WAIT = 1500;
const SKIP = 220;

/** Plays the opening again, to see a newly chosen photo. */
export const playOpening = () => dispatchEvent(new Event("megan-play-opening"));

const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
/** The page under the opening is worth showing: your library, the sign-in page, or what went wrong. */
const appReady = () => { const s = useStore.getState(); return s.ready || !!s.fatal || (s.account != null && !s.account.signedIn); };

/** MEGAN opening: the cherry eye opens, glances about, and its pupil widens until you've gone through it into the photo.
 *  The name rises across the window, then shrinks into its own place in the sidebar (or on the sign-in page) while the
 *  photo softens into the background and the page arrives. Once each time the window opens. A click or any key skips it. */
export function Opening() {
  const on = useStore((s) => s.prefs.intro);
  const [phase, setPhase] = useState<"play" | "skip" | "gone">(() => (on && !matchMedia("(prefers-reduced-motion: reduce)").matches ? "play" : "gone"));
  const [run, setRun] = useState(0);
  const ref = useRef<HTMLDivElement>(null), name = useName(), latest = useRef(name);
  latest.current = name;
  useEffect(() => {
    const again = () => { setRun((r) => r + 1); setPhase("play"); };
    addEventListener("megan-play-opening", again);
    return () => removeEventListener("megan-play-opening", again);
  }, []);
  useEffect(() => {
    if (phase !== "play") return;
    const stop = play(ref.current!, () => latest.current, () => setPhase("gone"));
    const skip = () => setPhase("skip");
    addEventListener("keydown", skip, { once: true });
    return () => { removeEventListener("keydown", skip); stop(); };
  }, [phase, run]);
  useEffect(() => {
    if (phase !== "skip") return;
    const t = setTimeout(() => setPhase("gone"), SKIP);
    return () => clearTimeout(t);
  }, [phase]);
  if (phase === "gone") return null;
  const photo = wallPhoto(introPhoto());
  return (
    <div key={run} ref={ref} aria-hidden className={`intro fixed inset-0 z-[200] overflow-hidden ${phase === "skip" ? "intro-skip" : ""}`} onPointerDown={() => setPhase("skip")}>
      <div data-dark className="absolute inset-0 bg-bg" />
      <div data-eye className="intro-eye"><div data-lids className="intro-lids"><div data-iris className="intro-iris" /></div></div>
      <div data-pupil className="intro-pupil absolute inset-0">
        <img data-photo data-face={photo.face?.join(" ")} src={photo.src} alt="" className="absolute inset-0 size-full object-cover" style={{ objectPosition: photo.focus }} />
        <div data-light className="absolute inset-0 bg-[#fbeff1]" />
      </div>
      <div data-shade className="intro-shade absolute inset-0" />
      <div data-word className="intro-word" />
    </div>
  );
}

/** Runs the opening in `root` and calls `done` at the end. Returns what stops it, leaving the page under it as it should be. */
function play(root: HTMLElement, name: () => string, done: () => void) {
  const $ = (part: string) => root.querySelector<HTMLElement>(`[data-${part}]`)!;
  const page: Animation[] = [], html = document.documentElement;
  let live = true;
  const run = (el: HTMLElement, frames: Keyframe[], delay: number, duration: number, easing = OUT) => el.animate(frames, { delay, duration, easing, fill: "both" });

  const eye = () => {
    const W = root.clientWidth, H = root.clientHeight, x = W / 2, y = H / 2, e = $("eye"), w = e.offsetWidth, h = e.offsetHeight;
    // The eye is drawn large and starts small, so it's still sharp as it comes towards you.
    const small = 0.42, tall = h * 0.39 * small, wide = tall * 0.3, look = W * 0.012;
    const open = run($("pupil"), [
      { clipPath: pupil(x, y, 0, 0), easing: OUT },
      { clipPath: pupil(x, y, tall * 0.045, tall * 0.62), offset: 0.148, easing: SOFT }, // a line of light
      { clipPath: pupil(x, y, wide, tall), offset: 0.314, easing: SOFT },
      { clipPath: pupil(x + look, y, wide, tall), offset: 0.402, easing: SOFT }, // a glance to one side
      { clipPath: pupil(x + look, y, wide, tall), offset: 0.454, easing: SOFT },
      { clipPath: pupil(x, y, wide * 0.42, tall), offset: 0.541, easing: DIVE }, // back to you, narrowing
      { clipPath: pupil(x, y, W * 0.95, H * 1.6) }, // and through it
    ], 0, 1890, "linear");
    run($("lids"), [{ clipPath: lids(w, h, 0) }, { clipPath: lids(w, h, 1) }], 230, 420);
    const side = `translateX(${look / small}px)`;
    run($("iris"), [{ transform: "none", easing: SOFT }, { transform: side, offset: 0.23, easing: SOFT }, { transform: side, offset: 0.6, easing: SOFT }, { transform: "none" }], 594, 429, "linear");
    // Grows on the same curve as the pupil, so its edge is always outside the photo and never drawn over her.
    run(e, [{ transform: `scale(${small * 0.94})`, easing: OUT }, { transform: `scale(${small})`, offset: 0.314, easing: "linear" }, { transform: `scale(${small * 0.97})`, offset: 0.541, easing: DIVE }, { transform: "scale(5.4)" }], 0, 1890, "linear");
    run(e, [{ opacity: 0 }, { opacity: 1 }], 230, 60, "linear");
    run($("light"), [{ opacity: 1 }, { opacity: 0 }], 620, 560, "ease-in-out");
    // Looks through the pupil at her face, wherever it is in the photo, and pulls back to the whole of it.
    const photo = $("photo") as HTMLImageElement, nums = (v: string) => v.split(" ").map(parseFloat), focus = nums(photo.style.objectPosition);
    const at = (zoom: number) => aim(photo.dataset.face ? nums(photo.dataset.face) : focus, focus, [photo.naturalWidth || W, photo.naturalHeight || H], [W, H], zoom);
    run(photo, [{ transform: at(1.62), easing: DIVE }, { transform: at(1.09), offset: 0.387, easing: "cubic-bezier(.3,.3,.4,1)" }, { transform: "scale(1.03)" }], 1023, 2250, "linear");
    void open.finished.then(() => {
      if (!live) return;
      open.cancel(); // the whole window now, whatever size it's made next
      e.remove(); $("dark").remove(); $("light").remove();
    }, () => {});
  };

  const word = () => {
    const W = root.clientWidth, H = root.clientHeight, el = $("word");
    el.replaceChildren();
    const parts = letters(name()).map((c) => {
      const box = document.createElement("span"), letter = document.createElement("span");
      letter.textContent = c === " " ? "\u00a0" : c;
      box.append(letter);
      el.append(box);
      return letter;
    });
    el.style.fontSize = "100px";
    const size = nameSize(el.offsetWidth, W, H);
    el.style.fontSize = `${size}px`;
    el.style.transform = `translate(${(W - el.offsetWidth) / 2}px, ${H - size * 1.25 - H * 0.015}px)`;
    run($("shade"), [{ opacity: 0 }, { opacity: 1 }], 0, 450, "ease-out");
    parts.forEach((p, i) => {
      const after = 50 + (i * 200) / parts.length;
      run(p, [{ transform: "translateY(105%)" }, { transform: "none" }], after, 620);
      run(p, [{ fontVariationSettings: '"wght" 200' }, { fontVariationSettings: '"wght" 800' }], after + 50, 720, SOFT);
    });
    return { el, parts, size };
  };

  const handoff = async ({ el, parts, size }: ReturnType<typeof word>) => {
    const H = root.clientHeight, from = new DOMMatrix(getComputedStyle(el).transform);
    // Where the name lives on the page underneath, measured before anything there moves.
    const target = [...document.querySelectorAll<HTMLElement>("[data-app-name]")].find((t) => t.offsetWidth > 0);
    const start = `translate(${from.e}px, ${from.f}px)`;
    if (target) {
      const box = target.getBoundingClientRect(), style = getComputedStyle(target), px = parseFloat(style.fontSize), k = px / size;
      const oneLine = box.height < px * 2, y = oneLine ? box.top + box.height / 2 - (px * 1.25) / 2 : box.top;
      const fits = oneLine && target.scrollWidth <= target.clientWidth;
      html.classList.add("arriving"); // hides the real name until this one gets there
      // Shrinks into the corner first and then goes up the edge, clear of her face.
      const corner = Math.max(H * 0.8, y), mid = Math.max(k, Math.min(1, 46 / size));
      run(el, [{ transform: `${start} scale(1)`, easing: "cubic-bezier(.6,0,.6,.8)" }, { transform: `translate(${Math.min(44, box.left)}px, ${corner}px) scale(${mid})`, offset: 0.46, easing: "cubic-bezier(.3,.3,.2,1)" }, { transform: `translate(${box.left}px, ${y}px) scale(${k})` }], 0, 700, "linear");
      const spacing = parseFloat(style.letterSpacing) / px || 0;
      run(el, [{ letterSpacing: "-0.01em" }, { letterSpacing: `${spacing}em` }], 0, 700, SOFT);
      if (!fits) run(el, [{ opacity: 1 }, { opacity: 0 }], 430, 200, "linear"); // a long name wraps there, so it can't match
    } else run(el, [{ transform: start, opacity: 1 }, { transform: `translate(${from.e}px, ${from.f + size * 0.2}px)`, opacity: 0 }], 0, 380, "ease-in");
    parts.forEach((p) => run(p, [{ fontVariationSettings: '"wght" 800' }, { fontVariationSettings: '"wght" 600' }], 0, 560, SOFT));
    run($("shade"), [{ opacity: 1 }, { opacity: 0 }], 0, 500, "ease-in-out");
    run($("pupil"), [{ filter: "blur(0px) saturate(1)" }, { filter: "blur(4px) saturate(1.3)" }], 0, 560, "ease-in-out");
    run($("pupil"), [{ opacity: 1 }, { opacity: 0 }], 120, 480, "ease-in-out");

    // The page arrives. Only the clips fade by themselves: fading a frosted panel would lose what shows through it.
    const arrive = (n: Element, frames: Keyframe[], delay: number, duration: number) => page.push(n.animate(frames, { delay, duration, easing: OUT, fill: "backwards" }));
    const nav = document.querySelector("nav[aria-label=Main]");
    if (nav) {
      arrive(nav, [{ transform: "translateX(-100%)" }, { transform: "none" }], 0, 560);
      const logo = nav.querySelector("img");
      if (logo) arrive(logo, [{ opacity: 0, transform: "scale(.6)" }, { opacity: 1, transform: "none" }], 360, 380);
      [...nav.querySelectorAll("button")].reverse().forEach((b, i) => arrive(b, [{ opacity: 0, transform: "translateX(-14px)" }, { opacity: 1, transform: "none" }], 400 + Math.min(i, 20) * 13, 320)); // fills in behind the name as it goes up
    }
    const main = document.querySelector("main");
    if (main?.firstElementChild) arrive(main.firstElementChild, [{ transform: "translateY(26px)" }, { transform: "none" }], 140, 620);
    [...(main?.querySelectorAll(".clip-media") ?? [])].map((c) => ({ c, box: c.getBoundingClientRect() })).filter(({ box }) => box.top < H && box.bottom > 0).slice(0, 30)
      .forEach(({ c, box }) => arrive(c, [{ opacity: 0, transform: "translateY(34px) scale(.97)" }, { opacity: 1, transform: "none" }], 170 + (box.top / H) * 150 + (box.left / innerWidth) * 90, 520));
    await wait(720);
  };

  const stop = () => {
    if (!live) return;
    live = false;
    html.classList.remove("arriving");
    page.forEach((a) => a.cancel());
  };
  void (async () => {
    const photo = $("photo") as HTMLImageElement;
    await Promise.race([Promise.allSettled([photo.decode(), document.fonts.load('800 100px "Unbounded Variable"')]), wait(PHOTO_WAIT)]);
    if (!live || !root.clientWidth) return live ? done() : undefined;
    eye();
    await wait(NAME);
    if (!live) return;
    const placed = word();
    await wait(HANDOFF - NAME);
    for (let waited = 0; live && !appReady() && waited < APP_WAIT; waited += 50) await wait(50);
    if (!live) return;
    await handoff(placed);
    if (!live) return;
    // The real name shows and this one goes in the same frame. Anything on the page still arriving finishes by itself.
    live = false;
    html.classList.remove("arriving");
    done();
  })();
  return stop;
}
