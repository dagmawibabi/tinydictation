// Puts the English model where the installer picks it up: src-tauri/bundled. Runs before every build; does nothing
// when the files are there already.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";

const root = new URL("../src-tauri/", import.meta.url);
const catalog = JSON.parse(readFileSync(new URL("catalog.json", root)));
const english = catalog.packs[catalog.languages.find((l) => l.code === "en").pack];
const dir = new URL("bundled/", root);
const stamp = new URL("release.txt", dir); // which model release the files are from
mkdirSync(dir, { recursive: true });
const current = existsSync(stamp) && readFileSync(stamp, "utf8") === catalog.revision;

for (const { file, sha256 } of [english, catalog.vad]) {
  const to = new URL(file.replace(/\.gz$/, ""), dir);
  if (current && existsSync(to)) continue;
  console.log(`Downloading ${file}`);
  const res = await fetch(`https://huggingface.co/TelegramMessenger/TinyASR/resolve/${catalog.revision}/models/${file}`);
  if (!res.ok) throw new Error(`${file}: HTTP ${res.status}`);
  const gz = Buffer.from(await res.arrayBuffer());
  if (createHash("sha256").update(gz).digest("hex") !== sha256) throw new Error(`${file}: wrong checksum`);
  const part = new URL(`${to.href}.part`);
  writeFileSync(part, gunzipSync(gz));
  renameSync(part, to);
}
writeFileSync(stamp, catalog.revision);
