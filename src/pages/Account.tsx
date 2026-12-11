import { Check, Copy, Eye as Shown, EyeOff, KeyRound, LogIn, UserPlus } from "lucide-react";
import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { call, type AccountState } from "../lib/api";
import one from "../assets/sign-in-1.jpg";
import two from "../assets/sign-in-2.jpg";
import three from "../assets/sign-in-3.jpg";
import { Name } from "../ui/Brand";
import { WindowControls } from "../ui/Shell";

const MIN_PASSWORD = 8;
type Mode = "create" | "sign-in" | "forgot";

/** Shown when MEGAN opens, until you sign in. The account is kept on this PC only. */
export function AccountPage({ state, onSignedIn }: { state: AccountState; onSignedIn: () => void }) {
  const [mode, setMode] = useState<Mode>(state.exists ? "sign-in" : "create");
  const [code, setCode] = useState<{ code: string; after: "created" | "reset" } | null>(null);
  return (
    <div className="relative isolate flex h-full overflow-hidden">
      <Portrait />
      <div className="relative flex min-w-0 flex-1 flex-col">
        <div aria-hidden className="cherry-light pointer-events-none absolute inset-0 -z-10" />
        <div data-tauri-drag-region className="flex justify-end"><WindowControls /></div>
        <div data-tauri-drag-region className="grid min-h-0 flex-1 place-items-center overflow-y-auto px-10 pb-14">
          <div key={code ? "code" : mode} className="w-full max-w-[400px] animate-in">
            <p className="font-display text-[15px] font-semibold tracking-[0.18em] text-accent uppercase min-[900px]:hidden"><Name /></p>
            {code ? <RecoveryCode code={code.code} after={code.after} onDone={onSignedIn} />
              : mode === "create" ? <Create onCreated={(c) => setCode({ code: c, after: "created" })} />
              : mode === "sign-in" ? <SignIn username={state.username} onSignedIn={onSignedIn} onForgot={() => setMode("forgot")} />
              : <Forgot onReset={(c) => setCode({ code: c, after: "reset" })} onBack={() => setMode("sign-in")} />}
          </div>
        </div>
      </div>
    </div>
  );
}

/** Each photo and the point to keep in view when it's cropped to fit. */
const PHOTOS = [{ src: one, focus: "46% 28%" }, { src: two, focus: "50% 36%" }, { src: three, focus: "44% 38%" }];
const TURN_MS = 7000;

/** Megan, large, fading into the page. A different photo each time it opens, then the next every few seconds.
 *  Hidden when the window is too narrow to fit her beside the form. */
function Portrait() {
  const [at, setAt] = useState(() => {
    const next = (Number(localStorage.getItem("sign-in-photo") ?? -1) + 1) % PHOTOS.length;
    localStorage.setItem("sign-in-photo", String(next));
    return next;
  });
  useEffect(() => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const t = setInterval(() => setAt((i) => (i + 1) % PHOTOS.length), TURN_MS);
    return () => clearInterval(t);
  }, []);
  return (
    <div data-tauri-drag-region className="relative hidden h-full w-[44%] max-w-[680px] shrink-0 overflow-hidden bg-black min-[900px]:block">
      {PHOTOS.map((p, i) => (
        <img key={p.src} src={p.src} alt="" draggable={false} style={{ objectPosition: p.focus }}
          className={`pointer-events-none absolute inset-0 size-full object-cover transition-[opacity,scale] ease-out select-none ${i === at ? "scale-100 opacity-100 duration-[1400ms]" : "scale-[1.04] opacity-0 duration-[1400ms]"}`} />
      ))}
      <div aria-hidden className="pointer-events-none absolute inset-0 bg-[linear-gradient(90deg,transparent_58%,var(--color-bg))]" />
      <div aria-hidden className="pointer-events-none absolute inset-0 bg-[linear-gradient(180deg,rgb(16_11_11/.35),transparent_22%,transparent_52%,rgb(16_11_11/.92))]" />
      <div className="pointer-events-none absolute right-12 bottom-11 left-11">
        <p className="font-display text-[46px] leading-none font-semibold tracking-[0.04em] break-words"><Name /></p>
        <p className="mt-3 text-[15px] text-text/75">Beautiful chaos, sorted.</p>
        <div className="mt-5 flex gap-1.5">{PHOTOS.map((p, i) => <span key={p.src} className={`h-1 rounded-full transition-all duration-500 ${i === at ? "w-6 bg-text/85" : "w-1.5 bg-text/30"}`} />)}</div>
      </div>
    </div>
  );
}

