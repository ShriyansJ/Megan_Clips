<img src="src/assets/logo.png" width="96" height="96" alt="">

# MEGAN

A private Windows library for your gaming clips. MEGAN indexes the folders you choose, works out which game each clip is
from with an AI model that runs on your own PC, and lets you browse, search and organise the result. It can also record
them: press one of four hotkeys while you play to save the last 15 seconds, 30 seconds, 1 minute or 2 minutes.

**Your videos are never changed.** Games, tags, favourites and collections are database records. MEGAN only reads the
original files; everything it makes lives in `%LOCALAPPDATA%\app.megan.library`, apart from clips you record.

## How to use MEGAN

1. **Install it.** Download `MEGAN_1.0.2_x64-setup.exe` from [Releases](https://github.com/ShriyansJ/Megan_Clips/releases/latest)
   and run it. If Windows SmartScreen stops it, click **More info → Run anyway**. MEGAN also needs FFmpeg: run
   `winget install Gyan.FFmpeg` in a terminal (or point to your own copy in **Settings**).
2. **Add your clips.** On first open, click **Choose clips folder**. MEGAN reads your videos and makes thumbnails; it
   never moves, renames or changes them. Add more folders later in **Settings**.
3. **Let the AI sort them (optional).** Open **AI Processing** and install the model, a one-time 610 MB download and the
   only time MEGAN uses the internet. Clips are then sorted by game on your own PC. Check the ones marked for review.
4. **Browse and organise.** Search, filter by game, heart your favourites and group clips into **Collections**. Click a
   clip to play it. In Valorant clips, **Highlights** finds your kills and **H** jumps to the next one.
5. **Record clips while you play.** Go to **Clipping → Recorder** and click **Turn on clipping**. Then press:

   | Key | Saves the last |
   |---|---|
   | **Alt+F8** | 15 seconds |
   | **Alt+F9** | 30 seconds |
   | **Alt+F11** | 1 minute |
   | **Alt+F12** | 2 minutes |

   A small "Clip saved" notice appears, and the clip lands in `Videos\MEGAN Clips` and in **Saved Clips**. Clips are
   compressed automatically so they take about a third of the space.
6. **Change how it records.** **Hotkeys** lets you pick any key and type any length (5 seconds to 10 minutes).
   **Clip Settings** has quality, frame rate, sound, which microphone to use and how loud, compression and where clips go.
7. **Trim a clip.** Open it, press **T** (or the scissors), drag the two ends on the strip under the video, and click
   **Save trimmed copy**. The original stays as it was.
8. **Keep it running.** Closing the window while clipping is on keeps MEGAN in the tray by the clock, so the hotkeys
   still work. Right-click the tray icon to save a clip or quit.

**Make it yours.** Settings → Appearance changes the app's name and picture.

**Good to know.** Needs Windows 10 or 11 (64-bit) and a graphics card with a video encoder, which nearly all have. If the
Recorder says the picture is black, the game is in exclusive fullscreen; switch it to borderless or windowed.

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
| Clipping | `recorder/` | Windows.Graphics.Capture to a hardware H.264 encoder, WASAPI sound, and a replay buffer in memory. |
| AI | `ai/` | OpenCLIP ViT-B/32 through ONNX Runtime, Windows OCR, and the scoring in `classify.rs`. |
| Highlights | `highlights.rs` | Reads the Valorant kill feed from the picture. No AI model involved. |
| Database | `db.rs`, `schema*.sql` | SQLite in WAL mode, settings, backup and restore. An older library is copied to `backups/` before it is upgraded. |

**Recognising a game.** Frames from across the clip are compared with descriptions of each game. Words read off the
screen, the recorder's window title, the filename and clips you corrected add evidence, and the total becomes one confidence
score. By default 90% and up is sorted automatically, 70–89% is flagged for review, and anything lower stays Unsorted. Open
**Why?** beside a clip's confidence to see the evidence. A filename alone can't sort a clip.

**Clipping.** Nothing is injected into games: the picture comes from Windows, as it does for Game Bar. Games are found from
the list Windows keeps for Game Mode, plus anything in a Steam library. Picture and sound are placed on the same clock, and the
last picture is repeated when nothing moves, so clips play at a steady speed. FFmpeg only runs for a moment, to write the
file. AI work waits while the game being clipped is in front. Tested on NVIDIA; AMD and Intel use the same Windows interface.

**Learning.** Corrections are kept as examples. Clips that look alike, or were recorded from the same window, are scored
again straight away without decoding the video a second time.

**Search.** The same stored frames power AI Search and Similar Clips.

**Highlights.** In clips sorted under Valorant, MEGAN finds the kill feed, keeps the rows outlined in yellow (your own
kills) and groups them into rounds. The III, IV, V and VI badges show kills from before the recording started, so a clip
of the last two kills of an ace still counts as an ace. Past six the badges aren't told apart, so those show as 7K+. Kills
by teammates you're spectating are left out. A clip recorded without the yellow outline has nothing to go on and shows no
kills. Press **H** in the player to jump to the next kill.
