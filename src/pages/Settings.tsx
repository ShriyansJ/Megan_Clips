import { open, save } from "@tauri-apps/plugin-dialog";
import { FolderPlus, FolderSync, Images, Trash2 } from "lucide-react";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import type { Folder } from "../lib/api";
import { ago } from "../lib/format";
import { act, go, saveSettings, setPrefs, useStore } from "../lib/store";
import { Confirm, PageHead, Select, Switch } from "../ui/bits";
import { DEFAULT_NAME, Logo, NameField, PictureDialog, useName } from "../ui/Brand";
import { IntroPicker, IntroThumb } from "../ui/IntroPicker";
import { PhotosViewer } from "../ui/Photos";
import { showScreensaver } from "../ui/Screensaver";
import { EFFECTS, EFFECT_NAMES, MONTHS, thisMonth, type SeasonPick } from "../ui/Season";
import { clashes, SCHEMES, type Scheme, type SchemeBg } from "../lib/tint";
import { AccountGroup, UpdatesGroup } from "./AccountSettings";
import { ManageGames } from "./Games";
import { ModelCard } from "./Processing";
import { pickFolders } from "./Welcome";

export const Group = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="grid gap-x-10 gap-y-3 border-t border-line py-7 first:border-0 first:pt-1 min-[1080px]:grid-cols-[180px_minmax(0,1fr)]"><h2 className="h-sec">{title}</h2><div className="min-w-0">{children}</div></section>
);
export const Line = ({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) => (
  <div className="flex items-center justify-between gap-8 py-2.5 first:pt-0"><div className="min-w-0"><p className="font-medium">{label}</p>{hint && <p className="text-muted">{hint}</p>}</div><div className="flex shrink-0 items-center gap-2">{children}</div></div>
);

/** Commits when you let go, because each change re-scores the whole library. */
function Threshold({ label, hint, value, min, max, onSave }: { label: string; hint: string; value: number; min: number; max: number; onSave: (v: number) => void }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  const commit = () => v !== value && onSave(v);
  return (
    <Line label={label} hint={hint}>
      <input type="range" aria-label={label} className="range !w-44" min={min} max={max} value={v} style={{ "--v": `${((v - min) / (max - min)) * 100}%` } as CSSProperties} onChange={(e) => setV(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
      <span className="num w-11 text-right font-medium">{v}%</span>
    </Line>
  );
}

const BACKGROUNDS: { id: SchemeBg; label: string }[] = [{ id: "tint", label: "Tinted" }, { id: "neutral", label: "Neutral" }, { id: "black", label: "Black" }];

/** The colour scheme and background. Choosing a colour turns off colours from her photo, so the choice shows. */
function SchemeLines() {
  const scheme = useStore((s) => s.prefs.scheme), bg = useStore((s) => s.prefs.schemeBg), fromPhoto = useStore((s) => s.prefs.wall && s.prefs.tint);
  const own = scheme.startsWith("#"), named = SCHEMES.find((x) => x.id === scheme);
  const choose = (scheme: Scheme) => setPrefs({ scheme, tint: false });
  const hint = fromPhoto ? "Colours from her photo is on, so the photo picks the colour for now. Choosing one here turns that off."
    : own ? `Your own colour, ${scheme.toUpperCase()}.` : scheme === "cherry" ? "Cherry, MEGAN's own colours." : `${named?.name}. Best rounds stay honey, and problems stay orange.`;
  return (
    <>
      <Line label="Colour scheme" hint={<>{hint}{clashes(scheme) && <span className="mt-0.5 block text-warn">That's close to the yellow, orange and green MEGAN uses for warnings, problems and done, so they'll be harder to tell apart.</span>}</>}>
        <div className="flex flex-wrap justify-end gap-2" role="radiogroup" aria-label="Colour scheme">
          {SCHEMES.map((x) => <button key={x.id} role="radio" aria-checked={x.id === scheme} aria-label={x.name} title={x.name} onClick={() => choose(x.id)}
            className={`size-6 rounded-full ring-offset-2 ring-offset-bg transition ${x.id === scheme ? "ring-2 ring-text" : "hover:scale-110"}`} style={{ background: x.swatch }} />)}
          <label title="Your own colour" className={`relative size-6 cursor-pointer rounded-full ring-offset-2 ring-offset-bg transition focus-within:outline-2 focus-within:outline-accent ${own ? "ring-2 ring-text" : "hover:scale-110"}`}
            style={{ background: own ? scheme : "conic-gradient(#ff5c7a, #c06cff, #4f8dff, #3fd0e0, #ff5c7a)" }}>
            <input type="color" aria-label="Your own colour" className="absolute inset-0 size-full cursor-pointer opacity-0" value={own ? scheme : "#7c5cff"} onChange={(e) => choose(e.target.value as Scheme)} />
          </label>
        </div>
      </Line>
      <Line label="Background" hint="Tinted takes a hint of the colour scheme. Black is the darkest, for OLED screens.">
        <div className="flex gap-1" role="radiogroup" aria-label="Background">
          {BACKGROUNDS.map((b) => <button key={b.id} role="radio" aria-checked={b.id === bg} aria-pressed={b.id === bg} className="btn" onClick={() => setPrefs({ schemeBg: b.id })}>{b.label}</button>)}
        </div>
      </Line>
    </>
  );
}

export function SettingsPage() {
  const info = useStore((s) => s.info!), s = info.settings, wall = useStore((s) => s.prefs.wall), tint = useStore((s) => s.prefs.tint), intro = useStore((s) => s.prefs.intro), slides = useStore((s) => s.prefs.slides), pick = useStore((s) => s.prefs.introPick), ownIntro = useStore((s) => s.prefs.introImage), daily = useStore((s) => s.prefs.daily), saver = useStore((s) => s.prefs.saver), season = useStore((s) => s.prefs.season);
  const [picking, setPicking] = useState(false);
  const [removing, setRemoving] = useState<Folder | null>(null), [restoring, setRestoring] = useState<string | null>(null);
  const app = useName(), [picture, setPicture] = useState<string | null>(null), [photos, setPhotos] = useState(false);
  const db = [{ name: "Library backup", extensions: ["db"] }];
  const images = [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp"] }];
  const logo = async () => setPicture(await open({ title: "Choose an app picture", filters: images }));
  const hero = async () => { const image = await open({ title: "Choose an Overview image", filters: images }); if (image) await act("set_hero_image", { image }, "Overview image updated"); };
  const change = async (f: Folder) => {
    const path = await open({ directory: true, title: "Choose the new clips folder", defaultPath: f.path });
    if (!path || path === f.path) return;
    await act("remove_folder", { id: f.id });
    await act("add_folder", { path }, "Clips folder changed");
  };
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Settings" />
      <div className="max-w-[980px] px-7 pb-16">
        <AccountGroup />
        <Group title="Clips folders">
          <ul className="divide-y divide-line">
            {info.folders.map((f) => (
              <li key={f.id} className="flex items-center gap-2 py-2.5 first:pt-0">
                <div className="min-w-0 flex-1 pr-3"><p className="selectable truncate font-medium" title={f.path}>{f.path}</p><p className={f.available ? "text-muted" : "text-warn"}>{!f.available ? "Not reachable right now. Its clips are kept until it's back." : f.enabled ? `Scanned ${ago(f.lastScanAt)}` : "Not being scanned"}</p></div>
                <button className="btn btn-ghost" onClick={() => void change(f)}>Change</button>
                <button className="btn btn-ghost btn-icon" aria-label={`Remove ${f.path}`} onClick={() => setRemoving(f)}><Trash2 size={15} /></button>
                <Switch label={`Scan ${f.path}`} on={f.enabled} onChange={(enabled) => void act("set_folder_enabled", { id: f.id, enabled })} />
              </li>
            ))}
          </ul>
          <div className="mt-3 mb-4 flex gap-2"><button className="btn" title="Hold Ctrl to pick several" onClick={() => void pickFolders()}><FolderPlus size={15} />Add folders</button><button className="btn" disabled={info.scan.running} onClick={() => void act("rescan")}><FolderSync size={15} />{info.scan.running ? "Scanning…" : "Scan now"}</button></div>
          <Line label="Watch for new clips" hint="Adds recordings to your library as soon as they're saved."><Switch label="Watch for new clips" on={s.watchFolders} onChange={(watchFolders) => void saveSettings({ watchFolders })} /></Line>
        </Group>

        <Group title="AI recognition">
          <div className="mb-4"><ModelCard /></div>
          <Line label="Categorise clips automatically" hint="Send new clips to the AI once they're imported."><Switch label="Categorise clips automatically" on={s.autoCategorise} onChange={(autoCategorise) => void saveSettings({ autoCategorise })} /></Line>
          <Threshold label="Accept without review" hint="At or above this confidence, a clip is simply sorted." value={s.autoThreshold} min={50} max={100} onSave={(v) => void saveSettings({ autoThreshold: v, reviewThreshold: Math.min(v, s.reviewThreshold) })} />
          <Threshold label="Sort, but ask me" hint="Between here and the level above, it's sorted and flagged. Below, it goes to Unsorted." value={s.reviewThreshold} min={20} max={s.autoThreshold} onSave={(reviewThreshold) => void saveSettings({ reviewThreshold })} />
        </Group>

        <Group title="Highlights">
          <Line label="Find my best rounds" hint="Reads the kill feed in Valorant clips to count your kills and mark when they happen."><Switch label="Find my best rounds" on={s.findHighlights} onChange={(findHighlights) => void saveSettings({ findHighlights })} /></Line>
        </Group>

        <Group title="Games"><ManageGames /></Group>

        <Group title="Appearance">
          <Line label="App name" hint="Call it whatever you like. Desktop and Start menu shortcuts keep their own name.">{app !== DEFAULT_NAME && <button className="btn btn-ghost" onClick={() => void saveSettings({ appName: DEFAULT_NAME })}>Use {DEFAULT_NAME}</button>}<NameField /></Line>
          <Line label="App picture" hint="Shown in the sidebar and on the taskbar. Shortcuts keep the original.">{s.logoImage && <button className="btn btn-ghost" onClick={() => void act("set_logo_image", { image: null, crop: null })}>Use original</button>}<Logo size={34} /><button className="btn" onClick={() => void logo()}>Choose picture…</button></Line>
          <SchemeLines />
          <Line label="Overview image" hint={s.heroImage ? "Using your own picture behind the latest clip." : "Your latest clip plays here. You can use a picture instead."}>{s.heroImage && <button className="btn btn-ghost" onClick={() => void act("set_hero_image", { image: null })}>Use latest clip</button>}<button className="btn" onClick={() => void hero()}>Choose image…</button></Line>
          <Line label="Live previews" hint="Play clips when you point at them, and on the Overview."><Switch label="Live previews" on={s.hoverPreview} onChange={(hoverPreview) => void saveSettings({ hoverPreview })} /></Line>
          <Line label="Thumbnail quality" hint="Applies to new clips. Rebuild thumbnails in Storage Manager to update the rest."><Select label="Thumbnail quality" value={s.thumbWidth} options={[{ value: 480, label: "Compact" }, { value: 640, label: "Standard" }, { value: 960, label: "High" }, { value: 1280, label: "Highest" }]} onChange={(thumbWidth) => void saveSettings({ thumbWidth })} className="w-32" /></Line>
        </Group>

        <Group title="Processing">
          <Line label="Background processing" hint="Pausing keeps the queue. It carries on where it stopped, even after a restart."><Switch label="Background processing" on={!s.paused} onChange={(on) => void saveSettings({ paused: !on })} /></Line>
          <Line label="Keep working while I play" hint={s.workWhilePlaying
            ? "Sorting your library and making smaller copies carry on in the background while a game is open, at low priority. On a slower PC that can cost some frames."
            : "Sorting your library and making smaller copies wait while a game, or anything fullscreen, is open, so the game gets the whole PC. They carry on when you stop."}>
            <Switch label="Keep working while I play" on={s.workWhilePlaying} onChange={(workWhilePlaying) => void saveSettings({ workWhilePlaying })} />
          </Line>
          <Line label="Clips at once" hint="Fewer leaves more of your PC free while you play."><Select label="Clips at once" value={s.workers} options={[1, 2, 3, 4, 6, 8].map((n) => ({ value: n, label: String(n) }))} onChange={(workers) => void saveSettings({ workers })} className="w-20" /></Line>
          <Line label="FFmpeg" hint={info.ffmpeg ? `Version ${info.ffmpeg.version}, found automatically` : "Not found. Install it with winget install Gyan.FFmpeg, or choose its folder."}>{!info.ffmpeg && <button className="btn" onClick={() => void act("detect_ffmpeg")}>Check again</button>}<button className="btn" onClick={async () => { const d = await open({ directory: true, title: "Choose the folder containing ffmpeg.exe" }); if (d) await saveSettings({ ffmpegDir: d }); }}>Choose folder…</button></Line>
        </Group>

        <UpdatesGroup />

        <Group title="Library data">
          <Line label="Back up" hint="Saves games, tags, favourites, collections and corrections to one file. Videos aren't included."><button className="btn" onClick={async () => { const dest = await save({ title: "Back up your library", defaultPath: `${app.replace(/[\\/:*?"<>|]/g, "").replace(/^[. ]+|[. ]+$/g, "") || DEFAULT_NAME} backup ${new Date().toISOString().slice(0, 10)}.db`, filters: db }); if (dest) await act("backup_database", { dest }, "Backup saved"); }}>Back up…</button></Line>
          <Line label="Restore" hint="Replaces the current library data with a backup."><button className="btn" onClick={async () => { const src = await open({ title: "Choose a backup", filters: db }); if (src) setRestoring(src); }}>Restore…</button></Line>
          <Line label="Thumbnail and playback cache" hint="See what the app stores, and clear it."><button className="btn" onClick={() => go({ page: "storage" })}>Storage Manager</button></Line>
          <Line label="Data and logs" hint={<span className="selectable break-all">{info.dataDir}</span>}><button className="btn" onClick={() => void act("open_data_folder")}>Open folder</button></Line>
        </Group>

        <Group title="Megan">
          <Line label="Megan behind every page" hint="Lightly blurred and glossy, starting on a different photo each time you open the app. Monthly Recap and Year in Review have their own."><Switch label="Megan behind every page" on={wall} onChange={(wall) => setPrefs({ wall })} /></Line>
          <Line label="Slideshow" hint={wall ? "Her photo changes every 10 to 15 seconds, fading from one to the next. Off keeps one photo until you open the app again." : "Turn on Megan behind every page to use this."}><Switch label="Slideshow" on={wall && slides} disabled={!wall} onChange={(slides) => setPrefs({ slides })} /></Line>
          <Line label="Colours from her photo" hint={wall ? "Buttons, bars and highlights take their colour from the photo behind the app. Off keeps your colour scheme." : "Turn on Megan behind every page to use this."}><Switch label="Colours from her photo" on={wall && tint} disabled={!wall} onChange={(tint) => setPrefs({ tint })} /></Line>
          <Line label="Opening" hint="Megan's eye opens onto her photo for a moment each time the window opens. Click or press any key to skip it."><Switch label="Opening" on={intro} onChange={(intro) => setPrefs({ intro })} /></Line>
          <Line label="Opening photo" hint={pick === -1 && ownIntro ? "Your own picture." : pick != null && pick >= 0 ? `Always photo ${pick + 1} of Megan.` : "A different sharp photo of Megan each time."}><IntroThumb /><button className="btn" onClick={() => setPicking(true)}>Choose…</button></Line>
          <Line label="Megan on Overview" hint="A sharp photo of her beside your latest clip, a different one each day. Click it to see them all."><Switch label="Megan on Overview" on={daily} onChange={(daily) => setPrefs({ daily })} /></Line>
          <Line label="Screensaver" hint={saver ? `After ${saver} minute${saver === 1 ? "" : "s"} away, her photos fill the screen with the time. Move the mouse or press a key to come back. Never while a game is open.` : "Off. Turn it on to see her photos and the time when you've been away for a while."}>
            <button className="btn btn-ghost" onClick={showScreensaver}>Show it now</button>
            <Select label="Screensaver" value={saver} options={[{ value: 0, label: "Off" }, ...[1, 3, 5, 10, 15, 30].map((n) => ({ value: n, label: `After ${n} min` }))]} onChange={(saver) => setPrefs({ saver })} className="w-36" />
          </Line>
          <Line label="Seasons" hint={season === "off" ? "Nothing drifts across the window." : season === "month" ? `${EFFECT_NAMES[thisMonth()]} this month. It changes with the month, from snow in December to fireworks in July. It rests while you play.` : `${EFFECT_NAMES[season]} all year. It rests while you play.`}>
            <Select<SeasonPick> label="Seasons" value={season} options={[{ value: "month", label: "Follows the month" }, ...EFFECTS.map((e, i) => ({ value: e, label: `${EFFECT_NAMES[e]} (${MONTHS[i]})` })), { value: "off", label: "Off" }]} onChange={(season) => setPrefs({ season })} className="w-56" />
          </Line>
          <Line label="Photos of Megan" hint="Go through the photos from the sign-in screen, as large as they'll go."><button className="btn" onClick={() => setPhotos(true)}><Images size={15} />View photos</button></Line>
        </Group>
        <p className="border-t border-line pt-6 text-faint">{app} {info.version}</p>
      </div>
      {photos && <PhotosViewer onClose={() => setPhotos(false)} />}
      {picking && <IntroPicker onClose={() => setPicking(false)} />}
      {picture && <PictureDialog path={picture} onClose={() => setPicture(null)} />}
      {removing && <Confirm title="Remove this folder?" action="Remove folder" body={<><span className="text-text">{removing.path}</span> leaves your library. The videos stay on your PC, and tags and corrections come back if you add it again.</>} onClose={() => setRemoving(null)} onYes={() => void act("remove_folder", { id: removing.id }, "Folder removed")} />}
      {restoring && <Confirm title="Restore this backup?" action="Restore" body="Your current games, tags, favourites and collections are replaced. A copy of the current library is saved in the app's data folder first." onClose={() => setRestoring(null)} onYes={() => void act("restore_database", { src: restoring }, "Library restored")} />}
    </div>
  );
}
