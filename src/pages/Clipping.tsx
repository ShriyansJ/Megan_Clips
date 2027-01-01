import { open } from "@tauri-apps/plugin-dialog";
import { AppWindow, Gamepad2, Monitor, Plus, RotateCcw, Scissors, Square, TriangleAlert, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { call, type Aspect, type Bind, type ClipChoices, type ClippingInfo, type ClipSettings, type ClipStatus, type Mic } from "../lib/api";
import { bytes, clipLength as length, clock } from "../lib/format";
import { act, go, saveClipSettings as save, useStore } from "../lib/store";
import { Bar, Empty, MenuItem, PageHead, Popover, Select, Switch } from "../ui/bits";
import { Name } from "../ui/Brand";
import { ClipPage } from "./Clips";
import { FfmpegButton, useFfmpegSetup } from "../ui/Ffmpeg";
import { Group, Line, StartWithWindows } from "./Settings";

/** Any length in between can be typed in. The same limits as the recorder. */
const MIN_SECONDS = 5, MAX_SECONDS = 600;
/** How far back a clip saved by voice goes. */
const VOICE_SECONDS = 30;
/** "45s", "1m 30s", "2m": short enough to edit. */
const short = (s: number) => { const m = Math.floor(s / 60), r = s % 60; return m ? (r ? `${m}m ${r}s` : `${m}m`) : `${r}s`; };
/** Reads "90", "90s", "1:30", "1m 30s", "1.5 min" or "2 minutes" as seconds. */
export function parseLength(text: string): number | null {
  const t = text.trim().toLowerCase().replace(/\s+/g, " "), sec = "(?:s|secs?|seconds?)", min = "(?:m|mins?|minutes?)";
  let m: RegExpMatchArray | null;
  if ((m = t.match(/^(\d+):([0-5]?\d)$/))) return +m[1] * 60 + +m[2];
  if ((m = t.match(new RegExp(`^(\\d+(?:\\.\\d+)?) ?${sec}?$`)))) return Math.round(+m[1]);
  if ((m = t.match(new RegExp(`^(\\d+(?:\\.\\d+)?) ?${min}$`)))) return Math.round(+m[1] * 60);
  if ((m = t.match(new RegExp(`^(\\d+) ?${min},? ?(\\d+) ?${sec}?$`)))) return +m[1] * 60 + +m[2];
  return null;
}
const exeName = (path: string) => path.split("\\").at(-1)!.replace(/\.exe$/i, "");
/** The four hotkeys MEGAN starts with. Alt+F10 is skipped because NVIDIA's overlay uses it. */
const DEFAULT_BINDS: Bind[] = [{ keys: "Alt+F8", seconds: 15 }, { keys: "Alt+F9", seconds: 30 }, { keys: "Alt+F11", seconds: 60 }, { keys: "Alt+F12", seconds: 120 }];
const DEFAULT_RECORD_KEYS = "Alt+F7";
const MAX_BINDS = 4;

export const clippedName = (s: ClipStatus | null) => (s?.name && !s.exe ? "your screen" : s?.name ?? "it");
export const longest = (c: ClipSettings) => Math.max(...c.binds.map((b) => b.seconds), c.voice ? VOICE_SECONDS : 0);
/** Each length once, shortest first, with the hotkey that saves it. */
const lengths = (c: ClipSettings) => [...new Map([...c.binds].sort((a, b) => a.seconds - b.seconds).map((b) => [b.seconds, b])).values()];

/** The same sum the recorder uses, so the estimate is the real ceiling. */
const perSecond = (c: ClipSettings, w: number, h: number, mbps = c.quality) => (mbps * 1e6 * ((w * h * c.fps) / (1920 * 1080 * 60)) ** 0.75) / 8;
const size = (c: ClipSettings, s: ClipStatus | null) => (s?.width ? [s.width, s.height] : c.height ? [Math.round((c.height * 16) / 9), c.height] : [1920, 1080]);
/** What the longest hotkey keeps waiting in the cache: the picture, plus 48 kHz stereo for the sound and the microphone. */
const kept = (c: ClipSettings, s: ClipStatus | null) => { const [w, h] = size(c, s); return (perSecond(c, w, h) + (c.sound !== "none" ? 192_000 : 0) + (c.mic ? 192_000 : 0)) * longest(c); };

const KEYS: Record<string, string> = { Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Backslash: "\\" };
export const hotkeyLabel = (keys: string) => keys.split("+").map((k) => KEYS[k] ?? k.replace(/^(Key|Digit|Arrow)/, "").replace(/^Numpad/, "Num ")).join(" + ");

/** How long the recording going on has run, ticking every second; null when nothing is being recorded. */
export function useRecordingTime() {
  const since = useStore((s) => s.clipping?.recordingSince ?? null);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (since == null) return;
    setNow(Date.now());
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [since]);
  return since == null ? null : Math.max(0, (now - since) / 1000);
}

/** The red dot of a recording. */
export const RecDot = ({ className = "" }: { className?: string }) => <span aria-hidden className={`size-2.5 shrink-0 rounded-full bg-rec ${className}`} />;

