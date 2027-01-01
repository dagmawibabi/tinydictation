const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const mb = (bytes) => `${(bytes / 2 ** 20).toFixed(1)} MB`;

let app; // the snapshot from Rust
let waiting = false; // for the new key

const language = () => app.catalog.languages.find((l) => l.code === app.settings.language);

function showKey() {
  const toggles = app.settings.toggle;
  $("key").textContent = waiting ? "Press a key" : app.trigger;
  $("key").classList.toggle("waiting", waiting);
  $("verb").textContent = waiting ? "" : toggles && !app.types ? "Press" : "Hold";
  $("then").hidden = waiting;
  // long combinations: smaller, so the line still ends before the theme button
  const h1 = $("key").parentElement;
  for (let px = 25; px > 11; px--) {
    h1.style.fontSize = `${px}px`;
    if ($("then").getBoundingClientRect().right <= 352) break;
  }
  $("hint").textContent = waiting
    ? "Any key or combination. Esc keeps the current one."
    : toggles
      ? `${app.types ? "Hold for a moment to start, press" : "Press"} again to finish. Esc cancels.`
      : app.types
        ? "A quick tap still types as usual. Esc cancels a dictation."
        : "Words are typed wherever your cursor is. Esc cancels a dictation.";
  $("mode").value = toggles ? "toggle" : "hold";
  $("text").placeholder = `Try it: click here, ${toggles && !app.types ? "press" : "hold"} ${app.trigger} and say something.`;
}

function showModel() {
  const m = app.model, lang = language(), pack = app.catalog.packs[lang.pack];
  const ready = m.phase === "ready";
  $("record").disabled = !ready;
  $("download").hidden = m.phase !== "missing";
  if (m.phase === "missing") $("download").textContent = `Download ${mb(m.bytes)}`;
  $("progress").hidden = m.phase !== "downloading";
  $("progress").firstElementChild.style.width = `${(m.progress ?? 0) * 100}%`;
  $("problem").hidden = !m.error;
  $("problem").textContent = m.error ?? "";

  const state = {
    missing: "Not downloaded yet",
    downloading: `Downloading, ${Math.round((m.progress ?? 0) * 100)}%`,
    loading: "Loading",
    ready: `Ready, loaded in ${(m.load_ms / 1000).toFixed(1)} s`,
  }[m.phase];
  const rows = [
    ["Status", state],
    ["Type", "Zipformer, INT4, runs offline on the CPU"],
    ["Size", ready ? `${mb(m.disk)} on disk, ${m.threads} threads` : `${mb(m.bytes ?? pack.size)} download`],
    ["Error rate", lang.rate ? `${lang.rate}% of ${lang.metric === "WER" ? "words" : "characters"} (FLEURS, by Telegram)` : "Not published for this language"],
    ["License", "Apache 2.0"],
  ];
  $("details").replaceChildren(...rows.flatMap(([k, v]) => {
    const dt = document.createElement("dt"), dd = document.createElement("dd");
    dt.textContent = k;
    dd.textContent = v;
    return [dt, dd];
  }));
  if (!ready) say(m.phase === "missing" ? "Download the model to begin." : "");
  else if (/^Download/.test($("status").textContent)) say("");
}

const say = (s) => ($("status").textContent = s);

async function save(change) {
  Object.assign(app.settings, change);
  try {
    await invoke("save", { settings: app.settings });
  } catch (e) {
    say(e);
  }
}

// Where the Record button's text goes in the test box.
let spot = null;

function write(text) {
  const t = $("text");
  spot ??= [t.selectionStart, t.selectionEnd];
  t.setRangeText(text, ...spot, "end");
  spot[1] = spot[0] + text.length;
  t.scrollTop = t.scrollHeight;
  $("clear").hidden = !t.value;
}

