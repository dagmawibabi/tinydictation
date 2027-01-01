# TinyDictation

Hold a key, speak, and the words appear wherever your cursor is as you say them. Recognition runs on your Windows or Linux PC, Mac or Android phone with
[TinyASR](https://github.com/dkaraush/tinyasr), Telegram's open-source speech model. Nothing you say leaves the device.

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
- **Hands-free sending.** Have it press Enter, or Ctrl + Enter (Command + Return on a Mac), when you finish, and your message is sent when you let go of the key.
- **94 languages and variants**, Amharic included. English (with Russian and Ukrainian) comes with the full installer; the others are
  a 30-40 MB download for each group of related languages. Downloaded ones come first
  in the language list, and can be deleted there.
- **Lives in the tray**, or the menu bar on a Mac. Closing the window closes its web view too; Quit is in the tray menu.

## Download

| | With English | Lite |
|---|---|---|
| Windows | [TinyDictation-setup.exe](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-setup.exe) (35 MB) | [TinyDictation-lite-setup.exe](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite-setup.exe) (under 2 MB) |
| Mac, Apple silicon | [TinyDictation.dmg](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation.dmg) (36 MB) | [TinyDictation-lite.dmg](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite.dmg) (under 3 MB) |
| Linux, any distribution | [TinyDictation.AppImage](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation.AppImage) (113 MB) | [TinyDictation-lite.AppImage](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite.AppImage) (80 MB) |
| Debian and Ubuntu | [TinyDictation.deb](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation.deb) (36 MB) | [TinyDictation-lite.deb](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite.deb) (under 3 MB) |
| Fedora | [TinyDictation.rpm](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation.rpm) (36 MB) | [TinyDictation-lite.rpm](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite.rpm) (under 3 MB) |
| Android 13 or newer | [TinyDictation.apk](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation.apk) (36 MB) | [TinyDictation-lite.apk](https://github.com/dagmawibabi/tinydictation/releases/latest/download/TinyDictation-lite.apk) (under 3 MB) |

The one with English works right away, without internet. Lite has no model inside: pick your language in the app and it
downloads that one, 30 to 40 MB. Otherwise they are the same app.

The Windows installers aren't signed, so Windows may warn about them: choose More info, then Run anyway.
Older versions are on the [releases page](https://github.com/dagmawibabi/tinydictation/releases).

### Mac

The download needs Apple silicon (M1 or later) and macOS 14.5 or later. On an Intel Mac you can [build it](#build) yourself,
though that hasn't been tested. Open the `.dmg`, drag the app to Applications and start it. macOS blocks the first start,
because the app isn't signed with an Apple certificate: choose Open Anyway in System Settings > Privacy & Security, then
start it again. It then asks for two things:

- **Microphone**, to hear you.
- **Accessibility**, to see the key and type. Press Allow it in the app's window, then turn TinyDictation on in
  System Settings > Privacy & Security > Accessibility.

For the same reason macOS no longer recognizes the app after an update, though the switch still looks on. Remove TinyDictation from the Accessibility list with the minus button, then allow it again.

### Android

Open the APK on your phone, and allow your browser or file manager to install apps if Android asks. It may warn you, because the
app doesn't come from Google Play. Turn on **Floating button** in the app, then allow two things:

- **Microphone**, to hear you.
- **Accessibility**, to show the button over other apps and type at your cursor. If Android calls it a restricted setting, open
  App info for TinyDictation, tap the three dots, choose Allow restricted settings and try again.

Hold the button and talk; let go to finish. Drag it anywhere, double-tap it to switch language, or push it against the side of
the screen to hide it.

### Linux

The downloads are for 64-bit Intel and AMD PCs, on X11 or Wayland. The AppImage has to be allowed to run first: `chmod +x TinyDictation.AppImage`.
Start at login doesn't work with the AppImage yet, so use the `.deb` or `.rpm` if you want that. The Linux version is new and has
mostly been tried on Fedora with GNOME on Wayland.

TinyDictation uses `evdev` and `uinput` so global key capture and hold-to-dictate work across X11 and Wayland (GNOME, KDE, Sway, Hyprland).
On first launch, press **Allow it** in the app window to install the udev rule (`/etc/udev/rules.d/99-tinydictation.rules`) via `pkexec` so your user can read keyboard events and write to `/dev/uinput`.
For the tray icon on GNOME, ensure `libayatana-appindicator3` (or `libappindicator-gtk3`) and the AppIndicator GNOME Shell extension are installed; without a tray library, closing the window exits the app.

## Build

Needs Rust (MSVC on Windows, the Xcode command line tools on a Mac) and Node.

```powershell
npm install
npm run build
```

Both installers land in `src-tauri/target/release/bundle/`, on Windows in `nsis/` there. On Linux it makes an AppImage, and a `.deb` and `.rpm` if `dpkg-deb` and `rpmbuild` are installed. The build first fetches
the English model (34 MB) into `src-tauri/bundled/`. All models come from a pinned revision and are checked against the
checksums in `src-tauri/catalog.json`. `python scripts/catalog.py` rebuilds that file.

### Android

The Android app (13 and newer) is in `android/`: a small floating button that types where your cursor is, in any app that
lets it. It needs the Android SDK with NDK 28.2, Rust with the `aarch64-linux-android` and `x86_64-linux-android` targets,
and `cargo-ndk`.

```powershell
node scripts/model.mjs
cd android
.\gradlew.bat :app:assembleRelease
```

Two APKs land in `android/app/build/outputs/apk/`: `full/release/` with the English model and `lite/release/` without. They are signed
with the key that `.tinydictation/android-key.properties` in your home folder points to, or with your debug key if there is none.

## Good to know

- A key that types something (Space, letters) has to be held for a moment to start, and is left alone while a full-screen app is in front.
- Windows doesn't let normal apps type into programs that run as administrator.
- On a Mac the key is left alone while a game is in front, rather than any full-screen app. Caps Lock can't be the key there, and
  macOS hides the keyboard from every app while you are in a password field.

## Code

| File | What it does |
|---|---|
| `src-tauri/src/keys.rs` | the trigger key, typing and correcting the text |
| `src-tauri/src/audio.rs` | microphone, resampling to 16 kHz |
| `src-tauri/src/speech.rs` | the worker that owns the model |
| `src-tauri/src/models.rs` | language catalog, downloads |
| `src-tauri/src/overlay.rs` | the pill shown while you speak |
| `src-tauri/src/windows/`, `macos/`, `linux/` | the same three files for each system: keyboard, the pill's window, settings |
| `ui/` | the window: plain HTML, CSS and JS |
| `android/app/` | the Android app, in Kotlin |
| `android/engine/` | what connects it to TinyASR, in Rust |

Tests: `cargo test` in `src-tauri` (after `node scripts/model.mjs`, once). Building with `--features wav-input` and setting `TINYDICTATION_WAV` to a 16-bit mono
48 kHz WAV feeds that file in place of the microphone.