/** Polled once a second while a Clipping page is open. */
function useClippingInfo() {
  const [info, setInfo] = useState<ClippingInfo | null>(null);
  const load = () => void call<ClippingInfo>("clipping_info").then(setInfo).catch(console.error);
  // Not while the window is minimised or hidden behind a game.
  useEffect(() => { load(); const t = setInterval(() => { if (!document.hidden) load(); }, 1000); return () => clearInterval(t); }, []);
  return [info, load] as const;
}

// ---------------------------------------------------------------- the recorder

/** What is being recorded right now, refreshed about once a second while you look at it. */
function Preview({ live }: { live: boolean }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    if (!live) { setSrc(null); return; }
    let url: string | null = null, gone = false;
    const load = async () => {
      if (document.hidden) return; // each picture is copied off the graphics card, so only when someone can see it
      const data = await call<ArrayBuffer>("clipping_preview").catch(() => null);
      if (gone || !data?.byteLength) return;
      const next = URL.createObjectURL(new Blob([data], { type: "image/jpeg" }));
      setSrc(next);
      if (url) URL.revokeObjectURL(url);
      url = next;
    };
    void load();
    const t = setInterval(() => void load(), 800);
    return () => { gone = true; clearInterval(t); if (url) URL.revokeObjectURL(url); };
  }, [live]);
  return src ? <img src={src} alt="What is being clipped now" className="size-full object-contain" /> : null;
}

