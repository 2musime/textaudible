# Textaudible on Windows

How to build, test and ship the Windows installer. There is no hosted CI
(SRS C-5), so this is a manual build on a Windows machine or virtual machine
(SRS R-11). End-user install steps are in `docs/INSTALL.md`.

## What the Windows build contains

| Part | Where it comes from | Pinned by |
|---|---|---|
| `textaudible-app.exe` | Built from this repository. The C runtime is linked statically. | Source |
| `models/`, `voices/` | `scripts/fetch-models.sh` | `scripts/models.sha256` |
| `onnxruntime/onnxruntime.dll` | Microsoft's CPU-only ONNX Runtime 1.28.0 release, `scripts/fetch-onnxruntime.sh` | `scripts/onnxruntime.sha256` |
| `onnxruntime/LICENSE`, `ThirdPartyNotices.txt` | The same release | As above |
| `msvcp140.dll`, `msvcp140_1.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` | Visual Studio's `VC\redist` folder, `scripts/fetch-vcruntime.sh` | `scripts/vcruntime.sha256` |
| WebView2 runtime, offline installer | Downloaded by the Tauri bundler at build time | Not pinned (see limitations) |

How ONNX Runtime is used differs from Linux, on purpose:

- **Linux** links pyke's static CPU-only library at build time (`ORT_LIB_PATH`
  in `.cargo/config.toml`).
- **Windows** has no CPU-only build in ort's table. It enables ort's
  `load-dynamic` feature, so ort-sys links and downloads nothing, and the app
  loads Microsoft's CPU-only DLL at startup from an **absolute path** in its
  own folder (`src-tauri/src/onnxruntime.rs`).

Loading by absolute path matters, because Windows 11 keeps an older
`onnxruntime.dll` in `C:\Windows\System32` (version 1.17 on the build VM).
The app never loads ONNX Runtime by bare name, so that copy can never be
picked up (SRS R-16). It also refuses any DLL that offers a provider other
than CPU, or CPU plus Azure. Microsoft's CPU release builds the Azure
provider into the same DLL; the app never registers it, and the DLL imports
no networking library.

No GPU runtime is fetched, linked or shipped (SRS R-12), and
`scripts/check.sh` fails if one appears.

## Requirements for building

- Windows 10 or 11, x64, with about 15 GB free disk space.
- Visual Studio 2026 (version 18) or its Build Tools, with the **Desktop
  development with C++** workload (MSVC and a Windows SDK). The build used
  VS Community 18, MSVC 14.51.
  - **Licence note:** the Visual C++ runtime DLLs ship from this install.
    Visual Studio Community is restricted for larger organisations. Use an
    edition your organisation is licensed for.
- Rust stable for `x86_64-pc-windows-msvc` via rustup. The build used 1.98.1.
- Node.js LTS with npm. The build used 24.21.0.
- Git for Windows, which provides Git Bash with `curl`, `sha256sum`, `tar`,
  `xz`, `unzip` and `patch`. All scripts run in Git Bash.
- Internet access **at build time only**, for the fetch scripts, crates, npm
  packages, NSIS and the WebView2 offline installer.

The repository's `.gitattributes` keeps LF line endings. If a checkout was
made before it existed, re-checkout so the bash scripts and the patch are
not CRLF:

```sh
git rm -r --cached -q . && git reset -q --hard
```

## Build steps

From a clean clone, in Git Bash:

```sh
git clone <repository> textaudible && cd textaudible
git switch develop

scripts/fetch-models.sh          # Kokoro-82M weights and voices, about 330 MB
scripts/fetch-kokoro-en.sh       # patched kokoro-en into vendor/
scripts/fetch-onnxruntime.sh     # Microsoft's CPU-only onnxruntime.dll
scripts/fetch-vcruntime.sh       # Visual C++ runtime DLLs from Visual Studio
npm ci
npm run tauri build
```

The installer is written to
`target/release/bundle/nsis/Textaudible_<version>_x64-setup.exe`.

Every fetch script checks SHA-256 and deletes a file that does not match.
Each accepts `--verify` to check what is on disk without fetching.

`src-tauri/tauri.windows.conf.json` holds everything Windows-specific. Tauri
merges it over `tauri.conf.json` on Windows only, so the Linux configuration
is unaffected. It selects NSIS only (MSI needs WiX, which in turn needs the
VBSCRIPT optional feature on current Windows 11), a per-user install that
needs no administrator rights, the WebView2 offline installer, and the
Windows-only files above.

### Quality gate

```sh
scripts/check.sh
```

The gate runs in Git Bash. On Windows it adds four checks: the ONNX Runtime
and Visual C++ runtime DLLs match their pins; no GPU provider DLL (such as
`DirectML.dll` or `onnxruntime_providers_cuda.dll`) exists under `target/`,
bundle included; and the `onnxruntime.dll` staged beside the built app is the
pinned one. Git Bash has no `nm`, so the espeak-symbol check scans the
`.pdb` beside the exe instead, and says "SKIPPED on Windows" if there is
none.

