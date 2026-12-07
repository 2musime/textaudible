# Changelog

All notable changes to Textaudible. Versions follow semantic versioning.

## Unreleased

### Added

- Microsoft Store packaging. `packaging/msix/` holds the package manifest
  with the Store identity, the Store icons and the Partner Center listing
  texts, and `scripts/stage-msix.sh` stages the package contents from the
  same resource lists as the installer. Build and test steps, and the 1.3.0
  results, are in `docs/WINDOWS.md`.

### Known issues

- The pinned ONNX Runtime download for Windows returns 404, so a fresh
  clone cannot fetch it until the pin is moved to a working official source.

## 1.3.0, 1 December 2026

A new publisher and app ID, ready for the Microsoft Store.

### Changed

- Textaudible is now published by David TUMUSIME. The Terms of Use,
  Privacy Policy and Acceptable Use Policy are updated to version 1.1 to
  name the new publisher and contact, so the app asks you to accept them
  again. Nothing else in them changes.
- The app ID is now `io.github.2musime.textaudible`. On first start after
  updating, your settings, pronunciations and logs move to the new data
  folder automatically. The homepage is now the GitHub repository.

## 1.2.0, 29 September 2026

Textaudible on Windows.

### New

- Windows 10 and 11 (64-bit) support, with a per-user installer that needs
  no administrator rights. It carries everything the app needs, including
  the WebView2 runtime and the Visual C++ runtime, so it installs and runs
  with no internet connection.
- The speech engine on Windows runs on Microsoft's CPU-only ONNX Runtime
  1.28.0, the same version as on Linux, loaded only from the app's own
  folder, never from Windows itself.
- Settings shows the installed memory on Windows, and the engine is sized
  from it as on Linux.

### Fixed

- Scripts saved with Windows line endings open as clean lines.
- File names that Windows reserves for devices, such as `nul.notes`, are
  now avoided with any extension, not only on their own.
- Saving settings or a script no longer fails when a virus scanner or the
  search indexer is reading the file at the same moment.

### Behind the scenes

- `.gitattributes` keeps LF line endings on every checkout, so the build
  scripts work in Git Bash on Windows.
- The project gate runs in Git Bash, fails on any GPU provider DLL in the
  build, and says when a Linux-only check is skipped. Its em dash check
  now actually detects em dashes.
- `THIRD_PARTY_LICENSES.md` now lists ONNX Runtime, on both platforms.

## 1.1.0, 25 September 2026

A calmer, clearer app.

### New

- A welcome page when the app opens: the promise in one line, Start writing
  and Open a script. It can be switched off, and the logo brings it back.
- A Recordings page: the audio files in your save folder, newest first,
  played right in the app. Files are only read when you play them.
- A status bar along the bottom: whether the voice engine is ready, links to
  the terms and the privacy policy, and the version.
- Line numbers beside the script, with a play button on the current line.
- Voices have friendly names with facts, such as "Bella (US)" and "American
  English, female voice", and a Listen button that plays a sample.
- The player has volume and mute, and shows time played and time remaining.
- Ctrl + Shift + Enter makes the audio file.

### Changed

- Tabs sit in one bar at the top of the window, with the offline badge.
- "Home" is now "Studio", where scripts are written, heard and made.
- Each thing is said once: the offline promise, shortcuts, engine status and
  "saved" no longer repeat, and the save folder lives only in Studio.
- The workspace uses the whole window, with fewer boxes and lines; a
  1366 x 768 laptop screen shows the script, actions and player at once.
- The main button shows what is happening: a spinner and percentage while it
  works, and "Saved" once the file is written.
- Length is now "Full script", or a "Sample" of 1, 3 or 5 minutes. Nothing is
  sped up or cut mid-sentence, and the app says so.
- Speed and pause are folded into one Delivery line, with Adjust to open them.
- A compact folder picker on Home, in Settings and on first run.

### Accessibility

- All text meets WCAG AAA contrast (7:1), including secondary text and
  disabled buttons. Control and editor edges meet 3:1. Both are checked on
  every build.
- Every control shows a visible focus ring; the player works from the
  keyboard.

### Fixed

- Saving as one file reported "3 files written"; it now says "Saved as one
  file".

## 1.0.0, 23 September 2026

First public release.

### What it does

- Turns a script into spoken audio entirely on your computer, with no network
  access at all.
- **Length limit of 1, 3 or 5 minutes, or the full text.** Output never goes
  over the chosen length, and stops at the last whole sentence that fits.
- **Estimate before you render:** how long the speech will be, how long making
  it will take on this computer, and where the limit will cut the script.
- **One audio file**, or a file per line, played back in the app when done.
- Progress by speech made, with time left, and a Stop that keeps what was made.
- Six English voices, speed and gap controls, and a pronunciation list for
  names and brands.
- Open and save scripts as text; optionally remember the script between
  sessions (off unless you turn it on).
- Settings, Help and About pages; first-run welcome and terms.

### Under the hood

- Two voice engines run in parallel, sized to the machine from measurement.
- Every call to the speech engine has a time limit, so the app cannot hang.
- Linux packages built on Ubuntu 24.04, so one binary runs on Ubuntu 24.04
  and newer and on Fedora 40 and newer.

### Known limitations

- US and UK English only; Windows and macOS are not available yet.
- Ubuntu 22.04 is not supported: a component of the speech engine needs a
  newer system library (glibc 2.39). The package refuses to install there.
- Very short lines, such as single words, give less accurate length
  estimates than ordinary sentences.
- The installers are not signed.
