import { open } from "@tauri-apps/plugin-dialog";
import { Image, MoreHorizontal, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { fileUrl, type Clip, type Game } from "../lib/api";
import { ago, bytes, plural } from "../lib/format";
import { act, go, useGameStats, useStore, type GameStats } from "../lib/store";
import { Confirm, Dialog, Dot, Empty, gameColour, MenuItem, PageHead, Popover, Slit, Switch } from "../ui/bits";
import { Name, useName } from "../ui/Brand";
import { thumbUrl } from "../ui/ClipCard";
import { useClipScene } from "../ui/Scene";
import { ClipPage } from "./Clips";

/** Chats and desktops are private: never put them on a cover or suggest them as games. */
export const isDesktop = (c: Clip) => /discord|chrome|firefox|edge|opera|whatsapp|explorer/i.test(`${c.sourceTitle ?? ""} ${c.name}`);

/** Your own cover if you set one, otherwise a real frame: favourites first, then your best rounds, then the AI's surest match. */
function coverClip(clips: Clip[]) {
  const score = (c: Clip) => (c.cacheKey ? 10 : 0) - (isDesktop(c) ? 20 : 0) + (c.favourite ? 2 : 0) + Math.min(5, c.best ?? 0) * 0.3 + (c.gameSource === "manual" ? 1 : c.confidence ?? 0);
  const best = clips.reduce<Clip | null>((b, c) => (!b || score(c) > score(b) ? c : b), null);
  return best && score(best) > 0 ? best : null;
}

export function Cover({ stats, className = "" }: { stats: GameStats; className?: string }) {
  const cache = useStore((s) => s.info!.cacheDir);
  const clip = useMemo(() => coverClip(stats.clips), [stats.clips]);
  const own = stats.game?.coverPath ?? stats.game?.artPath;
  const src = own ? fileUrl(own) : clip?.cacheKey ? thumbUrl(cache, clip.cacheKey) : null;
  return src ? <img src={src} alt="" className={`size-full object-cover ${className}`} /> : <div className={`size-full ${className}`} style={{ background: `color-mix(in oklab, ${gameColour(stats.game)} 16%, var(--color-panel))` }} />;
}

/** The game with the most clips leads, at twice the size. */
export function GameTile({ stats, lead = false }: { stats: GameStats; lead?: boolean }) {
  const { game, clips } = stats;
  return (
    <button onClick={() => go({ page: "game", id: game?.id })}
      className={`clip-media clip-edge group !rounded-2xl text-left ${lead ? "col-span-2 !aspect-[21/9] @3xl:row-span-2 @3xl:!aspect-auto" : ""}`}>
      <Cover stats={stats} className="absolute inset-0 transition-transform duration-700 ease-out group-hover:scale-[1.04]" />
      <span className="absolute inset-0 bg-[linear-gradient(to_top,rgb(16_11_11/.92),rgb(16_11_11/.2)_55%,transparent)]" />
      <span className={`absolute inset-x-0 bottom-0 flex items-end gap-3 ${lead ? "p-6" : "p-4"}`}>
        <Slit colour={gameColour(game)} height={lead ? 46 : 34} />
        <span className="min-w-0 flex-1">
          {game?.logoPath && !game.coverPath
            ? <img src={fileUrl(game.logoPath)} alt={game.name} draggable={false} className={`mb-1.5 block w-auto max-w-[75%] object-contain object-left drop-shadow-[0_2px_10px_rgb(0_0_0/.6)] ${lead ? "max-h-20" : "max-h-10"}`} />
            : <span className={`block truncate font-display leading-tight font-medium tracking-[-0.02em] ${lead ? "text-[clamp(22px,2.4vw,34px)]" : "text-[15px]"}`}>{game?.name ?? "Unsorted"}</span>}
          <span className="num mt-0.5 block truncate text-[13px] text-text/75">{plural(clips.length, "clip")}, {bytes(stats.size)}{lead && stats.latest && `, latest ${ago(stats.latest.recordedAt)}`}</span>
        </span>
      </span>
    </button>
  );
}

/** Window titles your recorder saved that don't have a category yet. */
export function useSuggestions() {
  const clips = useStore((s) => s.clips), games = useStore((s) => s.games);
  return useMemo(() => {
    const other = games.find((g) => g.kind === "other")?.id;
    const found = new Map<string, number[]>();
    for (const c of clips) {
      if ((c.gameId != null && c.gameId !== other) || c.gameSource == null || !c.sourceTitle || isDesktop(c)) continue;
      const name = c.sourceTitle.replace(/[®™�]/g, "").replace(/\s+v?\d+(\.\d+)+.*$/, "").trim();
      if (name) found.set(name, [...(found.get(name) ?? []), c.id]);
    }
    return [...found].filter(([, ids]) => ids.length >= 3).sort((a, b) => b[1].length - a[1].length).slice(0, 8);
  }, [clips, games]);
}

export function GameLibrary() {
  const stats = useGameStats(), suggestions = useSuggestions();
  const [creating, setCreating] = useState<{ name: string; clips: number[] } | null>(null);
  const shown = stats.filter((s) => s.game && s.clips.length > 0), unsorted = stats.find((s) => !s.game)?.clips.length ?? 0;
  const waiting = stats.filter((s) => s.game?.enabled && s.game.kind !== "other" && !s.clips.length);
  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Game Library" sub={plural(stats.filter((s) => s.clips.length && s.game && s.game.kind !== "other").length, "recognised game")}>
        <button className="btn" onClick={() => setCreating({ name: "", clips: [] })}><Plus size={15} />New game</button>
      </PageHead>
      <div className="@container px-7 pb-9"><div className="grid grid-cols-2 gap-4 @3xl:grid-cols-3 @7xl:grid-cols-4">{shown.map((s, i) => <GameTile key={s.game?.id ?? "none"} stats={s} lead={i === 0 && shown.length > 2} />)}</div></div>
      {unsorted > 0 && (
        <div className="px-7 pb-9"><button onClick={() => go({ page: "game" })} className="card flex w-full items-center gap-3 px-4 py-3.5 text-left transition-colors hover:border-line-2">
          <span className="num flex-1"><span className="font-medium">{plural(unsorted, "clip")} unsorted</span><span className="ml-3 text-muted">The AI couldn't place {unsorted === 1 ? "it" : "them"} confidently.</span></span><span className="text-accent">Sort {unsorted === 1 ? "it" : "them"}</span>
        </button></div>
      )}
      {waiting.length > 0 && (
        <section className="px-7 pb-8">
          <h2 className="h-sec">Ready to recognise</h2>
          <p className="mt-0.5 mb-3 text-muted"><Name /> knows these games and will sort clips from them as they arrive.</p>
          <div className="flex flex-wrap gap-2">{waiting.map((s) => <button key={s.game!.id} className="btn" onClick={() => go({ page: "game", id: s.game!.id })}><Dot colour={s.game!.colour} />{s.game!.name}</button>)}</div>
        </section>
      )}
      {suggestions.length > 0 && (
        <section className="px-7 pb-10">
          <h2 className="h-sec">Also in your library</h2>
          <p className="mt-0.5 mb-3 text-muted">Your recorder named these windows. Give one its own category and its clips move there.</p>
          <div className="flex flex-wrap gap-2">
            {suggestions.map(([name, ids]) => <button key={name} className="btn" onClick={() => setCreating({ name, clips: ids })}><Plus size={14} className="text-muted" />{name}<span className="num text-faint">{ids.length}</span></button>)}
          </div>
        </section>
      )}
      {creating && <GameDialog initial={creating} onClose={() => setCreating(null)} />}
    </div>
  );
}

