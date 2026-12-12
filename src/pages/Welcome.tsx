import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, FolderPlus } from "lucide-react";
import { useState } from "react";
import { act, go, toast, useStore } from "../lib/store";
import { Eye } from "../ui/bits";
import { Name } from "../ui/Brand";
import { WindowControls } from "../ui/Shell";

/** Pick one or more clips folders: Ctrl or Shift selects several. Returns whether any were added. */
export async function pickFolders() {
  const chosen = await open({ directory: true, multiple: true, title: "Choose your clips folders (Ctrl or Shift picks several)" });
  const paths = chosen == null ? [] : Array.isArray(chosen) ? chosen : [chosen];
  if (!paths.length) return false;
  const r = await act<{ added: number; skipped: [string, string][] }>("add_folders", { paths });
  if (!r) return false;
  toast(r.added === 1 ? "Folder added" : `${r.added} folders added`);
  for (const [path, why] of r.skipped) toast(`Skipped ${path}: ${why}`, "bad");
  return true;
}

/** For someone with no clips yet: makes the folder hotkey clips are saved to. */
async function makeClipsFolder() {
  const path = await act<string>("make_clips_folder");
  if (!path) return false;
  toast(`Made ${path}. Clips you save go here.`);
  return true;
}

export function Welcome() {
  const [busy, setBusy] = useState(false), ffmpeg = useStore((s) => s.info!.ffmpeg);
  return (
    <div data-tauri-drag-region className="flex h-full flex-col">
      <div data-tauri-drag-region className="flex justify-end"><WindowControls /></div>
      <div data-tauri-drag-region className="grid min-h-0 flex-1 place-items-center px-10 pb-16">
        <div className="w-full max-w-[560px] animate-in">
          <Eye size={92} busy className="-ml-1.5" />
          <h1 className="mt-7 font-display text-[40px] leading-[1.08] font-medium tracking-[-0.035em]">Beautiful chaos,<br />sorted.</h1>
          <p className="mt-5 max-w-[46ch] text-[15px] leading-relaxed text-muted"><Name /> turns a folder full of recordings into a library, and works out which game each clip is from. Show it where your clips are.</p>
          <div className="mt-8 flex flex-wrap gap-3">
            <button className="btn btn-primary !h-12 !rounded-xl !px-6 text-[15px]" disabled={busy} onClick={async () => { setBusy(true); try { if (await pickFolders()) go({ page: "overview" }); } finally { setBusy(false); } }}><FolderOpen size={18} />Choose clips folders</button>
            <button className="btn !h-12 !rounded-xl !px-5 text-[15px]" disabled={busy} onClick={async () => { setBusy(true); try { if (await makeClipsFolder()) go({ page: "clipping" }); } finally { setBusy(false); } }}><FolderPlus size={18} />Make a clips folder</button>
          </div>
          <p className="mt-4 text-muted">Keep your clips in more than one place? Hold <span className="font-medium text-text">Ctrl</span> to pick several folders at once. Folders on other drives can be added afterwards in Settings. No clips yet? Make a clips folder for the ones you save with your hotkeys.</p>
          <p className="mt-3 text-faint">Your videos stay where they are. <Name /> never moves, renames or edits them, and nothing is uploaded.</p>
          {!ffmpeg && <p className="mt-4 rounded-lg bg-warn/10 p-3 text-warn">FFmpeg wasn't found, and <Name /> needs it to read video. Run <span className="selectable font-medium">winget install Gyan.FFmpeg</span> in a terminal, then <button className="underline" onClick={() => void act("detect_ffmpeg")}>check again</button>.</p>}
        </div>
      </div>
    </div>
  );
}
