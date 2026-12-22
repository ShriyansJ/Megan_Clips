import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ArrowLeft, CalendarHeart, ChevronDown, PartyPopper, CalendarRange, Clapperboard, Clock3, Copy as Restore, Dices, Download, Film, Keyboard, SlidersHorizontal, FolderInput, Gamepad2, HardDrive, Heart, Home, Layers, Minus, PanelLeft,
  ScanEye, Scissors, Search, Settings, Sparkles, Square, Swords, Trophy, Video, WandSparkles, X,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { act, back, dismiss, go, setPrefs, setQuery, surprise, useStore, type Page } from "../lib/store";
import { Bar, Slit } from "./bits";
import { Logo, useName } from "./Brand";
import { InstallButton } from "../pages/AccountSettings";
import { CopiesNow } from "./Copies";
import { clippedName, RecDot, useRecordingTime } from "../pages/Clipping";
import { bytes, clock } from "../lib/format";
import { Ambient, Backdrop, MeganWall, useWallPhoto, ViewerLight } from "./Scene";
import { Season, useEffectNow } from "./Season";

const NAV: { title: string; items: { page: Page; label: string; icon: typeof Home }[] }[] = [
  { title: "Library", items: [
    { page: "overview", label: "Overview", icon: Home }, { page: "clips", label: "All Clips", icon: Clapperboard },
    { page: "games", label: "Game Library", icon: Gamepad2 }, { page: "favourites", label: "Favourites", icon: Heart },
    { page: "recent", label: "Recently Added", icon: Clock3 }, { page: "timeline", label: "Timeline", icon: CalendarRange },
  ] },
  { title: "Clipping", items: [
    { page: "clipping", label: "Recorder", icon: Scissors }, { page: "clip-keys", label: "Hotkeys", icon: Keyboard },
    { page: "clip-saved", label: "Saved Clips", icon: Film }, { page: "recordings", label: "Recordings", icon: Video }, { page: "clip-settings", label: "Clip Settings", icon: SlidersHorizontal },
  ] },
  { title: "Discover", items: [
    { page: "highlights", label: "Highlights", icon: Trophy }, { page: "showdown", label: "Clip Showdown", icon: Swords }, { page: "recap", label: "Monthly Recap", icon: CalendarHeart }, { page: "year", label: "Year in Review", icon: PartyPopper }, { page: "search", label: "AI Search", icon: Sparkles }, { page: "similar", label: "Similar Clips", icon: ScanEye }, { page: "collections", label: "Collections", icon: Layers },
  ] },
  { title: "System", items: [
    { page: "import", label: "Import Queue", icon: FolderInput }, { page: "ai", label: "AI Processing", icon: WandSparkles },
    { page: "storage", label: "Storage Manager", icon: HardDrive }, { page: "settings", label: "Settings", icon: Settings },
  ] },
];
const PARENT: Partial<Record<Page, Page>> = { game: "games", collection: "collections" };

