# Installing and Updating Textaudible

Satisfies SRS **NFR-6.7**: there is no auto-update mechanism, because that would
require network access and Textaudible makes no outbound connection (C1). The
distribution and upgrade procedure is therefore documented rather than
automated.

## What you get

One file. The installer carries the speech engine and voices inside it, so
there is nothing to download afterwards and the application works offline from
first launch.

| Platform | File | Size |
|---|---|---|
| Fedora 40 and newer | `textaudible-1.3.0-1.x86_64.rpm` | 323 MB |
| Ubuntu 24.04 and newer | `Textaudible_1.3.0_amd64.deb` | 327 MB |
| Other Linux with glibc 2.39+ | `Textaudible_1.3.0_amd64.AppImage` | 401 MB |
| Windows 10 and 11, 64-bit | `Textaudible_1.3.0_x64-setup.exe` | about 510 MB |

Download them from the Textaudible page on GitHub Releases, together with
`SHA256SUMS`. Check your download before installing:

```sh
sha256sum -c SHA256SUMS --ignore-missing
```

It should print `OK` for the file you downloaded. On Windows, in PowerShell,
compare this with the line for your file in `SHA256SUMS`:

```powershell
Get-FileHash .\Textaudible_1.3.0_x64-setup.exe -Algorithm SHA256
```

The size is the speech model: 325 MB of neural network weights that run on your
machine instead of someone else's server.

## Requirements

- 64-bit Linux: Ubuntu 24.04 or newer, Fedora 40 or newer, or another
  distribution with glibc 2.39 or newer. **Ubuntu 22.04 is not supported**: a
  part of the speech engine needs a newer system library, and the package
  refuses to install there rather than install something that cannot start.
- Or Windows 10 or 11, 64-bit (x64). Windows on ARM is not supported.
- 16 GB RAM and 4 CPU cores recommended; 8 GB works, more slowly under load.
  The application uses about 600 MB while idle with the model loaded, and up
  to about 1.8 GB while rendering, when it runs two voice engines at once.
  With less than 7 GB installed it uses one engine instead.
- 1 GB free disk space
- No GPU required, and no GPU is used

## Linux

### Fedora

```sh
sudo dnf install ./textaudible-1.3.0-1.x86_64.rpm
```

### Ubuntu

```sh
sudo apt install ./Textaudible_1.3.0_amd64.deb
```

Textaudible then appears in your applications. On first launch it asks you
to read and accept the Terms of Use, Privacy Policy and Acceptable Use Policy,
and to choose a folder for your audio.

### AppImage (no installation)

```sh
chmod +x Textaudible_1.3.0_amd64.AppImage
./Textaudible_1.3.0_amd64.AppImage
```

The AppImage needs no root and installs nothing. It is the right choice for a
locked-down machine, or for trying the application without committing to it.

### If the window does not appear

Textaudible uses your system's WebKit runtime. Most desktop installations
already have it. If the application starts and no window appears:

```sh
# Fedora
sudo dnf install webkit2gtk4.1

# Debian / Ubuntu
sudo apt install libwebkit2gtk-4.1-0
```

## Windows

1. Double-click `Textaudible_1.3.0_x64-setup.exe`.
2. Windows SmartScreen shows **"Windows protected your PC"**. The installer
   is not code-signed, because a certificate costs money that a pre-revenue
   product does not have (risk R-5). Choose **More info**, then **Run
   anyway**. This is worth knowing before you see it.
3. Follow the installer. It installs for your user account only, into
   `%LOCALAPPDATA%\Textaudible`, and needs no administrator rights.
4. Start Textaudible from the Start menu or the desktop shortcut. On first
   launch it asks you to read and accept the Terms of Use, Privacy Policy and
   Acceptable Use Policy, and to choose a folder for your audio.

Everything the application needs is inside the installer, including the
speech engine, the Microsoft WebView2 runtime it displays its window with,
and the Visual C++ runtime. It installs and runs with no internet
connection. Windows 11 and current Windows 10 already include WebView2, so
the installer only adds it where it is missing.

If Windows asks which folder to use, choose one you can write to, such as
`Music` or `Documents`.

## Updating

There is no update check and no auto-updater. Nothing phones home, which is the
point.

To update, download the new installer and install it over the existing one.
Your settings survive:

| What | Where it lives |
|---|---|
| Settings, including your export folder | `~/.local/share/io.github.2musime.textaudible/settings.json` |
| Pronunciation list | `~/.local/share/io.github.2musime.textaudible/lexicon.json` |
| Measured render speed | `~/.local/share/io.github.2musime.textaudible/performance.json` |
| Remembered script, only if turned on | `~/.local/share/io.github.2musime.textaudible/remembered-script.txt` |
| Technical log, never your text | `~/.local/share/io.github.2musime.textaudible/logs/` |

On Windows the same files live in `%APPDATA%\io.github.2musime.textaudible\`, for
example `%APPDATA%\io.github.2musime.textaudible\settings.json`. The Settings page
shows the exact folder.

None of these is touched by installing or uninstalling. Back up
`lexicon.json` if you have built up a long list of pronunciations.

Check for new versions yourself, whenever it suits you, at the download page.

## Uninstalling

```sh
sudo dnf remove textaudible      # Fedora
sudo apt remove textaudible      # Debian / Ubuntu
rm Textaudible*.AppImage         # AppImage
```

To remove your settings and pronunciation list as well:

```sh
rm -rf ~/.local/share/io.github.2musime.textaudible
```

On Windows, open **Settings**, **Apps**, **Installed apps**, find
Textaudible, and choose **Uninstall**. The uninstaller offers to delete the
application data too. To remove it by hand later, in PowerShell:

```powershell
Remove-Item -Recurse "$env:APPDATA\io.github.2musime.textaudible", "$env:LOCALAPPDATA\io.github.2musime.textaudible"
```

Your audio files stay where you saved them.

## Verifying what it does on your machine

The privacy claim is meant to be checked, not believed.

**Confirm it makes no network connection.** With the application running,
generate some speech and watch:

```sh
sudo ss -tunp | grep -i textaudible
```

Nothing should appear. For a stricter check, capture traffic across a whole
session:

```sh
sudo tcpdump -i any -n 'not port 22' -w session.pcap
```

**Or take the network away and see that nothing changes.** This is the better
test, because a capture only shows that nothing left while you were watching.
Run the application with no route to anywhere:

```sh
unshare -rn --map-user=$(id -u) textaudible-app
```

It needs no root, and the application should behave exactly as it always does.
Anything that quietly depended on a network connection would fail here.

This is the test we run ourselves before a release. From a source checkout,
`./scripts/verify-offline.sh` runs it over the whole test suite as well as the
application, and `docs/benchmarks/C1-network-evidence.md` records the results,
including the limits of what the test proves.

**Read the permissions it asks for.** `src-tauri/capabilities/default.json` in
the source lists every capability the interface is granted. There is no HTTP
permission and no shell permission, so the application cannot make a network
request whatever its code attempts.