The licence gate and the notices need `cargo install --locked cargo-deny` and
`cargo install --locked cargo-about --features cli`.

## Test checklist

Run against the installed app, not a development build.

| # | Check | Expected |
|---|---|---|
| 1 | Run the installer | Installs without an administrator prompt, into `%LOCALAPPDATA%\Textaudible` |
| 2 | First launch | Terms of Use, Privacy Policy and Acceptable Use Policy; then choose a folder |
| 3 | After accepting | The welcome page, then Studio |
| 4 | Status bar | "Voice engine ready" |
| 5 | Hear on one line | A preview plays |
| 6 | Sample, 1 min | The file is 60 seconds or less |
| 7 | Full script of about 5 minutes | Progress and time left shown while it works |
| 8 | Recordings | Lists the saved files and plays them |
| 9 | Settings, Help, About | Each opens. Settings shows the installed memory |
| 10 | Network adapter disabled | Everything above still works |
| 11 | Loaded DLLs | `onnxruntime.dll` and the `*140*.dll` files load from the install folder, never from `System32` |
| 12 | Log | `%APPDATA%\io.github.2musime.textaudible\logs\textaudible.log` has `onnxruntime providers=2 azure=1 accepted=1` |
| 13 | Uninstall | The install folder, shortcuts and uninstall entry are removed |

To check item 11 while the app runs, in PowerShell:

```powershell
(Get-Process textaudible-app).Modules |
  Where-Object ModuleName -match 'onnxruntime|140' |
  Select-Object ModuleName, FileName
```

## Results on the build VM, 29 September 2026

Windows 11 Enterprise Evaluation 26200 in a virtual machine, 6 logical CPUs,
8 GB RAM. **A VM is slower than real hardware, and these figures are not
user-hardware guarantees (SRS R-9).**

| Step | Result |
|---|---|
| `scripts/fetch-models.sh` | 8 files verified, 63 s |
| `npm run tauri build`, first run | 19 min 20 s, of which 10 min 18 s was the Rust release build |
| Installer | `Textaudible_1.1.0_x64-setup.exe`, 506.4 MB |
| Silent install (`/S`) | 141 s, no administrator rights |
| `scripts/check.sh` | Passed, 22 checks, 10 min |
| Engine load after launch | 6.7 s first launch; 7.9 s after a restart (12.2 s from launch to "engine loaded") |
| Silent uninstall | 6.3 s |

Renders, with the app's own estimate shown before starting:

| Render | Estimate shown | Actual | Output |
|---|---|---|---|
| Hear, one line | | 7 s of speech made in 14 s | Played to the end |
| Sample, 5 min | "Takes about 2 to 4 minutes" (no measured speed yet) | 4 min 59 s of speech in 7 min 19 s | 299.4 s WAV |
| Sample, 1 min | "Takes about 1 to 2 minutes" | 58 s of speech in 44 s | 57.9 s WAV. Most lines were already in the in-memory cache, so this is not a cold timing |
| Full script, 48 lines, 857 words | "About 5 min 27 s of speech. Takes about 8 to 13 minutes" (learned from the renders before) | 5 min 32 s of speech in 13 min | 332 s WAV. Slowed by UI automation polling during the test |

Also observed:

- `onnxruntime.dll` and all four Visual C++ runtime DLLs loaded from the
  install folder, although `System32` holds copies of both.
- The app and its WebView2 processes held no TCP or UDP sockets, checked
  at start-up and again after the renders. This is a snapshot, not a proof;
  checklist item 10 is the stronger test.
- A script saved with Windows (CRLF) line endings opened as clean lines.
- Settings showed "8 GB" memory and "6 logical cores", and chose 2 engines.

Not run on the VM: checklist item 10 (network adapter disabled), because it
needs administrator rights and would also cut off the remote session used
for the test. Audio playback was confirmed from the player's progress, not
by ear.

## Microsoft Store (MSIX)

The Store package holds the same files as the installer, without the
WebView2 installer (an MSIX uses the WebView2 that Windows already has). It
is packed with Microsoft's `winapp` CLI and uploaded **unsigned**; Microsoft
signs it. Store listing texts and Partner Center answers are in
`packaging/msix/STORE-LISTING.md`.

| File | Purpose |
|---|---|
| `packaging/msix/Package.appxmanifest` | Store identity, display names, capabilities |
| `packaging/msix/Assets/` | Store and Start menu icons, generated from `branding/build/icon-1024.png` |
| `packaging/msix/store-tile-300.png` | Optional 300 x 300 tile for the Store listing page |
| `scripts/stage-msix.sh` | Stages the exe, the resources and `Assets/` into `target/msix/stage` |

