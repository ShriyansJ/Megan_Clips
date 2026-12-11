import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";
import builtIn from "../assets/logo.png";
import { fileUrl } from "../lib/api";
import { act, saveSettings, useStore } from "../lib/store";
import { Dialog } from "./bits";

export const DEFAULT_NAME = "MEGAN";
/** What the app is called: MEGAN, unless someone renamed it in Settings. */
/** Before you sign in, the library isn't loaded, so the sign-in page gets the name from your account details. */
export const useName = () => useStore((s) => s.info?.settings.appName ?? s.account?.appName ?? DEFAULT_NAME);
export const Name = () => <>{useName()}</>;

/** The app's picture: the one chosen in Settings, or the built-in one if there isn't one or its file has gone. */
export function Logo({ size, className = "" }: { size: number; className?: string }) {
  const own = useStore((s) => (s.info ? s.info.settings.logoImage : s.account?.logoImage)), [lost, setLost] = useState<string | null>(null);
  return <img src={own && own !== lost ? fileUrl(own) : builtIn} onError={() => own && setLost(own)} alt="" width={size} height={size} draggable={false} className={`shrink-0 ${className}`} />;
}

export function NameField() {
  const name = useName(), [text, setText] = useState(name);
  useEffect(() => setText(name), [name]);
  const save = () => {
    const appName = text.trim().replace(/\s+/g, " ") || DEFAULT_NAME;
    setText(appName);
    if (appName !== name) void saveSettings({ appName });
  };
  return <input aria-label="App name" className="field w-52" maxLength={24} placeholder={DEFAULT_NAME} spellCheck={false} value={text} onChange={(e) => setText(e.target.value)} onBlur={save} onKeyDown={(e) => { if (e.key === "Enter") save(); if (e.key === "Escape") setText(name); }} />;
}

const FRAME = 264, MAX_ZOOM = 6;
const clamp = (v: number, max: number) => Math.min(Math.max(v, 0), Math.max(max, 0));

/** Choose which square of a picture to use: drag it, or use the arrow keys, and zoom. */
export function PictureDialog({ path, onClose }: { path: string; onClose: () => void }) {
  const [img, setImg] = useState<{ w: number; h: number } | null>(null), [bad, setBad] = useState(false), [busy, setBusy] = useState(false);
  const [zoom, setZoom] = useState(1), [mid, setMid] = useState({ x: 0, y: 0 });
  const from = useRef<{ x: number; y: number; mid: { x: number; y: number } } | null>(null);
  const short = img ? Math.min(img.w, img.h) : 1, side = short / zoom, scale = FRAME / side;
  const left = img ? clamp(mid.x - side / 2, img.w - side) : 0, top = img ? clamp(mid.y - side / 2, img.h - side) : 0;
  const move = (x: number, y: number) => img && setMid({ x: clamp(x, img.w - side) + side / 2, y: clamp(y, img.h - side) + side / 2 });
  const drag = (e: PointerEvent) => { const f = from.current; if (f) move(f.mid.x - (e.clientX - f.x) / scale, f.mid.y - (e.clientY - f.y) / scale); };
  const keys = (e: KeyboardEvent) => {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (by) { e.preventDefault(); move(left + (by[0] * side) / 20, top + (by[1] * side) / 20); }
  };
  const save = async () => {
    if (!img) return;
    setBusy(true);
    const saved = await act<null>("set_logo_image", { image: path, crop: { x: left / img.w, y: top / img.h, size: 1 / zoom } }, "App picture updated");
    if (saved === undefined) setBusy(false); else onClose();
  };
  return (
    <Dialog title="App picture" width={344} onClose={onClose} footer={<><button className="btn" onClick={onClose}>Cancel</button><button className="btn btn-primary" disabled={!img || busy} onClick={() => void save()}>Use picture</button></>}>
      {bad ? <p className="text-warn">That picture couldn't be opened. Try a JPG, PNG or WebP.</p> : <>
        <div tabIndex={0} role="group" aria-label="Picture. Arrow keys move it." onKeyDown={keys} onWheel={(e) => setZoom((z) => Math.min(MAX_ZOOM, Math.max(1, z * (e.deltaY < 0 ? 1.1 : 1 / 1.1))))}
          onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); from.current = { x: e.clientX, y: e.clientY, mid: { x: left, y: top } }; }} onPointerMove={drag} onPointerUp={() => { from.current = null; }} onPointerCancel={() => { from.current = null; }}
          className="relative mx-auto cursor-grab touch-none overflow-hidden rounded-[22%] bg-black/40 outline-offset-4 active:cursor-grabbing" style={{ width: FRAME, height: FRAME }}>
          <img src={fileUrl(path)} alt="" draggable={false} onError={() => setBad(true)} onLoad={(e) => { const { naturalWidth: w, naturalHeight: h } = e.currentTarget; setImg({ w, h }); setMid({ x: w / 2, y: h / 2 }); }}
            className="absolute top-0 left-0 max-w-none origin-top-left select-none" style={img ? { width: img.w * scale, height: img.h * scale, transform: `translate(${-left * scale}px,${-top * scale}px)` } : { opacity: 0 }} />
        </div>
        <label className="mt-5 flex items-center gap-3 text-muted">Zoom<input type="range" className="range flex-1" min={1} max={MAX_ZOOM} step={0.01} value={zoom} style={{ "--v": `${((zoom - 1) / (MAX_ZOOM - 1)) * 100}%` } as CSSProperties} onChange={(e) => setZoom(Number(e.target.value))} /></label>
        <p className="mt-2 text-faint">Drag the picture to move it.</p>
      </>}
    </Dialog>
  );
}