function Now({ info }: { info: ClippingInfo | null }) {
  const clip = useStore((s) => s.info!.settings.clip), ffmpeg = useStore((s) => s.info!.ffmpeg), gettingFfmpeg = useFfmpegSetup()?.working, status = useStore((s) => s.clipping);
  const state = status?.state ?? "off", live = state === "clipping", most = longest(clip), recording = useRecordingTime(), recorded = status?.recordingBytes ?? 0;
  const waiting = clip.mode === "app" ? `Waiting for ${status?.name ?? "your app"}` : clip.mode === "screen" ? "Waiting for a screen" : "Waiting for a game";
  const title = recording != null ? `Recording ${clippedName(status)}` : { off: "Clipping is off", waiting, starting: `Starting on ${clippedName(status)}`, clipping: `Clipping ${clippedName(status)}`, problem: `Can't clip ${clippedName(status)}` }[state];
  const stopKeys = clip.recordKeys ? ` or press ${hotkeyLabel(clip.recordKeys)}` : "";
  const text: ReactNode = {
    off: <>Turn it on and <Name /> keeps the last {length(most)} ready. When something good happens, press one of your hotkeys and the clip goes straight into your library.</>,
    waiting: clip.mode === "app" && !clip.app ? "Choose an app below." : "It starts by itself as soon as it's open, and uses nothing until then.",
    starting: "This takes a second.",
    clipping: <span className="num">{status?.width} × {status?.height} at {clip.fps} fps. {info && info.held > 0 && <>{length(Math.min(Math.round(info.held), most))} of {length(most)} ready{info.disk >= info.bytes ? <>, {bytes(info.disk)} of it waiting on disk</> : <>, using {bytes(info.bytes)} of memory</>}.</>}</span>,
    problem: status?.message ?? "Trying again in a few seconds.",
  }[state];
  const recText = <>Everything from when you started is kept until you stop{stopKeys}. Then it's saved in Recordings{clip.compress ? ", and made smaller when you aren't playing" : ""}. Your hotkeys still save clips while it records. Changing Clip Settings stops it and saves what's there.</>;
  return (
    <section className="grid items-center gap-x-9 gap-y-5 pb-9 min-[1080px]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
      <div className="clip-media clip-edge grid place-items-center !bg-black/35">
        {!live && <Scissors size={44} strokeWidth={1.2} className="col-start-1 row-start-1 text-faint" />}
        <div className="absolute inset-0"><Preview live={live} /></div>
      </div>
      <div className="min-w-0">
        <p className="flex items-start gap-3 font-display text-[22px] leading-[1.3] font-medium tracking-[-0.02em]">
          {recording != null ? <RecDot className="mt-[9px] animate-pulse shadow-[0_0_12px_2px_color-mix(in_srgb,var(--color-rec)_60%,transparent)]" />
            : live && <span aria-hidden className="mt-[9px] size-2.5 shrink-0 animate-pulse rounded-full bg-accent-2 shadow-[0_0_12px_2px_color-mix(in_srgb,var(--color-accent-2)_60%,transparent)]" />}
          <span className="line-clamp-2 min-w-0">{title}</span>
        </p>
        <p className={`mt-2 max-w-[52ch] ${state === "problem" ? "text-warn" : "text-muted"}`}>{recording != null ? recText : text}</p>
        {live && status?.black && <p className="mt-2 flex items-start gap-2 text-warn"><TriangleAlert size={14} className="mt-[3px] shrink-0" />The picture has been completely black for a while. If {clippedName(status)} is in fullscreen, Windows may be hiding it: switch to borderless in its video settings, or untick Disable fullscreen optimisations in its .exe's Properties, under Compatibility.</p>}
        {[status?.soundTrouble, status?.micTrouble].filter(Boolean).map((t) => <p key={t} className="mt-2 flex items-center gap-2 text-warn"><TriangleAlert size={14} className="shrink-0" />{t}.{t!.startsWith("Your chosen") ? "" : " Trying again."}</p>)}
        {!ffmpeg && <p className="mt-2 flex items-center gap-2 text-warn"><TriangleAlert size={14} className="shrink-0" />{gettingFfmpeg ? "Clips can be saved in a minute, once FFmpeg has finished downloading." : "Clips can't be saved without FFmpeg."} <FfmpegButton /></p>}
        {clip.on ? <>
          <p className="mt-5 mb-2 text-faint">Save the last</p>
          <div className="flex flex-wrap gap-2">
            {lengths(clip).map((b) => (
              <button key={b.seconds} className="btn btn-primary !h-10 !px-4" disabled={!live} title={b.keys ? `Or press ${hotkeyLabel(b.keys)}` : undefined} onClick={() => void act("save_clip", { seconds: b.seconds })}>
                <Scissors size={15} />{length(b.seconds)}
              </button>
            ))}
            <button className="btn !h-10" onClick={() => void save({ on: false })} title={recording != null ? "Stops the recording and saves it" : undefined}>Turn off</button>
          </div>
          <p className="mt-5 mb-2 text-faint">Or record until you stop</p>
          <div className="flex flex-wrap items-center gap-3">
            {recording == null
              ? <button className="btn !h-10 !px-4" disabled={!live} title={clip.recordKeys ? `Or press ${hotkeyLabel(clip.recordKeys)}` : undefined} onClick={() => void act("toggle_recording")}><RecDot />Start recording</button>
              : <>
                <button className="btn btn-primary !h-10 !px-4" title={clip.recordKeys ? `Or press ${hotkeyLabel(clip.recordKeys)}` : undefined} onClick={() => void act("toggle_recording")}><Square size={13} fill="currentColor" />Stop and save</button>
                <span className="num font-display text-lg tabular-nums" aria-label="Recording time">{clock(recording)}</span>
                {recorded > 0 && <span className="num text-muted" aria-label="Recording size">{bytes(recorded)} so far</span>}
              </>}
          </div>
        </> : <div className="mt-5"><button className="btn btn-primary !h-10 !px-5" onClick={() => void save({ on: true })}><Scissors size={16} />Turn on clipping</button></div>}
      </div>
    </section>
  );
}

/** Your hotkeys at a glance, with a way to change them. */
function KeyStrip({ clip, status }: { clip: ClipSettings; status: ClipStatus | null }) {
  return (
    <Group title="Hotkeys">
      <ul className="grid grid-cols-2 gap-2 min-[1180px]:grid-cols-5">
        {[...clip.binds.map((b) => ({ keys: b.keys, does: `Saves ${length(b.seconds)}` })), { keys: clip.recordKeys, does: "Starts and stops recording" }].map((b, i) => (
          <li key={i} className="rounded-xl border border-line bg-white/[0.03] px-3.5 py-3">
            <p className={`font-medium ${b.keys ? "" : "text-faint"}`}>{b.keys ? hotkeyLabel(b.keys) : "No keys"}</p>
            <p className="text-muted">{status?.hotkeyTrouble?.[i] ? <span className="text-warn">Keys in use elsewhere</span> : b.does}</p>
          </li>
        ))}
      </ul>
      <button className="btn mt-3" onClick={() => go({ page: "clip-keys" })}>Change hotkeys</button>
    </Group>
  );
}

const MODES = [
  { mode: "game", icon: Gamepad2, title: "Games", text: "Finds the game you're playing by itself" },
  { mode: "app", icon: AppWindow, title: "One app", text: "Only the app you choose" },
  { mode: "screen", icon: Monitor, title: "A whole screen", text: "Everything on it, including messages" },
] as const;

const Choice = ({ on, onPick, title, text }: { on: boolean; onPick: () => void; title: string; text?: string }) => (
  <button role="radio" aria-checked={on} onClick={onPick} className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left hover:bg-white/5 ${on ? "bg-accent-soft" : ""}`}>
    <span className={`grid size-4 shrink-0 place-items-center rounded-full border ${on ? "border-accent" : "border-line-2"}`}>{on && <span className="size-2 rounded-full bg-accent" />}</span>
    <span className="min-w-0 flex-1 truncate font-medium">{title}</span>{text && <span className="shrink-0 text-faint">{text}</span>}
  </button>
);

function Games({ clip, choices }: { clip: ClipSettings; choices: ClipChoices }) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const games = choices.apps.filter((a) => a.game), others = choices.apps.filter((a) => !a.game);
  const without = (l: string[], exe: string) => l.filter((x) => x.toLowerCase() !== exe.toLowerCase());
  return (
    <>
      <p className="text-muted">Any game Windows recognises is picked up, whichever store it's from. If two are open, the one you're looking at is used.</p>
      {games.length > 0 && <ul className="mt-3 divide-y divide-line">{games.map((a) => (
        <li key={a.exe} className="flex items-center gap-3 py-2"><div className="min-w-0 flex-1"><p className="truncate font-medium">{a.title}</p><p className="truncate text-faint" title={a.exe}>{exeName(a.exe)}</p></div>
          <button className="btn btn-ghost" onClick={() => void save({ always: without(clip.always, a.exe), never: [...without(clip.never, a.exe), a.exe] })}>Not a game</button></li>
      ))}</ul>}
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button className="btn" aria-haspopup="menu" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setAt({ x: r.left, y: r.bottom + 6 }); }}><Plus size={15} />Add a game it missed</button>
        {clip.never.map((exe) => <button key={exe} className="btn btn-ghost" title={`${exe}\nClick to clip it again`} onClick={() => void save({ never: without(clip.never, exe) })}>Ignoring {exeName(exe)}<X size={13} /></button>)}
      </div>
      {at && <Popover at={at} onClose={() => setAt(null)} className="w-80">
        {others.length === 0 && <p className="p-2.5 text-muted">Open the game first, then choose it here.</p>}
        {others.map((a) => <MenuItem key={a.exe} hint={exeName(a.exe)} onClick={() => { setAt(null); void save({ never: without(clip.never, a.exe), always: [...without(clip.always, a.exe), a.exe] }); }}>{a.title}</MenuItem>)}
      </Popover>}
    </>
  );
}

function Source({ clip }: { clip: ClipSettings }) {
  const [choices, setChoices] = useState<ClipChoices | null>(null);
  useEffect(() => {
    const load = () => void call<ClipChoices>("clipping_choices").then(setChoices).catch(console.error);
    load();
    const t = setInterval(() => { if (!document.hidden) load(); }, 2500);
    return () => clearInterval(t);
  }, [clip.always, clip.never]);
  const closed = clip.app && !choices?.apps.some((a) => a.exe.toLowerCase() === clip.app!.toLowerCase());
  return (
    <Group title="What to clip">
      <div role="radiogroup" aria-label="What to clip" className="grid grid-cols-3 gap-2.5">
        {MODES.map(({ mode, icon: Icon, title, text }) => (
          <button key={mode} role="radio" aria-checked={clip.mode === mode} onClick={() => void save({ mode })}
            className={`flex flex-col items-start rounded-xl border p-3.5 text-left transition-colors ${clip.mode === mode ? "border-accent/50 bg-accent-soft" : "border-line bg-white/[0.03] hover:border-line-2 hover:bg-white/5"}`}>
            <Icon size={19} strokeWidth={1.7} className={clip.mode === mode ? "text-accent" : "text-muted"} /><p className="mt-2.5 font-medium">{title}</p><p className="text-muted">{text}</p>
          </button>
        ))}
      </div>
      {choices && <div className="mt-4">
        {clip.mode === "game" && <Games clip={clip} choices={choices} />}
        {clip.mode === "app" && <div role="radiogroup" aria-label="App" className="max-h-72 overflow-y-auto">
          {closed && <Choice on title={clip.appTitle ?? exeName(clip.app!)} text="Not open" onPick={() => {}} />}
          {choices.apps.map((a) => <Choice key={a.exe} on={clip.app?.toLowerCase() === a.exe.toLowerCase()} title={a.title} text={exeName(a.exe)} onPick={() => void save({ app: a.exe, appTitle: a.title })} />)}
          {choices.apps.length === 0 && !closed && <p className="text-muted">Open the app you want to clip and it appears here.</p>}
        </div>}
        {clip.mode === "screen" && <div role="radiogroup" aria-label="Screen">
          {choices.screens.map((m, i) => <Choice key={m.id} on={choices.screens.some((x) => x.id === clip.screen) ? clip.screen === m.id : m.primary} title={`Screen ${i + 1}${m.primary ? " (main)" : ""}`} text={`${m.width} × ${m.height}`} onPick={() => void save({ screen: m.id })} />)}
        </div>}
      </div>}
    </Group>
  );
}

export function Clipping() {
  const clip = useStore((s) => s.info?.settings.clip), status = useStore((s) => s.clipping);
  const [info] = useClippingInfo();
  if (!clip) return <Empty title="Clipping isn't available" />;
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Recorder" />
      <div className="max-w-[980px] px-7 pb-16">
        <Now info={info} />
        <div className="border-t border-line pt-7"><KeyStrip clip={clip} status={status} /></div>
        <Source clip={clip} />
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- hotkeys

/** Listens for a key combination. Refuses plain letters, which you'd lose for typing, and keys another hotkey already has:
 *  `taken` says what each of those does. */
function KeyButton({ value, taken, onPick, onHint }: { value: string; taken: Map<string, string>; onPick: (keys: string) => void; onHint: (hint: string | null) => void }) {
  const [listening, setListening] = useState(false);
  useEffect(() => {
    if (!listening) return;
    const key = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") { onHint(null); return setListening(false); }
      if (["Control", "Alt", "Shift", "Meta", "AltGraph"].includes(e.key)) return;
      const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
      if (!mods.length && /^(Key|Digit|Space|Enter|Tab|Backspace|Arrow)/.test(e.code)) return onHint("Add Ctrl, Alt or Shift, or use a function key.");
      const keys = [...mods, e.code].join("+");
      const job = taken.get(keys);
      if (job) return onHint(`${hotkeyLabel(keys)} already ${job}. Try other keys.`);
      setListening(false);
      onHint(null);
      onPick(keys);
    };
    const stop = () => setListening(false);
    addEventListener("keydown", key, true);
    addEventListener("blur", stop);
    return () => { removeEventListener("keydown", key, true); removeEventListener("blur", stop); };
  }, [listening, taken]);
  return (
    <button className={`btn min-w-36 justify-center ${value || listening ? "" : "text-faint"}`} aria-pressed={listening} onClick={() => { onHint(listening ? null : "Press the keys you want, or Esc to cancel."); setListening(!listening); }}>
      {listening ? "Press keys…" : value ? hotkeyLabel(value) : "Choose keys"}
    </button>
  );
}

/** Type any length; it's checked and tidied when you press Enter or click away. */
function LengthInput({ value, label, onChange, onHint }: { value: number; label: string; onChange: (s: number) => void; onHint: (hint: string | null) => void }) {
  const [text, setText] = useState(short(value)), cancelled = useRef(false);
  useEffect(() => setText(short(value)), [value]);
  const commit = () => {
    if (cancelled.current) { cancelled.current = false; setText(short(value)); return; }
    const s = parseLength(text);
    if (s === null) { onHint(`"${text.trim()}" isn't a length. Try 45, 1:30 or 2m.`); setText(short(value)); return; }
    const kept = Math.min(MAX_SECONDS, Math.max(MIN_SECONDS, s));
    onHint(kept !== s ? `Clips can be ${length(MIN_SECONDS)} to ${length(MAX_SECONDS)} long, so this is ${length(kept)}.` : null);
    setText(short(kept));
    if (kept !== value) onChange(kept);
  };
  return (
    <input aria-label={label} value={text} spellCheck={false} onChange={(e) => setText(e.target.value)} onBlur={commit} onFocus={(e) => e.currentTarget.select()}
      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { cancelled.current = true; e.currentTarget.blur(); } }}
      className="field num w-28 text-center" />
  );
}

