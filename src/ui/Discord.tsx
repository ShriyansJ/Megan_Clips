import { listen } from "@tauri-apps/api/event";
import { Check, Copy, ExternalLink, FolderOpen, Hash, Plus, Send, TriangleAlert } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { call, type DiscordChannel } from "../lib/api";
import { bytes, clock } from "../lib/format";
import { act, refreshInfo, toast, useStore } from "../lib/store";
import { Dialog } from "./bits";

type Plan = { limitMb: number; seconds: number; width: number; height: number; fps: number; videoBps: number; audioBps: number; fits: boolean; longestSeconds: number };
type Exported = { path: string; bytes: number; width: number; height: number; fps: number; seconds: number; copied: boolean };
type Posted = Exported & { channel: string; link: string | null };

/** Discord's upload limits, by plan. */
const SIZES = [
  { mb: 10, label: "10 MB", hint: "Free" },
  { mb: 50, label: "50 MB", hint: "Nitro Basic" },
  { mb: 500, label: "500 MB", hint: "Nitro" },
];

/** What a server's channels take, by how boosted the server is. */
const SERVER_SIZES = [
  { mb: 10, label: "10 MB", hint: "Most servers" },
  { mb: 50, label: "50 MB", hint: "Boost level 2" },
  { mb: 100, label: "100 MB", hint: "Boost level 3" },
];
const PASTE = "paste";

export const openDiscord = (id: number, range: [number, number] | null = null) => useStore.setState({ discord: { id, range } });

const picture = (p: { height: number; fps: number }) => `${p.height}p, ${Math.round(p.fps)} fps`;