function Sidebar() {
  const name = useName();
  const page = useStore((s) => s.route.page), collapsed = useStore((s) => s.prefs.collapsed), wall = useWallPhoto() != null;
  const queue = useStore((s) => s.queue), paused = useStore((s) => s.info?.settings.paused), model = useStore((s) => s.info?.model.state);
  const current = PARENT[page] ?? page;
  const indexing = queue ? queue.index.queued + queue.index.running : 0;
  // Importing comes first, so report one stage at a time rather than a total that grows as it works.
  const thinking = queue && model === "ready" ? queue.classify.queued + queue.classify.running : 0;
  const hunting = queue ? queue.highlight.queued + queue.highlight.running : 0;
  const stage = indexing ? { left: indexing, done: queue!.index.done, label: "Importing clips", page: "import" as Page }
    : thinking ? { left: thinking, done: queue!.classify.done, label: "Recognising games", page: "ai" as Page }
    : { left: hunting, done: queue?.highlight.done ?? 0, label: "Finding highlights", page: "highlights" as Page };
  const todo = stage.left, total = stage.done + todo;
  const keyTrouble = useStore((s) => s.clipping?.hotkeyTrouble?.filter(Boolean).length ?? 0);
  const badge: Partial<Record<Page, number>> = { ai: queue ? queue.needsReview + queue.classify.failed : 0, import: queue?.index.failed ?? 0, "clip-keys": keyTrouble };
  const navOpen = useStore((s) => s.prefs.navOpen);
  const toggle = (title: string) => setPrefs({ navOpen: navOpen.includes(title) ? navOpen.filter((t) => t !== title) : [...navOpen, title] });
  return (
    <nav aria-label="Main" className={`relative flex h-full shrink-0 flex-col transition-[width,background-color] duration-200 ease-out ${wall ? "border-r border-white/10 bg-side/30 backdrop-blur-2xl" : "bg-side/70"} ${collapsed ? "w-[60px]" : "w-[228px]"}`}>
      <div data-tauri-drag-region className={`flex h-[60px] shrink-0 items-center gap-2.5 ${collapsed ? "justify-center" : "px-5"}`}>
        <Logo size={38} className="pointer-events-none" />
        {!collapsed && <span data-app-name className={`pointer-events-none min-w-0 font-display font-semibold tracking-[0.02em] ${name.length > 10 ? "line-clamp-2 text-[13px] leading-[1.25] break-words" : "truncate text-[16px]"}`}>{name}</span>}
      </div>
      <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-2.5 pb-3">
        {NAV.map((g) => {
          // With the sidebar narrowed to icons every section shows. A closed section still shows the page you're on, and
          // a dot when something inside it needs you.
          const open = collapsed || navOpen.includes(g.title), id = `nav-${g.title.toLowerCase()}`;
          const items = open ? g.items : g.items.filter((i) => i.page === current);
          const waiting = !open && g.items.some((i) => badge[i.page] && i.page !== current);
          return (
          <div key={g.title} className="mt-2 first:mt-1">
            {collapsed ? <div className="mx-2 mt-3.5 mb-2 border-t border-line" />
              : <button aria-expanded={open} aria-controls={id} onClick={() => toggle(g.title)} className="group/sec mb-0.5 flex h-7 w-full items-center gap-1.5 rounded-md px-2.5 text-[12px] text-faint transition-colors hover:text-text">
                  <span className="flex-1 text-left">{g.title}</span>
                  {waiting && <span className="size-1.5 rounded-full bg-warn" aria-label="Needs a look" />}
                  <ChevronDown size={13} className={`opacity-60 transition-transform duration-200 group-hover/sec:opacity-100 ${open ? "" : "-rotate-90"}`} />
                </button>}
            <div id={id} key={open ? "open" : "shut"} className={open && !collapsed ? "animate-in" : ""}>
            {items.map(({ page: p, label, icon: Icon }) => (
              <button key={p} title={collapsed ? label : undefined} aria-label={label} aria-current={current === p ? "page" : undefined} onClick={() => go({ page: p })}
                className={`relative mb-px flex h-[34px] w-full items-center gap-3 rounded-lg transition-colors ${collapsed ? "justify-center" : "px-2.5"} ${current === p ? "bg-[linear-gradient(90deg,color-mix(in_srgb,var(--color-accent)_20%,transparent),color-mix(in_srgb,var(--color-accent)_3%,transparent))] text-text" : "text-muted hover:bg-white/5 hover:text-text"}`}>
                {current === p && <Slit height={24} className="absolute top-[5px] -left-[2px] text-accent" />}
                <Icon size={17} strokeWidth={1.8} className={current === p ? "text-accent" : ""} />
                {!collapsed && <span className="flex-1 truncate text-left font-medium">{label}</span>}
                {!!badge[p] && (collapsed
                  ? <span className="absolute top-1.5 right-2 size-1.5 rounded-full bg-warn" />
                  : <span className="num rounded-md bg-warn/15 px-1.5 text-xs font-medium text-warn">{badge[p]! > 999 ? "999+" : badge[p]}</span>)}
              </button>
            ))}
            </div>
          </div>
          );
        })}
      </div>
      <UpdateNow collapsed={collapsed} />
      <ClippingNow collapsed={collapsed} />
      <CopiesNow collapsed={collapsed} />
      {todo > 0 && (
        <button onClick={() => go({ page: stage.page })} aria-label={`${todo} jobs left`} className={`m-2.5 rounded-lg p-2.5 text-left hover:bg-white/5 ${collapsed ? "px-2" : ""}`}>
          {!collapsed && (
            <span className="num mb-2 flex justify-between text-xs text-muted">
              <span>{paused ? "Paused" : stage.label}</span><span>{todo.toLocaleString()} left</span>
            </span>
          )}
          <Bar label="Background progress" value={total ? 1 - todo / total : 0} />
        </button>
      )}
    </nav>
  );
}

