import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import { checkAccount, start, useStore, type Route } from "./lib/store";
import { AccountPage } from "./pages/Account";
import { AiProcessing, ImportQueue } from "./pages/Processing";
import { ClipKeys, Clipping, ClipSettingsPage, Recordings, SavedClips } from "./pages/Clipping";
import { Clips, Favourites, Recent, Similar, Search, Timeline } from "./pages/Clips";
import { Collections, CollectionPage } from "./pages/Collections";
import { GameLibrary, GamePage } from "./pages/Games";
import { Highlights } from "./pages/Highlights";
import { Overview } from "./pages/Overview";
import { RecapPage } from "./pages/Recap";
import { YearPage } from "./pages/Year";
import { SettingsPage } from "./pages/Settings";
import { Showdown } from "./pages/Showdown";
import { Storage } from "./pages/Storage";
import { Welcome } from "./pages/Welcome";
import { ContextMenu } from "./ui/Actions";
import { Empty, Eye } from "./ui/bits";
import { DEFAULT_NAME } from "./ui/Brand";
import { Shell, Toasts, WindowControls } from "./ui/Shell";
import { CopiesDialog, CopiesReport } from "./ui/Copies";
import { DiscordDialog } from "./ui/Discord";
import { WhatsNew } from "./ui/WhatsNew";
import { Viewer } from "./ui/Viewer";
import { Screensaver } from "./ui/Screensaver";
import { RecycleDialog } from "./ui/Recycle";
import { RenameDialog } from "./ui/Rename";

const CLIPPING = new Set<Route["page"]>(["clipping", "clip-keys", "clip-saved", "recordings", "clip-settings"]);

function Page({ route }: { route: Route }) {
  switch (route.page) {
    case "overview": return <Overview />;
    case "clipping": return <Clipping />;
    case "clip-keys": return <ClipKeys />;
    case "clip-saved": return <SavedClips />;
    case "recordings": return <Recordings />;
    case "clip-settings": return <ClipSettingsPage />;
    case "clips": return <Clips />;
    case "games": return <GameLibrary />;
    case "game": return <GamePage id={route.id ?? null} />;
    case "favourites": return <Favourites />;
    case "recent": return <Recent />;
    case "timeline": return <Timeline />;
    case "highlights": return <Highlights />;
    case "showdown": return <Showdown />;
    case "recap": return <RecapPage id={route.id} />;
    case "year": return <YearPage id={route.id} />;
    case "search": return <Search />;
    case "similar": return <Similar id={route.id} />;
    case "collections": return <Collections />;
    case "collection": return <CollectionPage id={route.id!} />;
    case "import": return <ImportQueue />;
    case "ai": return <AiProcessing />;
    case "storage": return <Storage />;
    case "settings": return <SettingsPage />;
  }
}

export function App() {
  const ready = useStore((s) => s.ready), fatal = useStore((s) => s.fatal), route = useStore((s) => s.route);
  const account = useStore((s) => s.account);
  const viewing = useStore((s) => s.viewer != null), welcome = useStore((s) => s.info?.folders.length === 0 && s.clips.length === 0);
  useEffect(() => {
    void checkAccount().then((a) => { if (a?.signedIn) void start(); });
    // Shown once the first paint is ready, so the window never flashes white.
    requestAnimationFrame(() => void getCurrentWindow().show());
    const menu = (e: Event) => { if (!(e.target as HTMLElement).closest("input,textarea,.selectable")) e.preventDefault(); };
    addEventListener("contextmenu", menu);
    return () => removeEventListener("contextmenu", menu);
  }, []);

  if (account && !account.signedIn) {
    return <AccountPage state={account} onSignedIn={() => { useStore.setState({ account: { ...account, signedIn: true } }); void start(); }} />;
  }
  if (!ready) {
    return (
      <div data-tauri-drag-region className="flex h-full flex-col">
        <div data-tauri-drag-region className="flex justify-end"><WindowControls /></div>
        <div className="min-h-0 flex-1">{fatal ? <Empty title={`${DEFAULT_NAME} could not open your library`} action={<button className="btn" onClick={() => location.reload()}>Try again</button>}>{fatal}</Empty> : <div className="grid h-full place-items-center"><Eye size={60} busy /></div>}</div>
      </div>
    );
  }
  return <>
    {welcome && route.page !== "settings" && !CLIPPING.has(route.page) ? <Welcome /> : <Shell overlay={viewing && <Viewer />}><Page key={`${route.page}:${route.id}`} route={route} /></Shell>}
    <ContextMenu />
    <DiscordDialog />
    <CopiesDialog />
    <CopiesReport />
    <RecycleDialog />
    <RenameDialog />
    <WhatsNew />
    <Toasts />
    <Screensaver />
  </>;
}
