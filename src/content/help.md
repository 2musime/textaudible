# Help

Everything here is part of the application, so it works offline like the rest
of it.

## Getting started

1. **Choose a folder** to save audio into. You only do this once.
2. **Write or paste your script** in Studio.
3. **Choose the length:** the full script, or a sample of 1, 3 or 5 minutes.
4. Put the cursor on a line and press <kbd>Ctrl</kbd> + <kbd>Enter</kbd>, or the play
   button beside its line number, to hear it.
5. Press **Make the audio file**. You can keep working while it runs.

When it finishes, the audio plays right there, and the file is in your folder.

Textaudible opens on a welcome page. Click the Textaudible name at the top left
to return to it, or untick **Show this page when Textaudible opens** to go
straight to your script. The bar along the bottom shows whether the voice
engine is ready, with links to the terms and the privacy policy.

## Length: full script or a sample

**Full script** speaks all of it. **Sample** speaks the opening of the script,
up to 1, 3 or 5 minutes. A sample length is a ceiling, not a target: Textaudible
never makes audio longer than the length you choose. It stops at the last whole sentence that fits, and
it stops sooner if your text runs out first.

Before you start, it shows:

- how long the speech will be;
- how long making it will take on this computer;
- if the text is too long, where the speech will stop. Press **Show where** to
  see the exact spot in your script.

As a rough guide, one minute of speech is about 1,000 characters, or 170
words. Five minutes is about 850 words.

**Full script** is limited to 30 minutes. For anything longer,
choose a length or split the script into parts.

## How long will it take?

Making audio takes less time than listening to it. On a typical 4-core laptop,
five minutes of speech takes about one and a half to three minutes to make.
Other programs running at the same time, such as a browser with many tabs,
make it slower.

The estimate learns from your computer. After your first few renders it uses
the speed your machine actually achieved.

## One file or a file per line

Under **Save to** in Studio:

- **One file** joins the whole script, with the pauses you set, into a single
  audio file. This is the usual choice.
- **A file per line** saves each line separately, numbered in order. Useful
  when you edit each line as its own clip.

Files are WAV, 24 kHz mono, which every audio and video editor opens.

## Recordings

The **Recordings** page lists the audio files in your save folder, newest
first, and plays them right there. It shows each file's length, size and date.
Files are only read when you play them, so a full folder stays quick.

## Delivery: speed and pauses

Under **Delivery**, press **Adjust** to change these. **Speed** makes the
voice faster or slower. Faster speech fits more text into
the same length.

**Pause after each line** adds silence at the end of every line. Pauses count
toward a sample length. The voice is never sped up to fit a length.

## Pronunciations

If the voice says a name or brand wrongly, teach it on the **Pronunciations**
page. Spell the word the way it sounds, using real words: *Shopify* becomes
*Shop if eye*. Press **Listen** to check before you save. Made-up spellings are
often read letter by letter, so listen first.

Saved pronunciations apply to every script.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>Enter</kbd> | Hear the line the cursor is on |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Enter</kbd> | Make the audio file |
| <kbd>Ctrl</kbd> + <kbd>1</kbd> to <kbd>6</kbd> | Switch pages: Studio, Recordings, Pronunciations, Settings, Help, About |
| <kbd>Ctrl</kbd> + <kbd>O</kbd> | Open a script |
| <kbd>Ctrl</kbd> + <kbd>S</kbd> | Save the script |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> | Save the script as a new file |

## When something goes wrong

**"Too long to preview".** Preview is for single lines. Use **Make the audio
file** for longer text: it shows progress and can be stopped.

**It is taking a long time.** Look at the time left under the progress bar.
Closing other programs helps more than anything else. You can press **Stop**
at any time; with One file, what was made so far is kept.

**"The voice engine did not answer".** Press **Restart voice engine**. Your
script is not lost.

**The window does not appear.** Textaudible needs your system's WebKit
library. Install it and try again:

- Fedora: `sudo dnf install webkit2gtk4.1`
- Ubuntu: `sudo apt install libwebkit2gtk-4.1-0`

**A file already exists.** Textaudible will not replace a file unless you tick
**Replace files that are already there**.

## Where things are kept

Your settings and pronunciation list live in:

`~/.local/share/io.github.2musime.textaudible/`

Your script is not saved unless you save it (**Save** above the editor, or
Ctrl + S), or turn on **Remember my script between sessions** in Settings.
Audio goes only to the folder you choose.

Scripts open and save as plain text, `.txt` or `.md`.

## Checking that it works offline

Textaudible has no network access. You can check this yourself. Close it, then
start it with the network taken away:

`unshare -rn --map-user=$(id -u) textaudible-app`

It should work exactly as usual.

## Updating and uninstalling

Textaudible never updates itself. To update, install the new version over the
old one; your settings stay.

To uninstall:

- Fedora: `sudo dnf remove textaudible`
- Ubuntu: `sudo apt remove textaudible`

To remove your settings and pronunciations too, delete the folder shown under
**Where things are kept**.

## Support

Email tumusimedavid14@gmail.com
