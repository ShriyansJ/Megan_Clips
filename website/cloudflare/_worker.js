// Runs on Cloudflare, only for the addresses in _routes.json. Its file hosting can't do two things this site needs:
// send part of a video, which is how browsers skip about in one (Safari won't play it at all without), and send a file
// over 25 MB. The installer is, so publish.mjs uploads it in pieces and this puts them back together.
export default {
  async fetch(request, env) {
    if (request.method !== "GET" && request.method !== "HEAD") return new Response("Not allowed", { status: 405, headers: { Allow: "GET, HEAD" } });
    const { pathname } = new URL(request.url), file = (at) => env.ASSETS.fetch(new URL(at, request.url));
    if (pathname.startsWith("/download/")) return pathname.endsWith(".exe") ? installer(request, file, pathname) : file("/not-here");
    if (pathname.endsWith(".mp4")) return video(request, file, pathname);
    return env.ASSETS.fetch(request);
  },
};

async function installer(request, file, pathname) {
  const about = await file(`${pathname}.json`);
  if (!about.ok) return about;
  const { size, pieces, sha256 } = await about.json();
  const headers = {
    "Content-Type": "application/octet-stream",
    "Content-Length": String(size),
    "Content-Disposition": `attachment; filename="${pathname.split("/").pop()}"`,
    "Cache-Control": "public, max-age=300",
    ETag: `"${sha256}"`,
    "X-Content-Type-Options": "nosniff",
    "X-Robots-Tag": "noindex",
  };
  if (request.headers.get("If-None-Match") === headers.ETag) return new Response(null, { status: 304, headers: { ETag: headers.ETag } });
  if (request.method === "HEAD") return new Response(null, { headers });
  const { readable, writable } = new FixedLengthStream(size);
  // Each piece goes straight through, so the whole installer is never held in memory.
  void (async () => {
    try {
      for (let n = 1; n <= pieces; n++) {
        const piece = await file(`${pathname}.${n}`);
        if (!piece.ok) throw new Error(`piece ${n} is missing`);
        await piece.body.pipeTo(writable, { preventClose: true });
      }
      await writable.close();
    } catch (e) {
      await writable.abort(e).catch(() => {});
    }
  })();
  return new Response(readable, { headers });
}

async function video(request, file, pathname) {
  const whole = await file(pathname);
  if (!whole.ok) return whole;
  const bytes = await whole.arrayBuffer(), size = bytes.byteLength, headers = new Headers(whole.headers), etag = headers.get("ETag");
  headers.set("Accept-Ranges", "bytes");
  headers.delete("Content-Encoding");
  if (etag && request.headers.get("If-None-Match") === etag) return new Response(null, { status: 304, headers });
  const send = (from, to, status) => { headers.set("Content-Length", String(to - from)); return new Response(request.method === "HEAD" ? null : bytes.slice(from, to), { status, headers }); };
  const [, a, b] = /^bytes=(\d*)-(\d*)$/.exec(request.headers.get("Range") ?? "") ?? [], since = request.headers.get("If-Range");
  // No part asked for, or they have part of an older copy: send all of it.
  if ((!a && !b) || (since && since !== etag)) return send(0, size, 200);
  const from = a ? +a : Math.max(0, size - +b), to = a && b ? Math.min(+b + 1, size) : size;
  if (from >= to) return new Response(null, { status: 416, headers: { "Content-Range": `bytes */${size}` } });
  headers.set("Content-Range", `bytes ${from}-${to - 1}/${size}`);
  return send(from, to, 206);
}
