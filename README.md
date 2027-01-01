# TinyDictation

Hold a key, speak, and the words appear wherever your cursor is as you say them. Recognition runs on your PC with
[TinyASR](https://github.com/dkaraush/tinyasr), Telegram's open-source speech model. Nothing you say leaves the machine.

<table>
  <tr>
    <td><a href="marketing/carousel/01-intro.png"><img src="marketing/carousel/01-intro.png" alt="Hold a key. Speak. It types."></a></td>
    <td><a href="marketing/carousel/02-hold-space.png"><img src="marketing/carousel/02-hold-space.png" alt="Hold Space and start talking: the app window while it listens"></a></td>
    <td><a href="marketing/carousel/03-any-app.png"><img src="marketing/carousel/03-any-app.png" alt="It types where your cursor is, here in an email"></a></td>
    <td><a href="marketing/carousel/04-languages.png"><img src="marketing/carousel/04-languages.png" alt="94 languages and variants, with Amharic picked in the list"></a></td>
  </tr>
  <tr>
    <td><a href="marketing/carousel/05-any-key.png"><img src="marketing/carousel/05-any-key.png" alt="Pick any key: Space, Right Ctrl, F9 or Ctrl + Alt + D"></a></td>
    <td><a href="marketing/carousel/06-offline.png"><img src="marketing/carousel/06-offline.png" alt="Your voice stays on your PC"></a></td>
    <td><a href="marketing/carousel/07-themes.png"><img src="marketing/carousel/07-themes.png" alt="The app window in light and dark"></a></td>
    <td><a href="marketing/carousel/08-links.png"><img src="marketing/carousel/08-links.png" alt="Put your keyboard to rest"></a></td>
  </tr>
</table>

- **Any key.** Hold Space by default (a quick tap is still a space), or pick another key or combination.
- **Live.** Words are typed while you talk, and corrected as the sentence becomes clear.
- **Hands-free sending.** Have it press Enter, or Ctrl + Enter, when you finish, and your message is sent when you let go of the key.
- **94 languages and variants**, Amharic included. English (with Russian and Ukrainian) comes with the full installer; the others are
  a 30-40 MB download for each group of related languages.
- **Lives in the tray.** Closing the window closes its web view too; Quit is in the tray menu.

## Download

- [TinyDictation with English](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-setup.exe)
  (35 MB) works right away, without internet.
- [TinyDictation Lite](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite-setup.exe)
  (under 2 MB) has no model inside. Pick your language in the app and it downloads that one, 30 to 40 MB.

Both install the same app. The installers aren't signed, so Windows may warn about them: choose More info, then Run anyway.
Older versions are on the [releases page](https://github.com/dagmawibabi/tinydictation/releases).

## Build

Needs Rust (MSVC) and Node.

```powershell
npm install
npm run build
```

Both installers land in `src-tauri/target/release/bundle/nsis/`. The build first fetches
the English model (34 MB) into `src-tauri/bundled/`. All models come from a pinned revision and are checked against the
checksums in `src-tauri/catalog.json`. `python scripts/catalog.py` rebuilds that file.

## Good to know

- A key that types something (Space, letters) has to be held for a moment to start, and is left alone while a full-screen app is in front.
- Windows doesn't let normal apps type into programs that run as administrator.

## Code

| File | What it does |
|---|---|
| `src-tauri/src/keys.rs` | keyboard hook, typing and correcting the text |
| `src-tauri/src/audio.rs` | microphone, resampling to 16 kHz |
| `src-tauri/src/speech.rs` | the worker that owns the model |
| `src-tauri/src/models.rs` | language catalog, downloads |
| `src-tauri/src/overlay.rs` | the pill shown while you speak |
| `ui/` | the window: plain HTML, CSS and JS |

Tests: `cargo test` in `src-tauri` (after `node scripts/model.mjs`, once). Building with `--features wav-input` and setting `TINYDICTATION_WAV` to a 16-bit mono
48 kHz WAV feeds that file in place of the microphone.
