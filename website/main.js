/* MEGAN's website. Plain JavaScript, no libraries. Everything here adds to a page that already reads fine without it. */
(() => {
  "use strict";
  const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const html = document.documentElement, live = html.classList.contains("live");
  const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v)), mix = (a, b, t) => a + (b - a) * t, grow = (a, b, t) => a * (b / a) ** t;
  /** How far `p` has got from `a` to `b`, 0 to 1. */
  const part = (p, a, b) => clamp((p - a) / (b - a));
  const inOut = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2), out = (t) => 1 - (1 - t) ** 3;
  const px = (n) => Math.round(n * 10) / 10;
  /** Sets a style only when it has changed, so whatever is standing still costs nothing. */
  const put = (el, name, value) => { const was = (el.was ??= {}); if (was[name] !== value) el.style[name] = was[name] = value; };

  // ---------------------------------------------------------------- the page moving

  /** Calls `draw` with how far the page has scrolled through something, following a mouse wheel's steps smoothly. */
  const scenes = [];
  let ticking = false, before = 0;
  const wake = () => { if (!ticking) { ticking = true; before = performance.now(); requestAnimationFrame(tick); } };
  function tick(now) {
    const follow = 1 - Math.exp(-Math.min(64, now - before) / 70);
    before = now; ticking = false;
    let moving = false;
    for (const s of scenes) {
      if (!s.near) continue;
      const to = s.measure(), d = to - s.at;
      s.at = s.fresh || Math.abs(d) < 0.0006 ? to : s.at + d * follow;
      s.fresh = false;
      if (s.at !== to) moving = true;
      if (s.at !== s.drawn) s.draw((s.drawn = s.at));
    }
    if (moving) wake();
  }
  function scene(el, measure, draw) {
    const s = { measure, draw, at: 0, drawn: NaN, near: false, fresh: true };
    scenes.push(s);
    new IntersectionObserver(([e]) => { s.near = e.isIntersecting; if (s.near) wake(); else s.fresh = true; }, { rootMargin: "25% 0px" }).observe(el);
    return { again: () => { s.drawn = NaN; s.fresh = true; wake(); } };
  }
  addEventListener("scroll", wake, { passive: true });

  /** Runs `on(true)` when something comes into view and `on(false)` when it leaves. */
  const inView = (el, on, margin = "-15% 0px") => new IntersectionObserver((l) => on(l[l.length - 1].isIntersecting), { rootMargin: margin }).observe(el);
  /** Plays a video only while it can be seen. */
  const playSeen = (v, when = () => true) => inView(v, (seen) => { if (seen && live && when()) v.play().catch(() => {}); else v.pause(); }, "0px");

  /** Scrolls by itself at a pace you can watch. Any touch, wheel or key takes over. */
  let gliding = 0;
  function glide(to, ms) {
    const me = ++gliding, from = scrollY, t0 = performance.now(), stop = () => { if (gliding === me) gliding++; };
    for (const e of ["wheel", "touchstart", "keydown", "pointerdown"]) addEventListener(e, stop, { once: true, passive: true });
    requestAnimationFrame(function step(now) {
      if (gliding !== me) return;
      const t = clamp((now - t0) / ms);
      scrollTo({ top: from + (to - from) * (0.5 - Math.cos(t * Math.PI) / 2), behavior: "instant" });
      if (t < 1) requestAnimationFrame(step);
    });
  }

  // The bar: gone while you read down, back when you scroll up. The eye in it opens as you get further.
  {
    const bar = $(".bar"), slits = $$(".mark-slit");
    let last = scrollY, end = 1;
    const update = () => {
      const y = scrollY;
      bar.classList.toggle("solid", y > innerHeight * 0.5);
      if (Math.abs(y - last) > 6) { bar.classList.toggle("away", y > last && y > 90); last = y; }
      for (const s of slits) s.style.transform = `scaleX(${(1 + clamp(y / end) * 1.7).toFixed(3)})`;
    };
    addEventListener("scroll", update, { passive: true });
    new ResizeObserver(() => { end = Math.max(1, html.scrollHeight - innerHeight); update(); }).observe(document.body);
  }

  // ---------------------------------------------------------------- the eye

  /** MEGAN's own shapes, from its opening: a cat's-eye pupil around (x, y), and eyelids that go from shut (0) to open (1). */
  const pupil = (x, y, w, h) => { const k = (w * 4) / 3, m = h * 0.4; return `path("M ${px(x)} ${px(y - h)} C ${px(x + k)} ${px(y - m)} ${px(x + k)} ${px(y + m)} ${px(x)} ${px(y + h)} C ${px(x - k)} ${px(y + m)} ${px(x - k)} ${px(y - m)} ${px(x)} ${px(y - h)} Z")`; };
  const lids = (w, h, open) => { const x = (v) => px((v / 58) * w), y = (v, o = open) => px(h / 2 + ((v - 23) / 46) * h * o), m = px(h / 2); return `path("M 0 ${m} C ${x(9)} ${y(6)} ${x(19)} ${y(0)} ${x(29)} ${y(0)} C ${x(39)} ${y(0)} ${x(49)} ${y(6)} ${px(w)} ${m} C ${x(49)} ${y(40)} ${x(39)} ${y(46)} ${x(29)} ${y(46)} C ${x(19)} ${y(46)} ${x(9)} ${y(40)} 0 ${m} Z")`; };

  /** Where the pointer is, from -1 to 1 each way, and whether it's over something worth widening for. */
  const look = { x: 0, y: 0, keen: 0 };
  if (matchMedia("(hover: hover)").matches) addEventListener("pointermove", (e) => { look.x = (e.clientX / innerWidth) * 2 - 1; look.y = (e.clientY / innerHeight) * 2 - 1; }, { passive: true });
  for (const b of $$("[data-dilate]")) for (const [e, v] of [["pointerenter", 1], ["pointerleave", 0], ["focus", 1], ["blur", 0]]) b.addEventListener(e, () => { look.keen = v; b.closest(".end")?.classList.toggle("dilate", !!v); });

  const dive = $(".dive");
  (function opening() {
    const stage = $(".stage"), eye = $(".eye"), lid = $(".lids", eye), iris = $(".iris", eye), game = $(".game"), film = $(".film"), video = $("video", film), light = $(".light"), shade = $(".film-shade");
    const hero = $(".hero"), h1 = $("h1", hero), desk = $(".desk"), win = $(".desk-win"), said = $(".desk-words"), chord = $(".play .chord"), caps = $$(".cap"), saved = $(".saved", dive);
    // Where the first clip sits in the library picture, which was taken at 1280 × 800.
    const TILE = { x: 256, y: 205.32, w: 316.52, h: 178.04, r: 12 };
    // Where the giant stands in the film, across and down.
    const GIANT = { x: 0.495, y: 0.4 };
    let W, H, cx, cy, ew, eh, tall, wide, far, cover, tile, at = 0, t0 = 0, near = true, lx = 0, ly = 0, keen = 0, blink = 0, nextBlink = 5200, finishing = false, warm = false;

    function measure() {
      W = stage.clientWidth; H = live ? stage.clientHeight : innerHeight;
      // Above the headline and below the bar, or beside the bar's two ends when the window is short.
      const top = W <= 1000 && H < 560 ? 10 : 60, words = h1.offsetTop + (h1.offsetParent === hero ? 0 : hero.offsetTop);
      const room = Math.max(120, words - top);
      eh = Math.min(room * 0.93, W * (W < 760 ? 0.94 : 0.62) * (46 / 58)); ew = (eh * 58) / 46;
      cx = W / 2; cy = top + room / 2 + (words - top - room) / 2;
      tall = eh * 0.385; wide = tall * 0.33;
      // Drawn at twice its size, so it's still sharp as it comes towards you.
      eye.style.setProperty("--ew", `${px(ew * 2)}px`); eye.style.setProperty("--eh", `${px(eh * 2)}px`);
      const fw = Math.max(W, (H * 16) / 9), fh = (fw * 9) / 16;
      cover = { x: (W - fw) / 2, y: (H - fh) / 2, w: fw, h: fh }; far = Math.min(1, (tall * 2) / (fh * 0.74));
      film.style.cssText += `;left:${px(cover.x)}px;top:${px(cover.y)}px;right:auto;bottom:auto;width:${px(fw)}px;height:${px(fh)}px`;
      if (!live) {
        const v = view(0, 0, 0);
        eye.style.cssText = `width:${px(ew)}px;height:${px(eh)}px;top:${px(cy)}px`; lid.style.clipPath = lids(ew, eh, 1); game.style.clipPath = pupil(cx, cy, wide, tall);
        film.style.transform = `translate(${px(v.x - cover.x)}px, ${px(v.y - cover.y)}px) scale(${v.z.toFixed(4)})`;
        return;
      }
      const k = win.offsetWidth / 1280;
      tile = { x: win.offsetLeft + TILE.x * k, y: win.offsetTop + TILE.y * k, w: TILE.w * k, h: TILE.h * k, r: TILE.r * k };
    }

    /** How the film sits: from outside you see the whole fight through the pupil, and it grows to fill the window as you go in. */
    function view(d, ox, oy) {
      const u = 1 - (1 - part(d, 0, 0.45)) ** 2, z = grow(far, 1, u);
      return { z, x: mix(mix(cx + ox, W / 2, d) - cover.w * GIANT.x * z, cover.x, u), y: mix(mix(cy + oy, H / 2, d) - cover.h * GIANT.y * z, cover.y, u) };
    }

    /** `p` is in screens scrolled: 0 to 0.75 goes through the eye, then you play, press a key, and it lands in the library. */
    function draw(p) {
      const age = (performance.now() - t0) / 1000;
      const d = part(p, 0, 0.75) ** 1.12, inside = d >= 1;
      // The opening: a line of light, a slit, the lids open, a glance to the side.
      const line = out(part(age, 0.05, 0.36)), wider = inOut(part(age, 0.34, 0.8)), lift = out(part(age, 0.28, 0.85));
      const glance = inOut(part(age, 1, 1.22)) * (1 - inOut(part(age, 1.42, 1.72)));
      const shut = 1 - blink, w0 = mix(tall * 0.045 * line, wide * (1 + keen * 0.55), wider), h0 = mix(tall * 0.62 * line, tall, wider) * shut;
      const ox = (lx * eh * 0.05 + glance * eh * 0.05) * (1 - d), oy = ly * eh * 0.022 * (1 - d);
      if (!inside) {
        const s = grow(1, 8, d);
        put(eye, "visibility", "visible");
        put(eye, "transform", `translate(${px(cx - ew)}px, ${px(cy - eh)}px) scale(${(0.5 * s).toFixed(4)})`);
        put(eye, "opacity", part(age, 0.28, 0.36));
        put(lid, "clipPath", lids(ew * 2, eh * 2, lift * shut));
        put(iris, "transform", `translate(${px(ox * 2)}px, ${px(oy * 2)}px)`);
        put(game, "clipPath", pupil(mix(cx + ox, W / 2, d), mix(cy + oy, H / 2, d), grow(Math.max(w0, 0.5), W * 0.95, d), grow(Math.max(h0, 0.5), H * 1.75, d)));
      } else { put(eye, "visibility", "hidden"); put(game, "clipPath", "none"); }
      put(light, "opacity", 1 - inOut(part(age, 0.8, 1.45)));

      const away = part(p, 0.02, 0.34);
      put(hero, "opacity", 1 - away); put(hero, "transform", `translateY(${px(-away * H * 0.12)}px)`); put(hero, "visibility", away >= 1 ? "hidden" : "visible");

      // Playing: one line at a time, and the key going down.
      const show = [[0.84, 1.1], [1.13, 1.58], [1.64, 2.08]].map(([a, b]) => Math.min(part(p, a, a + 0.07), 1 - part(p, b - 0.05, b)));
      caps.forEach((c, i) => { put(c, "opacity", show[i]); put(c, "transform", `translateY(${px((1 - show[i]) * 16)}px)`); });
      const keysUp = Math.min(part(p, 1.13, 1.2), 1 - part(p, 1.6, 1.67));
      put(chord, "visibility", keysUp ? "visible" : "hidden"); put(chord, "opacity", keysUp || (warm && p < 1.13 ? 0.002 : 0)); put(chord, "transform", `translateY(${px((1 - part(p, 1.13, 1.2)) * 18)}px)`); put(chord, "pointerEvents", keysUp > 0.5 && p < 1.5 ? "auto" : "none");
      chord.classList.toggle("down", p > 1.44 && p < 1.62);
      saved.classList.toggle("on", p > 1.5 && p < 2.16);
      put(shade, "opacity", Math.min(part(p, 0.66, 0.84), 1 - part(p, 2.04, 2.22)));

      // Into the library: the game shrinks to the clip's own place in it.
      const t = inOut(part(p, 2.1, 2.76)), v = view(d, ox * 0.4, oy * 0.4), s = mix(v.z, tile.w / cover.w, t), fx = mix(v.x, tile.x, t), fy = mix(v.y, tile.y, t);
      put(film, "transform", `translate(${px(fx - cover.x)}px, ${px(fy - cover.y)}px) scale(${s.toFixed(5)})`);
      put(film, "borderRadius", `${px((tile.r / s) * t)}px`);
      put(film, "opacity", 1 - part(p, 2.76, 2.88));
      // It's there, too faint to see, from well before it's needed, so its picture is ready.
      put(win, "opacity", Math.max(0.002, part(p, 2.12, 2.5))); put(said, "opacity", part(p, 2.56, 2.8)); put(desk, "visibility", warm || p > 0.8 ? "visible" : "hidden");

      // The fight goes round and round behind the pupil. Once you're through, it finishes.
      if (p > 0.42 && !finishing) { finishing = true; if (video.currentTime < 5.55) video.currentTime = 5.55; if (!video.ended) video.play().catch(() => {}); }
      if (p < 0.3 && finishing) { finishing = false; video.currentTime = 0; video.play().catch(() => {}); }
    }

    measure();
    const relayout = () => { measure(); if (live) s.again(); };
    addEventListener("resize", relayout);
    // The words settle once their lettering arrives, and the eye has to fit above them.
    for (const e of [h1, $(".hero-row", hero)]) new ResizeObserver(relayout).observe(e);
    if (!live) { video.removeAttribute("autoplay"); return; }

    const s = scene(dive, () => (at = clamp(-dive.getBoundingClientRect().top / H, 0, 3.05)), draw);
    video.currentTime = 0;
    video.play().catch(() => {});
    // Its own clock while the eye is on screen: it follows the pointer, blinks, and plays the opening.
    let was = 0;
    const idle = (now) => {
      if (!near) return;
      const dt = Math.min(50, now - was); was = now;
      const ease = 1 - Math.exp(-dt / 130);
      lx += (look.x - lx) * ease; ly += (look.y - ly) * ease; keen += (look.keen - keen) * ease;
      nextBlink -= dt;
      if (nextBlink < 0) nextBlink = 3600 + Math.random() * 5200;
      blink = nextBlink < 190 ? Math.sin((1 - nextBlink / 190) * Math.PI) ** 0.7 * 0.97 : 0;
      if (!finishing && video.currentTime > 4.9) video.currentTime = 0;
      if (at < 0.76) s.again();
      requestAnimationFrame(idle);
    };
    const start = () => {
      t0 = performance.now(); html.classList.add("open"); requestAnimationFrame((n) => { was = n; idle(n); });
      // Once the opening has played, the next things are drawn too faintly to see, so nothing has to be made ready while you scroll.
      setTimeout(() => { warm = true; html.classList.add("warm"); s.again(); }, 2300);
    };
    new IntersectionObserver(([e]) => { const was = near; near = e.isIntersecting; if (near && !was) requestAnimationFrame(idle); if (!near) video.pause(); else if (!video.ended) video.play().catch(() => {}); }).observe(stage);
    // Waits a moment for the lettering, so it doesn't change shape as it rises.
    Promise.race([document.fonts?.load('800 100px "Unbounded"') ?? 0, new Promise((r) => setTimeout(r, 600))]).then(() => { measure(); start(); });

    const landing = () => dive.offsetTop + H * 2.98;
    $("[data-tour]").addEventListener("click", (e) => { e.preventDefault(); glide(landing(), 8200); });
    const press = () => glide(landing(), 3400);
    chord.addEventListener("click", press);
    addEventListener("keydown", (e) => { if (e.altKey && e.key === "F9" && at > 0.7 && at < 1.6) { e.preventDefault(); press(); } });
  })();

  // ---------------------------------------------------------------- the four keys
  {
    const slices = $$(".reel i"), chords = $$(".chords .chord"), section = $(".keys");
    const keep = (seconds, press) => {
      const from = 24 - Math.round((seconds / 120) * 24);
      slices.forEach((s, i) => s.classList.toggle("kept", i >= from));
      for (const c of chords) {
        const mine = +c.dataset.keep === seconds;
        c.setAttribute("aria-pressed", mine);
        if (mine && press) { c.classList.add("down"); setTimeout(() => c.classList.remove("down"), 160); }
      }
    };
    keep(30);
    for (const c of chords) c.addEventListener("click", () => keep(+c.dataset.keep, true));
    addEventListener("keydown", (e) => {
      const c = e.altKey && chords.find((x) => x.dataset.key === e.key), r = section.getBoundingClientRect();
      if (c && r.top < innerHeight * 0.8 && r.bottom > innerHeight * 0.2) { e.preventDefault(); keep(+c.dataset.keep, true); }
    });
  }

  if (live) inView($(".voice"), (seen) => $(".voice").classList.toggle("said", seen), "-32% 0px");

  // ---------------------------------------------------------------- chaos, sorted
  if (live) {
    const sort = $(".sort"), stage = $(".sort-stage"), shelves = $$(".shelf"), grid = $(".shelves"), tiles = shelves.flatMap((s, i) => $$("img", s).map((el, j) => ({ el, i, j })));
    let seed = 7;
    const rnd = () => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646;
    const order = tiles.map((_, i) => i).sort(() => rnd() - 0.5);
    tiles.forEach((t, n) => { t.spot = order[n]; t.u = rnd(); t.v = rnd(); t.turn = (rnd() - 0.5) * 58; t.big = 0.35 + rnd() * 0.85; t.wait = t.i * 0.04 + t.j * 0.045 + rnd() * 0.12; t.el.style.zIndex = 1 + order[n] % 4; });
    let pinned = false;
    const measure = () => {
      pinned = innerWidth > 1000 && innerHeight >= 600;
      sort.classList.toggle("pin", pinned);
      // Four clips of each game have to fit under the title, however short the window is.
      grid.style.maxWidth = pinned ? `${Math.round((((innerHeight - 270) / 4) * (16 / 9) + 22) * 6)}px` : "";
      const W = stage.clientWidth, gridTop = grid.offsetTop + (grid.offsetParent === stage ? 0 : grid.offsetParent.offsetTop), H = pinned ? innerHeight - gridTop : grid.offsetHeight;
      const across = pinned ? 6 : 3, down = Math.ceil(tiles.length / across), left = grid.getBoundingClientRect().left - stage.getBoundingClientRect().left;
      for (const t of tiles) {
        // Where it belongs, then where it's been dropped: one of an even spread of places, nudged and turned.
        let x = t.el.offsetWidth / 2, y = t.el.offsetHeight / 2;
        for (let e = t.el; e && e !== grid; e = e.offsetParent) { x += e.offsetLeft; y += e.offsetTop; if (e.offsetParent && !grid.contains(e.offsetParent)) { x -= grid.offsetLeft; y -= grid.offsetTop; break; } }
        const col = t.spot % across, row = Math.floor(t.spot / across);
        t.dx = ((col + 0.12 + t.u * 0.76) / across) * W - left - x; t.dy = pinned ? H * (0.13 + ((row + t.v * 0.9) / down) * 0.9) - y : ((row + 0.05 + t.v * 0.9) / down) * H - y;
      }
    };
    const progress = () => { const r = sort.getBoundingClientRect(); return pinned ? clamp(-r.top / (r.height - innerHeight)) : clamp((innerHeight * 0.72 - grid.getBoundingClientRect().top) / Math.max(1, grid.offsetHeight * 0.92)); };
    const draw = (p) => {
      const done = shelves.map(() => true);
      for (const t of tiles) {
        const from = pinned ? 0.1 + t.wait * 1.05 : (Math.floor(t.i / (innerWidth > 760 ? 3 : 2)) / (innerWidth > 760 ? 2 : 3)) * 0.72 + t.wait * 0.3, k = 1 - inOut(part(p, from, from + (pinned ? 0.4 : 0.28)));
        put(t.el, "transform", k ? `translate(${px(t.dx * k)}px, ${px(t.dy * k)}px) rotate(${px(t.turn * k)}deg) scale(${(1 + t.big * k * (pinned ? 1 : 0.25)).toFixed(3)})` : "");
        if (k > 0.04) done[t.i] = false;
      }
      shelves.forEach((s, i) => s.classList.toggle("done", done[i]));
      sort.classList.toggle("all", done.every(Boolean));
    };
    measure();
    const s = scene(sort, progress, draw), relayout = () => { measure(); s.again(); };
    addEventListener("resize", relayout);
    addEventListener("load", relayout);
  }

  // ---------------------------------------------------------------- search: what MEGAN really answered for the demo library
  {
    const answers = {
      "a goal in extra time": [[21, "18 Jul, 23:05", "Boostball"], [10, "Backboard double touch", "Boostball"], [29, "28 Nov, 22:01", "Boostball"], [28, "28 Nov, 21:26", "Boostball"], [18, "4 Apr, 20:09", "Boostball"], [80, "Sam’s pass, my goal", "Boostball"]],
      "a house at night": [[79, "Roof done before dark", "Blockhaven"], [14, "18 Oct, 19:48", "Blockhaven"], [76, "24 Nov, 21:52", "Red Quarter"], [72, "26 Oct, 22:09", "Red Quarter"], [82, "Through the smoke", "Red Quarter"], [13, "5 Sept, 19:27", "Blockhaven"]],
      "driving in the rain": [[54, "24 Oct, 20:31", "Midnight Ring"], [32, "Clean through the last corner", "Midnight Ring"], [51, "2 May, 22:16", "Midnight Ring"], [57, "3 Dec, 21:14", "Midnight Ring"], [53, "21 Aug, 23:33", "Midnight Ring"], [61, "Overtake in the rain", "Midnight Ring"]],
      "a knight fighting a giant": [[7, "4 Oct, 20:14", "Ashen Vow"], [3, "21 Mar, 22:55", "Ashen Vow"], [59, "No flasks left", "Ashen Vow"], [8, "14 Nov, 22:38", "Ashen Vow"], [4, "6 Jun, 22:40", "Ashen Vow"], [9, "5 Dec, 22:59", "Ashen Vow"]],
      "gliding onto an island": [[48, "Last one standing", "Last Isle"], [36, "Fireworks and a win", "Last Isle"], [41, "Landed right on the chest", "Last Isle"], [43, "18 Apr, 21:42", "Last Isle"], [47, "11 Dec, 22:17", "Last Isle"], [34, "Eight KOs, no idea how", "Last Isle"]],
    };
    const colour = { "Boostball": "#5aa9ff", "Red Quarter": "#ff5c6c", "Blockhaven": "#6fbf5a", "Ashen Vow": "#4fc7b5", "Midnight Ring": "#f07fc0", "Last Isle": "#f0a848" };
    const chips = $$(".ask .chip"), asked = $(".asked output"), found = $(".found"), items = $$("li", found);
    items.forEach((li, i) => li.style.setProperty("--n", i));
    let run = 0;
    const wait = (ms) => new Promise((r) => setTimeout(r, live ? ms : 0));
    async function ask(q) {
      const me = ++run;
      for (const c of chips) c.setAttribute("aria-pressed", c.textContent === q);
      found.classList.add("swap");
      const ready = Promise.all(answers[q].map(([id]) => { const i = new Image(); i.src = `media/clips/${id}.webp`; return i.decode().catch(() => {}); }));
      if (live) for (let n = 1; n <= q.length; n++) { asked.textContent = q.slice(0, n); await wait(17); if (me !== run) return; }
      asked.textContent = q;
      await Promise.all([ready, wait(140)]);
      if (me !== run) return;
      answers[q].forEach(([id, name, game], i) => { const li = items[i]; $("img", li).src = `media/clips/${id}.webp`; $("b", li).textContent = name; $("span", li).textContent = game; li.style.setProperty("--c", colour[game]); });
      found.classList.remove("swap");
    }
    for (const c of chips) c.addEventListener("click", () => void ask(c.textContent));
  }

  // ---------------------------------------------------------------- the player
  {
    const section = $(".watch"), box = $(".player"), video = $("video", box), seek = $(".seek", box), strip = $(".film-strip", box), keep = $(".keep", box), kept = $(".kept", box), time = $(".time", box), discord = $(".discord", box), speed = $(".speed", box), trimBtn = $('.controls [data-do="trim"]');
    const FPS = 30, SPEEDS = [1, 2, 0.1, 0.25, 0.5];
    let length = 9.6, trim = null, seen = false;
    const clock = (s) => `0:0${Math.max(0, s).toFixed(1)}`;
    const show = () => {
      const t = video.currentTime, v = `${(t / length) * 100}%`;
      seek.value = t; seek.style.setProperty("--v", v); strip.style.setProperty("--v", v);
      time.firstElementChild.textContent = clock(t);
    };
    const go = (t) => { video.currentTime = clamp(t, 0, length - 0.02); show(); };
    const play = (on = video.paused) => { discord.hidden = true; if (on) { if (trim && (video.currentTime < trim.a || video.currentTime >= trim.b - 0.05)) go(trim.a); void video.play().catch(() => {}); } else video.pause(); };
    const setTrim = (r) => {
      trim = r;
      box.classList.toggle("trimming", !!r); trimBtn.setAttribute("aria-pressed", !!r);
      if (!r) { kept.textContent = ""; return; }
      keep.style.setProperty("--a", `${(r.a / length) * 100}%`); keep.style.setProperty("--b", `${(r.b / length) * 100}%`);
      kept.textContent = `Keeps ${(r.b - r.a).toFixed(1)} seconds, from ${clock(r.a)} to ${clock(r.b)}`;
    };
    const pace = (r) => { video.playbackRate = r; speed.textContent = `${r}×`; speed.setAttribute("aria-label", `Speed, now ${r} times normal`); };
    const step = (n) => { video.pause(); go(video.currentTime + n / FPS); };
    const post = (on = discord.hidden) => { discord.hidden = !on; if (on) video.pause(); };
    const does = {
      play: () => play(), back: () => step(-1), next: () => step(1), trim: () => { discord.hidden = true; if (trim) setTrim(null); else { setTrim({ a: 3.2, b: 7.4 }); go(3.2); play(true); } },
      discord: () => post(), speed: () => pace(SPEEDS[(SPEEDS.indexOf(video.playbackRate) + 1) % SPEEDS.length]), slow: () => { pace(video.playbackRate === 0.1 ? 1 : 0.1); play(true); },
    };
    for (const b of $$("[data-do]", section)) b.addEventListener("click", () => does[b.dataset.do]());
    $(".screen", box).addEventListener("click", () => play());
    $(".discord-shut", box).addEventListener("click", () => post(false));
    seek.addEventListener("input", () => { discord.hidden = true; go(+seek.value); });
    video.addEventListener("loadedmetadata", () => { length = video.duration; seek.max = length; time.lastChild.textContent = ` / ${clock(length)}`; });
    for (const [e, on] of [["play", true], ["pause", false]]) video.addEventListener(e, () => box.classList.toggle("playing", on));
    video.addEventListener("seeked", show);

    // The strip: press anywhere to go there, or drag an end of the part being kept.
    let hold = null;
    const at = (e) => { const r = strip.getBoundingClientRect(); return clamp((e.clientX - r.left) / r.width) * length; };
    const drag = (e) => {
      const t = at(e);
      if (hold === "a") setTrim({ a: Math.min(t, trim.b - 0.5), b: trim.b }); else if (hold === "b") setTrim({ a: trim.a, b: Math.max(t, trim.a + 0.5) });
      go(hold === "a" ? trim.a : hold === "b" ? trim.b - 0.04 : t);
    };
    strip.addEventListener("pointerdown", (e) => { discord.hidden = true; hold = e.target.dataset.edge ?? "head"; strip.setPointerCapture(e.pointerId); video.pause(); drag(e); });
    strip.addEventListener("pointermove", (e) => { if (hold) drag(e); });
    for (const e of ["pointerup", "pointercancel"]) strip.addEventListener(e, () => { if (hold && hold !== "head") { go(trim.a); play(true); } hold = null; });
    for (const g of $$(".grip", keep)) g.addEventListener("keydown", (e) => {
      const d = e.key === "ArrowLeft" ? -0.1 : e.key === "ArrowRight" ? 0.1 : 0;
      if (!d) return;
      e.preventDefault(); e.stopPropagation(); video.pause();
      if (g.dataset.edge === "a") { setTrim({ a: clamp(trim.a + d, 0, trim.b - 0.5), b: trim.b }); go(trim.a); } else { setTrim({ a: trim.a, b: clamp(trim.b + d, trim.a + 0.5, length) }); go(trim.b - 0.04); }
    });

    // MEGAN's keys. Space and the arrows also scroll the page, so those only work once the player has been clicked.
    addEventListener("keydown", (e) => {
      if (!seen || e.ctrlKey || e.altKey || e.metaKey || e.target.closest?.("input:not(.seek), textarea, details")) return;
      const mine = box.contains(document.activeElement), k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const run = { ",": does.back, ".": does.next, t: does.trim, d: does.discord, Escape: () => (discord.hidden ? setTrim(null) : post(false)) }[k]
        ?? (mine && document.activeElement !== seek ? { " ": document.activeElement === box ? does.play : null, k: does.play, ArrowLeft: () => go(video.currentTime - 1), ArrowRight: () => go(video.currentTime + 1), Home: () => go(0) }[k] : null);
      if (run) { e.preventDefault(); run(); }
    });

    // The room takes the picture's colours, as it does in the app: a tiny copy of it, blurred across the whole section.
    const g = $(".glow").getContext("2d"), copy = (from, a) => { g.globalAlpha = a; g.drawImage(from, -4, -2.25, 56, 31.5); }, paint = (a) => { if (video.readyState > 1) copy(video, a); };
    g.filter = "blur(3.5px) saturate(1.5)";
    const still = new Image();
    still.onload = () => { if (video.readyState < 2) copy(still, 1); };
    still.src = "media/overtime.webp";
    video.addEventListener("seeked", () => paint(1));
    let last = 0;
    (function frame(now) {
      if (seen) {
        if (!video.paused) { if (trim && video.currentTime >= trim.b) go(trim.a); show(); }
        if (now - last > 110 && !video.paused) { paint(0.3); last = now; }
      }
      requestAnimationFrame(frame);
    })(0);
    inView(section, (on) => { seen = on; if (on) video.preload = "auto"; }, "10% 0px");
    playSeen(video, () => discord.hidden);
  }

  // ---------------------------------------------------------------- kills
  {
    const demo = $(".kill-demo"), marks = $$(".kill-bar button", demo), now = $(".kill-now", demo), key = $(".kill-key", demo);
    let at = -1, seen = false;
    const to = (i) => { at = (i + marks.length) % marks.length; const m = marks[at], t = +m.dataset.at; marks.forEach((x) => x.classList.toggle("on", x === m)); $(".kill-bar", demo).style.setProperty("--v", `${(t / 30) * 100}%`); now.textContent = `Kill ${at + 1} of ${marks.length}, at 0:${String(Math.floor(t)).padStart(2, "0")}`; };
    marks.forEach((m, i) => m.addEventListener("click", () => to(i)));
    key.addEventListener("click", () => to(at + 1));
    inView(demo, (on) => { seen = on; }, "0px");
    addEventListener("keydown", (e) => { if (seen && !e.ctrlKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === "h" && !e.target.closest?.("input")) { key.classList.add("down"); setTimeout(() => key.classList.remove("down"), 150); to(at + (e.shiftKey ? -1 : 1)); } });
  }

  // ---------------------------------------------------------------- showdown
  {
    const clips = [["goal", "Backboard double touch", "Boostball"], ["knight", "Beat it with the starter sword", "Ashen Vow"], ["rain", "Overtake in the rain", "Midnight Ring"], ["clutch", "1v4 to save the round", "Red Quarter"], ["landing", "Landed right on the chest", "Last Isle"], ["house", "Roof done before dark", "Blockhaven"], ["frost", "No flasks left", "Ashen Vow"], ["smoke", "Through the smoke", "Red Quarter"]];
    const sides = $$(".side"), places = $$(".top3 li"), names = places.map((p) => p.textContent), undo = $('[data-duel="undo"]'), section = $(".duel");
    let picks = [], pair = [0, 1], met = new Map(), busy = false, seen = false;
    const id = (a, b) => (a < b ? `${a}-${b}` : `${b}-${a}`);
    /** How good each clip is from every pick at once (a Bradley-Terry model, like the app's), so beating a good clip counts for more. */
    const strengths = () => {
      let s = clips.map(() => 1);
      for (let n = 0; n < 40; n++) s = s.map((v, i) => { const mine = picks.filter((p) => p.includes(i)); return (0.5 + mine.filter((p) => p[0] === i).length) / (1 / (v + 1) + mine.reduce((a, [w, l]) => a + 1 / (v + s[w === i ? l : w]), 0)); });
      return s;
    };
    const next = () => {
      const s = strengths();
      let best = null;
      for (let a = 0; a < clips.length; a++) for (let b = a + 1; b < clips.length; b++) {
        if (pair.includes(a) && pair.includes(b)) continue;
        const score = (met.get(id(a, b)) ?? 0) * 5 + picks.filter((p) => p.includes(a) || p.includes(b)).length * 0.6 + Math.abs(Math.log(s[a] / s[b])) + (pair.includes(a) || pair.includes(b) ? 0.9 : 0) + Math.random() * 0.4;
        if (!best || score < best[0]) best = [score, a, b];
      }
      return Math.random() < 0.5 ? [best[1], best[2]] : [best[2], best[1]];
    };
    const put = () => {
      pair.forEach((c, i) => {
        const [file, name, game] = clips[c], v = $("video", sides[i]);
        v.poster = `media/showdown/${file}.webp`; sides[i].style.backgroundImage = `url("${v.poster}")`; $("b", sides[i]).textContent = name; $("small", sides[i]).textContent = game;
        sides[i].setAttribute("aria-label", `${name}, from ${game}. Choose this one.`);
        if (seen) { v.src = `media/showdown/${file}.mp4`; if (live) v.play().catch(() => {}); }
      });
      const s = strengths(), top = clips.map((_, i) => i).filter((i) => picks.some((p) => p.includes(i))).sort((a, b) => s[b] - s[a]);
      places.forEach((p, i) => {
        p.replaceChildren();
        if (top[i] == null) { p.textContent = names[i]; return; }
        const img = new Image(); img.src = `media/showdown/${clips[top[i]][0]}.webp`; img.alt = "";
        p.append(img, clips[top[i]][1]);
      });
      undo.disabled = !picks.length;
    };
    const choose = (i) => {
      if (busy) return;
      busy = true;
      picks.push([pair[i], pair[1 - i]]); met.set(id(...pair), (met.get(id(...pair)) ?? 0) + 1);
      sides[i].classList.add("won"); sides[1 - i].classList.add("lost");
      setTimeout(() => { pair = next(); put(); sides.forEach((s) => s.classList.remove("won", "lost")); busy = false; }, live ? 520 : 0);
    };
    sides.forEach((s, i) => s.addEventListener("click", () => choose(i)));
    $('[data-duel="skip"]').addEventListener("click", () => { met.set(id(...pair), (met.get(id(...pair)) ?? 0) + 1); pair = next(); put(); });
    undo.addEventListener("click", () => { const [w, l] = picks.pop(); met.set(id(w, l), 0); pair = [w, l]; put(); });
    put();
    inView($(".ring"), (on) => { const first = on && !seen; seen = on; if (first) put(); if (!on) sides.forEach((s) => $("video", s).pause()); }, "15% 0px");
  }

  // ---------------------------------------------------------------- recap: the window scrolls through the page as you go past
  {
    const win = $(".recap-win"), pics = $$("img", win), tabs = $$("[data-recap]");
    const draw = (p) => { const tall = pics.find((i) => !i.hidden), room = Math.max(0, tall.offsetHeight * (tall.dataset.end ?? 1) - win.clientHeight); for (const i of pics) i.style.transform = `translateY(${px(-room * inOut(p))}px)`; };
    const s = live && scene(win, () => { const r = win.getBoundingClientRect(); return part(-r.top, -innerHeight * 0.42, r.height * 0.52); }, draw);
    tabs.forEach((t, n) => t.addEventListener("click", () => { tabs.forEach((x) => x.setAttribute("aria-pressed", x === t)); pics.forEach((i, m) => { i.hidden = m !== n; }); if (s) s.again(); }));
    if (s) addEventListener("resize", s.again);
  }

  // ---------------------------------------------------------------- Megan: the photo that's open gives the section its colour, as it does in the app
  {
    const section = $(".her"), row = $(".peeps"), peeps = $$("button", row), says = $(".her-says span");
    let h = +peeps[1].dataset.hue, open = 1, chosen = false;
    const show = (i) => {
      if (i === open) return;
      open = i;
      // The short way round the colour wheel.
      h += ((((+peeps[i].dataset.hue - h) % 360) + 540) % 360) - 180;
      section.style.setProperty("--h", h);
      peeps.forEach((b, n) => b.setAttribute("aria-pressed", n === i));
      says.textContent = peeps[i].dataset.says;
    };
    peeps.forEach((b, i) => b.addEventListener("click", () => { chosen = true; show(i); }));
    // They take turns as you go past, until you choose one: the middle one while it's in front of you.
    if (live) {
      let near = false;
      const turn = () => { if (!near || chosen) return; const r = row.getBoundingClientRect(), y = (r.top + r.height / 2) / innerHeight; show(y > 0.8 ? 0 : y > 0.24 ? 1 : 2); };
      inView(row, (on) => { near = on; turn(); }, "70% 0px");
      addEventListener("scroll", turn, { passive: true });
    }
  }

  // ---------------------------------------------------------------- make it yours
  {
    const swatches = $$("[data-scheme]"), pic = $(".yours-win img"), name = $("#app-name");
    let h = 14, first = true;
    const wear = (b) => {
      // The short way round the colour wheel.
      const to = +b.dataset.h; h += ((((to - h) % 360) + 540) % 360) - 180;
      html.style.setProperty("--h", h); html.style.setProperty("--k", b.dataset.k);
      for (const x of swatches) x.setAttribute("aria-pressed", x === b);
      const src = `media/theme-${b.dataset.scheme}.webp`, i = new Image();
      i.src = src; i.decode().catch(() => {}).then(() => { if (b.getAttribute("aria-pressed") === "true") pic.src = src; });
    };
    for (const b of swatches) b.addEventListener("click", () => wear(b));
    inView($(".yours"), (on) => { if (on && first) { first = false; for (const b of swatches) new Image().src = `media/theme-${b.dataset.scheme}.webp`; } }, "20% 0px");
    const call = () => { const text = name.value.replace(/\s+/g, " ").trim() || "MEGAN"; for (const e of $$("[data-name]")) e.textContent = text; };
    name.addEventListener("input", call);
    name.addEventListener("keydown", (e) => { if (e.key === "Enter") name.blur(); });
    name.addEventListener("blur", () => { if (!name.value.trim()) name.value = "MEGAN"; });
    call();
  }

  // ---------------------------------------------------------------- the last two eyes: one shuts, one watches you
  {
    const box = $(".sleepy"), lid = $(".lids", box), shut = (open) => { lid.style.clipPath = lids(box.clientWidth, box.clientHeight, open); };
    if (live) { const s = scene(box, () => { const r = box.getBoundingClientRect(); return part(innerHeight - r.top, r.height * 0.7, innerHeight * 0.74); }, (p) => shut(1 - inOut(p))); addEventListener("resize", s.again); } else shut(0);
    const end = $(".end-eye"), iris = $(".iris", end), slit = $(".end-slit", end);
    let x = 0, y = 0, on = false;
    const follow = () => { if (!on) return; x += (look.x - x) * 0.09; y += (look.y - y) * 0.09; iris.style.transform = `translate(${px(x * 14)}px, ${px(y * 12)}px)`; slit.style.transform = `translate(${px(x * 34)}px, ${px(y * 24)}px)`; requestAnimationFrame(follow); };
    if (live) inView(end, (seen) => { const was = on; on = seen; if (on && !was) follow(); }, "0px");
  }
})();
