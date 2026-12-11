import { Check, ChevronDown, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import type { Game } from "../lib/api";

/** MEGAN's mark: a cherry eye with a platinum slit down glossy black. */
export function Eye({ size = 28, busy = false, className = "" }: { size?: number; busy?: boolean; className?: string }) {
  return (
    <svg viewBox="0 0 64 64" width={size} height={size} className={`${busy ? "eye-busy" : ""} ${className}`} aria-hidden>
      <path d="M3 32C12 15 22 9 32 9s20 6 29 23c-9 17-19 23-29 23S12 49 3 32Z" fill="#d61f4c" />
      <circle cx="32" cy="32" r="17" fill="#19070d" />
      <path className="eye-slit" d="M32 14c4.6 6.4 6 12 6 18s-1.4 11.6-6 18c-4.6-6.4-6-12-6-18s1.4-11.6 6-18Z" fill="#fbeff1" />
    </svg>
  );
}

/** The bright line from MEGAN's eye, used to mark a place or a game. */
export const Slit = ({ colour = "currentColor", height = 22, className = "" }: { colour?: string; height?: number; className?: string }) => (
  <svg viewBox="0 0 12 36" width={height / 4.6} height={height} preserveAspectRatio="none" aria-hidden className={`shrink-0 ${className}`}><path d="M6 0c4.6 6.4 6 12 6 18s-1.4 11.6-6 18C1.4 29.6 0 24 0 18S1.4 6.400 6 0Z" fill={colour} /></svg>
);

/** Your own logo from `local/logo.png` if you added one, otherwise the eye. */
const own = Object.values(import.meta.glob<string>("../../local/logo.png", { eager: true, query: "?url", import: "default" }))[0];
export const Logo = ({ size, busy }: { size: number; busy: boolean }) =>
  own ? <img src={own} alt="" width={size + 8} height={size + 8} className="pointer-events-none shrink-0 drop-shadow-[0_0_10px_rgb(214_31_76/.45)]" />
    : <Eye size={size} busy={busy} className="pointer-events-none shrink-0" />;

/** Twin cherries, for pages with nothing in them yet. */
export function Cherries({ size = 64, className = "" }: { size?: number; className?: string }) {
  return (
    <svg viewBox="0 0 64 64" width={size} height={size} fill="none" aria-hidden className={className}>
      <path d="M18 40C20 26 28 14 43 7c2 12 4 20 3 29" stroke="#8fae6a" strokeWidth="2.6" strokeLinecap="round" />
      <path d="M43 7c7-4 14-2 18 4-7 4-14 2-18-4Z" fill="#8fae6a" />
      <circle cx="18" cy="47" r="12.500" fill="#d61f4c" /><circle cx="46" cy="44" r="12.500" fill="#ec3a66" />
      <path d="M12.500 41.500c1.600-2 3.600-3 5.800-3.200M40.500 38.500c1.600-2 3.600-3 5.800-3.200" stroke="#fbeff1" strokeWidth="2.600" strokeLinecap="round" />
    </svg>
  );
}

export const Dot = ({ colour }: { colour: string }) => <span className="inline-block size-2 shrink-0 rounded-full" style={{ background: colour }} />;
export const UNSORTED_COLOUR = "#6d6879";
export const gameColour = (g: Game | null | undefined) => g?.colour ?? UNSORTED_COLOUR;

export function Switch({ on, onChange, label, disabled }: { on: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)}
      className={`relative h-[22px] w-[38px] shrink-0 rounded-full transition-colors ${on ? "bg-accent-2" : "bg-white/15 hover:bg-white/20"}`}>
      <span className={`absolute top-[3px] left-[3px] size-4 rounded-full bg-white transition-transform ${on ? "translate-x-4" : ""}`} />
    </button>
  );
}

