# Microsoft Store listing

What was entered in Partner Center for the first submission, version
1.3.0.0, on 7 December 2026, so the next submission starts from the same
answers. Store ID `9N85SG5X3W8S`. How the package itself is built is in
`docs/WINDOWS.md`, "Microsoft Store (MSIX)".

## Product identity

| Field | Value |
|---|---|
| Package/Identity/Name | `DavidTUMUSIME.Textaudible` |
| Package/Identity/Publisher | `CN=6F9620C9-E02C-41FB-AEDF-3FD9926F8962` |
| Package/Properties/PublisherDisplayName | `David TUMUSIME` |
| Package family name | `DavidTUMUSIME.Textaudible_3qxxrp91kgsae` |

## Pricing and availability

Free. No add-ons, no in-app purchases, no advertising, so no tax or payout
profile is needed. The banner "You need to update your tax and payout
information before you can charge money" can be ignored while the app is
free.

## Properties

| Field | Answer |
|---|---|
| Category | Productivity |
| Accesses, collects or transmits personal information | No |
| Privacy policy URL | `https://github.com/2musime/textaudible/blob/main/docs/legal/PRIVACY.md` |
| Website | `https://github.com/2musime/textaudible` |
| Support contact | `tumusimedavid14@gmail.com` |
| Tested to meet accessibility guidelines | Not ticked: no screen reader testing is recorded yet |
| Install to alternate drives; OneDrive backup of app data | Ticked (defaults) |
| Purchases outside the Store; non-Microsoft drivers or NT services | Not ticked |
| Memory | Minimum 8 GB, recommended 16 GB |
| Keyboard | Minimum and recommended |
| Mouse | Recommended |
| DirectX, video memory | Not specified: CPU only |

## Age ratings

Ratings board or physical media: No. IARC questionnaire: utility or
productivity app; no violence, sexual content, gambling or purchases; no
interaction between users and no sharing of user content.

## Packages

`Textaudible_<version>_x64.msix`, unsigned. Device family: Windows 10/11
Desktop only. The notice about AArch32 on Windows on Arm is general and does
not apply to an x64 package.

## Store listing, English (United States)

### Description

```
Textaudible turns your written scripts into clear, natural spoken audio, entirely on your own computer. No internet connection, no account, no subscription and no per-character charges.

Made for content creators who need reliable narration for videos, tutorials, presentations, courses and podcasts.

HOW IT WORKS
1. Type or paste your script, or open a .txt or .md file.
2. Choose a voice and press play on any line to hear it instantly.
3. Make the audio: the full script, or a 1, 3 or 5 minute sample.
4. Find your recordings in the Recordings page, ready to use.

WHAT YOU GET
• Six natural voices: four American English and two British English.
• Know before you wait: Textaudible shows how long the finished speech will be, and roughly how long it will take to make, before you start.
• One file or a file per line: save the whole script as one recording, or each line as its own numbered clip for easy video editing.
• Control the delivery: adjust the speaking speed and add pauses after each line.
• Teach it names: if a brand or name is said wrongly, spell it the way it sounds once, and Textaudible remembers it for every script.
• Standard WAV audio (24 kHz mono) that opens in every audio and video editor.

PRIVATE BY DESIGN
Your scripts never leave your computer. Textaudible has no network access, no accounts, no analytics and no advertising. It works the same on a plane, during an outage or with no Wi-Fi at all.

GOOD TO KNOW
• Textaudible speaks English only.
• It produces one steady, professional narration style. It does not do character voices, emotions or dramatic acting.
• It runs on your processor, not online servers, so speed depends on your computer. 16 GB of memory and 4 processor cores are recommended; 8 GB works, more slowly.

Write it. Hear it. Use it.
```

No render time is promised anywhere: SRS R-9 forbids quoting one as a
guarantee on user hardware.

### Product features

```
Text-to-speech
Works offline
Private scripts
No account needed
Unlimited audio
Six English voices
Length preview
```

"AI-powered" and "On-device AI" are accurate (Kokoro-82M is a neural model)
and may be used. Avoid "human-like", "voice cloning" and "emotional".

### Screenshots

At least 1366 x 768, PNG. Captions:

| Screen | Caption |
|---|---|
| Studio (put first) | Choose a voice and see how long your audio will be before you make it. |
| Welcome page | Your scripts, spoken on your own computer. Offline and private. |
| Pronunciations | Teach it how to say names and brands, once. |

For the Studio shot, paste the script with one sentence per line, so the
numbered lines and "A file per line" show. Pronunciations entry used:
`Textaudible` sounds like `Text audible`.

### Store logos

1:1 app tile icon: `packaging/msix/store-tile-300.png`. Box art and poster
art are left empty; the Store then uses the package logo.

## Submission options

### Notes for certification

```
Textaudible is an offline text-to-speech desktop app (Win32, packaged as MSIX). It needs no account, login or network connection. On first launch the user accepts the Terms of Use, Privacy Policy and Acceptable Use Policy and chooses a folder for saved audio. To test: type or paste text in Studio, select "Hear one line" for a preview, or "Sample, 1 min" to save a WAV file. The voice engine takes a few seconds to load after launch; the status bar shows "Voice engine ready".
```

### Restricted capability: runFullTrust

```
Textaudible is a desktop (Win32) app built with Rust and Tauri, packaged as MSIX. runFullTrust is required for its desktop executable (textaudible-app.exe) to run, as is standard for Windows.FullTrustApplication apps.

How it is used:
- Converts the user's text into speech entirely on their computer, using an on-device AI voice model in the package.
- Saves WAV files only to folders the user chooses.
- Makes no network connections, declares no network capability, and needs no administrator rights.
```

## Open items for the next submission

- **Website.** Move the Website, Privacy policy and Support URLs to
  `https://textaudible.github.io/` once that site is live.
- **Privacy Policy data folder.** `docs/legal/PRIVACY.md` gives the Windows
  data folder as `%APPDATA%\io.github.2musime.textaudible\`. The Store
  version keeps it in
  `%LOCALAPPDATA%\Packages\DavidTUMUSIME.Textaudible_3qxxrp91kgsae\LocalCache\Roaming\io.github.2musime.textaudible\`.
  A version 1.2 of the policy should name both.
- **Legal review notes.** `docs/legal/REVIEW-NOTES.md` items 3 (written
  release from the former employer) and 5 (synthetic media disclosure).
- **Accessibility.** Tick the accessibility declaration only after testing
  with a screen reader such as Narrator.