/** What every hotkey but `except` (a clip hotkey's place, or -1 for the recording one) does, by its keys. */
const jobs = (c: ClipSettings, except: number) => new Map([
  ...c.binds.flatMap((b, j) => (j !== except && b.keys ? [[b.keys, `saves ${length(b.seconds)}`] as const] : [])),
  ...(except !== -1 && c.recordKeys ? [[c.recordKeys, "starts and stops recording"] as const] : []),
]);

function RecordRow({ clip, trouble }: { clip: ClipSettings; trouble: string | null }) {
  const [hint, setHint] = useState<string | null>(null);
  const taken = useMemo(() => jobs(clip, -1), [clip]);
  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <span className="grid size-7 shrink-0 place-items-center rounded-md bg-white/5"><RecDot /></span>
        <KeyButton value={clip.recordKeys} taken={taken} onPick={(recordKeys) => void save({ recordKeys })} onHint={setHint} />
        <span className="text-muted">starts a recording, and stops and saves it</span>
        {clip.recordKeys && <button className="btn btn-ghost btn-icon ml-auto" aria-label="Remove the keys for recording" title="Remove these keys" onClick={() => void save({ recordKeys: "" })}><X size={15} /></button>}
      </div>
      {(hint || trouble || !clip.recordKeys) && <p className={`mt-1.5 pl-10 ${trouble && !hint ? "text-warn" : "text-muted"}`}>{hint ?? trouble ?? "No keys, so recording can only be started from the Recorder page or the icon by the clock."}</p>}
    </div>
  );
}