/** Closes on outside press or Escape, and stays inside the window. */
export function Popover({ at, onClose, children, className = "" }: { at: { x: number; y: number; right?: boolean }; onClose: () => void; children: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  const [pos, setPos] = useState<CSSProperties>({ left: at.x, top: at.y, visibility: "hidden" });
  useLayoutEffect(() => {
    const place = () => {
      const { offsetWidth: w, offsetHeight: h } = ref.current!;
      const left = at.right ? at.x - w : at.x;
      setPos({ left: Math.max(8, Math.min(left, innerWidth - w - 8)), top: Math.max(8, Math.min(at.y, innerHeight - h - 8)) });
    };
    place();
    const o = new ResizeObserver(place);
    o.observe(ref.current!);
    return () => o.disconnect();
  }, [at.x, at.y, at.right]);
  useEffect(() => {
    const down = (e: PointerEvent) => { if (!ref.current?.contains(e.target as Node)) close.current(); };
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); close.current(); } };
    const blur = () => close.current();
    addEventListener("pointerdown", down, true);
    addEventListener("keydown", key, true);
    addEventListener("blur", blur);
    return () => { removeEventListener("pointerdown", down, true); removeEventListener("keydown", key, true); removeEventListener("blur", blur); };
  }, []);
  return createPortal(
    <div ref={ref} style={pos} className={`pop fixed z-50 max-h-[calc(100vh-16px)] animate-pop overflow-y-auto p-1.5 ${className}`}>{children}</div>,
    document.body,
  );
}

export function MenuItem({ icon, children, onClick, checked, danger, hint }: { icon?: ReactNode; children: ReactNode; onClick: () => void; checked?: boolean; danger?: boolean; hint?: ReactNode }) {
  return (
    <button role="menuitem" onClick={onClick}
      className={`flex h-8 w-full items-center gap-2.5 rounded-[7px] px-2.5 text-left hover:bg-white/[0.07] focus-visible:outline-offset-[-2px] ${danger ? "text-bad" : ""}`}>
      {icon && <span className={`grid w-4 shrink-0 place-items-center ${danger ? "" : "text-muted"}`}>{icon}</span>}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {checked && <Check size={14} className="text-accent" />}
      {hint && <span className="text-xs text-faint">{hint}</span>}
    </button>
  );
}

export type Option<T> = { value: T; label: string; icon?: ReactNode };
export function Select<T extends string | number | null>({ value, options, onChange, label, active, className = "" }: {
  value: T; options: Option<T>[]; onChange: (v: T) => void; label: string; active?: boolean; className?: string;
}) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const current = options.find((o) => o.value === value);
  return (
    <>
      <button className={`btn ${className}`} aria-haspopup="menu" aria-label={`${label}: ${current?.label ?? ""}`} aria-pressed={active}
        onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setAt(at ? null : { x: r.left, y: r.bottom + 6 }); }}>
        {current?.icon}
        <span className="min-w-0 flex-1 truncate text-left">{current?.label ?? label}</span>
        <ChevronDown size={14} className="opacity-60" />
      </button>
      {at && (
        <Popover at={at} onClose={() => setAt(null)} className="min-w-44">
          {options.map((o) => <MenuItem key={String(o.value)} icon={o.icon} checked={o.value === value} onClick={() => { onChange(o.value); setAt(null); }}>{o.label}</MenuItem>)}
        </Popover>
      )}
    </>
  );
}

