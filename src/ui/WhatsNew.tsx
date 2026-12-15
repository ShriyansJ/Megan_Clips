import { Sparkles } from "lucide-react";
import { Fragment, useEffect, useState, type ReactNode } from "react";
import { call } from "../lib/api";
import { Dialog } from "./bits";
import { useName } from "./Brand";

/** One version's notes, from CHANGELOG.md. */
export type Notes = { version: string; date: string | null; notes: string };

const EVENT = "megan-release-notes";
/** Opens the notes of every version, from Settings. */
export const showReleaseNotes = () => dispatchEvent(new Event(EVENT));

const day = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

/** After an update, what changed: every version since the one you last opened, newest first. */
export function WhatsNew() {
  const [notes, setNotes] = useState<Notes[] | null>(null), [everything, setEverything] = useState(false);
  const app = useName();
  useEffect(() => {
    void call<Notes[]>("whats_new").then((n) => { if (n.length) setNotes(n); }, () => {});
    const open = () => void call<Notes[]>("release_notes").then((n) => { setEverything(true); setNotes(n); }, () => {});
    addEventListener(EVENT, open);
    return () => removeEventListener(EVENT, open);
  }, []);
  if (!notes) return null;
  const close = () => {
    if (!everything) void call("seen_whats_new").catch(() => {});
    setNotes(null);
    setEverything(false);
  };
  const title = everything ? `What's new in ${app}` : notes.length > 1 ? `${app} has ${notes.length} updates` : `${app} ${notes[0].version} is here`;
  return (
    <Dialog title={title} width={580} onClose={close} footer={<button className="btn btn-primary" onClick={close}>Got it</button>}>
      {!everything && (
        <p className="mb-4 flex items-start gap-2 text-muted">
          <Sparkles size={16} className="mt-0.5 shrink-0 text-accent" />
          {notes.length > 1 ? `Everything that changed since you last opened ${app}, newest first.` : `Here's what changed.`}
        </p>
      )}
      <div className="grid max-h-[58vh] gap-5 overflow-y-auto pr-1 selectable">
        {notes.map((n, i) => (
          <section key={n.version} className={i ? "border-t border-line pt-5" : ""}>
            <h3 className="mb-2 flex flex-wrap items-baseline gap-x-2">
              <span className="font-semibold">{app} {n.version}</span>
              {n.date && <span className="text-xs text-faint">{day(n.date)}</span>}
            </h3>
            <Markdown text={n.notes} />
          </section>
        ))}
      </div>
    </Dialog>
  );
}

/** The little Markdown release notes use: paragraphs, "- " lists, **bold** and `code`. */
export function Markdown({ text }: { text: string }) {
  const blocks = text.replace(/\r/g, "").split(/\n\s*\n/).map((b) => b.trim()).filter(Boolean);
  return (
    <div className="grid gap-2.5 text-muted">
      {blocks.map((block, i) => {
        const lines = block.split("\n");
        if (lines[0].startsWith("- ") || lines[0].startsWith("* ")) {
          const items: string[] = [];
          for (const line of lines) {
            if (/^[-*] /.test(line)) items.push(line.slice(2));
            else if (items.length) items[items.length - 1] += ` ${line.trim()}`;
          }
          return <ul key={i} className="grid list-disc gap-1.5 pl-5">{items.map((item, j) => <li key={j}>{inline(item)}</li>)}</ul>;
        }
        return <p key={i}>{inline(lines.map((l) => l.trim()).join(" "))}</p>;
      })}
    </div>
  );
}

function inline(text: string): ReactNode {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).map((part, i) =>
    part.startsWith("**") && part.endsWith("**") && part.length > 4 ? <strong key={i} className="font-semibold text-text">{part.slice(2, -2)}</strong>
      : part.startsWith("`") && part.endsWith("`") && part.length > 2 ? <code key={i} className="rounded bg-white/10 px-1 text-[0.92em]">{part.slice(1, -1)}</code>
      : <Fragment key={i}>{part}</Fragment>);
}