function showActivity(a) {
  if (a.kind === "partial") return write(a.text);
  const on = a.kind === "listening";
  $("record").textContent = on ? "Stop" : "Record";
  $("record").classList.toggle("on", on);
  $("record").disabled = a.kind === "thinking" || app.model.phase !== "ready";
  if (on) say("Listening");
  if (a.kind === "thinking") say("Writing");
  if (a.kind === "cancelled") say("Cancelled");
  if (a.kind === "cancelled" && spot) write("");
  if (a.kind === "failed") say(a.error);
  if (a.kind === "done") {
    say(a.text ? `${a.audio_s.toFixed(1)} s of speech, finished in ${(a.wait_ms / 1000).toFixed(2)} s` : "No speech heard");
    if (a.from_app && a.text) {
      write(a.text + " ");
      $("text").focus();
    }
  }
  if (!on && a.kind !== "thinking") spot = null;
}

const dark = matchMedia("(prefers-color-scheme: dark)");

function showTheme() {
  const label = `Switch to ${dark.matches ? "light" : "dark"} theme`;
  $("theme").title = label;
  $("theme").ariaLabel = label;
}

dark.onchange = showTheme;
showTheme();
$("theme").onclick = () => save({ theme: dark.matches ? "light" : "dark" });

function capture(on) {
  waiting = on;
  invoke("capture_key", { on });
  showKey();
}

// macOS: until the user allows it, the app sees no keys. It can be allowed, or taken back, at any time.
async function showAccess() {
  const ok = await invoke("access");
  $("access").hidden = ok;
  $("hint").hidden = !ok;
  if (app.os === "macos") setTimeout(showAccess, 1000);
}

$("access").querySelector("button").onclick = () => invoke("ask_access");
$("key").onclick = () => capture(!waiting);
addEventListener("blur", () => waiting && capture(false));
$("record").onclick = () => invoke("record", { on: !$("record").classList.contains("on") });
$("text").oninput = () => ($("clear").hidden = !$("text").value);
$("clear").onclick = () => {
  $("text").value = "";
  $("clear").hidden = true;
  say("");
  $("text").focus();
};
$("mode").onchange = (e) => save({ toggle: e.target.value === "toggle" }).then(showKey);
$("finish").onchange = (e) => save({ enter: !!e.target.value, ctrl_enter: e.target.value === "ctrl" });
$("microphone").onchange = (e) => save({ microphone: e.target.value });
$("language").onchange = (e) => save({ language: e.target.value }).then(showModel);
$("autostart").onchange = async (e) => {
  try {
    await invoke("set_autostart", { on: e.target.checked });
  } catch (err) {
    e.target.checked = !e.target.checked;
    say(err);
  }
};
$("download").onclick = () => invoke("download");
document.querySelectorAll("[data-link]").forEach((b) => (b.onclick = () => invoke("open_link", { which: b.dataset.link })));
addEventListener("contextmenu", (e) => e.target.id !== "text" && e.preventDefault());

(async () => {
  await listen("model", (e) => app && ((app.model = e.payload), showModel()));
  await listen("activity", (e) => app && showActivity(e.payload));
  await listen("captured", ({ payload: p }) => {
    waiting = false;
    if (p.trigger) {
      Object.assign(app, { trigger: p.name, types: p.types });
      save({ trigger: p.trigger });
    }
    showKey();
    if (p.error) $("hint").textContent = p.error;
  });
  app = await invoke("snapshot");
  $("language").append(...app.catalog.languages.map((l) => new Option(l.name, l.code)));
  $("language").value = app.settings.language;
  $("finish").value = !app.settings.enter ? "" : app.settings.ctrl_enter ? "ctrl" : "enter";
  $("autostart").checked = app.autostart;
  if (app.os === "macos") {
    $("autostart").labels[0].textContent = "Open at login";
    $("finish").options[1].textContent = "Press Return";
    $("finish").options[2].textContent = "Press ⌘ Return";
  }
  showAccess();
  showKey();
  showModel();
  if (app.error) say(app.error);

  const mic = app.settings.microphone, mics = await invoke("microphones");
  if (mic && !mics.includes(mic)) mics.push(mic);
  $("microphone").append(...mics.map((m) => new Option(m, m)));
  $("microphone").value = mic;
})();
