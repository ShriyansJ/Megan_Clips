import { Pencil, Plus, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import type { Clip } from "../lib/api";
import { plural } from "../lib/format";
import { act, go, refreshCollections, useStore } from "../lib/store";
import { AskDialogs, type Ask } from "../ui/Actions";
import { Confirm, Empty, NameDialog, PageHead } from "../ui/bits";
import { thumbUrl } from "../ui/ClipCard";
import { useClipScene } from "../ui/Scene";
import { ClipPage } from "./Clips";

export function Collections() {
  const collections = useStore((s) => s.collections), byId = useStore((s) => s.byId), cache = useStore((s) => s.info!.cacheDir);
  const [ask, setAsk] = useState<Ask>(null);
  const create = <button className="btn" onClick={() => setAsk({ kind: "collection", ids: [] })}><Plus size={15} />New collection</button>;
  return (
    <div className="flex h-full flex-col overflow-y-auto [scrollbar-gutter:stable]">
      <PageHead title="Collections" sub={collections.length > 0 && plural(collections.length, "collection")}>{collections.length > 0 && create}</PageHead>
      {!collections.length && <div className="flex-1"><Empty title="Group clips your way" action={create}>Make a collection for a montage, a friend, or your best aces. A clip can be in as many as you like.</Empty></div>}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-5 px-7 pb-10">
        {collections.map((c) => {
          const clips = c.clips.map((id) => byId.get(id)).filter((x): x is Clip => !!x);
          const art = clips.filter((x) => x.cacheKey).slice(0, 3);
          return (
            <button key={c.id} onClick={() => go({ page: "collection", id: c.id })} className="group text-left">
              <div className="clip-media grid grid-cols-3 grid-rows-2 gap-[3px]">
                {art.length ? art.map((x, i) => <img key={x.id} src={thumbUrl(cache, x.cacheKey!)} alt="" className={`size-full min-h-0 object-cover ${art.length === 1 ? "col-span-3 row-span-2" : i === 0 ? "col-span-2 row-span-2" : art.length === 2 ? "row-span-2" : ""}`} />)
                  : <span className="col-span-3 row-span-2 grid place-items-center text-faint">Empty</span>}
              </div>
              <p className="mt-2.5 truncate font-medium group-hover:text-accent">{c.name}</p>
              <p className="num text-[12.5px] text-muted">{plural(clips.length, "clip")}</p>
            </button>
          );
        })}
      </div>
      <AskDialogs ask={ask} onClose={() => setAsk(null)} />
    </div>
  );
}

export function CollectionPage({ id }: { id: number }) {
  const collection = useStore((s) => s.collections.find((c) => c.id === id)), byId = useStore((s) => s.byId);
  const [dialog, setDialog] = useState<"rename" | "delete" | null>(null);
  const clips = useMemo(() => (collection?.clips ?? []).map((c) => byId.get(c)).filter((x): x is Clip => !!x), [collection, byId]);
  const front = clips.find((c) => c.cacheKey);
  useClipScene(front);
  if (!collection) return <Empty title="This collection no longer exists" action={<button className="btn" onClick={() => go({ page: "collections" })}>Collections</button>} />;
  return <>
    <ClipPage tall={!!front} title={collection.name} clips={clips}
      actions={<><button className="btn" onClick={() => setDialog("rename")}><Pencil size={14} />Rename</button><button className="btn btn-icon" aria-label="Delete collection" onClick={() => setDialog("delete")}><Trash2 size={15} /></button></>}
      empty={<Empty title="Nothing in here yet" action={<button className="btn" onClick={() => go({ page: "clips" })}>Browse clips</button>}>Right-click any clip and choose Add to collection.</Empty>} />
    {dialog === "rename" && <NameDialog title="Rename collection" label="Name" initial={collection.name} action="Rename" onClose={() => setDialog(null)} onSave={async (name) => { await act("save_collection", { id, name }); await refreshCollections(); }} />}
    {dialog === "delete" && <Confirm title={`Delete ${collection.name}?`} action="Delete collection" body="The clips stay in your library." onClose={() => setDialog(null)} onYes={async () => { await act("delete_collection", { id }, "Collection deleted"); go({ page: "collections" }); await refreshCollections(); }} />}
  </>;
}
