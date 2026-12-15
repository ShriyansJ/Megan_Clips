// Builds a release that existing copies of MEGAN can update to.
//
//   npm run release              (notes from this version's entry in CHANGELOG.md)
//   npm run release -- notes.md  (notes from a file instead)
//
// Signs the installer with your updater key (MEGAN_UPDATER_KEY, or ~/.tauri/megan-updater.key) and writes
// latest.json beside it. Upload both to a GitHub release tagged v<version>: every MEGAN checks
// releases/latest/download/latest.json, and only installs files signed by this key.
import { execSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { versions } from "./bump.mjs";

const REPO = "ShriyansJ/Megan_Clips";
const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const version = conf.version, name = conf.productName;
const { found, shared } = versions();
if (shared !== version) {
  console.error("The version isn't the same everywhere:\n" + found.map((f) => `  ${f.version}  ${f.file}`).join("\n"));
  console.error("\nSet it in all of them with: npm run bump -- <new version>");
  process.exit(1);
}
const key = process.env.MEGAN_UPDATER_KEY ?? join(homedir(), ".tauri", "megan-updater.key");
if (!existsSync(key)) {
  console.error(`No updater key at ${key}. Without it, copies of ${name} already installed can't update to this build.`);
  process.exit(1);
}
// The app shows CHANGELOG.md after it updates, so every version needs its entry there.
const entry = readFileSync("CHANGELOG.md", "utf8").split(/^## /m).find((s) => s.split(/[\s·]/)[0] === version);
if (!entry) {
  console.error(`CHANGELOG.md has no notes for ${version}. Add them under "## ${version} · <date>", newest first.`);
  process.exit(1);
}
const notes = process.argv[2] ? readFileSync(process.argv[2], "utf8").trim() : entry.slice(entry.indexOf("\n")).trim();

execSync(`npx tauri build --config "{\\"bundle\\":{\\"createUpdaterArtifacts\\":true}}"`, {
  stdio: "inherit",
  env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "" },
});

const dir = "src-tauri/target/release/bundle/nsis", setup = `${name}_${version}_x64-setup.exe`;
const signature = readFileSync(join(dir, `${setup}.sig`), "utf8").trim();
const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": { signature, url: `https://github.com/${REPO}/releases/download/v${version}/${setup}` } },
};
writeFileSync(join(dir, "latest.json"), JSON.stringify(manifest, null, 2) + "\n");
console.log(`\nUpload to the v${version} release:\n  ${join(dir, setup)}\n  ${join(dir, "latest.json")}`);