function KeyRow({ clip, i, trouble }: { clip: ClipSettings; i: number; trouble: string | null }) {
  const [hint, setHint] = useState<string | null>(null);
  const bind = clip.binds[i];
  const taken = useMemo(() => jobs(clip, i), [clip, i]);
  const only = clip.binds.length === 1, remove = `Remove ${only ? "the keys for " : ""}hotkey ${i + 1}`;
  const change = (p: Partial<Bind>) => void save({ binds: clip.binds.map((b, j) => (j === i ? { ...b, ...p } : b)) });
  return (
    <li className="py-3.5 first:pt-0">
      <div className="flex flex-wrap items-center gap-3">
        <span className="num grid size-7 shrink-0 place-items-center rounded-md bg-white/5 text-muted">{i + 1}</span>
        <KeyButton value={bind.keys} taken={taken} onPick={(keys) => change({ keys })} onHint={setHint} />
        <span className="text-muted">saves the last</span>
        <LengthInput label={`Length for hotkey ${i + 1}`} value={bind.seconds} onChange={(seconds) => change({ seconds })} onHint={setHint} />
        {(bind.keys || !only) && (
          <button className="btn btn-ghost btn-icon ml-auto" aria-label={remove} title={only ? "Remove these keys" : "Remove this hotkey"}
            onClick={() => (only ? change({ keys: "" }) : void save({ binds: clip.binds.filter((_, j) => j !== i) }))}><X size={15} /></button>
        )}
      </div>
      {(hint || trouble || !bind.keys) && <p className={`mt-1.5 pl-10 ${trouble && !hint ? "text-warn" : "text-muted"}`}>{hint ?? trouble ?? "No keys, so this length can only be saved from the Recorder page or the icon by the clock."}</p>}
    </li>
  );
}

