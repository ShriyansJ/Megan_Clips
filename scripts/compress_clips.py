"""Compress game clips to ~6 Mbps H.265 on the GPU, into a separate folder.

Never modifies or deletes originals. Safe to stop and re-run: finished clips are
skipped, so it can also be used to pick up new recordings.

    python scripts/compress_clips.py [source_dir] [output_dir]
"""
import csv
import ctypes
import glob
import json
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

VIDEOS = Path.home() / "Videos"
SRC = Path(sys.argv[1]) if len(sys.argv) > 1 else VIDEOS / "Captures"
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else VIDEOS / "Captures Compressed"
MBPS = 6


def tool(name):
    found = shutil.which(name) or next(iter(glob.glob(os.path.expandvars(
        rf"%LOCALAPPDATA%\Microsoft\WinGet\Packages\Gyan.FFmpeg*\*\bin\{name}.exe"))), None)
    if not found:
        sys.exit(f"{name} not found")
    return found


FFMPEG, FFPROBE = tool("ffmpeg"), tool("ffprobe")


def output_path(src):
    """Captures/Foo.mp4 -> Captures Compressed/Foo compressed.mp4"""
    return OUT / src.relative_to(SRC).with_name(f"{src.name[:-4]} compressed.mp4")


def run(args):
    return subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace")


def probe(path):
    r = run([FFPROBE, "-v", "error", "-show_streams", "-show_format", "-of", "json", str(path)])
    data = json.loads(r.stdout or "{}")
    streams = data.get("streams", [])
    video = next((s for s in streams if s["codec_type"] == "video"), None)
    if not video:
        raise RuntimeError(f"no readable video: {r.stderr.strip()[-200:]}")
    return {
        "frames": int(video.get("nb_frames", 0)),
        "duration": float(data["format"]["duration"]),
        "audio": sum(s["codec_type"] == "audio" for s in streams),
    }


def encode(src, part):
    r = run([
        FFMPEG, "-hide_banner", "-v", "error", "-nostdin", "-y", "-i", str(src),
        "-map", "0:v:0", "-map", "0:a?", "-map_metadata", "0",
        "-c:v", "hevc_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "vbr",
        "-b:v", f"{MBPS}M", "-maxrate", f"{MBPS * 1.6}M", "-bufsize", f"{MBPS * 2}M",
        "-spatial-aq", "1", "-temporal-aq", "1", "-rc-lookahead", "32",
        "-bf", "3", "-b_ref_mode", "middle", "-fps_mode", "passthrough", "-tag:v", "hvc1",
        "-c:a", "copy", "-movflags", "+faststart", str(part)])
    if r.returncode:
        raise RuntimeError(f"encode failed: {r.stderr.strip()[-300:]}")


def verify(src, part, dest):
    """Check the new file against the original, then give it its final name."""
    a, b = probe(src), probe(part)
    if abs(a["frames"] - b["frames"]) > 2:
        raise RuntimeError(f"frame count {a['frames']} -> {b['frames']}")
    if abs(a["duration"] - b["duration"]) > 0.25:
        raise RuntimeError(f"duration {a['duration']:.2f} -> {b['duration']:.2f}")
    if a["audio"] != b["audio"]:
        raise RuntimeError(f"audio tracks {a['audio']} -> {b['audio']}")
    r = run([FFMPEG, "-v", "error", "-nostdin", "-xerror", "-i", str(part),
             "-map", "0", "-fps_mode", "passthrough", "-enc_time_base", "demux", "-f", "null", "-"])
    if r.returncode:
        raise RuntimeError(f"does not play cleanly: {r.stderr.strip()[-300:]}")
    status = "ok"
    if part.stat().st_size >= src.stat().st_size * 0.95:
        shutil.copyfile(src, part)  # already small; keep the original quality
        status = "copied (already small)"
    stat = src.stat()
    os.utime(part, (stat.st_atime, stat.st_mtime))
    os.replace(part, dest)
    return status


def main():
    # Keep Windows awake while this runs (cleared automatically on exit).
    ctypes.windll.kernel32.SetThreadExecutionState(0x80000001)
    OUT.mkdir(parents=True, exist_ok=True)
    clips = sorted(SRC.rglob("*.mp4"))
    todo = [c for c in clips if not output_path(c).exists()]
    print(f"{len(clips)} clips, {len(todo)} to do", flush=True)
    start, results = time.time(), []

    def finish(src, part, dest):
        try:
            status = verify(src, part, dest)
        except Exception as e:
            part.unlink(missing_ok=True)
            status = f"FAILED {e}"
        results.append((src, dest, status))
        if status != "ok" or len(results) % 25 == 0:
            print(f"[{len(results)}/{len(todo)}] {(time.time() - start) / 60:.0f} min  "
                  f"{src.name}: {status}", flush=True)

    with ThreadPoolExecutor(2) as pool:  # verify on the CPU while the GPU encodes the next clip
        for src in todo:
            dest = output_path(src)
            dest.parent.mkdir(parents=True, exist_ok=True)
            part = dest.with_name(dest.stem + ".part.mp4")
            try:
                encode(src, part)
            except Exception as e:
                part.unlink(missing_ok=True)
                results.append((src, dest, f"FAILED {e}"))
                print(f"{src.name}: FAILED {e}", flush=True)
                continue
            pool.submit(finish, src, part, dest)

    failed = [r for r in results if r[2].startswith("FAILED")]
    with open(OUT / "compression-report.csv", "a", newline="", encoding="utf-8-sig") as f:
        w = csv.writer(f)
        for src, dest, status in results:
            w.writerow([src, src.stat().st_size, dest.stat().st_size if dest.exists() else "", status])
    done = [(c, output_path(c)) for c in clips if output_path(c).exists()]
    before = sum(a.stat().st_size for a, _ in done) / 2**30
    after = sum(b.stat().st_size for _, b in done) / 2**30
    print(f"DONE {len(done)}/{len(clips)} clips, {len(failed)} failed, "
          f"{before:.1f} GB -> {after:.1f} GB, {(time.time() - start) / 60:.0f} min", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
