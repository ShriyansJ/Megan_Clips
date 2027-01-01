# What's new in MEGAN

Each version's notes, newest first. MEGAN shows the ones you haven't seen after it updates, and `npm run release` uses the entry for the version it builds.

## 1.3.4 · 2027-01-01

Your frame rate no longer drops after you save a clip.

- MEGAN made each clip smaller on your graphics card right after saving it, which could cost a fifth or more of your frames for several seconds. That now waits until you've stopped playing, and stops if you go back to a game part-way. If you close MEGAN first, it carries on next time.
- Clips still show up within a second or two, with a thumbnail. They stay at full size until you stop playing, so a long session takes more disk space for a while.
- Saving a clip writes less to your disk while you play, and the Clip saved card does less work while it's on screen.
- If your taskbar hides itself, MEGAN no longer takes any maximised window, like Discord or a browser, for a fullscreen game. Before, it held back its background work until you closed or shrank it.
- If you turned on **Keep working while I play** in Settings → AI and processing, clips are still made smaller during your game. Turn it off for the best frame rate.

## 1.3.3 · 2027-01-01

Your Discord profile says what you're really clipping.

- When MEGAN clips your whole screen, your profile now names the game you're playing, instead of only saying "Clipping the screen". Each game keeps its own time and count of clips, even if you look away for a few minutes.
- New in Settings → General: **Name the apps I use too**. Your profile then says Clipping Firefox, for example, while that's in front. Only the app's name is shown, never what you're doing in it. It's off until you turn it on.
- Remove a clip hotkey you don't want, along with its length: press the X beside it on the Hotkeys page. You can have one to four, and add one back with Add a hotkey.
- Fixed: after the PC went to sleep, MEGAN could stop recording the picture without noticing, while the sound kept filling its memory and your disk. It now notices within seconds and starts again.
- Fixed: Megan's photo was missing from the profile, with a question mark in its place.
- The Get MEGAN button on your profile opens the website.

## 1.3.2 · 2026-12-22

A new opening.

- MEGAN's eye opens, looks around, then takes you through it into her photo. The name rises across the window and shrinks into its place in the sidebar as your library slides in.
- It uses the opening photo you chose and the name you gave the app, as before. Click or press any key to skip it, or turn it off in Settings → Megan.

## 1.3.1 · 2026-12-22

Better clips of fullscreen games.

- Some games in fullscreen could come out black, with only the mouse pointer showing. When that happens, MEGAN now notices within a few seconds and records the screen the game is on instead. Nothing is added to the game itself.
- It only does this while the game is in front, so switching to another window never puts your desktop in a clip. Messages that pop up over the game are in the clip though, and the mouse pointer isn't.
- The same goes for clipping your whole screen, which could freeze on the desktop behind a fullscreen game.
- A few older games in exclusive fullscreen still can't be recorded. The Recorder page says so, and what to change: switch the game to borderless, or untick Disable fullscreen optimisations for it in Windows.

## 1.3.0 · 2026-12-21

Two new ways to enjoy your clips: Surprise me and Clip Showdown.

- **Surprise me**, beside the search box on every page, plays random clips one after another. Every clip gets a turn before any comes round again. Press N to skip, or turn on Favourites only to keep it to the clips you've hearted.
- **Clip Showdown**, under Discover, puts two clips side by side and you pick the better one: click it, or press the left or right arrow. Keep going and your own top 10 builds up.
- Point at a clip in a showdown to hear it. Can't decide? Press the down arrow for two others. Ctrl+Z takes your last pick back.
- Choose one game, your favourites, or only your best rounds, and save your top 10 as a collection.
- Going to the next clip in full screen now stays in full screen.

## 1.2.19 · 2026-12-20

Find damaged clips in your library.

- In Storage Manager, under Damaged clips, MEGAN can play every clip through in the background and list any that won't open, stop early or break up, with roughly where. Your clips are only read, never changed.
- Click a clip in the list to watch it from just before the damage. Then move it to the Recycle Bin, or press the tick if it's fine.
- It pauses while you play, and carries on next time if you close MEGAN. A big library can take an hour or more.
- It also points out clips that versions 1.2.9 to 1.2.17 may have spoiled by saving them soon after another one.
- Damage can't be repaired, and a glitch of a single frame can be missed.

