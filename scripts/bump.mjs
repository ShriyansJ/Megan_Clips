// Raises MEGAN's version everywhere it's written, so they can't drift apart.
//
//   npm run bump -- 1.2.11      sets the new version in every file below
//   npm run bump                 says the version each file has now
//
// `npm run release` runs the same check and stops if any file disagrees.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** Each place the version is written, as a pattern whose first group is the version. Each must match exactly once. */
export const places = [
  ["src-tauri/tauri.conf.json", /^ {2}"version": "([^"]+)",$/m],
  ["src-tauri/Cargo.toml", /^\[package\]\r?\nname = "megan"\r?\nversion = "([^"]+)"$/m],
  ["src-tauri/Cargo.lock", /^name = "megan"\r?\nversion = "([^"]+)"$/m],
  ["package.json", /^ {2}"version": "([^"]+)",$/m],
  ["package-lock.json", /^ {2}"name": "megan",\r?\n {2}"version": "([^"]+)",$/m],
  ["package-lock.json", /^ {4}"": \{\r?\n {6}"name": "megan",\r?\n {6}"version": "([^"]+)",$/m],
  ["README.md", /`MEGAN_([^_`]+)_x64-setup\.exe`/],
];

function find(text, file, pattern) {
  const all = [...text.matchAll(new RegExp(pattern.source, pattern.flags + "gd"))];
  if (all.length !== 1) throw new Error(`${file}: expected the version once, found it ${all.length} times`);
  return all[0];
}

/** The version in each place, and the one they all share, or null if they disagree. */
export function versions() {
  const found = places.map(([file, pattern]) => ({ file, version: find(readFileSync(file, "utf8"), file, pattern)[1] }));
  const shared = new Set(found.map((f) => f.version)).size === 1 ? found[0].version : null;
  return { found, shared };
}

function set(next) {
  if (!/^\d+\.\d+\.\d+$/.test(next)) throw new Error(`"${next}" isn't a version like 1.2.11`);
  // Work everything out before writing anything, so a file that doesn't match leaves them all as they were.
  const texts = new Map();
  for (const [file, pattern] of places) {
    const text = texts.get(file) ?? readFileSync(file, "utf8");
    const [start, end] = find(text, file, pattern).indices[1];
    texts.set(file, text.slice(0, start) + next + text.slice(end));
  }
  for (const [file, text] of texts) writeFileSync(file, text);
  for (const { file, version } of versions().found) console.log(`  ${version}  ${file}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    if (process.argv[2]) set(process.argv[2]);
    else {
      const { found, shared } = versions();
      for (const { file, version } of found) console.log(`  ${version}  ${file}`);
      console.log(shared ? `\nAll at ${shared}.` : "\nThese disagree. Run: npm run bump -- <new version>");
      if (!shared) process.exitCode = 1;
    }
  } catch (e) {
    console.error(e.message);
    process.exitCode = 1;
  }
}
