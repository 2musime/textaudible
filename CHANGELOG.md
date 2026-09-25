# Changelog

All notable changes to Textaudible. Versions follow semantic versioning.

## 1.0.0, 23 September 2026

First public release, published by Sokrab Information Technology.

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