## 1.2.18 · 2026-12-20

Clips show up within a second or two, and clips saved close together no longer come out damaged.

- Clips and recordings appear in your library straight after you save them, with a thumbnail moments later, even while you're still in your game. They're full size at first, then made smaller in the background. You can watch, rename or delete them meanwhile.
- Fixed clips that could be damaged, or fail to save, when you'd saved another one shortly before.
- MEGAN now downloads FFmpeg by itself if you don't have it (about 120 MB), so there's nothing to install by hand. If you have your own copy, it uses that.
- Start with Windows is now in Settings → General too, as well as in Clip Settings.
- On the Storage page, move large files and duplicates to the Recycle Bin with the bin button beside each one.

## 1.2.17 · 2026-12-15

Fixes MEGAN getting stuck on its loading screen, and updates that stopped with "Insufficient permissions to close MEGAN".

- 1.2.15 and 1.2.16 could stay on the loading screen for good when they opened. MEGAN opens normally again.
- Updates no longer stop with "Insufficient permissions to close MEGAN" when antivirus such as McAfee has MEGAN's file open. The installer now only waits for MEGAN itself to close.

## 1.2.16 · 2026-12-15

Scan now tells you what it found.

- Scan now, in Import Queue and in Settings → Library, now says what it found, like "Scanned 1 folder: no new clips." or "found 3 new clips". A scan usually takes a moment, so before this it looked like the button did nothing.

## 1.2.15 · 2026-12-15

Post clips straight to a Discord channel, and see what's new after every update.

- In Post on Discord (D), choose a channel under Send to, add a message if you like, and MEGAN posts the clip there itself. Add a channel once with a webhook link from the server's Integrations → Webhooks, in the same window or under Settings → General → Discord.
- The webhook link stays on your PC and is only ever sent to Discord. Posts never ping anyone.
- After MEGAN updates, it shows what changed, including every version you skipped. See it again any time under Settings → General → Updates.

## 1.2.14 · 2026-12-15

Your Discord profile shows the new photo of Megan when you share what you're clipping.

Discord kept showing the old picture because it saves its own copy. From now on, a new picture shows up with the release that brings it.

## 1.2.13 · 2026-12-15

A new photo of Megan for MEGAN's icon and built-in picture: in the taskbar, Start menu, sidebar and sign-in screen, and on your Discord profile when you share what you're clipping.

If you chose your own app picture in Settings, you keep it.

## 1.2.12 · 2026-12-15

Show what you're clipping on your Discord profile.

- Turn on Settings → General → Show on my Discord profile. While MEGAN clips a game, your profile shows which game, how long you've played and how many clips you've saved. While you record, it says so.
- It goes from your profile as soon as clipping stops, you turn it off, or MEGAN closes. It never names apps such as your browser or chats.
- MEGAN only talks to the Discord app on your PC. Nothing else is shared.

## 1.2.11 · 2026-12-15

Record whole matches, not just clips.

- Press Alt+F7 (or use the Recorder page or the tray menu) to start recording, and again to stop and save. You can change the key on the Hotkeys page.
- Recordings are kept apart from your clips, in a Recordings folder and on their own Recordings page.
- While recording, MEGAN shows how long it's been and how big the recording is so far.
- A recording stops and saves itself when the game closes, after 8 hours, or before your disk fills up. Quitting MEGAN saves it first.
- Sort clips and recordings by date added or by game, as well as by date, length and size.

## 1.2.10 · 2026-12-14

Clips taller than 16:9, like 4:3 clips from games played at a stretched resolution, now fit in the viewer with the play bar showing underneath. Before, the picture could be taller than the window and push the play bar off the bottom of the screen.

## 1.2.9 · 2026-12-14

Clip with your voice: say "Megan, clip that" and the last 30 seconds are saved, ending as you say it, so your words are in the clip. It's on from the start. Open Clip Settings, then Voice, and click Learn my voice: MEGAN downloads a 26 MB voice model once, then you say the phrase three times. After that only your voice saves a clip. Everything is heard and checked on your PC, and you can turn it off in the same place.

Choose the shape of your clips under Clip Settings, then Video, then Aspect ratio: Game aspect ratio (as before), Stretch to fit 16:9, Fit 16:9 with black bars, or Crop to 16:9.

The recording MEGAN keeps for clipping is now held on disk instead of in memory.

