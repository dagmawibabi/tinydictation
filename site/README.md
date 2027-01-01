# TinyDictation site

One SvelteKit page with a working demo: TinyASR, the app's speech engine, runs in the visitor's browser.

```powershell
pnpm install
pnpm dev
```

`pnpm build` writes a static site to `build/`. Any static host will do, but it has to be https (or localhost):
browsers give the microphone to nothing else. No special headers are needed.

## Design

Black, white and steel greys, no accent colour. Sora only, self-hosted; headlines thicken from a hairline. Square
corners and 1px rules, except keycaps and the pill, which are round because the real ones are. The level bars are the
only motif: they follow the voice, fill up as the model downloads and mark the open question.

## The demo

| File                                    | What it does                                             |
| --------------------------------------- | -------------------------------------------------------- |
| `src/lib/components/Hero.svelte`        | the key, the text field and the download                 |
| `src/lib/components/Levels.svelte`      | the level bars                                           |
| `src/lib/dictation/dictation.svelte.ts` | microphone and state                                     |
| `src/lib/dictation/worker.ts`           | downloads and checks the model, runs TinyASR             |
| `src/lib/dictation/engine/`             | TinyASR's own WebAssembly build, and where it came from  |
| `src/lib/data/catalog.json`             | languages and model files, from `src-tauri/catalog.json` |

Models come straight from Telegram's page on Hugging Face, pinned to one revision, checked by SHA-256 and kept in the
browser's Cache Storage. When `src-tauri/catalog.json` changes, copy its `revision`, `vad`, `packs` and `languages`
here too.
