import { Pencil } from "lucide-react";
import { useState } from "react";
import { call } from "../lib/api";
import { toast, useStore } from "../lib/store";
import { Dialog } from "./bits";

/** Opens the rename box for one clip. */
export const askRename = (id: number) => useStore.setState({ renameAsk: id, menu: null });

/** What Windows will refuse, said before it's tried. The app checks again when renaming. */
function problem(raw: string): string | null {
  const name = raw.trim().replace(/[. ]+$/, "");
  if (!name) return "Give it a name.";
  const bad = [...name].find((c) => '\\/:*?"<>|'.includes(c) || c.charCodeAt(0) < 32);
  if (bad) return bad.charCodeAt(0) < 32 ? "Names can't contain control characters." : `Names can't contain ${bad}`;
  if ([...name].length > 150) return "That's too long: 150 characters at most.";
  const stem = name.split(".")[0].trim().toUpperCase();
  if (/^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(stem)) return `Windows keeps the name ${stem} for itself.`;
  return null;
}

/** Renames the clip's file in its folder. Its tags, favourite, game and collections stay with it. */
export function RenameDialog() {
  const clip = useStore((s) => (s.renameAsk != null ? s.byId.get(s.renameAsk) : undefined));
  if (!clip) return null;
  return <RenameBox key={clip.id} id={clip.id} name={clip.name} ext={clip.ext} />;
}

function RenameBox({ id, name, ext }: { id: number; name: string; ext: string }) {
  const [value, setValue] = useState(name), [busy, setBusy] = useState(false), [failed, setFailed] = useState<string | null>(null);
  const close = () => useStore.setState({ renameAsk: null });
  const wrong = problem(value), same = value.trim().replace(/[. ]+$/, "") === name;
  const save = async () => {
    if (wrong || busy) return;
    if (same) return close();
    setBusy(true);
    try {
      const done = await call<string>("rename_clip", { id, name: value });
      toast(`Renamed to ${done}`);
      close();
    } catch (e) {
      const why = String(e).replace(/^Error: /, "");
      setFailed(why.charAt(0).toUpperCase() + why.slice(1) + (/[.!?]$/.test(why) ? "" : "."));
      setBusy(false);
    }
  };
  return (
    <Dialog title="Rename clip" onClose={close} width={460} footer={<>
      <button className="btn" onClick={close}>Cancel</button>
      <button className="btn btn-primary" disabled={!!wrong || busy} onClick={() => void save()}>{busy ? "Renaming…" : "Rename"}</button>
    </>}>
      <label className="block text-muted">Name
        <span className="mt-1.5 flex items-center gap-2">
          <input autoFocus className="field min-w-0 flex-1" value={value} maxLength={200} spellCheck={false}
            onFocus={(e) => e.currentTarget.select()} onChange={(e) => { setValue(e.target.value); setFailed(null); }} onKeyDown={(e) => e.key === "Enter" && void save()} />
          <span className="shrink-0 text-faint">.{ext}</span>
        </span>
      </label>
      <p className={`mt-2 min-h-5 ${wrong || failed ? "text-warn" : "text-faint"}`}>{failed ?? wrong ?? "The file on your PC is renamed too. Tags, favourites and collections stay with it."}</p>
    </Dialog>
  );
}

/** The pencil button in the viewer. */
export function RenameButton({ id, className = "", size = 16 }: { id: number; className?: string; size?: number }) {
  return <button aria-label="Rename" title="Rename (F2)" onClick={(e) => { e.stopPropagation(); askRename(id); }} className={className}><Pencil size={size} /></button>;
}