## 1.2.8 · 2026-12-13

Rename clips: right-click a clip and choose Rename, select it and press F2, or click the pencil in the viewer. The file on your PC is renamed too, in the same folder, and the clip keeps its tags, favourite, game and collections.

MEGAN tells you straight away if Windows won't allow a name, and never overwrites another file: if the name is taken, it says so and nothing changes. You can even rename a clip while it's playing.

## 1.2.7 · 2026-12-13

A tidier MEGAN.

Settings is split into tabs: General, Library, Appearance, Megan, and AI and processing. The Find a setting box at the top searches all of them at once, and knows other words too, so "snow" finds Seasons and "hotkey" finds Hotkeys. Settings opens on the tab you were last on.

The sidebar folds up: click Library, Clipping, Discover or System to open or close it. Only Library starts open, and MEGAN remembers the rest. The page you're on always stays in view, and a closed section shows a dot when something inside needs a look.

Colours from her photo now sits in Settings → Appearance, next to the colour scheme.

## 1.2.6 · 2026-12-13

Your own colours: Settings → Appearance → Colour scheme. Pick cherry, rose, violet, ocean, ice or mono, or click the rainbow circle for any colour you like. Buttons, highlights, menus, the clip viewer and the backgrounds all change with it, and text stays easy to read whatever you choose. Best rounds stay honey, and problems stay orange.

Background: Tinted takes a hint of your colour, Neutral is plain grey, and Black is the darkest, for OLED screens.

Each PC keeps its own choice, so a friend can have blue while you keep cherry. Picking a colour turns off Colours from her photo; turn it back on in Settings → Megan whenever you like.

## 1.2.5 · 2026-12-12

MEGAN updates itself: from now on, when you open MEGAN and a newer version is out, it installs it straight away, closes for a moment and opens again with everything as it was. It never does this while a game is open. Turn it off in Settings → Updates → Update when it opens.

Delete clips: point at a clip and click the bin, right-click and choose Move to Recycle Bin, select several and click Delete, or press the Delete key, in the viewer too. MEGAN asks first and moves them to the Windows Recycle Bin, never deleting anything outright. Put a clip back from the Recycle Bin and it returns with its tags, favourites and collections.

## 1.2.4 · 2026-12-12

Clips are exactly as long as you asked: a 30 second clip is now 30 seconds, not up to a second more. The picture still starts cleanly from its first frame, and the sound lines up.

Clips are the size you chose: in Clip Settings → Size, 1080p now always gives a 1920 × 1080 clip and 720p a 1280 × 720 one, even when the game runs at a lower resolution than your screen. Before, a smaller game gave a smaller, blurrier clip. "Same as the game" still records at the game's own size.

## 1.2.3 · 2026-12-12

Megan screensaver: when you've been away from your PC for a few minutes, MEGAN fills the screen with sharp photos of Megan, slowly drifting closer, with the time and date. Move the mouse or press a key to come back. It never starts while a game or anything fullscreen is open, or while a clip is open. Choose how long it waits, or turn it off, in Settings → Megan → Screensaver, and try it with Show it now.

Seasons: something drifts across the window for each month. Frost and sparkles in January, hearts in February, cherry blossom in March, spring rain in April, flower petals in May, summer light in June, fireworks in July, fireflies in August, first leaves in September, autumn leaves and bats in October, falling leaves in November and snow in December. It rests while you play. Pick one for all year, or turn it off, in Settings → Megan → Seasons.

## 1.2.2 · 2026-12-12

Megan today: Overview now shows a sharp photo of Megan beside your latest clip, a different one each day. Click it to look through all her photos from there. Turn it off in Settings → Megan.

Choose the opening photo: in Settings → Megan → Opening photo, pick a different sharp photo each time, any photo of Megan every time, or a picture of your own, then play the opening to see it. If you installed 1.2.1 early, this is new for you too.

## 1.2.1 · 2026-12-12

A Megan opening: when MEGAN opens, its cherry eye opens onto a sharp photo of Megan, which holds for a moment and then softens into the background as the app appears. Click or press any key to skip it, or turn it off in Settings → Megan.

Choose the opening photo: in Settings → Megan → Opening photo, pick a different sharp photo each time, any photo of Megan every time, or a picture of your own. Your picture is copied into MEGAN's own folder, so the original can move or be deleted. Play the opening from there to see it.