/** Makes a copy small enough to post on Discord, then puts it on the clipboard. */
export function DiscordDialog() {
  const ask = useStore((s) => s.discord), clip = useStore((s) => (s.discord ? s.byId.get(s.discord.id) : undefined));
  const channels = useStore((s) => s.info?.discordChannels ?? []);
  const [to, setTo] = useState(() => localStorage.getItem("discord-to") ?? PASTE), [adding, setAdding] = useState(false);
  const [message, setMessage] = useState(""), [posted, setPosted] = useState<Posted | null>(null);
  const target = channels.find((c) => c.id === to);
  const [pasteLimit, setLimit] = useState(() => Number(localStorage.getItem("discord-limit")) || 10);
  const limit = target ? target.limitMb : pasteLimit;
  const [whole, setWhole] = useState(false);
  const [plan, setPlan] = useState<Plan | null>(null), [problem, setProblem] = useState<string | null>(null);
  const [progress, setProgress] = useState<number | null>(null), [made, setMade] = useState<Exported | null>(null);
  const close = () => { if (progress == null) useStore.setState({ discord: null }); };
  const range = ask?.range && !whole ? ask.range : null;

  useEffect(() => { setWhole(false); setMade(null); setPosted(null); setProblem(null); }, [ask?.id, ask?.range?.[0], ask?.range?.[1]]);
  useEffect(() => setMessage(clip?.name ?? ""), [ask?.id]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!ask) return;
    let live = true;
    setPlan(null);
    call<Plan>("discord_plan", { id: ask.id, start: range?.[0] ?? null, end: range?.[1] ?? null, limitMb: limit })
      .then((p) => live && setPlan(p), (e) => live && setProblem(String(e)));
    return () => { live = false; };
  }, [ask?.id, range?.[0], range?.[1], limit]);
  useEffect(() => {
    if (!ask) return;
    const off = listen<[number, number]>("discord-progress", (e) => { if (e.payload[0] === ask.id) setProgress(e.payload[1]); });
    return () => void off.then((f) => f());
  }, [ask?.id]);

  if (!ask) return null;
  const send = (id: string) => { setTo(id); localStorage.setItem("discord-to", id); setMade(null); setProblem(null); };
  if (adding) return <AddChannelDialog onClose={() => setAdding(false)} onAdded={(c) => send(c.id)} />;
  const choose = async (mb: number) => {
    setMade(null);
    if (!target) { setLimit(mb); localStorage.setItem("discord-limit", String(mb)); return; }
    if ((await act("set_discord_channel_limit", { id: target.id, limitMb: mb })) !== undefined) await refreshInfo();
  };
  const make = async () => {
    setProblem(null);
    setProgress(0);
    const part = { id: ask.id, start: range?.[0] ?? null, end: range?.[1] ?? null };
    try {
      if (target) {
        setPosted(await call<Posted>("post_to_discord", { ...part, channel: target.id, message }));
      } else {
        const r = await call<Exported>("export_for_discord", { ...part, limitMb: limit });
        setMade(r);
        if (!r.copied) toast("Made the copy, but couldn't put it on the clipboard. Use Show in folder.", "bad");
      }
    } catch (e) {
      setProblem(String(e));
    } finally {
      setProgress(null);
    }
  };
  const working = progress != null, finished = made ?? posted;
  const label = !working ? (target ? `Post to ${target.name}` : "Make copy") : (progress ?? 0) >= 1 && target ? "Posting…" : `Making copy… ${Math.round((progress ?? 0) * 100)}%`;
  const sizes = target ? SERVER_SIZES : SIZES;
  return (
    <Dialog title="Post on Discord" width={480} onClose={close}
      footer={finished
        ? <><button className="btn" onClick={() => void act("show_discord_file", { path: finished.path })}><FolderOpen size={15} />Show in folder</button>
            {posted?.link && <button className="btn" onClick={() => void act("open_discord_message", { link: posted.link })}><ExternalLink size={15} />Open in Discord</button>}
            <button className="btn btn-primary" onClick={close}>Done</button></>
        : <><button className="btn" disabled={working} onClick={close}>Cancel</button><button className="btn btn-primary" disabled={working || !plan?.fits} onClick={() => void make()}><Send size={15} />{label}</button></>}>
      {posted ? <PostedNote posted={posted} /> : made ? <Done made={made} /> : <>
        <p className="text-muted">{target
          ? <>Makes a smaller copy of <span className="text-text">{clip?.name ?? "this clip"}</span> that plays right in the chat, and posts it in <span className="text-text">{target.name}</span>. The original stays as it is.</>
          : <>Makes a smaller copy of <span className="text-text">{clip?.name ?? "this clip"}</span> that plays right in the chat, then copies it so you can paste it into Discord. The original stays as it is.</>}</p>
        <div className="mt-4 mb-2 flex items-center justify-between"><p className="font-medium">Send to</p><button className="btn btn-ghost -mr-2 h-7 px-2 text-xs" disabled={working} onClick={() => setAdding(true)}><Plus size={14} />Add a channel</button></div>
        <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label="Send to">
          <Choice on={!target} onClick={() => send(PASTE)} title="Paste it myself" hint="Copies it for Ctrl+V" disabled={working} />
          {channels.map((c) => <Choice key={c.id} on={target?.id === c.id} onClick={() => send(c.id)} title={c.name} hint="Posts it there for you" icon={<Hash size={13} className="text-faint" />} disabled={working} />)}
        </div>
        {target && <>
          <p className="mt-4 mb-2 font-medium">Message</p>
          <input aria-label="Message" className="field w-full" maxLength={2000} placeholder="Say something about it, or leave it empty" value={message} disabled={working} onChange={(e) => setMessage(e.target.value)} />
        </>}
        {ask.range && (
          <div className="mt-4 grid grid-cols-2 gap-2" role="radiogroup" aria-label="Which part">
            <Choice on={!whole} onClick={() => { setWhole(false); setMade(null); }} title="Trimmed part" hint={clock(ask.range[1] - ask.range[0], true)} disabled={working} />
            <Choice on={whole} onClick={() => { setWhole(true); setMade(null); }} title="Whole clip" hint={clip ? clock(clip.duration) : ""} disabled={working} />
          </div>
        )}
        <p className="mt-4 mb-2 font-medium">{target ? "What the server takes" : "Your upload limit"}</p>
        <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Upload limit">
          {sizes.map((s) => <Choice key={s.mb} on={limit === s.mb} onClick={() => void choose(s.mb)} title={s.label} hint={s.hint} disabled={working} />)}
        </div>
        <div className="mt-4 min-h-[44px] rounded-lg bg-white/[0.04] px-3 py-2.5">
          {problem ? <p role="alert" className="flex gap-2 text-bad"><TriangleAlert size={15} className="mt-0.5 shrink-0" />{problem}</p>
            : !plan ? <p className="text-faint">Working out the best quality…</p>
            : plan.fits ? <p>Comes out at <span className="font-medium">{picture(plan)}</span>, under {plan.limitMb} MB, for {clock(plan.seconds, true)}.</p>
            : <p className="flex gap-2 text-warn"><TriangleAlert size={15} className="mt-0.5 shrink-0" />Too long to look good in {plan.limitMb} MB. {ask.range && !whole ? "Trim it" : "Trim it in the viewer (T)"} to {clock(plan.longestSeconds)} or less, or choose a bigger limit.</p>}
          {working && <div className="mt-2.5 h-1 overflow-hidden rounded-full bg-white/10"><div className="h-full rounded-full bg-accent-2 transition-[width] duration-200" style={{ width: `${Math.round((progress ?? 0) * 100)}%` }} /></div>}
        </div>
      </>}
    </Dialog>
  );
}