const COLOURS = ["#ff5c6c", "#f0a848", "#e6d15c", "#6fbf5a", "#4fc7b5", "#5aa9ff", "#a583ff", "#f07fc0"];
export function GameDialog({ initial, game, onClose }: { initial?: { name: string; clips: number[] }; game?: Game; onClose: () => void }) {
  const app = useName();
  const [name, setName] = useState(game?.name ?? initial?.name ?? ""), [colour, setColour] = useState(game?.colour ?? COLOURS[Math.floor(Math.random() * COLOURS.length)]);
  const n = initial?.clips.length ?? 0;
  const save = async () => {
    if (game) await act("update_game", { id: game.id, name, colour, enabled: game.enabled }, "Saved");
    else {
      const id = await act<number>("create_game", { name, colour, aliases: initial?.name ? [initial.name] : [], clipIds: initial?.clips ?? [] }, `Created ${name}`);
      if (id == null) return; // keep the dialog open so the name can be fixed
    }
    onClose();
  };
  return (
    <Dialog title={game ? "Edit game" : "New game"} onClose={onClose} footer={<>
      <button className="btn" onClick={onClose}>Cancel</button><button className="btn btn-primary" disabled={!name.trim()} onClick={() => void save()}>{game ? "Save" : "Create game"}</button>
    </>}>
      <label className="block text-muted">Name<input autoFocus maxLength={60} className="field mt-1.5 w-full" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && name.trim() && void save()} /></label>
      <p className="mt-4 mb-2 text-muted">Colour</p>
      <div className="flex gap-2.5">{COLOURS.concat(COLOURS.includes(colour) ? [] : colour).map((c) => <button key={c} aria-label={`Colour ${c}`} aria-pressed={c === colour} onClick={() => setColour(c)} className={`size-7 rounded-full ring-offset-2 ring-offset-pop ${c === colour ? "ring-2 ring-white" : "hover:opacity-80"}`} style={{ background: c }} />)}</div>
      {!game && <p className="mt-4 text-muted">{n ? `${plural(n, "clip")} will move here, and ${app} will use them to recognise more.` : `${app} looks for this game by name straight away. It gets much better once you sort a few clips into it yourself.`}</p>}
    </Dialog>
  );
}

