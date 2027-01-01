<img src="src/assets/logo.png" width="96" height="96" alt="">

# MEGAN

A private Windows library for your gaming clips. MEGAN indexes the folders you choose, works out which game each clip is
from with an AI model that runs on your own PC, and lets you browse, search and organise the result. It can also record
them: press a hotkey while you play to save the last 15 seconds, 30 seconds, 1 minute or 2 minutes.

**[See the website](https://megan-clips.pages.dev)**

**Your videos are never changed.** Games, tags, favourites and collections are database records. MEGAN only reads the
original files; everything it makes lives in `%LOCALAPPDATA%\app.megan.library`, apart from clips you record. The only
time a video leaves its folder is when you delete it yourself, and then it goes to the Windows Recycle Bin.

## How to use MEGAN

1. **Install it.** Download `MEGAN_1.3.4_x64-setup.exe` from [the website](https://megan-clips.pages.dev)
   or [Releases](https://github.com/ShriyansJ/Megan_Clips/releases/latest) and run it.
   If Windows SmartScreen stops it, click **More info → Run anyway**. MEGAN also needs FFmpeg to read and save
   video. If you don't have it, MEGAN downloads it by itself the first time it opens (about 120 MB); if you do, it uses
   yours. Choose a different copy under **Settings → AI and processing → FFmpeg**.
2. **Create your account.** On first open, choose a username, email and password, then save the recovery code it shows
   you: it's the only way back in if you forget your password. The account is kept on this PC and never uploaded. Tick
   **Keep me signed in** if you don't want to type your password each time.
3. **Add your clips.** Click **Choose clips folders**. Hold **Ctrl** to pick several at once. MEGAN reads the videos in
   all of them and makes thumbnails; it never moves, renames or changes them. Add more later in **Settings**. No clips
   yet? Click **Make a clips folder** and MEGAN sets one up for the clips you record.
4. **Let the AI sort them (optional).** Open **AI Processing** and install the model, a one-time 610 MB download from
   Hugging Face. Clips are then sorted by game on your own PC. Check the ones marked for review.
5. **Browse and organise.** Search, filter by game, sort by date, size, length, name or game, heart your favourites
   and group clips into **Collections**. Click a
   clip to play it. In Valorant clips, **Highlights** finds your kills: click a mark on the seek bar to watch one, **H** jumps to the next and **Shift+H** to the one before.
6. **Record clips while you play.** Go to **Clipping → Recorder** and click **Turn on clipping**. Then press:

   | Key | Saves the last |
   |---|---|
   | **Alt+F8** | 15 seconds |
   | **Alt+F9** | 30 seconds |
   | **Alt+F11** | 1 minute |
   | **Alt+F12** | 2 minutes |

   A small "Clip saved" notice appears, and within a second or two the clip is in `Videos\MEGAN Clips` and in **Saved
   Clips**, ready to watch. Once you stop playing it's compressed so it takes about a third of the space, and the
   smaller file takes its place. That waits because it would cost your game frames.

   **Record a whole match.** Press **Alt+F7** (or **Start recording** on the Recorder page, or in the tray menu) and
   MEGAN keeps everything from then on until you press it again, however long, showing the time and size as it goes. The
   recording is saved in a `Recordings` folder inside your clips folder, compressed the same way, and listed in
   **Recordings**, apart from your clips. Anything else you keep in a folder called Recordings, like OBS's, shows there too. It stops and saves by itself if the game closes, your disk is nearly full, or after 8 hours,
   and closing MEGAN saves it first. Your clip hotkeys keep working while it records.
7. **Change how it records.** **Hotkeys** lets you pick any key and type any length (5 seconds to 10 minutes), and the
   key that starts and stops a recording.
   **Clip Settings** has quality, size, aspect ratio (the game's own, or 16:9 by stretching, black bars or cropping),
   frame rate, sound, which microphone to use and how loud, compression and where clips go.
   **Clip with my voice** (under Voice, on from the start) saves the last 30 seconds when you say "Megan, clip that".
   You say it three times first so it learns your voice, and after that nobody else's voice will save a clip. It uses
   Windows' own English speech recognition and a 26 MB voice model downloaded once, and everything stays on your PC.
8. **Trim a clip.** Open it, press **T** (or the scissors), drag the two ends on the strip under the video, and click
   **Save trimmed copy**. The original stays as it was.
   **Post it on Discord.** Press **D** (or the paper plane), pick your upload limit, and MEGAN makes a copy that fits and
   copies it for you: press **Ctrl+V** in Discord to attach it.
   To skip the pasting, add a channel once under **Settings → General → Discord → Channels to post in** (or **Add a
   channel** in the same window): paste a webhook link from the server's **Integrations → Webhooks**. Then choose
   that channel in **Send to**, add a message if you like, and MEGAN posts the clip there itself. The webhook link
   stays in MEGAN's database on your PC and is only ever sent to Discord.
   **Show it on your Discord profile.** Turn on **Settings → General → Show on my Discord profile**, and while MEGAN
   clips your profile shows which game you're playing, how long for and how many clips you've saved. When you clip a whole
   screen, that's the game in front on it. Turn on **Name the apps I use too** to show other apps as well: only ever their
   name, never their window's title. MEGAN tells the Discord app on your PC through its local pipe, and it goes from your
   profile when clipping stops.
   **Make clips smaller.** Right-click any clips (or select them all) and choose **Make smaller copies**, or use the button
   in **Storage Manager**. MEGAN makes smaller copies in `Videos\MEGAN Compressed` one at a time, pausing while you play,
   then tells you where the copies and the originals are. The originals are never touched: delete them yourself once
   you're happy with the copies, or keep both. If Windows won't let MEGAN write in Videos, the copies go in a
   `MEGAN Compressed` folder in your user folder instead. **Storage Manager** always lists where your copies are, and
   right-clicking a clip that has one offers **Show smaller copy**.
   **Find damaged clips.** In **Storage Manager**, under **Damaged clips**, MEGAN plays every clip through in the
   background and lists any that won't open, stop early or break up, with roughly where. Clips are only read. Click one to
   watch it from just before the damage, then bin it, or press the tick if it's fine. It pauses while you play and carries
   on if you close MEGAN. A glitch of a single frame can be missed, and damage can't be repaired.
   **Delete clips.** Point at a clip and click the bin, right-click it and choose **Move to Recycle Bin**, or select some
   and press **Delete**. MEGAN asks first, then moves them to the Windows Recycle Bin, never deleting anything outright.
   Put a clip back from the Recycle Bin and it returns to MEGAN with its tags, favourites and collections.
9. **Keep it running.** Closing the window while clipping is on keeps MEGAN in the tray by the clock, so the hotkeys
   still work. Right-click the tray icon to save a clip or quit. **Settings → General → Start with Windows** opens MEGAN
   when you turn your PC on, quietly by the clock if clipping is on.
10. **Stay up to date.** When you open MEGAN and a new version is out, it updates itself: it closes for a moment and opens
    again, with your library and settings as they were. It never does this while a game is open. A version that comes
    out while MEGAN is open shows in the sidebar; click **Update** or just open MEGAN next time. Settings → General →
    Updates turns updating by itself off, checks by hand, or stops checking. After an update, MEGAN shows what changed,
    including every version you skipped; **See what's new** in the same place shows them all again.

**Monthly Recap.** Under **Discover → Monthly Recap**, each month gets a page of your real clips: how many you made, your
clip of the month, a calendar of the days you clipped, the games you played, the time of day you clip most and your best
rounds. Once a month is over, Overview says its recap is ready. **Share** turns the month into a picture with Megan behind
it, square for a post or tall for a story: save it, or copy it and paste it straight into Discord.

**Year in Review.** Under **Discover → Year in Review**, the whole year at once: your clip of the year, your best month,
every day you clipped, the games you played most and your best rounds, compared with the year before. Through December,
Overview tells you it's there. It has a **Share** picture too.

**Surprise me.** The button beside the search box plays random clips one after another, each once before any comes round
again. Press **N** to skip one, or turn on **Favourites only**. Recordings of whole matches are left out.

**Clip Showdown.** Under **Discover → Clip Showdown**, two clips play side by side and you pick the better one: click it, or
press **←** or **→**. **↓** skips to two others and **Ctrl+Z** takes a pick back. Point at a clip to hear it. Your picks build
your own top 10, for every game or just one, which **Save as collection** keeps. Beating a good clip counts for more than
beating a weak one, and MEGAN chooses who meets next so good clips climb quickly.

**Make it yours.** Settings is split into tabs, and the search box at the top finds any setting. Click a
sidebar section's name to fold it away; MEGAN remembers which are open. To rename a clip, right-click it and choose
**Rename**, press F2, or click the pencil in the viewer: the file on your PC is renamed too, and its tags, favourite and
collections stay with it. Settings →
Appearance changes the app's name and picture, and its colours: cherry, rose, violet,
ocean, ice, mono or any colour you pick, on a tinted, neutral or black background. When MEGAN opens, its cherry eye opens and
takes you through it to a sharp photo of Megan. The name shrinks into its place in the sidebar, and the photo softens into the
background behind every page. From there the photo changes every
10 to 15 seconds, and if Colours from her photo is on, buttons and highlights take their colour from it: blue with a blue photo, pink
with a pink one. Settings → Megan → Opening photo picks what the opening shows: a different sharp photo each time, one
photo of Megan every time, or a picture of your own. Overview also shows a sharp photo of her beside your latest clip, a
different one each day. Something drifts across the window for the time of year: snow in December, hearts in February,
cherry blossom in March, fireworks in July, autumn leaves and bats in October, and something for every month in
between. When you've been away for a few minutes, a screensaver fills the screen with her photos and the time, and
moving the mouse brings MEGAN back. Neither runs while a game is open. Each of these can be turned off in Settings → Megan.

**Good to know.** Needs Windows 10 or 11 (64-bit) and a graphics card with a video encoder, which nearly all have. While a game or anything
fullscreen is open, MEGAN pauses sorting your library and making clips smaller, so your game gets the whole PC, and
carries on when you stop. To let it keep working while you play, turn on Settings → AI and processing → **Keep working
while I play**. If
Windows hides a fullscreen game from recorders, MEGAN records the screen it's on instead, only while the game is in front;
messages that pop up over the game are then in the clip, and the mouse pointer isn't. If the Recorder still says the picture
is black, switch the game to borderless, or untick **Disable fullscreen optimisations** under Properties → Compatibility
for the game's .exe.
If MEGAN says Windows won't let it save in a folder, Windows Security's Controlled folder access is blocking it: allow
MEGAN under Virus & threat protection → Ransomware protection, or choose another folder in **Clip Settings**. If you
haven't chosen a folder, MEGAN saves to `MEGAN Clips` in your user folder instead.
Your account locks MEGAN's window; it doesn't encrypt your videos or library files, which anyone signed in to your
Windows account can still open.

## Build it

Needs Node 20+, Rust (MSVC toolchain) and the Visual Studio C++ build tools.

```
npm install
npm run app          # run in development
npm run package      # release build and installer
npm run release               # the same, signed for updating, plus latest.json for the GitHub release
npm run bump -- 1.2.11        # set a new version everywhere it's written
npm test                      # interface tests
cd src-tauri && cargo test
```

Every push and pull request runs the type check, both sets of tests and the build on GitHub
(`.github/workflows/checks.yml`). It never builds an installer or signs anything.

To change the installer and shortcut icon too, replace `assets/icon.png`, run `npx tauri icon assets/icon.png`, and rebuild.
Their name is `productName` in `src-tauri/tauri.conf.json`.

Set `MEGAN_DATA_DIR` to run against a throwaway library, and `MEGAN_LOG=debug` for detailed logs.

**Releasing an update.** Raise the version with `npm run bump -- <version>`, which sets it in `tauri.conf.json`,
`Cargo.toml`, `package.json`, both lockfiles and the download line above. Write what changed at the top of
`CHANGELOG.md` under `## <version> · <date>`: MEGAN shows those notes after it updates (every version you skipped,
newest first), and they become the release notes. Then run `npm run release`. The release stops if the versions
disagree or the changelog has no entry for this one. It needs the updater's private key, `~/.tauri/megan-updater.key` (or `MEGAN_UPDATER_KEY`): keep it
safe and private, because every installed copy only accepts updates signed with it, and a lost key means everyone has to
download the next version by hand. Upload the installer and `latest.json` to a release tagged `v<version>`. To try an
update without publishing, serve a `latest.json` yourself and point `MEGAN_UPDATE_URL` at it.

**The website.** `website` is all of [megan-clips.pages.dev](https://megan-clips.pages.dev), in plain HTML, CSS and
JavaScript: open `website/index.html` to see it, and change its files directly. It hands out its own copy of the installer.
To put it online, sign in to Cloudflare once with `npx wrangler login`, then run
`node website/publish.mjs "<path to the installer>"`. For a new version of MEGAN, first change the version number and the
download links in `website/index.html`; it stops if they don't match the installer.

## How it works

| Part | Where | What it does |
|---|---|---|
| Interface | `src/` | React, Tailwind and Zustand. Lists are virtualised, so only visible clips are drawn. |
| Commands | `src-tauri/src/commands/` | Everything the interface can ask for, a file for each area. Runs off the window's thread. |
| Library | `library.rs` | Scans folders, notices new, changed, moved and deleted files, and watches for recordings. |
| Media | `media.rs` | FFmpeg: details, thumbnails, filmstrips, and playback copies for formats Windows can't play. |
| FFmpeg | `ffmpeg.rs` | Downloads one fixed FFmpeg build from GitHub if the PC has none, and checks its SHA-256 before using it. |
| Compressing | `recorder/shrink.rs` | Makes each saved clip smaller once you've stopped playing, and stops if you start again. What's left is kept in SQLite. |
| Smaller copies | `copies.rs` | Makes smaller copies one at a time, in their own folder, and remembers where each one went. |
| Game art | `steam.rs` | Uses the artwork and logos Steam already keeps on your PC for the Game Library. Nothing is downloaded. |
| Damaged clips | `checks.rs` | Plays clips through one at a time when you ask, and remembers which ones have something wrong. |
| Queue | `queue.rs` | Background jobs, stored in SQLite so they survive closing the app or a crash. |
| Clipping | `recorder/` | Windows.Graphics.Capture to a hardware H.264 encoder, WASAPI sound, and a replay buffer written to files in the cache, so it costs almost no memory. A recording tells that buffer to keep everything from where it started, so it needs no second encoder. |
| AI | `ai/` | OpenCLIP ViT-B/32 through ONNX Runtime, Windows OCR, and the scoring in `classify.rs`. |
| Highlights | `highlights.rs` | Reads the Valorant kill feed from the picture. No AI model involved. |
| Account | `account.rs` | Your sign-in. Passwords and recovery codes are stored as Argon2id hashes. Until you sign in, the window can't use any other command. |
| Clip Showdown | `src/lib/pick.ts`, `commands/showdown.rs` | Your picks are kept in the database. The ranking is worked out from all of them at once (a Bradley-Terry model), so the order you picked in doesn't matter. |
| Posting | `webhooks.rs` | Posts a Discord-sized copy to a channel through its webhook. Only Discord's own addresses are accepted, and the link never reaches the window. |
| Discord | `presence.rs` | Rich Presence through the Discord app's local pipe, only while clipping and only when turned on. |
| What's new | `whats_new.rs` | Shows the notes in `CHANGELOG.md` (built into the app) for every version since the one you last opened. |
| Updates | `updates.rs` | Checks the latest GitHub release as MEGAN opens and installs it, only if it's signed with MEGAN's updater key. |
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
kills. Press **H** in the player to jump to the next kill, or **Shift+H** for the one before.
