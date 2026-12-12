import { open } from "@tauri-apps/plugin-dialog";
import { Check, ImagePlus, Play, Shuffle, Trash2 } from "lucide-react";
import { useState } from "react";
import { call, fileUrl } from "../lib/api";
import { setPrefs, toast, useStore } from "../lib/store";
import { Dialog } from "./bits";
import { useName } from "./Brand";
import { playOpening } from "./Opening";
import { PHOTOS, SHARP } from "./Photos";

const IMAGES = [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp"] }];

/** A tick in the corner of the chosen tile. No coloured outline: the photos of Megan never get one. */
const Chosen = () => <span className="absolute top-2 right-2 grid size-6 place-items-center rounded-full bg-black/75 text-white shadow"><Check size={14} strokeWidth={3} /></span>;

/** Settings' small picture of what the opening shows now. */
export function IntroThumb() {
  const pick = useStore((s) => s.prefs.introPick), own = useStore((s) => s.prefs.introImage);
  if (pick === -1 && own) return <img src={fileUrl(own)} alt="Your own picture" className="h-10 w-8 rounded-md object-cover" />;
  if (pick != null && pick >= 0 && PHOTOS[pick]) return <img src={PHOTOS[pick].src} alt={`Photo ${pick + 1} of Megan`} className="h-10 w-8 rounded-md object-cover" style={{ objectPosition: PHOTOS[pick].focus }} />;
  return <span className="grid h-10 w-8 place-items-center rounded-md bg-white/10 text-muted"><Shuffle size={15} /></span>;
}

/** Choose the photo the opening shows: a different sharp one each time, any photo of Megan, or a picture of your own. */
export function IntroPicker({ onClose }: { onClose: () => void }) {
  const pick = useStore((s) => s.prefs.introPick), own = useStore((s) => s.prefs.introImage);
  const [busy, setBusy] = useState(false), app = useName();
  const current = pick === -1 && !own ? null : pick;

  const chooseOwn = async () => {
    const image = await open({ title: "Choose a picture for the opening", filters: IMAGES });
    if (typeof image !== "string") return;
    setBusy(true);
    try {
      const path = await call<string | null>("set_intro_image", { image, old: own });
      setPrefs({ introImage: path, introPick: -1 });
      toast(`Your picture will show when ${app} opens`);
    } catch (e) { toast(String(e), "bad"); } finally { setBusy(false); }
  };
  const removeOwn = async () => {
    setBusy(true);
    try {
      await call<string | null>("set_intro_image", { image: null, old: own });
      setPrefs({ introImage: null, introPick: pick === -1 ? null : pick });
    } catch (e) { toast(String(e), "bad"); } finally { setBusy(false); }
  };
  const tile = "group relative aspect-[3/4] overflow-hidden rounded-lg bg-white/5 text-left transition-transform hover:scale-[1.03] focus-visible:scale-[1.03]";

  return (
    <Dialog title="Opening photo" onClose={onClose} width={820}
      footer={<>
        {own && <button className="btn btn-ghost mr-auto" disabled={busy} onClick={() => void removeOwn()}><Trash2 size={15} />Remove your picture</button>}
        <button className="btn" onClick={() => { onClose(); setTimeout(playOpening, 150); }}><Play size={15} />Play the opening</button>
        <button className="btn btn-primary" onClick={onClose}>Done</button>
      </>}>
      <p className="mb-4 text-muted">Shows unblurred for a moment each time {app} opens, then becomes the first photo behind the app.</p>
      <div className="grid max-h-[min(58vh,560px)] grid-cols-5 gap-2.5 overflow-y-auto pr-1">
        <button className={`${tile} grid place-items-center bg-[linear-gradient(160deg,rgb(255_255_255/.1),rgb(255_255_255/.03))] p-3 text-center`} aria-pressed={current == null} onClick={() => setPrefs({ introPick: null })}>
          <span><Shuffle size={24} className="mx-auto mb-2 text-text/80" /><span className="block font-medium">Changes each time</span><span className="mt-1 block text-[12px] text-muted">One of the {SHARP.length} sharpest</span></span>
          {current == null && <Chosen />}
        </button>
        <button className={`${tile} grid place-items-center p-3 text-center`} aria-pressed={current === -1} disabled={busy} onClick={() => (own ? setPrefs({ introPick: -1 }) : void chooseOwn())}>
          {own ? <>
            <img src={fileUrl(own)} alt="Your own picture" className="absolute inset-0 size-full object-cover" />
            <span className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 to-transparent px-2.5 pt-6 pb-2 text-[12.5px] font-medium">Your picture</span>
          </> : <span><ImagePlus size={24} className="mx-auto mb-2 text-text/80" /><span className="block font-medium">Your own picture</span><span className="mt-1 block text-[12px] text-muted">JPG, PNG or WebP</span></span>}
          {current === -1 && <Chosen />}
        </button>
        {PHOTOS.map((p, i) => (
          <button key={p.src} className={tile} aria-pressed={current === i} aria-label={`Photo ${i + 1} of Megan`} onClick={() => setPrefs({ introPick: i })}>
            <img src={p.src} alt="" loading="lazy" decoding="async" className="absolute inset-0 size-full object-cover" style={{ objectPosition: p.focus }} />
            {current === i && <Chosen />}
          </button>
        ))}
      </div>
      {own && <p className="mt-3 text-[12.5px] text-faint">Want a different picture of your own? <button className="text-accent hover:underline" disabled={busy} onClick={() => void chooseOwn()}>Choose another</button></p>}
    </Dialog>
  );
}
