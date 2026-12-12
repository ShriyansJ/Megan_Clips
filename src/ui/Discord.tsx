import { listen } from "@tauri-apps/api/event";
import { Check, Copy, FolderOpen, Send, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { call } from "../lib/api";
import { bytes, clock } from "../lib/format";
import { act, toast, useStore } from "../lib/store";
import { Dialog } from "./bits";

type Plan = { limitMb: number; seconds: number; width: number; height: number; fps: number; videoBps: number; audioBps: number; fits: boolean; longestSeconds: number };
type Exported = { path: string; bytes: number; width: number; height: number; fps: number; seconds: number; copied: boolean };

/** Discord's upload limits, by plan. */
const SIZES = [
  { mb: 10, label: "10 MB", hint: "Free" },
  { mb: 50, label: "50 MB", hint: "Nitro Basic" },
  { mb: 500, label: "500 MB", hint: "Nitro" },
];

export const openDiscord = (id: number, range: [number, number] | null = null) => useStore.setState({ discord: { id, range } });

const picture = (p: { height: number; fps: number }) => `${p.height}p, ${Math.round(p.fps)} fps`;

/** Makes a copy small enough to post on Discord, then puts it on the clipboard. */
export function DiscordDialog() {
  const ask = useStore((s) => s.discord), clip = useStore((s) => (s.discord ? s.byId.get(s.discord.id) : undefined));
  const [limit, setLimit] = useState(() => Number(localStorage.getItem("discord-limit")) || 10);
  const [whole, setWhole] = useState(false);
  const [plan, setPlan] = useState<Plan | null>(null), [problem, setProblem] = useState<string | null>(null);
  const [progress, setProgress] = useState<number | null>(null), [made, setMade] = useState<Exported | null>(null);
  const close = () => { if (progress == null) useStore.setState({ discord: null }); };
  const range = ask?.range && !whole ? ask.range : null;

  useEffect(() => { setWhole(false); setMade(null); setProblem(null); }, [ask?.id, ask?.range?.[0], ask?.range?.[1]]);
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
  const choose = (mb: number) => { setLimit(mb); localStorage.setItem("discord-limit", String(mb)); setMade(null); };
  const make = async () => {
    setProblem(null);
    setProgress(0);
    try {
      const r = await call<Exported>("export_for_discord", { id: ask.id, start: range?.[0] ?? null, end: range?.[1] ?? null, limitMb: limit });
      setMade(r);
      if (!r.copied) toast("Made the copy, but couldn't put it on the clipboard. Use Show in folder.", "bad");
    } catch (e) {
      setProblem(String(e));
    } finally {
      setProgress(null);
    }
  };
  const working = progress != null;
  return (
    <Dialog title="Post on Discord" width={460} onClose={close}
      footer={made
        ? <><button className="btn" onClick={() => void act("show_discord_file", { path: made.path })}><FolderOpen size={15} />Show in folder</button><button className="btn btn-primary" onClick={close}>Done</button></>
        : <><button className="btn" disabled={working} onClick={close}>Cancel</button><button className="btn btn-primary" disabled={working || !plan?.fits} onClick={() => void make()}><Send size={15} />{working ? `Making copy… ${Math.round((progress ?? 0) * 100)}%` : "Make copy"}</button></>}>
      {made ? <Done made={made} /> : <>
        <p className="text-muted">Makes a smaller copy of <span className="text-text">{clip?.name ?? "this clip"}</span> that plays right in the chat, then copies it so you can paste it into Discord. The original stays as it is.</p>
        {ask.range && (
          <div className="mt-4 grid grid-cols-2 gap-2" role="radiogroup" aria-label="Which part">
            <Choice on={!whole} onClick={() => { setWhole(false); setMade(null); }} title="Trimmed part" hint={clock(ask.range[1] - ask.range[0], true)} disabled={working} />
            <Choice on={whole} onClick={() => { setWhole(true); setMade(null); }} title="Whole clip" hint={clip ? clock(clip.duration) : ""} disabled={working} />
          </div>
        )}
        <p className="mt-4 mb-2 font-medium">Your upload limit</p>
        <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Upload limit">
          {SIZES.map((s) => <Choice key={s.mb} on={limit === s.mb} onClick={() => choose(s.mb)} title={s.label} hint={s.hint} disabled={working} />)}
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

export function Choice({ on, onClick, title, hint, disabled }: { on: boolean; onClick: () => void; title: string; hint: string; disabled?: boolean }) {
  return (
    <button role="radio" aria-checked={on} disabled={disabled} onClick={onClick}
      className={`rounded-lg border px-3 py-2 text-left transition-colors ${on ? "border-accent bg-accent-soft" : "border-line-2 hover:bg-white/5"}`}>
      <span className="block font-medium">{title}</span><span className="block text-xs text-muted">{hint}</span>
    </button>
  );
}
