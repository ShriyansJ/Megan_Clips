import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "lucide-react";
import { useState } from "react";
import { act, go, useStore } from "../lib/store";
import { Eye } from "../ui/bits";
import { Name } from "../ui/Brand";
import { WindowControls } from "../ui/Shell";

export async function pickFolder() {
  const path = await open({ directory: true, title: "Choose your clips folder" });
  if (path) await act("add_folder", { path }, "Folder added");
  return !!path;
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
          <button className="btn btn-primary mt-8 !h-12 !rounded-xl !px-6 text-[15px]" disabled={busy} onClick={async () => { setBusy(true); try { if (await pickFolder()) go({ page: "overview" }); } finally { setBusy(false); } }}><FolderOpen size={18} />Choose clips folder</button>
          <p className="mt-5 text-faint">Your videos stay where they are. <Name /> never moves, renames or edits them, and nothing is uploaded.</p>
          {!ffmpeg && <p className="mt-4 rounded-lg bg-warn/10 p-3 text-warn">FFmpeg wasn't found, and <Name /> needs it to read video. Run <span className="selectable font-medium">winget install Gyan.FFmpeg</span> in a terminal, then <button className="underline" onClick={() => void act("detect_ffmpeg")}>check again</button>.</p>}
        </div>
      </div>
    </div>
  );
}
