import { Download, LogOut, RefreshCw, Sparkles } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { call } from "../lib/api";
import { act, checkAccount, saveSettings, signOut, toast, useStore } from "../lib/store";
import { Dialog, Switch } from "../ui/bits";
import { useName } from "../ui/Brand";
import { Markdown, showReleaseNotes } from "../ui/WhatsNew";
import { Field, Password, Problem, RecoveryCode } from "./Account";
import { Extra, Group, Line } from "./Settings";

export function AccountGroup() {
  const account = useStore((s) => s.account), [dialog, setDialog] = useState<"password" | "code" | null>(null);
  useEffect(() => void checkAccount(), []);
  if (!account?.exists) return null;
  return (
    <Group title="Account">
      <Line label={account.username ?? ""} hint={<>{account.email}<br />Kept on this PC only. Nothing is uploaded.</>}><button className="btn" onClick={() => void signOut()}><LogOut size={15} />Sign out</button></Line>
      <Line label="Keep me signed in" words="account login password" hint="Open without asking for your password. Signing out turns this off."><Switch label="Keep me signed in" on={account.staySignedIn} onChange={async (stay) => { if ((await act("set_stay_signed_in", { stay })) !== undefined) void checkAccount(); }} /></Line>
      <Line label="Password"><button className="btn" onClick={() => setDialog("password")}>Change password…</button></Line>
      <Line label="Recovery code" hint="Lets you choose a new password if you forget yours. Lost it? Make a new one; the old one stops working."><button className="btn" onClick={() => setDialog("code")}>Make a new code…</button></Line>
      {dialog === "password" && <ChangePassword onClose={() => setDialog(null)} />}
      {dialog === "code" && <NewCode onClose={() => setDialog(null)} />}
    </Group>
  );
}

function ChangePassword({ onClose }: { onClose: () => void }) {
  const [current, setCurrent] = useState(""), [password, setPassword] = useState(""), [again, setAgain] = useState("");
  const [busy, setBusy] = useState(false), [problem, setProblem] = useState<string | null>(null);
  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    if (password !== again) return setProblem("The two new passwords don't match.");
    setBusy(true);
    setProblem(null);
    try { await call("change_password", { current, password }); toast("Password changed"); onClose(); } catch (err) { setProblem(String(err)); } finally { setBusy(false); }
  };
  return (
    <Dialog title="Change password" width={400} onClose={onClose} footer={<><button className="btn" onClick={onClose}>Cancel</button><button className="btn btn-primary" disabled={busy || !current || !password || !again} onClick={() => void submit()}>Change password</button></>}>
      <form onSubmit={(e) => void submit(e)} className="grid gap-3.5">
        <Field label="Current password"><Password value={current} onChange={setCurrent} autoComplete="current-password" label="Current password" autoFocus /></Field>
        <Field label="New password" hint="At least 8 characters."><Password value={password} onChange={setPassword} autoComplete="new-password" label="New password" /></Field>
        <Field label="Confirm new password"><Password value={again} onChange={setAgain} autoComplete="new-password" label="Confirm new password" /></Field>
        <Problem text={problem} />
        <button hidden />
      </form>
    </Dialog>
  );
}

function NewCode({ onClose }: { onClose: () => void }) {
  const [password, setPassword] = useState(""), [code, setCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false), [problem, setProblem] = useState<string | null>(null);
  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    setBusy(true);
    setProblem(null);
    try { setCode(await call<string>("new_recovery_code", { password })); } catch (err) { setProblem(String(err)); } finally { setBusy(false); }
  };
  if (code) return <Dialog title="Your new recovery code" width={460} onClose={onClose}><RecoveryCode code={code} after="new" onDone={onClose} /></Dialog>;
  return (
    <Dialog title="Make a new recovery code" width={400} onClose={onClose} footer={<><button className="btn" onClick={onClose}>Cancel</button><button className="btn btn-primary" disabled={busy || !password} onClick={() => void submit()}>Make code</button></>}>
      <form onSubmit={(e) => void submit(e)} className="grid gap-3.5">
        <p className="text-muted">Your current code will stop working.</p>
        <Field label="Your password"><Password value={password} onChange={setPassword} autoComplete="current-password" autoFocus /></Field>
        <Problem text={problem} />
        <button hidden />
      </form>
    </Dialog>
  );
}

export function UpdatesGroup() {
  const info = useStore((s) => s.info!), u = info.update, app = useName();
  const busy = u.checking || u.downloading || u.installing;
  const status = u.installing ? "Installing. It'll open again by itself."
    : u.downloading ? `Downloading ${u.available?.version}${u.progress != null ? ` (${Math.round(u.progress * 100)}%)` : ""}`
    : u.checking ? "Checking…"
    : u.available ? `${app} ${u.available.version} is ready to install.`
    : u.error ? u.error
    : u.checkedAt ? "You have the newest version." : "Not checked yet.";
  return (
    <Group title="Updates">
      <Line label={`${app} ${info.version}`} hint={<span className={u.error && !busy && !u.available ? "text-warn" : ""}>{status}</span>}>
        {u.available ? <InstallButton /> : <button className="btn" disabled={busy} onClick={() => void act("check_for_update")}><RefreshCw size={15} className={u.checking ? "animate-spin" : ""} />Check for updates</button>}
      </Line>
      {u.available?.notes && !busy && <Extra><div className="mb-3 max-h-40 overflow-y-auto rounded-lg border border-line bg-white/[0.03] p-3 selectable"><Markdown text={u.available.notes} /></div></Extra>}
      <Line label="What's new" hint={`The notes for every version of ${app}. They also show by themselves after it updates.`} words="patch notes changelog release">
        <button className="btn" onClick={showReleaseNotes}><Sparkles size={15} />See what's new</button>
      </Line>
      <Line label="Check automatically" words="update" hint={`Asks GitHub when ${app} opens, and twice a day, whether there's a newer version. Nothing about you or your clips is sent.`}>
        <Switch label="Check automatically" on={info.settings.checkUpdates} onChange={(checkUpdates) => void saveSettings({ checkUpdates })} />
      </Line>
      <Line label="Update when it opens" hint={!info.settings.checkUpdates ? "Turn on Check automatically to use this." : info.settings.autoUpdate
        ? `A newer version found as ${app} opens installs straight away, and ${app} opens again by itself a few seconds later. Never while a game is open. One found later waits until you next open ${app}.`
        : "Updates only install when you click Update and restart."}>
        <Switch label="Update when it opens" on={info.settings.checkUpdates && info.settings.autoUpdate} disabled={!info.settings.checkUpdates} onChange={(autoUpdate) => void saveSettings({ autoUpdate })} />
      </Line>
    </Group>
  );
}

/** Closes the app, installs, and opens it again. */
export function InstallButton({ compact }: { compact?: boolean }) {
  const u = useStore((s) => s.info!.update);
  const label = u.installing ? "Installing…" : u.downloading ? (u.progress != null ? `Downloading ${Math.round(u.progress * 100)}%` : "Downloading…") : compact ? `Update to ${u.available?.version}` : "Update and restart";
  return <button className={`btn btn-primary ${compact ? "w-full justify-center" : ""}`} disabled={u.downloading || u.installing} onClick={() => void act("install_update")}><Download size={15} />{label}</button>;
}