export function GamePage({ id }: { id: number | null }) {
  const stats = useGameStats().find((s) => (s.game?.id ?? null) === id);
  const [menu, setMenu] = useState<{ x: number; y: number; right: boolean } | null>(null), [dialog, setDialog] = useState<"edit" | "delete" | null>(null);
  const front = useMemo(() => coverClip(stats?.clips ?? []), [stats?.clips]);
  useClipScene(front, stats?.game?.coverPath ?? stats?.game?.artPath);
  if (!stats) return <Empty title="This game no longer exists" action={<button className="btn" onClick={() => go({ page: "games" })}>Game Library</button>} />;
  const { game } = stats, name = game?.name ?? "Unsorted";
  const review = stats.clips.filter((c) => c.needsReview);
  const pickCover = async () => {
    setMenu(null);
    const image = await open({ title: `Choose a cover for ${name}`, filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp"] }] });
    if (image) await act("set_game_cover", { id: game!.id, image, clipId: null }, "Cover updated");
  };
  return <>
    <ClipPage tall={!!front || !!game?.coverPath || !!game?.artPath} title={name} clips={stats.clips} hideGame
      empty={<Empty title={`No ${name} clips`}>{game ? "Clips land here when the AI recognises them, or when you move them yourself." : "Anything the AI can't place confidently waits here."}</Empty>}
      actions={<>
        {review.length > 0 && <button className="btn" onClick={() => go({ page: "ai" })}>Review {review.length.toLocaleString()} flagged</button>}
        {game && <button className="btn btn-icon" aria-label="Game options" aria-haspopup="menu" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setMenu({ x: r.right, y: r.bottom + 6, right: true }); }}><MoreHorizontal size={16} /></button>}
      </>}
      above={!game && stats.clips.length > 0 && <p className="-mt-2 px-7 pb-4 text-muted">The AI wasn't confident about these. Right-click one, or select several, to set the game. <Name /> learns from each one.</p>} />
    {menu && game && (
      <Popover at={menu} onClose={() => setMenu(null)} className="w-52">
        <MenuItem icon={<Pencil size={14} />} onClick={() => { setMenu(null); setDialog("edit"); }}>Edit name and colour</MenuItem>
        <MenuItem icon={<Image size={14} />} onClick={() => void pickCover()}>Choose cover image…</MenuItem>
        {game.coverPath && <MenuItem icon={<RotateCcw size={14} />} onClick={() => { setMenu(null); void act("set_game_cover", { id: game.id, image: null, clipId: null }); }}>Use a clip as cover</MenuItem>}
        {game.kind === "custom" && <MenuItem danger icon={<Trash2 size={14} />} onClick={() => { setMenu(null); setDialog("delete"); }}>Delete game</MenuItem>}
      </Popover>
    )}
    {dialog === "edit" && game && <GameDialog game={game} onClose={() => setDialog(null)} />}
    {dialog === "delete" && game && <DeleteGame game={game} count={stats.clips.length} onClose={() => setDialog(null)} />}
  </>;
}

const DeleteGame = ({ game, count, onClose }: { game: Game; count: number; onClose: () => void }) => (
  <Confirm title={`Delete ${game.name}?`} action="Delete game" onClose={onClose} onYes={() => { void act("delete_game", { id: game.id }, `Deleted ${game.name}`); if (useStore.getState().route.page === "game") go({ page: "games" }); }}
    body={`The category is removed and ${plural(count, "clip")} will be sorted again. Your video files are not affected.`} />
);

/** Category management, shown in Settings. */
export function ManageGames() {
  const stats = useGameStats();
  const [edit, setEdit] = useState<Game | null>(null), [del, setDel] = useState<GameStats | null>(null), [creating, setCreating] = useState(false);
  return <>
    <ul className="divide-y divide-line">
      {stats.filter((s) => s.game).map((s) => {
        const g = s.game!;
        return (
          <li key={g.id} className="flex items-center gap-3 py-2">
            <span className="size-2.5 rounded-full" style={{ background: g.colour }} /><span className={`flex-1 truncate font-medium ${g.enabled ? "" : "text-faint"}`}>{g.name}</span>
            <span className="num w-20 text-right text-muted">{plural(s.clips.length, "clip")}</span>
            <button className="btn btn-ghost btn-icon" aria-label={`Edit ${g.name}`} onClick={() => setEdit(g)}><Pencil size={14} /></button>
            {g.kind === "custom" ? <button className="btn btn-ghost btn-icon" aria-label={`Delete ${g.name}`} onClick={() => setDel(s)}><Trash2 size={14} /></button> : <span className="w-8" />}
            <Switch label={`Recognise ${g.name}`} on={g.enabled} disabled={g.kind === "other"} onChange={(enabled) => void act("update_game", { id: g.id, name: g.name, colour: g.colour, enabled })} />
          </li>
        );
      })}
    </ul>
    <button className="btn mt-3" onClick={() => setCreating(true)}><Plus size={15} />New game</button>
    {edit && <GameDialog game={edit} onClose={() => setEdit(null)} />}
    {creating && <GameDialog onClose={() => setCreating(false)} />}
    {del && <DeleteGame game={del.game!} count={del.clips.length} onClose={() => setDel(null)} />}
  </>;
}