function Create({ onCreated }: { onCreated: (code: string) => void }) {
  const [username, setUsername] = useState(""), [email, setEmail] = useState(""), [password, setPassword] = useState(""), [again, setAgain] = useState("");
  const [stay, setStay] = useState(false);
  const form = useForm();
  const submit = form.run(async () => {
    if (password !== again) throw "The two passwords don't match.";
    onCreated(await call<string>("create_account", { username, email, password, staySignedIn: stay }));
  });
  return <>
    <Heading title="Create your account">Your account locks <Name /> so only you can open your library. It's kept on this PC and never uploaded.</Heading>
    <form onSubmit={submit} className="mt-6 grid gap-3.5" noValidate>
      <Field label="Username"><input className="field w-full" autoFocus autoComplete="username" spellCheck={false} maxLength={24} value={username} onChange={(e) => setUsername(e.target.value)} /></Field>
      <Field label="Email"><input className="field w-full" type="email" autoComplete="email" spellCheck={false} maxLength={254} value={email} onChange={(e) => setEmail(e.target.value)} /></Field>
      <Field label="Password" hint={`At least ${MIN_PASSWORD} characters.`}><Password value={password} onChange={setPassword} autoComplete="new-password" /></Field>
      <Field label="Confirm password"><Password value={again} onChange={setAgain} autoComplete="new-password" label="Confirm password" /></Field>
      <Stay on={stay} onChange={setStay} />
      <Problem text={form.problem} />
      <button className="btn btn-primary mt-1 !h-11 justify-center !rounded-xl text-[15px]" disabled={form.busy || !username || !email || !password || !again}><UserPlus size={17} />Create account</button>
    </form>
  </>;
}

function SignIn({ username, onSignedIn, onForgot }: { username: string | null; onSignedIn: () => void; onForgot: () => void }) {
  const [login, setLogin] = useState(username ?? ""), [password, setPassword] = useState(""), [stay, setStay] = useState(false);
  const form = useForm();
  const submit = form.run(async () => {
    await call("sign_in", { login, password, staySignedIn: stay });
    onSignedIn();
  }, () => setPassword(""));
  return <>
    <Heading title={username ? `Welcome back, ${username}` : "Sign in"}>Sign in to open your library.</Heading>
    <form onSubmit={submit} className="mt-6 grid gap-3.5" noValidate>
      <Field label="Username or email"><input className="field w-full" autoFocus={!username} autoComplete="username" spellCheck={false} value={login} onChange={(e) => setLogin(e.target.value)} /></Field>
      <Field label="Password"><Password value={password} onChange={setPassword} autoComplete="current-password" autoFocus={!!username} /></Field>
      <Stay on={stay} onChange={setStay} />
      <Problem text={form.problem} />
      <button className="btn btn-primary mt-1 !h-11 justify-center !rounded-xl text-[15px]" disabled={form.busy || !login || !password}><LogIn size={17} />Sign in</button>
      <button type="button" className="justify-self-start text-muted underline-offset-4 hover:text-text hover:underline" onClick={onForgot}>Forgot your password?</button>
    </form>
  </>;
}

function Forgot({ onReset, onBack }: { onReset: (code: string) => void; onBack: () => void }) {
  const [login, setLogin] = useState(""), [code, setCode] = useState(""), [password, setPassword] = useState(""), [again, setAgain] = useState("");
  const form = useForm();
  const submit = form.run(async () => {
    if (password !== again) throw "The two passwords don't match.";
    onReset(await call<string>("reset_password", { login, code, password }));
  });
  return <>
    <Heading title="Choose a new password">Use the recovery code you saved when you made your account. Once it's used, you get a new one.</Heading>
    <form onSubmit={submit} className="mt-6 grid gap-3.5" noValidate>
      <Field label="Username or email"><input className="field w-full" autoFocus autoComplete="username" spellCheck={false} value={login} onChange={(e) => setLogin(e.target.value)} /></Field>
      <Field label="Recovery code"><input className="field w-full font-mono tracking-[0.12em] uppercase" autoComplete="off" spellCheck={false} placeholder="XXXX-XXXX-XXXX-XXXX" maxLength={24} value={code} onChange={(e) => setCode(e.target.value)} /></Field>
      <Field label="New password" hint={`At least ${MIN_PASSWORD} characters.`}><Password value={password} onChange={setPassword} autoComplete="new-password" label="New password" /></Field>
      <Field label="Confirm new password"><Password value={again} onChange={setAgain} autoComplete="new-password" label="Confirm new password" /></Field>
      <Problem text={form.problem} />
      <button className="btn btn-primary mt-1 !h-11 justify-center !rounded-xl text-[15px]" disabled={form.busy || !login || !code || !password || !again}><KeyRound size={17} />Set new password</button>
      <button type="button" className="justify-self-start text-muted underline-offset-4 hover:text-text hover:underline" onClick={onBack}>Back to sign in</button>
    </form>
  </>;
}

