// Puts this website online at https://megan-clips.pages.dev, along with the installer its Download buttons give people.
//
//   node website/publish.mjs "C:\Users\you\Downloads\MEGAN_1.3.2_x64-setup.exe"
//
// Sign in to Cloudflare first, once: npx wrangler login
// For a new version, change the version number and the download links in index.html, then run this with the new installer.
// Add --only-build to put everything together in website/.publish without sending it.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url)), out = path.join(here, ".publish");
const installer = process.argv.slice(2).find((a) => !a.startsWith("--"));
const stop = (why) => { console.error(why); process.exit(1); };

if (!installer || !existsSync(installer)) stop('Say where the installer is, for example:\n  node website/publish.mjs "C:\\Users\\you\\Downloads\\MEGAN_1.3.2_x64-setup.exe"');

// The page has to be talking about the installer it hands out.
const name = path.basename(installer), version = name.match(/_(\d+\.\d+\.\d+)_/)?.[1], page = readFileSync(path.join(here, "index.html"), "utf8");
const linked = [...new Set([...page.matchAll(/\/download\/([^"]+\.exe)/g)].map((m) => m[1]))];
if (linked.join() !== name) stop(`index.html links to ${linked.join(" and ") || "no installer"}, but you gave me ${name}. Change the links in index.html first.`);
if (!version || !page.includes(`Version ${version},`)) stop(`index.html doesn't say "Version ${version}". Change it there first.`);

rmSync(out, { recursive: true, force: true });
mkdirSync(path.join(out, "download"), { recursive: true });
for (const f of ["index.html", "404.html", "styles.css", "main.js", "fonts", "media"]) cpSync(path.join(here, f), path.join(out, f), { recursive: true });
cpSync(path.join(here, "cloudflare"), out, { recursive: true });

// Cloudflare takes files of up to 25 MB and the installer is bigger, so it goes up in pieces. cloudflare/_worker.js joins them.
const bytes = readFileSync(installer), PIECE = 20 * 1024 * 1024, pieces = Math.ceil(bytes.length / PIECE), sha256 = createHash("sha256").update(bytes).digest("hex");
for (let n = 0; n < pieces; n++) writeFileSync(path.join(out, "download", `${name}.${n + 1}`), bytes.subarray(n * PIECE, (n + 1) * PIECE));
writeFileSync(path.join(out, "download", `${name}.json`), JSON.stringify({ size: bytes.length, pieces, sha256 }));
console.log(`Put together in ${out}\n${name}: ${(bytes.length / 1e6).toFixed(1)} MB in ${pieces} pieces, sha256 ${sha256}`);

if (!process.argv.includes("--only-build")) process.exit(spawnSync("npx --yes wrangler pages deploy --branch main", { cwd: here, stdio: "inherit", shell: true }).status ?? 1);