The manifest identity comes from Partner Center, **Product identity**, and
must match it exactly: Name `DavidTUMUSIME.Textaudible`, Publisher
`CN=6F9620C9-E02C-41FB-AEDF-3FD9926F8962`, PublisherDisplayName
`David TUMUSIME`. The only capability is `runFullTrust`; there is no network
capability. Each release needs a new four-part version whose last part is 0,
for example `1.3.1.0`. Edit `Version` in the manifest before packing.

### Building the Store package

After the build steps and the quality gate above, in Git Bash:

```sh
scripts/stage-msix.sh
```

Then in PowerShell, from the repository root (`winget install
microsoft.winappcli --source winget` once):

```powershell
winapp pack .\target\msix\stage --manifest .\packaging\msix\Package.appxmanifest --no-sign --output .\target\msix\Textaudible_<version>_x64.msix
Get-FileHash .\target\msix\Textaudible_<version>_x64.msix -Algorithm SHA256
```

Upload that file in Partner Center, **Packages**.

### Testing before upload

Windows only installs a signed MSIX, so tests use a local certificate. Keep
`devcert.pfx` out of git: it holds a private key under the public default
password, and `.gitignore` excludes `*.pfx`.

```powershell
winapp cert generate --manifest .\packaging\msix\Package.appxmanifest --output .\target\msix\devcert.pfx --if-exists skip
winapp cert install .\target\msix\devcert.pfx      # as administrator, once
winapp pack .\target\msix\stage --manifest .\packaging\msix\Package.appxmanifest --cert .\target\msix\devcert.pfx --output .\target\msix\Textaudible_<version>_x64_test.msix
Add-AppxPackage .\target\msix\Textaudible_<version>_x64_test.msix
```

Run the test checklist above against the installed package. Under MSIX the
data folder is redirected: the log is in
`%LOCALAPPDATA%\Packages\DavidTUMUSIME.Textaudible_3qxxrp91kgsae\LocalCache\Roaming\io.github.2musime.textaudible\logs\`.
Then run the Windows App Certification Kit, as administrator:

```powershell
$kit = "C:\Program Files (x86)\Windows Kits\10\App Certification Kit\appcert.exe"
& $kit reset
& $kit test -appxpackagepath <full path to the _test.msix> -reportoutputpath <full path>\wack-report.xml
```

### Results for 1.3.0, 7 December 2026

Same VM as above. Built from tag `v1.3.0` (0f9355d); quality gate passed.

| Check | Result |
|---|---|
| Store package `Textaudible_1.3.0.0_x64.msix` | 325,747,553 bytes, SHA-256 `3288B55154F03BDB482D350D56B75DCF8F43E140DB1A2EBEBD0AF0F141148B76` |
| Test package installed from the Start menu | Started; `onnxruntime.dll` and the four `*140*.dll` loaded from `C:\Program Files\WindowsApps\...`, never `System32` |
| Log | `onnxruntime providers=2 azure=1 accepted=1`; engine loaded in 3.9 s |
| Uninstall | Package, Start menu entry and data folder removed |
| Certification Kit | Overall **PASS**. The optional "Blocked executables" test failed: the exe references `CreateProcessW` and `ShellExecuteW`, and random byte runs in the model and voice files match names such as `cmd` and `reg`. Optional tests do not block submission |

ONNX Runtime came from a copy fetched and verified on 29 September 2026,
because `github.com/microsoft/onnxruntime` returned 404 on 7 December 2026.
See the limitation below.

## Known limitations

- **Unsigned installer.** Windows SmartScreen shows "Windows protected your
  PC". Choose **More info**, then **Run anyway**. A code-signing certificate
  would remove this (SRS R-5).
- **WebView2 offline installer is not hash-pinned.** The Tauri bundler
  downloads it from Microsoft at build time. NSIS and its plug-in are
  hash-checked by Tauri. The WebView2 installer only runs on a PC that lacks
  WebView2, which Windows 11 and current Windows 10 already include.
- **The Visual C++ runtime is pinned to MSVC 14.51.** After a Visual Studio
  update, `scripts/fetch-vcruntime.sh` fails until `scripts/vcruntime.sha256`
  is deliberately repinned.
- **ONNX Runtime download unavailable.** On 7 December 2026 the pinned URL
  in `scripts/onnxruntime.sha256`, and the whole `microsoft/onnxruntime`
  repository, returned 404. A fresh clone cannot run
  `scripts/fetch-onnxruntime.sh` until the pin points at a working official
  source with a freshly verified hash.
- **x64 only.** Windows on ARM is not built or tested.
- **User data survives uninstall**, as on Linux: settings, pronunciation list
  and logs in `%APPDATA%\io.github.2musime.textaudible`, and the WebView2 cache in
  `%LOCALAPPDATA%\io.github.2musime.textaudible`. An empty registry key
  under `HKCU\Software\`, named after the publisher, also remains. The
  Store version keeps its data inside the package's own folder, which
  Windows removes on uninstall.
- **Engine load takes several seconds** on the VM. The window appears at
  once and the status bar says when the engine is ready.
