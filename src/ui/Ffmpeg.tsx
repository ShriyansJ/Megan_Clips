import { Download, RotateCw } from "lucide-react";
import { bytes } from "../lib/format";
import { act, useStore } from "../lib/store";
import { Bar } from "./bits";

/** How getting FFmpeg is going, in words and as a share for a bar. Null once it's here. */
export function useFfmpegSetup(): { text: string; working: boolean; value?: number } | null {
  const ready = useStore((s) => !!s.info!.ffmpeg), setup = useStore((s) => s.info!.ffmpegSetup);
  if (ready) return null;
  if (setup.state === "downloading") return { text: `Getting FFmpeg, which reads and saves video: ${bytes(setup.done)} of ${bytes(setup.total)}`, working: true, value: setup.done / setup.total };
  if (setup.state === "unpacking") return { text: "Setting up FFmpeg, which reads and saves video", working: true, value: 1 };
  if (setup.state === "failed") return { text: `FFmpeg, which reads and saves video, couldn't be set up: ${setup.message}.`, working: false };
  return { text: "FFmpeg, which reads and saves video, isn't set up yet.", working: false };
}

/** Gets FFmpeg, or looks again in case it's been installed by hand. Nothing to press while it's on its way. */
export function FfmpegButton() {
  const setup = useStore((s) => s.info!.ffmpegSetup), ready = useStore((s) => !!s.info!.ffmpeg);
  if (ready || setup.state === "downloading" || setup.state === "unpacking") return null;
  const again = setup.state === "failed", Icon = again ? RotateCw : Download;
  return <button className="btn shrink-0" onClick={() => void act("set_up_ffmpeg")}><Icon size={15} />{again ? "Try again" : "Set up FFmpeg"}</button>;
}

/** A card about it, for pages that can't do much without it. Gone once it's here. */
export function FfmpegCard({ className = "" }: { className?: string }) {
  const setup = useFfmpegSetup();
  if (!setup) return null;
  return (
    <div role="status" className={`flex items-center gap-4 rounded-xl p-4 ${setup.working ? "bg-white/[0.04]" : "bg-warn/10 text-warn"} ${className}`}>
      <div className="num min-w-0 flex-1"><p>{setup.text}</p>{setup.value != null && <div className="mt-2"><Bar label="FFmpeg download" value={setup.value} /></div>}</div>
      <FfmpegButton />
    </div>
  );
}
