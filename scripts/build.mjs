// Builds both installers: one with the English model inside, and a lite one without any. They install the same program.
// On Windows they are TinyDictation-setup.exe and TinyDictation-lite-setup.exe, on a Mac TinyDictation.dmg and
// TinyDictation-lite.dmg, for the kind of processor the Mac has.
import { execFileSync } from "node:child_process";
import { readFileSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
const { version } = JSON.parse(readFileSync(new URL("package.json", root)));
const mac = process.platform === "darwin";
const out = new URL(`src-tauri/target/release/bundle/${mac ? "dmg" : "nsis"}/`, root);
const done = mac ? new URL("../", out) : out; // on a Mac, making one image empties the folder of the one before
const built = mac ? `TinyDictation_${version}_${process.arch === "arm64" ? "aarch64" : "x64"}.dmg` : `TinyDictation_${version}_x64-setup.exe`;
const ending = mac ? ".dmg" : "-setup.exe";
const cli = fileURLToPath(new URL("node_modules/@tauri-apps/cli/tauri.js", root));

function tauri(name, ...args) {
  execFileSync(process.execPath, [cli, ...args], { cwd: fileURLToPath(root), stdio: "inherit" });
  renameSync(new URL(built, out), new URL(name + ending, done));
}

tauri("TinyDictation", "build");
tauri("TinyDictation-lite", "bundle", "--config", JSON.stringify({ bundle: { resources: null } }));
