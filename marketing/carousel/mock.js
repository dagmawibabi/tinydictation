// Stands in for the Rust side, so the app's own page (ui/) can be shown in any state. Values are the real app's.
(() => {
  const q = JSON.parse(decodeURIComponent(location.hash.slice(1) || "%7B%7D"));
  const root = document.documentElement;
  root.style.colorScheme = q.theme ?? "light";
  const on = {};
  const state = async () => ({
    trigger: q.key ?? "Space", types: q.types ?? true, autostart: q.autostart ?? true, error: null,
    settings: { toggle: q.toggle ?? false, language: q.language ?? "en", microphone: "", theme: "" },
    catalog: await (await fetch("/src-tauri/catalog.json")).json(),
    model: q.model ?? { phase: "ready", load_ms: 100, disk: 40461808, threads: 8 },
  });
  window.__TAURI__ = {
    core: { invoke: async (c) => (c === "snapshot" ? state() : c === "microphones" ? [] : null) },
    event: { listen: async (n, f) => (on[n] = f) },
  };
  addEventListener("load", () => setTimeout(() => {
    if (q.say) {
      document.getElementById("text").focus();
      on.activity({ payload: { kind: "listening" } });
      on.activity({ payload: { kind: "partial", text: q.say } });
    }
    root.dataset.ready = "1";
  }, 400));
})();
