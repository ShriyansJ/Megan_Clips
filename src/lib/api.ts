import { convertFileSrc, invoke } from "@tauri-apps/api/core";

export type Clip = {
  id: number; path: string; name: string; ext: string; size: number; mtime: number; addedAt: number; recordedAt: number;
  duration: number | null; width: number | null; height: number | null; fps: number | null; sourceTitle: string | null;
  gameId: number | null; gameSource: "ai" | "manual" | null; confidence: number | null; needsReview: boolean;
  favourite: boolean; tags: string[]; cacheKey: string | null; indexState: JobStatus; aiState: JobStatus | "none";
  /** Kills in the best round, or null if this clip has not been looked at. `moments` are in seconds. */
  best: number | null; moments: number[];
  /** In a folder called Recordings: a whole match rather than a moment. */ recording: boolean;
};
export type JobStatus = "queued" | "running" | "done" | "failed";
export type Game = {
  id: number; slug: string; name: string; kind: "builtin" | "custom" | "other"; colour: string; enabled: boolean;
  aliases: string[]; prompts: string[]; coverPath: string | null;
  /** Wide artwork and logo Steam keeps on this PC for the game, if any. Your own cover wins over them. */
  artPath: string | null; logoPath: string | null;
};
export type Folder = { id: number; path: string; enabled: boolean; lastScanAt: number | null; available: boolean };
export type Settings = {
  watchFolders: boolean; autoCategorise: boolean; autoThreshold: number; reviewThreshold: number; thumbWidth: number;
  workers: number; paused: boolean; ffmpegDir: string | null; appName: string; logoImage: string | null; heroImage: string | null; hoverPreview: boolean; findHighlights: boolean; checkUpdates: boolean; autoUpdate: boolean; workWhilePlaying: boolean;
  /** Show what's being clipped on your Discord profile. */ discordPresence: boolean; /** Name the apps being clipped there too, not only games. */ discordApps: boolean;
  clip: ClipSettings;
};
export type ClipSettings = {
  on: boolean; mode: "game" | "app" | "screen"; app: string | null; appTitle: string | null; screen: string | null; binds: Bind[];
  /** Starts and stops a recording; empty when it has no keys. */ recordKeys: string;
  fps: number; height: number; /** The shape of saved clips: the game's own, or 16:9 by stretching, black bars or cropping. */ aspect: Aspect; quality: number; /** Mbps for 1080p60 after saving; 0 keeps clips as recorded. */ compress: number; sound: "everything" | "app" | "none"; mic: boolean; /** Windows' id for the microphone; null for its default. */ micDevice: string | null; /** Percent. */ micVolume: number; chime: boolean; notice: boolean; /** Saying "Megan, clip that" saves the last 30 seconds, if it's your voice. */ voice: boolean; keepRunning: boolean;
  folder: string | null; always: string[]; never: string[];
};
export type Aspect = "game" | "stretch" | "fit" | "crop";
/** A hotkey and how far back its clip goes. `keys` is empty when it isn't set. */
export type Bind = { keys: string; seconds: number };
export type ClipStatus = {
  state: "off" | "waiting" | "starting" | "clipping" | "problem"; name: string | null; exe: string | null; message: string | null; width: number; height: number;
  encoder: string | null; /** Completely black for a while: usually exclusive fullscreen. */ black: boolean; soundTrouble: string | null; micTrouble: string | null; /** One for each hotkey, then one for the recording hotkey. */ hotkeyTrouble: (string | null)[]; voice: VoiceStatus;
  /** When the recording going on now began, in milliseconds since 1970. */ recordingSince: number | null; /** How big it is so far. */ recordingBytes: number;
};
/** Clipping by voice. `waiting` means it knows your voice and listens once something is being clipped. */
export type VoiceStatus = {
  state: "off" | "downloading" | "learning" | "unlearned" | "listening" | "waiting" | "problem";
  done: number; total: number; /** While learning. */ heard: number; of: number; message: string | null;
};
export type ClippingInfo = { status: ClipStatus; folder: string; startsWithWindows: boolean; held: number; /** In memory, then waiting on disk. */ bytes: number; disk: number };
export type Mic = { id: string; name: string; default: boolean };
export type ClipChoices = { apps: { title: string; exe: string; game: boolean }[]; screens: { id: string; width: number; height: number; primary: boolean }[]; mics: Mic[] };
export type SavedClip = { path: string | null; name: string; seconds: number; bytes: number; /** At full size for now, and about to be made smaller. */ shrinking: boolean; error: string | null; /** Started and stopped, rather than the last moments. */ recording: boolean };
export type ModelState =
  | { state: "missing" } | { state: "downloading"; done: number; total: number }
  | { state: "ready"; device: string | null } | { state: "failed"; message: string };