function PostedNote({ posted }: { posted: Posted }) {
  return (
    <div className="flex items-start gap-3">
      <span className="grid size-9 shrink-0 place-items-center rounded-full bg-good/15 text-good"><Check size={18} /></span>
      <div className="min-w-0">
        <p className="font-medium">Posted in {posted.channel}.</p>
        <p className="mt-1 text-muted">{bytes(posted.bytes)}, {picture(posted)}, {clock(posted.seconds, true)}</p>
        <p className="mt-1 text-xs break-all text-faint selectable">{posted.path}</p>
      </div>
    </div>
  );
}

/** Adds a channel clips can be posted to, from a webhook link made in Discord. */
export function AddChannelDialog({ onClose, onAdded }: { onClose: () => void; onAdded?: (c: DiscordChannel) => void }) {
  const [link, setLink] = useState(""), [name, setName] = useState(""), [busy, setBusy] = useState(false), [problem, setProblem] = useState<string | null>(null);
  const add = async () => {
    setBusy(true);
    setProblem(null);
    try {
      const c = await call<DiscordChannel>("add_discord_channel", { link, name });
      await refreshInfo();
      toast(`Added ${c.name}. Clips can be posted there now.`);
      onAdded?.(c);
      onClose();
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog title="Add a Discord channel" width={480} onClose={() => !busy && onClose()}
      footer={<><button className="btn" disabled={busy} onClick={onClose}>Cancel</button><button className="btn btn-primary" disabled={busy || !link.trim()} onClick={() => void add()}><Plus size={15} />{busy ? "Checking with Discord…" : "Add channel"}</button></>}>
      <ol className="grid list-decimal gap-1 pl-5 text-muted">
        <li>In Discord, open the server's <span className="text-text">Server Settings → Integrations → Webhooks</span>. You need permission to manage webhooks there.</li>
        <li>Click <span className="text-text">New Webhook</span>, pick the channel, then <span className="text-text">Copy Webhook URL</span>.</li>
        <li>Paste it here.</li>
      </ol>
      <p className="mt-4 mb-1.5 font-medium">Webhook link</p>
      <input aria-label="Webhook link" className="field w-full" placeholder="https://discord.com/api/webhooks/…" spellCheck={false} autoComplete="off" value={link} disabled={busy} onChange={(e) => setLink(e.target.value)} onKeyDown={(e) => e.key === "Enter" && link.trim() && void add()} />
      <p className="mt-3 mb-1.5 font-medium">What to call it</p>
      <input aria-label="What to call it" className="field w-full" maxLength={40} placeholder="#clips in our server" value={name} disabled={busy} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && link.trim() && void add()} />
      {problem && <p role="alert" className="mt-3 flex gap-2 text-bad"><TriangleAlert size={15} className="mt-0.5 shrink-0" />{problem}</p>}
      <p className="mt-4 text-xs text-faint">Anyone with this link can post in that channel, so MEGAN keeps it on this PC, never shows it again and only ever sends it to Discord.</p>
    </Dialog>
  );
}

function Done({ made }: { made: Exported }) {
  const [copied, setCopied] = useState(made.copied);
  const again = async () => { if ((await act("copy_discord_file", { path: made.path })) !== undefined) { setCopied(true); toast("Copied. Paste it into Discord with Ctrl+V"); } };
  return <>
    <div className="flex items-start gap-3">
      <span className="grid size-9 shrink-0 place-items-center rounded-full bg-good/15 text-good"><Check size={18} /></span>
      <div className="min-w-0">
        <p className="font-medium">{copied ? "Copied. Paste it into Discord with Ctrl+V." : "Your copy is ready."}</p>
        <p className="mt-1 text-muted">{bytes(made.bytes)}, {picture(made)}, {clock(made.seconds, true)}</p>
        <p className="mt-1 text-xs break-all text-faint selectable">{made.path}</p>
      </div>
    </div>
    <button className="btn mt-4" onClick={() => void again()}><Copy size={15} />Copy again</button>
  </>;
}

export function Choice({ on, onClick, title, hint, disabled, icon }: { on: boolean; onClick: () => void; title: string; hint: string; disabled?: boolean; icon?: ReactNode }) {
  return (
    <button role="radio" aria-checked={on} disabled={disabled} onClick={onClick}
      className={`rounded-lg border px-3 py-2 text-left transition-colors ${on ? "border-accent bg-accent-soft" : "border-line-2 hover:bg-white/5"}`}>
      <span className="flex min-w-0 items-center gap-1 font-medium">{icon}<span className="truncate">{title}</span></span><span className="block text-xs text-muted">{hint}</span>
    </button>
  );
}