/** The only time the code is shown. It's the way back in if you forget your password. */
export function RecoveryCode({ code, after, onDone }: { code: string; after: "created" | "reset" | "new"; onDone: () => void }) {
  const words = "If you ever forget your password, this code is the only way back in. Write it down or keep it in a password manager. It won't be shown again.";
  const [saved, setSaved] = useState(false), [copied, setCopied] = useState(false);
  const copy = async () => { await navigator.clipboard.writeText(code); setCopied(true); setTimeout(() => setCopied(false), 1800); };
  return <>
    {after === "new" ? <p className="leading-relaxed text-muted">Your old code no longer works. {words}</p>
      : <Heading title={after === "reset" ? "Password changed" : "Save your recovery code"}>{after === "reset" ? "Your old recovery code no longer works. Here's your new one. " : ""}{words}</Heading>}
    <div className="mt-6 flex items-center gap-3 rounded-xl border border-line-2 bg-black/30 p-4">
      <span className="selectable flex-1 text-center font-mono text-[18px] font-medium tracking-[0.08em] whitespace-nowrap">{code}</span>
      <button type="button" className="btn" onClick={() => void copy()}>{copied ? <Check size={15} /> : <Copy size={15} />}{copied ? "Copied" : "Copy"}</button>
    </div>
    <label className="mt-5 flex cursor-pointer items-center gap-2.5 text-muted select-none">
      <input type="checkbox" className="size-4 accent-[var(--color-accent-2)]" checked={saved} onChange={(e) => setSaved(e.target.checked)} />I've saved my recovery code somewhere safe
    </label>
    <button className="btn btn-primary mt-5 !h-11 w-full justify-center !rounded-xl text-[15px]" disabled={!saved} onClick={onDone}>Continue</button>
  </>;
}

// ---------------------------------------------------------------- pieces

function useForm() {
  const [busy, setBusy] = useState(false), [problem, setProblem] = useState<string | null>(null);
  const run = (work: () => Promise<void>, failed?: () => void) => async (e: FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setProblem(null);
    try { await work(); } catch (err) { setProblem(String(err)); failed?.(); } finally { setBusy(false); }
  };
  return { busy, problem, run };
}

const Heading = ({ title, children }: { title: string; children: ReactNode }) => <>
  <h1 className="mt-3 font-display min-[900px]:mt-0 text-[30px] leading-[1.12] font-medium tracking-[-0.03em]">{title}</h1>
  <p className="mt-3 leading-relaxed text-muted">{children}</p>
</>;

export const Field = ({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) => (
  <label className="grid gap-1.5"><span className="font-medium">{label}</span>{children}{hint && <span className="text-xs text-faint">{hint}</span>}</label>
);

export function Password({ value, onChange, autoComplete, label = "Password", autoFocus }: { value: string; onChange: (v: string) => void; autoComplete: string; label?: string; autoFocus?: boolean }) {
  const [show, setShow] = useState(false);
  return (
    <span className="relative block">
      <input className="field w-full !pr-10" type={show ? "text" : "password"} autoComplete={autoComplete} autoFocus={autoFocus} spellCheck={false} maxLength={128} value={value} onChange={(e) => onChange(e.target.value)} />
      <button type="button" aria-label={show ? `Hide ${label.toLowerCase()}` : `Show ${label.toLowerCase()}`} aria-pressed={show} onClick={() => setShow(!show)}
        className="absolute inset-y-0 right-0 grid w-9 place-items-center text-faint hover:text-text">{show ? <EyeOff size={16} /> : <Shown size={16} />}</button>
    </span>
  );
}

const Stay = ({ on, onChange }: { on: boolean; onChange: (v: boolean) => void }) => (
  <label className="flex cursor-pointer items-center gap-2.5 text-muted select-none">
    <input type="checkbox" className="size-4 accent-[var(--color-accent-2)]" checked={on} onChange={(e) => onChange(e.target.checked)} />Keep me signed in on this PC
  </label>
);

export const Problem = ({ text }: { text: string | null }) => text ? <p role="alert" className="rounded-lg bg-bad/10 px-3 py-2.5 text-bad">{text}</p> : null;
