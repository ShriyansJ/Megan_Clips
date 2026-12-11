<img src="src/assets/logo.png" width="96" height="96" alt="">

# MEGAN

A private Windows library for your gaming clips. MEGAN indexes the folders you choose, works out which game each clip is
from with an AI model that runs on your own PC, and lets you browse, search and organise the result.

**Your videos are never changed.** Games, tags, favourites and collections are database records. MEGAN only reads the
original files; everything it makes lives in `%LOCALAPPDATA%\app.megan.library`.

## Use it

Build the installer (below) or run `src-tauri/target/release/bundle/nsis/MEGAN_0.1.0_x64-setup.exe`, choose your clips
folder, then install the AI model from **AI Processing**. That is a one-time 610 MB download from Hugging Face and the only
time MEGAN uses the network.

Needs Windows 10 or 11 (64-bit) and [FFmpeg](https://ffmpeg.org/download.html) (`winget install Gyan.FFmpeg`). MEGAN
finds FFmpeg on your PATH, or you can point to it in Settings. Recognition uses the GPU through DirectML, or the CPU.

**Make it yours.** Settings → Appearance changes the app's name and picture, in the app and on the taskbar. Shortcuts and
the installer keep the ones they were built with.

## Build it

Needs Node 20+, Rust (MSVC toolchain) and the Visual Studio C++ build tools.

```
npm install
npm run app          # run in development
npm run package      # release build and installer
cd src-tauri && cargo test
```

To change the installer and shortcut icon too, replace `assets/icon.png`, run `npx tauri icon assets/icon.png`, and rebuild.
Their name is `productName` in `src-tauri/tauri.conf.json`.

Set `MEGAN_DATA_DIR` to run against a throwaway library, and `MEGAN_LOG=debug` for detailed logs.

## How it works

| Part | Where | What it does |
|---|---|---|
| Interface | `src/` | React, Tailwind and Zustand. Lists are virtualised, so only visible clips are drawn. |
| Commands | `src-tauri/src/commands.rs` | Everything the interface can ask for. Runs off the window's thread. |
| Library | `library.rs` | Scans folders, notices new, changed, moved and deleted files, and watches for recordings. |
| Media | `media.rs` | FFmpeg: details, thumbnails, filmstrips, and playback copies for formats Windows can't play. |
| Queue | `queue.rs` | Background jobs, stored in SQLite so they survive closing the app or a crash. |
| AI | `ai/` | OpenCLIP ViT-B/32 through ONNX Runtime, Windows OCR, and the scoring in `classify.rs`. |
| Highlights | `highlights.rs` | Reads the Valorant kill feed from the picture. No AI model involved. |
| Database | `db.rs`, `schema*.sql` | SQLite in WAL mode, settings, backup and restore. An older library is copied to `backups/` before it is upgraded. |

**Recognising a game.** Frames from across the clip are compared with descriptions of each game. Words read off the
screen, the recorder's window title, the filename and clips you corrected add evidence, and the total becomes one confidence
score. By default 90% and up is sorted automatically, 70–89% is flagged for review, and anything lower stays Unsorted. Open
**Why?** beside a clip's confidence to see the evidence. A filename alone can't sort a clip.

**Learning.** Corrections are kept as examples. Clips that look alike, or were recorded from the same window, are scored
again straight away without decoding the video a second time.

**Search.** The same stored frames power AI Search and Similar Clips.

**Highlights.** In clips sorted under Valorant, MEGAN finds the kill feed, keeps the rows outlined in yellow (your own
kills) and groups them into rounds. The III, IV, V and VI badges show kills from before the recording started, so a clip
of the last two kills of an ace still counts as an ace. Past six the badges aren't told apart, so those show as 7K+. Kills
by teammates you're spectating are left out. A clip recorded without the yellow outline has nothing to go on and shows no
kills. Press **H** in the player to jump to the next kill.
