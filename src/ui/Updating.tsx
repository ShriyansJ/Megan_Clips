import { listen } from "@tauri-apps/api/event";
import { Download } from "lucide-react";
import { useEffect, useState } from "react";
import { useStore } from "../lib/store";
import { useName } from "./Brand";

/** While MEGAN installs an update by itself as it opens, so it closing for a moment is no surprise. */
export function Updating() {
  const [version, setVersion] = useState<string | null>(null), app = useName();
  const u = useStore((s) => s.info?.update);
  useEffect(() => {
    const off = listen<string>("updating", (e) => setVersion(e.payload || null)); // empty: it didn't install, and MEGAN carries on
    return () => { void off.then((f) => f()); };
  }, []);
  const busy = u?.automatic && (u.downloading || u.installing);
  const shown = busy ? u!.available?.version ?? version : version;
  if (!shown) return null;
  const progress = u?.downloading && u.progress != null ? ` ${Math.round(u.progress * 100)}%` : "";
  return (
    <div role="status" className="pointer-events-none fixed inset-x-0 bottom-8 z-[210] flex justify-center px-6">
      <div className="pop flex animate-in items-center gap-3 px-5 py-3.5">
        <Download size={18} className="shrink-0 text-accent" />
        <div>
          <p className="font-medium">Updating {app} to {shown}{progress}</p>
          <p className="text-muted">{u?.installing ? "Installing. It opens again by itself in a moment." : "It closes for a moment and opens again by itself."}</p>
        </div>
      </div>
    </div>
  );
}