export type FfmpegSetup =
  | { state: "idle" } | { state: "downloading"; done: number; total: number } | { state: "unpacking" } | { state: "failed"; message: string };
export type AppInfo = {
  version: string; dataDir: string; cacheDir: string; folders: Folder[]; settings: Settings;
  ffmpeg: { ffmpeg: string; version: string } | null; /** Getting FFmpeg when this PC has none. */ ffmpegSetup: FfmpegSetup; model: ModelState; modelName: string; ocrError: string | null;
  scan: { running: boolean; found: number; error: string | null }; update: UpdateState; discord: DiscordState;
  /** Channels clips can be posted to. Their webhook links never leave the backend. */ discordChannels: DiscordChannel[];
};
export type DiscordChannel = { id: string; name: string; limitMb: number };
/** How showing on your Discord profile is going. */
export type DiscordState =
  | { state: "off" } | { state: "idle" } | { state: "noDiscord" }
  | { state: "shown"; details: string; text: string } | { state: "problem"; message: string };
export type UpdateState = {
  checking: boolean; checkedAt: number | null; available: { version: string; notes: string | null; date: string | null } | null;
  progress: number | null; downloading: boolean; installing: boolean; automatic: boolean; error: string | null;
};
export type AccountState = {
  exists: boolean; signedIn: boolean; username: string | null; email: string | null; staySignedIn: boolean; appName: string; logoImage: string | null;
};
export type Collection = { id: number; name: string; createdAt: number; clips: number[] };
export type Counts = { queued: number; running: number; done: number; failed: number };
/** A batch of smaller copies: how far along it is, or what it made. Sizes are in bytes. */
export type CopyBatch = {
  id: number; folder: string; total: number; done: number; skipped: number; failed: number; waiting: number; current: string | null;
  before: number; after: number; originals: [string, number][]; problems: [string, string][]; paused: boolean; inLibrary: boolean; seen: boolean;
};
export type QueueInfo = {
  discovered: number; index: Counts; classify: Counts; highlight: Counts; categorised: number; needsReview: number; unsorted: number; perMinute: number;
};
export type QueueItem = {
  id: number; clipId: number; name: string; kind: "index" | "classify" | "highlight"; status: JobStatus; attempts: number; error: string | null; at: number | null;
};
export type Evidence = {
  gameId: number; name: string; score: number; vision: number; text: number; textHits: string[];
  metadata: number; metadataHit: string | null; corrections: number;
};
export type ClipDetail = {
  videoCodec: string | null; audioCodec: string | null; audioTracks: number | null; bitrate: number | null; container: string | null;
  strip: string | null; stripExact: boolean; stripTimes: number[]; proxy: string | null; collections: number[]; indexError: string | null; aiError: string | null;
  prediction: { gameId: number | null; confidence: number; evidence: Evidence[]; at: number } | null;
};
export type Match = { id: number; score: number; at: number; onScreen: boolean };
/** Something wrong with a clip, and roughly how many seconds in. `glitch` is a guess from when it was saved, and `unchecked` couldn't be played through at all. */
export type ClipProblem = { id: number; problem: "unreadable" | "short" | "picture" | "sound" | "glitch" | "unchecked"; at: number | null; /** FFmpeg's own words. */ detail: string | null };
/** Looking for damaged clips. `checked` counts those checked as they are now, and `waiting` those still to do. */
export type ClipChecks = { total: number; checked: number; waiting: number; current: string | null; paused: boolean; problems: ClipProblem[] };
export type CacheInfo = { thumbnails: number; playback: number; database: number; model: number; /** The FFmpeg MEGAN downloaded, if it did. */ ffmpeg: number; diskFree: number | null };

export const call = <T = void>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);
export const fileUrl = (path: string) => convertFileSrc(path);
/** A clip's own video. A clip just saved is replaced by a smaller file of the same name, so its size is part of the address:
 *  otherwise the window could mix what it remembers of one with the other. */
export const clipUrl = (path: string, size: number) => `${convertFileSrc(path)}?v=${size}`;