/** A newer version is out: one click downloads it, closes, installs and opens again. */
function UpdateNow({ collapsed }: { collapsed: boolean }) {
  const u = useStore((s) => s.info?.update), name = useName();
  if (!u?.available) return null;
  const text = `${name} ${u.available.version} is out`;
  if (collapsed) return <button title={`${text}. Update now.`} aria-label={`${text}. Update now.`} disabled={u.downloading || u.installing} onClick={() => void act("install_update")} className="mx-2.5 mt-1 mb-1 grid h-9 place-items-center rounded-lg bg-accent-2/20 text-accent hover:bg-accent-2/30"><Download size={16} /></button>;
  return (
    <div className="mx-2.5 mt-1 mb-1 rounded-lg border border-line bg-white/[0.03] p-3">
      <p className="font-medium">{text}</p>
      <p className="mt-0.5 mb-2.5 text-xs text-faint">{u.installing ? "Installing. It'll open again by itself." : u.error ?? "Takes a few seconds, then opens again."}</p>
      <InstallButton compact />
    </div>
  );
}

/** Always in view while clipping is on, so you never wonder whether it is. */
function ClippingNow({ collapsed }: { collapsed: boolean }) {
  const status = useStore((s) => s.clipping), recording = useRecordingTime();
  if (!status || status.state === "off") return null;
  const live = status.state === "clipping", bad = status.state === "problem" || !!status.hotkeyTrouble?.some(Boolean);
  const text = recording != null ? `Recording ${clippedName(status)}` : live ? `Clipping ${clippedName(status)}` : bad ? "Clipping has a problem" : status.name ? `Waiting for ${status.name}` : "Waiting for a game";
  return (
    <button onClick={() => go({ page: "clipping" })} title={text} aria-label={text} className={`mx-2.5 mt-1 mb-2.5 flex items-center gap-2.5 rounded-lg border border-line bg-white/[0.03] text-left hover:bg-white/[0.07] ${collapsed ? "h-9 justify-center" : "px-3 py-2"}`}>
      {recording != null ? <RecDot className="!size-2 animate-pulse shadow-[0_0_10px_2px_color-mix(in_srgb,var(--color-rec)_55%,transparent)]" />
        : <span className={`size-2 shrink-0 rounded-full ${bad ? "bg-warn" : live ? "animate-pulse bg-accent-2 shadow-[0_0_10px_2px_color-mix(in_srgb,var(--color-accent-2)_55%,transparent)]" : "bg-faint"}`} />}
      {!collapsed && <span className="min-w-0"><span className="block truncate font-medium">{text}</span>
        {recording != null ? <span className="num block truncate text-xs text-faint">{clock(recording)}{status.recordingBytes > 0 && ` · ${bytes(status.recordingBytes)}`}</span> : live && !bad && <span className="block truncate text-xs text-faint">Press a hotkey to save a clip</span>}</span>}
    </button>
  );
}

export function WindowControls() {
  const [max, setMax] = useState(false);
  const w = getCurrentWindow();
  useEffect(() => {
    const sync = () => void w.isMaximized().then(setMax);
    sync();
    const off = w.onResized(sync);
    return () => void off.then((f) => f());
  }, []);
  const cls = "grid h-full w-[46px] place-items-center text-text/80 hover:text-text focus-visible:outline-offset-[-3px]";
  return (
    <div className="flex h-9 shrink-0 self-start">
      <button tabIndex={-1} aria-label="Minimise" className={`${cls} hover:bg-white/8`} onClick={() => void w.minimize()}><Minus size={15} /></button>
      <button tabIndex={-1} aria-label={max ? "Restore" : "Maximise"} className={`${cls} hover:bg-white/8`} onClick={() => void w.toggleMaximize()}>{max ? <Restore size={12} className="-scale-x-100" /> : <Square size={12} />}</button>
      <button tabIndex={-1} aria-label="Close" className={`${cls} hover:bg-[#d83b4b] hover:!text-white`} onClick={() => void w.close()}><X size={16} /></button>
    </div>
  );
}