Megan slideshow: the photo behind the app now changes every 10 to 15 seconds, fading from one to the next, and the app's colours follow each photo. Turn it off in Settings → Megan to keep one photo.

The first photo when MEGAN opens is now always one of the sharpest, unless you choose one.

## 1.2.0 · 2026-12-12

Year in Review: under Discover, your whole year at once: your clip of the year, your best month, every day you clipped, the games you played most, when you clip and your best rounds, compared with the year before. Overview tells you it's there through December, and it shares as a picture like the monthly recap.

Colours from Megan's photo: buttons, bars and highlights now take their colour from the photo of Megan behind the app, blue with a blue photo and pink with a pink one, fading as the photo changes. Warm and muted photos keep cherry. Turn it off in Settings → Megan.

Kill markers: the marks on the seek bar are bigger, show which kill they are, and jump to it when clicked. Shift+H goes back to the kill before, and longer recordings list your kills by round.

## 1.1.9 · 2026-12-12

Share your recap as a picture: on Monthly Recap, the new Share button turns the month into a picture with Megan behind it, showing your clips, footage, best round, clip of the month and the games you played. Pick Square for a post or a Discord chat, or Story for Instagram and TikTok, which adds a day-by-day calendar. Save it as a PNG, or press Copy for Discord and paste it into a chat with Ctrl+V.

## 1.1.8 · 2026-12-12

Monthly Recap: under Discover, each month gets its own page of your real clips: how many you made compared with the month before, your clip of the month, a calendar of the days you clipped, the games you played, the time of day you clip most and your best rounds. When a month ends, Overview tells you its recap is ready.

Megan behind every page: a photo of Megan, lightly blurred and glossy, now sits behind the whole app, a different one each time it opens. Each month's recap has its own. You can turn it off in Settings → Megan.

28 more photos of Megan: 40 in all, behind the app and in Settings → Megan → View photos. The sign-in screen shows the sharpest of them.

## 1.1.7 · 2026-12-12

The player glows: the video's own colours now spill out around the player as it plays, following what's on screen.

Scrub through clips: move the mouse sideways across any clip to flick through it, then the preview plays on from where you stop.

Game art from Steam: games you have on Steam get their real artwork and logo in the Game Library, taken from what Steam already keeps on your PC. Nothing is downloaded, and a cover you chose yourself still comes first.

Easier to find smaller copies: Storage Manager now always lists where your smaller copies are, with a button to open the folder. Right-click a clip (or look under the player) for "Show smaller copy", and a small notice in the corner tells you when a batch is ready.

## 1.1.6 · 2026-12-12

More photos of Megan: the sign-in screen now has twelve photos that change like a slideshow, with small arrows and dots to go through them yourself. To look at them any time, open Settings and choose "View photos" at the bottom.

Fixed: making smaller copies failed on some AMD graphics cards with "Nothing was written into output file". MEGAN now tries your other ways of encoding when one refuses a clip, and skips empty sound tracks some recorders (like Radeon ReLive) leave in clips. Error messages now show the real reason instead of FFmpeg's aftermath.

Fixed: the AI showed "Not available: only one environment is allowed per process" after it had been idle. It now loads again whenever it's needed.

## 1.1.5 · 2026-12-12

Make clips smaller: right-click any clips (or select them all) and choose "Make smaller copies", or use the button in Storage Manager. MEGAN makes smaller copies one at a time on your graphics card, in Videos\MEGAN Compressed, then tells you how much space was saved and where both the copies and the originals are, so you can delete the originals or keep both. Your originals are never changed or deleted.

New setting: Settings > Processing > "Keep working while I play". Off (the default), sorting your library and making smaller copies wait while a game or anything fullscreen is open. On, they carry on in the background at low priority.

## 1.1.4 · 2026-12-12

MEGAN no longer slows your games or your PC.

- While a game, or anything fullscreen, is open, MEGAN pauses sorting your library and carries on when you stop. Before, this only happened when MEGAN was clipping that game.
- Sorting your library now runs at the lowest priority and uses far fewer processor threads, so the PC stays quick even while a big folder is being added.
- Fixed thumbnails often taking a slow path that used many times more processor.
- The recorder no longer puts its graphics work ahead of your game, and copies the screen less often.
- The Recorder's live preview stops while MEGAN is minimised or hidden.