export function Dialog({ title, onClose, children, footer, width = 420 }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; width?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    if (!ref.current?.contains(document.activeElement)) ref.current?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); close.current(); }
      if (e.key !== "Tab") return;
      const items = [...ref.current!.querySelectorAll<HTMLElement>("button:not(:disabled),input,textarea")];
      const first = items[0], last = items.at(-1);
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus(); }
    };
    addEventListener("keydown", key, true);
    return () => { removeEventListener("keydown", key, true); before?.focus?.(); };
  }, []);
  return createPortal(
    <div className="fixed inset-0 z-40 grid animate-fade place-items-center bg-black/60 p-6" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} tabIndex={-1} role="dialog" aria-modal aria-label={title} style={{ width }} className="pop max-h-full max-w-full animate-in overflow-y-auto p-5 outline-none">
        <div className="mb-4 flex items-center justify-between">
          <h2 className="h-sec">{title}</h2>
          <button className="btn btn-ghost btn-icon -mr-2" aria-label="Close" onClick={onClose}><X size={16} /></button>
        </div>
        {children}
        {footer && <div className="mt-5 flex justify-end gap-2">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

export function Confirm({ title, body, action, onYes, onClose }: { title: string; body: ReactNode; action: string; onYes: () => void; onClose: () => void }) {
  return (
    <Dialog title={title} onClose={onClose} footer={<>
      <button className="btn" onClick={onClose}>Cancel</button>
      <button className="btn btn-danger" onClick={() => { onYes(); onClose(); }}>{action}</button>
    </>}>
      <p className="text-muted">{body}</p>
    </Dialog>
  );
}

export function NameDialog({ title, label, initial = "", action, onSave, onClose, suggestions = [] }: {
  title: string; label: string; initial?: string; action: string; onSave: (name: string) => void; onClose: () => void; suggestions?: string[];
}) {
  const [name, setName] = useState(initial);
  const save = (n = name) => { if (n.trim()) { onSave(n.trim()); onClose(); } };
  const matches = suggestions.filter((s) => s.toLowerCase().includes(name.toLowerCase()) && s !== name).slice(0, 8);
  return (
    <Dialog title={title} onClose={onClose} footer={<>
      <button className="btn" onClick={onClose}>Cancel</button>
      <button className="btn btn-primary" disabled={!name.trim()} onClick={() => save()}>{action}</button>
    </>}>
      <label className="block text-muted">{label}
        <input autoFocus className="field mt-1.5 w-full" maxLength={60} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && save()} />
      </label>
      {matches.length > 0 && <div className="mt-3 flex flex-wrap gap-1.5">{matches.map((s) => <button key={s} className="btn h-7 px-2.5 text-xs" onClick={() => save(s)}>{s}</button>)}</div>}
    </Dialog>
  );
}

export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="grid h-full min-h-64 place-items-center p-8 text-center">
      <div className="max-w-sm animate-in">
        <Cherries className="mx-auto mb-4" />
        <p className="h-sec">{title}</p>
        {children && <div className="mt-1.5 text-muted">{children}</div>}
        {action && <div className="mt-5 flex justify-center gap-2">{action}</div>}
      </div>
    </div>
  );
}

export function Bar({ value, label }: { value: number; label: string }) {
  const pct = Math.round(Math.min(1, Math.max(0, value)) * 100);
  return (
    <div role="progressbar" aria-label={label} aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100} className="h-1.5 overflow-hidden rounded-full bg-white/10">
      <div className="h-full rounded-full bg-accent transition-[width] duration-500" style={{ width: `${pct}%` }} />
    </div>
  );
}

/** `tall` leaves room for the picture behind a page that has one. */
export function PageHead({ title, sub, children, tall = false }: { title: ReactNode; sub?: ReactNode; children?: ReactNode; tall?: boolean }) {
  return (
    <header className={`flex flex-wrap items-end justify-between gap-x-6 gap-y-3 px-7 pb-5 ${tall ? "pt-[clamp(56px,17vh,180px)]" : "pt-4"}`}>
      <div className="min-w-0">
        <h1 className={`h-page truncate ${tall ? "!text-[clamp(32px,3.6vw,52px)] !leading-[1.15]" : ""}`}>{title}</h1>
        {sub && <p className={`num mt-1 ${tall ? "text-text/80" : "text-muted"}`}>{sub}</p>}
      </div>
      {children && <div className="flex flex-wrap items-center gap-2">{children}</div>}
    </header>
  );
}
