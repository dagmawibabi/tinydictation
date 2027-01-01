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
  $("language").textContent = language().name;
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

// ---------- The list of languages: those on this computer first, with a button to delete what was downloaded ----------

const TRASH = '<svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 4.25h11M6 4V2.5h4V4M4 4.5l.6 9h6.8l.6-9M6.6 7v4M9.4 7v4"/></svg>';

function languageRow(l) {
  const row = document.createElement("div"), pick = document.createElement("button");
  const on = l.code === app.settings.language;
  pick.className = "pick";
  pick.textContent = l.name;
  if (on) pick.ariaCurrent = "true";
  pick.onclick = () => {
    $("languages").hidePopover();
    save({ language: l.code }).then(showModel);
  };
  row.append(pick);
  if (app.disk[l.pack]) { // 0: it came with the app
    const del = document.createElement("button");
    del.className = "delete";
    del.innerHTML = TRASH;
    del.title = del.ariaLabel = `Delete ${l.name}`;
    del.onclick = () => askDelete(l);
    row.append(del);
  }
  return row;
}

function showLanguages() {
  const here = app.catalog.languages.filter((l) => app.disk[l.pack] != null);
  const rest = app.catalog.languages.filter((l) => app.disk[l.pack] == null);
  const rows = here.map(languageRow);
  if (here.length && rest.length) rows.push(document.createElement("hr"));
  $("languages").replaceChildren(...rows, ...rest.map(languageRow));
}

function askDelete(l) {
  const others = app.catalog.languages.filter((o) => o.pack === l.pack && o !== l).map((o) => o.name);
  const names = others.length > 4 ? [...others.slice(0, 3), `${others.length - 3} more`] : others;
  const shared = names.length ? ` ${new Intl.ListFormat("en").format(names)} ${names.length > 1 ? "use" : "uses"} the same model and will go too.` : "";
  $("languages").hidePopover();
  $("delete-title").textContent = `Delete ${l.name}?`;
  $("delete").querySelector("p").textContent = `This frees ${mb(app.disk[l.pack])}.${shared} You can download it again later.`;
  $("delete").returnValue = "";
  $("delete").onclose = async () => {
    if ($("delete").returnValue !== "delete") return;
    try {
      await invoke("delete_model", { pack: l.pack });
    } catch (e) {
      say(e);
    }
    app.disk = await invoke("disk");
  };
  $("delete").showModal();
  $("delete").focus(); // not its first button, which would get the focus ring
}

$("languages").addEventListener("beforetoggle", (e) => {
  if (e.newState !== "open") return;
  showLanguages();
  const b = $("language").getBoundingClientRect(), s = $("languages").style;
  const below = b.bottom + 272 <= innerHeight;
  s.left = `${b.left}px`;
  s.width = `${b.width}px`;
  s.top = below ? `${b.bottom + 4}px` : "auto";
  s.bottom = below ? "auto" : `${innerHeight - b.top + 4}px`;
});
$("languages").addEventListener("toggle", (e) => {
  if (e.newState !== "open") return;
  // at the chosen one if it is here, otherwise at the top, where those that are here are
  const on = app.disk[language().pack] != null && $("languages").querySelector("[aria-current]");
  if (on) on.scrollIntoView({ block: "center" });
  else $("languages").scrollTop = 0;
  (on || $("languages").querySelector(".pick")).focus({ preventScroll: true });
});

// as in a list of the system: arrows, Home and End, and typing the start of a name
let typed = "", typedAt = 0;
$("languages").onkeydown = (e) => {
  const all = [...$("languages").querySelectorAll(".pick")];
  const at = all.indexOf(document.activeElement.closest("div").querySelector(".pick"));
  let to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key];
  if (to === undefined && e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.altKey && !e.metaKey) {
    typed = (e.timeStamp - typedAt < 800 ? typed : "") + e.key.toLowerCase();
    typedAt = e.timeStamp;
    to = all.findIndex((b) => b.textContent.toLowerCase().startsWith(typed));
  }
  if (to === undefined) return;
  e.preventDefault();
  all[to]?.focus();
};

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
  if (!ok || app.os === "macos") setTimeout(showAccess, 1000);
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
  await listen("model", async ({ payload: m }) => {
    if (!app) return;
    app.model = m;
    showModel();
    if (m.phase === "ready" || m.phase === "missing") app.disk = await invoke("disk");
  });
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
  $("finish").value = !app.settings.enter ? "" : app.settings.ctrl_enter ? "ctrl" : "enter";
  $("autostart").checked = app.autostart;
  if (app.os === "macos") {
    $("autostart").labels[0].textContent = "Open at login";
    $("finish").options[1].textContent = "Press Return";
    $("finish").options[2].textContent = "Press ⌘ Return";
  } else if (app.os === "linux") {
    $("autostart").labels[0].textContent = "Start at login";
    $("access-text").textContent = "TinyDictation needs input device permission to see the key and type.";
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
