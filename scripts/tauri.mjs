// Runs the Tauri CLI, adding local/tauri.json when there is one. `local/` is ignored by git, so a private icon and logo stay private.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";

const args = process.argv.slice(2);
if (existsSync("local/tauri.json")) args.splice(1, 0, "--config", "local/tauri.json");
process.exit(spawnSync(process.execPath, ["node_modules/@tauri-apps/cli/tauri.js", ...args], { stdio: "inherit" }).status ?? 1);
