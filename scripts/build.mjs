// Builds both installers: TinyDictation-setup.exe with the English model inside, and TinyDictation-lite-setup.exe
// without any. They install the same program.
import { execFileSync } from "node:child_process";
import { readFileSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
const { version } = JSON.parse(readFileSync(new URL("package.json", root)));
const out = new URL("src-tauri/target/release/bundle/nsis/", root);
const cli = fileURLToPath(new URL("node_modules/@tauri-apps/cli/tauri.js", root));

function tauri(name, ...args) {
  execFileSync(process.execPath, [cli, ...args], { cwd: fileURLToPath(root), stdio: "inherit" });
  renameSync(new URL(`TinyDictation_${version}_x64-setup.exe`, out), new URL(name, out));
}

tauri("TinyDictation-setup.exe", "build");
tauri("TinyDictation-lite-setup.exe", "bundle", "--config", JSON.stringify({ bundle: { resources: null } }));
