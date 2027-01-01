// Builds both installers: one with the English model inside, and a lite one without any. They install the same program.
// On Windows they are TinyDictation-setup.exe and TinyDictation-lite-setup.exe, on a Mac TinyDictation.dmg and
// TinyDictation-lite.dmg, and on Linux the corresponding AppImage/deb/rpm packages.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
const { version } = JSON.parse(readFileSync(new URL("package.json", root)));
const mac = process.platform === "darwin";
const linux = process.platform === "linux";
const cli = fileURLToPath(new URL("node_modules/@tauri-apps/cli/tauri.js", root));

function hasCmd(cmd) {
  try {
    execFileSync("which", [cmd], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
}

function tauri(name, ...args) {
  if (linux) {
    const targets = ["appimage"];
    if (hasCmd("dpkg-deb")) targets.push("deb");
    if (hasCmd("rpmbuild")) targets.push("rpm");
    const env = { APPIMAGE_EXTRACT_AND_RUN: "1", NO_STRIP: "true", ...process.env };
    execFileSync(process.execPath, [cli, ...args, "--bundles", targets.join(",")], { cwd: fileURLToPath(root), stdio: "inherit", env });
    const bundleRoot = new URL("src-tauri/target/release/bundle/", root);
    for (const kind of targets) {
      const dir = new URL(`${kind}/`, bundleRoot);
      if (!existsSync(dir)) continue;
      for (const f of readdirSync(dir)) {
        if (!/^(tiny[-_]?dictation)/i.test(f) || f.includes("-lite")) continue;
        if (!/\.(AppImage|deb|rpm|tar\.gz)$/.test(f)) continue;
        const ext = f.endsWith(".tar.gz") ? ".tar.gz" : f.slice(f.lastIndexOf("."));
        renameSync(new URL(f, dir), new URL(`${name}${ext}`, bundleRoot));
      }
    }
    return;
  }

  const out = new URL(`src-tauri/target/release/bundle/${mac ? "dmg" : "nsis"}/`, root);
  const done = mac ? new URL("../", out) : out; // on a Mac, making one image empties the folder of the one before
  const built = mac ? `TinyDictation_${version}_${process.arch === "arm64" ? "aarch64" : "x64"}.dmg` : `TinyDictation_${version}_x64-setup.exe`;
  const ending = mac ? ".dmg" : "-setup.exe";
  execFileSync(process.execPath, [cli, ...args], { cwd: fileURLToPath(root), stdio: "inherit" });
  renameSync(new URL(built, out), new URL(name + ending, done));
}

tauri("TinyDictation", "build");
tauri("TinyDictation-lite", "bundle", "--config", JSON.stringify({ bundle: { resources: null } }));
