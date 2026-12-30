# Vamp Live

Play multitracks on stage, from a Mac or a Windows computer. It is free and works offline.

[Website](https://armm29393.github.io/vamp-live-web/) · [Download](https://github.com/armm29393/vamp-live/releases/latest) · [ภาษาไทย](README.th.md)

![The stage screen while a song plays: Chorus 2, 7 bars left, Bridge comes next](.github/stage.webp)

Loop a section until the band is ready, skip one, or go to the next song. Every change lands on the downbeat. Click and guide stay in the band's ears, and the audience hears only music. You can play with the stage screen on the [website](https://armm29393.github.io/vamp-live-web/) before you download anything.

## What it does

- Imports stems (WAV, AIFF, MP3, M4A, FLAC, OGG) and Ableton Live projects, and finds the tempo, the first bar and the key from the sound
- Rearranges sections and changes key and tempo without touching your files
- Sends the click, the guide, the pads and each group of instruments to outputs of their own
- Takes orders from the keyboard, MIDI pedals and phones on the same Wi-Fi
- Sends MIDI and SMPTE (LTC) to run lights and lyrics
- Checks before a show what you forgot, then locks all editing

## Before you use it at a show

0.1 is a beta. It was tested on a Mac, but not yet with these four:

- a real Windows computer
- a real MIDI pedal
- phones on a venue's Wi-Fi
- the cable of an audio interface pulled in the middle of a song

Rehearse on the computer you will use, and have a plan B. Please report what goes wrong under [Issues](https://github.com/armm29393/vamp-live/issues).

## Installing it

Get it from the [download page](https://github.com/armm29393/vamp-live/releases/latest), for macOS 11 or later and 64-bit Windows 10 or 11.

The app isn't registered with Apple or Microsoft yet, so your computer asks before it opens the first time. The website shows [what to press](https://armm29393.github.io/vamp-live-web/#install).

The app starts in your computer's language if it speaks it, and in English if not. In Thailand it starts in Thai even when the computer is set to English. The first window lets you change that and choose dark or light. Then the app shows you around in seven short steps, with three practice songs to try them on. If you know your way, skip it and start with an empty setlist.

## Shortcuts

| Key | What it does |
| --- | --- |
| Space | Play or stop |
| ← → | Previous or next section |
| ↑ ↓ | Pick the previous or next song |
| Enter | Go to the song you picked |
| 1 to 9, and 0 | Pick song 1 to 10 |
| L | This section once more |
| I | Loop this section until told otherwise |
| F | Fade out and stop |
| Home | Back to the start of the song |
| P | Pads on or off |
| T | Tap the tempo |
| M | Metronome |

Change them, or assign MIDI pedals, in Settings > Controls.

## Another language

The app speaks English and Thai. To add yours, fill in one file and open a pull request. It takes no code, and you can do it in the browser: [how to translate](app/lang/README.md).

## Support

Vamp Live is free. If it helps your band and you want to give something back, pick the way that suits you:

- [Buy Me a Coffee](https://buymeacoffee.com/armtechhit1): by card, without signing up
- [GitHub Sponsors](https://github.com/sponsors/armm29393): once or every month, with a GitHub account
- [EasyDonate](https://ezdn.app/armm_): PromptPay or TrueMoney, for people in Thailand

## Building it

You need [Rust](https://rustup.rs), and the tools of your system:

- Mac: the Xcode Command Line Tools (`xcode-select --install`)
- Windows: the Visual Studio Build Tools with C++, and [LLVM](https://releases.llvm.org). Building there hasn't been tried yet, as the Windows version is made on a Mac

```sh
cd app
cargo run                         # opens the app
cargo test -- --skip monkey       # unit tests
cargo test monkey                 # tests that press the real screen, at random too
./dist.sh                         # installers for Mac and Windows in dist/, made on a Mac
```

The app always uses the setlists on your computer. To leave them alone, give it an empty folder, which is also how to see the first start again: `LIVESTEMS_DATA=/tmp/vamp cargo run`. LiveStems, which you will meet in the code, is what the app was called at first.

| Folder | What is in it |
| --- | --- |
| `app/src/sound` | The player, the sound card, and the sounds the app makes itself |
| `app/src/app` | What holds the parts together, and runs the show when the window breaks |
| `app/src/screen` | Everything you see and press |
| `app/src/library` | Importing songs |
| `app/src/system` | MIDI, the remote, and what differs between systems |
| `app/lang` | Translations, one file for each language |

## Made by others

Thai is set in Noto Sans Thai, under the SIL Open Font License. The guide's English voice is synthetic, made with [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M). All libraries and their licences are listed in `Licences.txt`, which comes with the installers.

Vamp Live has nothing to do with MultiTracks, Ableton, Apple or Microsoft. Their names are trademarks of their owners.

## Licence

© 2026 ARMM. Vamp Live is free software under the [GNU General Public License](LICENSE), version 3 or any later version. You may use it, change it and pass it on. If you pass on a version you changed, its code has to come with it, under the same licence. There is no warranty.