## 1.1.3 · 2026-12-12

No clips yet? The first screen now has a "Make a clips folder" button that sets one up for the clips you record.

Fixed: if Windows Security's Controlled folder access stopped MEGAN from saving in your Videos folder, clipping failed with "The system cannot find the file specified". MEGAN now checks the folder before saving, and if you haven't chosen one it uses "MEGAN Clips" in your user folder instead. If a folder you chose is blocked, it tells you how to allow MEGAN or pick another, instead of a confusing error. Copies for Discord work the same way.

## 1.1.2 · 2026-12-12

Post on Discord: make a copy of any clip, or just the part you trimmed, that fits your upload limit (10 MB, 50 MB or 500 MB) and plays right in the chat. It's copied for you, so just press Ctrl+V in Discord. Find it in the viewer (the paper plane button, or D) or by right-clicking a clip.

Also fixed: a clip with a date like "2026-12-12" in its name could be hidden from All Clips and search.

## 1.1.1 · 2026-12-11

MEGAN 1.1.1 lets you choose several clips folders at once.

**What's new**

- **Pick more than one folder.** When MEGAN asks for your clips folders, hold **Ctrl** (or **Shift**) and select as many folders as you like. MEGAN adds them all, and every clip in them shows up in your library. Folders on other drives can be added afterwards with **Settings → Clips folders → Add folders**, which picks several at once too.
- If one of the folders you picked can't be used, MEGAN says which one and why, and still adds the rest.

**Updating**

**On 1.1.0?** MEGAN tells you in the sidebar. Click **Update** and it installs and opens again by itself.

**On 1.0 or new to MEGAN?** Download **MEGAN_1.1.1_x64-setup.exe** below and run it. Your library and settings are kept. From now on MEGAN updates itself. Windows may say it "protected your PC" because the installer isn't signed: click **More info**, then **Run anyway**.

**How to use it**

1. **Install** with the setup file below, and install FFmpeg (`winget install Gyan.FFmpeg`).
2. **Create your account** and save your recovery code.
3. **Add your clips:** click **Choose clips folders** and hold **Ctrl** to pick several. Your videos are never moved or changed.
4. **Sort by game (optional):** in **AI Processing**, install the AI model. Check any clips marked for review.
5. **Browse:** search, filter by game, heart favourites, make **Collections**, and click a clip to play it.
6. **Record:** go to **Clipping → Recorder**, click **Turn on clipping**, then while you play press **Alt+F8** (last 15 s), **Alt+F9** (30 s), **Alt+F11** (1 min) or **Alt+F12** (2 min). Clips go to `Videos\MEGAN Clips` and **Saved Clips**.
7. **Customise:** change keys and lengths in **Hotkeys**; quality, microphone and compression in **Clip Settings**.
8. **Trim:** open a clip, press **T**, drag the two ends and click **Save trimmed copy**.
9. **Close the window** while clipping and MEGAN keeps going from the tray by the clock.

**Needs**

Windows 10 (2004 or later) or 11, 64-bit, and a graphics card with a video encoder (nearly all from the last ten years).

## 1.1.0 · 2026-12-11

MEGAN 1.1.0 updates itself, and adds a sign-in to keep your library to yourself.

**What's new**

- **Updates itself.** When a new version is out, the sidebar says so. Click **Update**, and MEGAN downloads it, installs it and opens again, with your library and settings as they were. Updates are only installed if they're signed with MEGAN's own key. You can check by hand, or turn checking off, in Settings → Updates.
- **Your account.** The first time MEGAN opens, you create an account with a username, email and password. After that, it asks for your password when it opens, unless you tick **Keep me signed in**. The account stays on your PC and is never uploaded. You also get a recovery code, which lets you choose a new password if you forget yours, so keep it somewhere safe. Settings → Account lets you sign out, change your password or make a new recovery code.
- **A new sign-in screen** with rotating photos of Megan.

Clipping keeps going while MEGAN is signed out, so your hotkeys still save clips.

**Updating from 1.0**

Download **MEGAN_1.1.0_x64-setup.exe** below and run it over your current copy. You don't need to uninstall, and your library and settings are kept. This is the last time you'll need to do that: from 1.1.0 on, MEGAN updates itself.