export function ClipKeys() {
  const clip = useStore((s) => s.info?.settings.clip), status = useStore((s) => s.clipping);
  if (!clip) return <Empty title="Clipping isn't available" />;
  // A new one starts at the first of the usual lengths you don't have.
  const add = () => void save({ binds: [...clip.binds, { keys: "", seconds: (DEFAULT_BINDS.find((d) => !clip.binds.some((b) => b.seconds === d.seconds)) ?? DEFAULT_BINDS[1]!).seconds }] });
  const usual = JSON.stringify(clip.binds) === JSON.stringify(DEFAULT_BINDS) && clip.recordKeys === DEFAULT_RECORD_KEYS;
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Hotkeys" sub="Up to four hotkeys, each saving a different length, and one for recording" />
      <div className="max-w-[980px] px-7 pb-16">
        <Group title="Your hotkeys">
          <ul className="divide-y divide-line">{clip.binds.map((_, i) => <KeyRow key={`${clip.binds.length}-${i}`} clip={clip} i={i} trouble={status?.hotkeyTrouble?.[i] ?? null} />)}</ul>
          {clip.binds.length < MAX_BINDS && <button className="btn mt-1" onClick={add}><Plus size={15} />Add a hotkey</button>}
          <p className="mt-4 text-muted">Type any length from {length(MIN_SECONDS)} to {length(MAX_SECONDS)}, like 45, 1:30 or 2m. The hotkeys work while you're in a game, even if you're holding Shift or Ctrl. {!clip.on && "They start working once clipping is on."}</p>
        </Group>
        <Group title="Recording">
          <RecordRow clip={clip} trouble={status?.hotkeyTrouble?.[clip.binds.length] ?? null} />
          <p className="mt-4 text-muted">A recording keeps everything from when you start it until you stop it, however long, and is saved with your clips. It also stops and saves by itself when the game closes or your disk is nearly full.</p>
        </Group>
        <Group title="Memory">
          <p className="text-muted">Every length comes from one recording, so <Name /> only keeps the longest, {length(longest(clip))}. It waits on disk in <Name />'s cache rather than in memory, taking up to {bytes(kept(clip, status))} while you play. A shorter longest length takes less.</p>
          {!usual && <button className="btn mt-4" onClick={() => void save({ binds: DEFAULT_BINDS, recordKeys: DEFAULT_RECORD_KEYS })}><RotateCcw size={15} />Go back to the usual hotkeys</button>}
        </Group>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- saved clips

const inside = (path: string, folder: string) => path.toLowerCase().startsWith(folder.toLowerCase().replace(/\\?$/, "\\"));

export function SavedClips() {
  const all = useStore((s) => s.clips);
  const [info] = useClippingInfo();
  const folder = info?.folder;
  const clips = useMemo(() => (folder ? all.filter((c) => !c.recording && inside(c.path, folder)) : []), [all, folder]);
  if (!info) return null;
  return <ClipPage title="Saved Clips" clips={clips} hideKind empty={
    <Empty title="No clips saved yet" action={<button className="btn" onClick={() => go({ page: "clipping" })}>Go to the recorder</button>}>Clips you save with your hotkeys appear here, newest first.</Empty>
  } />;
}

/** Every recording in the library: MEGAN's own, and anything else kept in a folder called Recordings. */
export function Recordings() {
  const all = useStore((s) => s.clips), keys = useStore((s) => s.info?.settings.clip.recordKeys);
  const clips = useMemo(() => all.filter((c) => c.recording), [all]);
  return <ClipPage title="Recordings" clips={clips} hideKind empty={
    <Empty title="No recordings yet" action={<button className="btn" onClick={() => go({ page: "clipping" })}>Go to the recorder</button>}>
      Start a recording on the Recorder page{keys ? <> or with {hotkeyLabel(keys)}</> : null}, and stop it when you're done. Recordings are kept here, apart from your clips, in a Recordings folder inside your clips folder.
    </Empty>
  } />;
}

// ---------------------------------------------------------------- settings

/** Which microphone to record. Checks again every few seconds, so one you plug in shows up. */
function MicPicker({ chosen }: { chosen: string | null }) {
  const [mics, setMics] = useState<Mic[] | null>(null);
  useEffect(() => {
    const load = () => void call<ClipChoices>("clipping_choices").then((c) => setMics(c.mics)).catch(console.error);
    load();
    const t = setInterval(() => { if (!document.hidden) load(); }, 4000);
    return () => clearInterval(t);
  }, []);
  if (!mics) return null;
  // Windows calls nearly every one "Microphone (…)"; the part in brackets is what tells them apart.
  const named = (m: Mic) => m.name.replace(/^Microphone \((.+)\)$/, "$1");
  const standard = mics.find((m) => m.default), missing = chosen != null && !mics.some((m) => m.id === chosen);
  const options = [
    { value: null as string | null, label: `Windows' default${standard ? ` (${named(standard)})` : ""}` },
    ...mics.map((m) => ({ value: m.id as string | null, label: named(m) })),
    ...(missing ? [{ value: chosen, label: "Not connected" }] : []),
  ];
  return (
    <Line label="Which microphone" hint={missing ? <span className="text-warn">The one you chose isn't connected, so Windows' default is used until it's back.</span> : "Windows' default follows whatever you set in Windows' sound settings."}>
      <Select label="Which microphone" value={chosen} options={options} onChange={(micDevice) => void save({ micDevice })} className="w-72" />
    </Line>
  );
}

/** Commits when you let go, so dragging doesn't save on every step. */
function MicVolume({ value }: { value: number }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  const commit = () => v !== value && void save({ micVolume: v });
  return (
    <Line label="Microphone volume" hint="Turn it up if your voice is quiet next to the game. Quieter microphones, like most dynamic ones, often need 150% to 250%.">
      <input type="range" aria-label="Microphone volume" className="range !w-40" min={0} max={400} step={10} value={v} style={{ "--v": `${v / 4}%` } as CSSProperties}
        onChange={(e) => setV(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
      <span className="num w-12 text-right">{v}%</span>
    </Line>
  );
}

/** Saying "Megan, clip that" saves the last 30 seconds, but only in the voice it learned. */
function VoiceClipping({ clip }: { clip: ClipSettings }) {
  const v = useStore((s) => s.clipping?.voice);
  const said = "“Megan, clip that”";
  const learn = () => void act("voice_learn");
  const state = clip.voice ? v?.state ?? "waiting" : "off";
  const status: Record<string, ReactNode> = {
    downloading: <><span>Getting what it needs to recognise your voice, once.</span><span className="mt-2 block w-64"><Bar label="Voice model download" value={v ? v.done / (v.total || 1) : 0} /></span><span className="num mt-1.5 block text-xs text-faint">{bytes(v?.done ?? 0)} of {bytes(v?.total ?? 0)}</span></>,
    learning: <>Say {said} out loud, the way you would in a game, so it learns your voice. <span className="num font-medium text-text">Heard {v?.heard ?? 0} of {v?.of ?? 3}.</span></>,
    unlearned: <>It needs to learn your voice first.</>,
    listening: <>Listening. Say {said} and the last {length(VOICE_SECONDS)} are saved, your words included.</>,
    waiting: clip.on ? <>It listens while a game or app is being clipped.</> : <>It listens once clipping is on and a game or app is being clipped.</>,
    problem: <span className="text-warn">{v?.message}</span>,
  };
  const trouble = v?.message && state !== "problem" ? <span className="mt-1 block text-warn">{v.message}</span> : null;
  return (
    <>
      <Line label="Clip with my voice" words="voice speech say speak megan hands-free talk"
        hint={<>Say {said} and the last {length(VOICE_SECONDS)} are saved, ending as you say it. Only your voice works: it learns how you sound first, and nothing you say leaves this PC.{!clip.mic && " Turn on My microphone to hear your words in the clip."}</>}>
        <Switch label="Clip with my voice" on={clip.voice} onChange={(voice) => void save({ voice })} />
      </Line>
      {clip.voice && (
        <Line label="Voice" hint={<>{status[state]}{trouble}</>} words="voice learn teach">
          {state === "problem" || state === "unlearned" ? <button className="btn" onClick={learn}>{state === "problem" ? "Try again" : "Learn my voice"}</button>
            : state === "listening" || state === "waiting" ? <button className="btn" onClick={learn}>Learn my voice again</button> : null}
        </Line>
      )}
    </>
  );
}

/** The shape of saved clips, in the order the menu lists them. */
const ASPECTS: Record<Aspect, { label: string; hint: string }> = {
  stretch: { label: "Stretch to fit 16:9", hint: "Every clip is 16:9. A game in another shape, like 4:3 or ultrawide, is stretched or squashed to fill it, with nothing cut off." },
  fit: { label: "Fit 16:9 with black bars", hint: "Every clip is 16:9. A game in another shape keeps its shape, with black bars at the sides or top and bottom." },
  game: { label: "Game aspect ratio", hint: "Clips are the shape the game runs in, so a 4:3 or ultrawide game gives a 4:3 or ultrawide clip." },
  crop: { label: "Crop to 16:9", hint: "Every clip is 16:9, filled by the middle of the picture. A game in another shape loses its edges: the top and bottom of 4:3, the sides of ultrawide." },
};

export function ClipSettingsPage() {
  const clip = useStore((s) => s.info?.settings.clip), status = useStore((s) => s.clipping);
  const [info, load] = useClippingInfo();
  if (!clip) return <Empty title="Clipping isn't available" />;
  const [w, h] = size(clip, status);
  const pickFolder = async () => { const folder = await open({ directory: true, title: "Choose where clips are saved", defaultPath: info?.folder }); if (folder) { await save({ folder }); load(); } };
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Clip Settings" />
      <div className="max-w-[980px] px-7 pb-16">
        <Group title="Video">
          <Line label="Compress saved clips" hint={clip.compress
            ? `Each clip is made smaller on your graphics card once you stop playing: about ${bytes(perSecond(clip, w, h, clip.compress) * 60)} a minute instead of ${bytes(perSecond(clip, w, h) * 60)}. You can watch it straight away, at full size until that's done.`
            : `Clips are kept exactly as recorded, about ${bytes(perSecond(clip, w, h) * 60)} a minute.`}>
            <Select label="Compress saved clips" value={clip.compress} options={[{ value: 0, label: "Off" }, { value: 10, label: "A little" }, { value: 6, label: "Standard" }, { value: 4, label: "A lot" }]} onChange={(compress) => void save({ compress })} className="w-36" />
          </Line>
          <Line label="Recording quality" hint={`How much detail is captured before compressing. Takes up to ${bytes(kept(clip, status))} of disk space for your longest hotkey while you play.`}><Select label="Recording quality" value={clip.quality} options={[{ value: 10, label: "Lower" }, { value: 20, label: "Standard" }, { value: 40, label: "High" }]} onChange={(quality) => void save({ quality })} className="w-36" /></Line>
          <Line label="Size" hint={clip.height ? "Clips are always this tall, even if the game runs at a lower resolution." : clip.aspect === "game" ? "Clips are the size the game runs at." : "Clips are as tall as the game runs at."}><Select label="Size" value={clip.height} options={[{ value: 0, label: "Same as the game" }, { value: 1440, label: "1440p" }, { value: 1080, label: "1080p" }, { value: 720, label: "720p" }]} onChange={(height) => void save({ height })} className="w-44" /></Line>
          <Line label="Aspect ratio" hint={ASPECTS[clip.aspect].hint} words="shape widescreen 16:9 4:3 ultrawide stretched black bars letterbox crop">
            <Select label="Aspect ratio" value={clip.aspect} options={(Object.keys(ASPECTS) as Aspect[]).map((value) => ({ value, label: ASPECTS[value].label }))} onChange={(aspect) => void save({ aspect })} className="w-52" />
          </Line>
          <Line label="Frame rate"><Select label="Frame rate" value={clip.fps} options={[30, 60, 120].map((value) => ({ value, label: `${value} fps` }))} onChange={(fps) => void save({ fps })} className="w-24" /></Line>
          <Line label="Save to" hint={<span className="selectable break-all">{info?.folder}</span>}><button className="btn" onClick={() => void pickFolder()}>Choose folder…</button></Line>
        </Group>
        <Group title="Sound">
          <Line label="Record" hint={clip.sound === "app" ? (clip.mode === "screen" ? "A screen has no sound of its own, so this records everything." : "Just the game or app, without voice chat or music.") : clip.sound === "everything" ? "The game, your friends in voice chat, music and anything else playing." : "Clips will be silent unless your microphone is on."}><Select label="Record" value={clip.sound} options={[{ value: "everything", label: "Everything I hear" }, { value: "app", label: "Only the game or app" }, { value: "none", label: "No sound" }]} onChange={(sound) => void save({ sound })} className="w-48" /></Line>
          <Line label="My microphone" hint="Adds your own voice to every clip."><Switch label="My microphone" on={clip.mic} onChange={(mic) => void save({ mic })} /></Line>
          {clip.mic && <MicPicker chosen={clip.micDevice} />}
          {clip.mic && <MicVolume value={clip.micVolume} />}
          <Line label="Sound when a clip is saved" hint="Only you hear it. It's never in the clip."><Switch label="Sound when a clip is saved" on={clip.chime} onChange={(chime) => void save({ chime })} /></Line>
        </Group>
        <Group title="Voice">
          <VoiceClipping clip={clip} />
        </Group>
        <Group title="Notice">
          <Line label="Show a notice when a clip is saved" hint="A small card in the top corner of the screen you're playing on, for a couple of seconds. It never takes the mouse or keyboard from your game, and isn't in your clips."><Switch label="Show a notice when a clip is saved" on={clip.notice} onChange={(notice) => void save({ notice })} /></Line>
        </Group>
        <Group title="While you play">
          <Line label="Keep clipping when the window is closed" hint={<><Name /> moves to the icons by the clock and frees most of its memory. Right-click it there to save a clip or quit.</>}><Switch label="Keep clipping when the window is closed" on={clip.keepRunning} onChange={(keepRunning) => void save({ keepRunning })} /></Line>
          <StartWithWindows />
        </Group>
      </div>
    </div>
  );
}