function TopBar() {
  const query = useStore((s) => s.query), canBack = useStore((s) => s.history.length > 0), collapsed = useStore((s) => s.prefs.collapsed);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement).closest?.("input,textarea");
      if ((e.ctrlKey && (e.key === "k" || e.key === "f")) || (e.key === "/" && !typing)) {
        e.preventDefault();
        useStore.setState({ viewer: null });
        requestAnimationFrame(() => { input.current?.focus(); input.current?.select(); });
      }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);
  return (
    <div data-tauri-drag-region className="flex h-[60px] shrink-0 items-center gap-1.5 pl-4">
      <button className="btn btn-ghost btn-icon" aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"} title="Toggle sidebar" onClick={() => setPrefs({ collapsed: !collapsed })}><PanelLeft size={17} /></button>
      <button className="btn btn-ghost btn-icon" aria-label="Back" title="Back" disabled={!canBack} onClick={back}><ArrowLeft size={17} /></button>
      <div className="relative ml-1.5 w-full max-w-[440px]">
        <Search size={15} className="pointer-events-none absolute top-1/2 left-3 z-10 -translate-y-1/2 text-muted" />
        <input ref={input} value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") { setQuery(""); e.currentTarget.blur(); } }}
          aria-label="Search clips" placeholder="Search names, games and tags" spellCheck={false} className="field w-full !border-line-2 !bg-bg/55 pr-16 pl-9 backdrop-blur-md" />
        {query
          ? <button className="absolute top-1/2 right-2 grid size-6 -translate-y-1/2 place-items-center rounded-md text-muted hover:bg-white/10 hover:text-text" aria-label="Clear search" onClick={() => { setQuery(""); input.current?.focus(); }}><X size={14} /></button>
          : <kbd className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 font-sans text-xs text-faint">Ctrl K</kbd>}
      </div>
      <button className="btn ml-1.5 backdrop-blur-md" title="Play random clips, one after another" aria-label="Surprise me" onClick={() => surprise()}><Dices size={16} /><span className="hidden min-[1080px]:inline">Surprise me</span></button>
      <div data-tauri-drag-region className="h-full min-w-4 flex-1" />
      <WindowControls />
    </div>
  );
}

export function Toasts() {
  const toasts = useStore((s) => s.toasts);
  return (
    <div aria-live="polite" className="pointer-events-none fixed right-5 bottom-5 z-[60] flex flex-col items-end gap-2">
      {toasts.map((t) => (
        <button key={t.id} onClick={() => { dismiss(t.id); t.open?.(); }} className="pop pointer-events-auto flex max-w-md animate-in [overflow-wrap:anywhere] items-center gap-2.5 px-3.5 py-2.5 text-left">
          <span className={`size-2 shrink-0 rounded-full ${t.tone === "bad" ? "bg-bad" : "bg-good"}`} /><span className="min-w-0">{t.text}</span>{t.open && <span className="font-medium text-accent">Open</span>}
        </button>
      ))}
    </div>
  );
}

export function Shell({ children, overlay }: { children: ReactNode; overlay?: ReactNode }) {
  const wall = useWallPhoto() != null, effect = useEffectNow(), resting = useStore((s) => s.saver);
  return (
    <div className={`relative isolate flex h-full overflow-hidden ${wall ? "has-wall" : ""}`}>
      <MeganWall />
      <Ambient />
      <Sidebar />
      <div className="relative flex min-w-0 flex-1 flex-col">
        <Backdrop />
        {effect && !overlay && <Season effect={effect} paused={resting} />}
        {overlay && <ViewerLight />}
        <div className="relative"><TopBar /></div>
        <main className="relative min-h-0 flex-1"><div className={`h-full ${overlay ? "invisible" : ""}`}>{children}</div>{overlay}</main>
      </div>
    </div>
  );
}