Windows may say it "protected your PC" because the installer isn't signed: click **More info**, then **Run anyway**.

**How to use it**

1. **Install** with the setup file below, and install FFmpeg (`winget install Gyan.FFmpeg`).
2. **Create your account** and save your recovery code.
3. **Add your clips:** click **Choose clips folder**. Your videos are never moved or changed.
4. **Sort by game (optional):** in **AI Processing**, install the AI model. Check any clips marked for review.
5. **Browse:** search, filter by game, heart favourites, make **Collections**, and click a clip to play it.
6. **Record:** go to **Clipping → Recorder**, click **Turn on clipping**, then while you play press **Alt+F8** (last 15 s), **Alt+F9** (30 s), **Alt+F11** (1 min) or **Alt+F12** (2 min). Clips go to `Videos\MEGAN Clips` and **Saved Clips**.
7. **Customise:** change keys and lengths in **Hotkeys**; quality, microphone and compression in **Clip Settings**.
8. **Trim:** open a clip, press **T**, drag the two ends and click **Save trimmed copy**.
9. **Close the window** while clipping and MEGAN keeps going from the tray by the clock.

**Needs**

Windows 10 (2004 or later) or 11, 64-bit, and a graphics card with a video encoder (nearly all from the last ten years).

## 1.0.2 · 2026-12-11

MEGAN is a private Windows app for your gaming clips. It organises the clips you already have, works out which game each one is from with an AI model that runs on your own PC, and now records new ones too. Nothing is uploaded and there's no account.

**Download**

Run **MEGAN_1.0.2_x64-setup.exe** below. Windows may say it "protected your PC" because the installer isn't signed: click **More info**, then **Run anyway**.

You'll also need [FFmpeg](https://ffmpeg.org/download.html) (`winget install Gyan.FFmpeg`). MEGAN finds it on its own, or you can point to it in Settings. The AI model is a one-time 610 MB download from inside the app.

**How to use it**

1. **Install** with the setup file below, and install FFmpeg (`winget install Gyan.FFmpeg`).
2. **Add your clips:** click **Choose clips folder** on first open. Your videos are never moved or changed.
3. **Sort by game (optional):** in **AI Processing**, install the AI model. Check any clips marked for review.
4. **Browse:** search, filter by game, heart favourites, make **Collections**, and click a clip to play it.
5. **Record:** go to **Clipping → Recorder**, click **Turn on clipping**, then while you play press **Alt+F8** (last 15 s), **Alt+F9** (30 s), **Alt+F11** (1 min) or **Alt+F12** (2 min). Clips go to `Videos\MEGAN Clips` and **Saved Clips**.
6. **Customise:** change keys and lengths in **Hotkeys**; quality, microphone and compression in **Clip Settings**.
7. **Trim:** open a clip, press **T**, drag the two ends and click **Save trimmed copy**.
8. **Close the window** while clipping and MEGAN keeps going from the tray by the clock.

**Your library**

- Point MEGAN at your clips folders; your videos are never moved, renamed or changed.
- Games are recognised by an AI model on your PC, with the reasons shown, and anything uncertain is left for you to check.
- VALORANT highlights: kills are read from the kill feed, so you can jump straight to them and find your best rounds.
- AI search, similar clips, collections, favourites, a timeline, and a storage manager.
- Change the app's name and picture in Settings.

**Clipping**

- Clips a game it finds by itself, one app you choose, or a whole screen, with sound and your microphone.
- Four hotkeys, each saving a different length you type in, from 5 seconds to 10 minutes (Alt+F8, F9, F11 and F12 to start).
- Every clip is compressed on your graphics card straight away, to about a third of the size.
- A small "Clip saved" notice in the corner of your screen, kept out of every recording.
- Warns you if a game in exclusive fullscreen is recording black.
- Choose which microphone to record, and how loud it is.
- Keeps running from the icon by the clock when you close the window, and can start with Windows.

**Trimming**

Press **T** in the viewer, drag the ends on the filmstrip, and save a frame-accurate trimmed copy. The original is left as it was.

**Needs**

Windows 10 (2004 or later) or 11, 64-bit, and a graphics card with a video encoder (nearly all from the last ten years). Tested on an NVIDIA RTX 4060 Ti; AMD and Intel cards use their own encoders but haven't been tested.
