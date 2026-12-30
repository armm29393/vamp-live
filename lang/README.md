# Translating Vamp Live

Every language apart from Thai and English is one file in this folder, named after its code: `es.json`, `pt-BR.json`, `zh-Hans.json`. Adding a language means adding a file and opening a pull request. No programming is needed, and all of it can be done in the browser.

## A new language

1. Open [template.json](template.json) here on GitHub and copy all of it.
2. Go back to this folder and press **Add file > Create new file**. GitHub makes a copy of the project for you to write in (a fork): let it. Name the file after your language's code, for example `es.json`. Use the two letter code (`es`, `fr`, `ja`), and add a region or a script only where it matters (`pt-BR`, `zh-Hans`).
3. Paste, and fill in your translation. You don't have to do everything at once: a file that is half done is welcome.
4. Press **Commit changes…**, then **Propose changes**, and then **Create pull request**.

To improve a language the app already has, open its file, press the pencil and go on from step 4.

The next version of the app has your language in the list, under **Settings > General** and in the window that a new person sees first. Once at least 80% of the texts are translated, a new computer that is set to your language starts in it by itself.

## The file

```json
{
  "language": "Español",
  "translators": ["Your name"],
  "texts": {
    "Settings": "Ajustes",
    "Import {n} songs": { "one": "Importar {n} canción", "other": "Importar {n} canciones" },
    "Again||the same section once more": "Otra vez"
  }
}
```

- `language` is the name of the language in the language itself. `translators` is shown when the pointer rests on it, and may stay empty.
- The English on the left is how the app finds a text. Leave it exactly as it is, and write your translation on the right.
- **An empty text shows in English.**
- **Keep what stands between `{ }`**, such as `{name}` or `{n}`. The app puts a name or a number there. You may move it to where your language wants it, but don't translate it.
- **Numbers.** Some texts change with a number, and take several forms. Fill in the ones your language has and leave out the rest; `other` is always needed. The names are those of [Unicode's plural rules](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html): Spanish has `one` and `other`, Russian `one`, `few` and `many`, Japanese only `other`.
- What follows `||` explains which meaning is meant. It never shows on the screen: don't translate it.
- `\n` is a new line, and a `"` inside a text is written `\"`.

## Good to know

- The app is used on stage, in the dark and in a hurry. Short and plain beats complete. Buttons have little room: a text that is too long is made smaller first, then cut off.
- Use the words musicians in your language really say, even when they are English ones: click, stem, pad, bus, loop, mute.
- Names of sections (Verse, Chorus) stay in English on the song itself, in every language, as on most charts. Your translation stands beside them in menus. Names of sounds, buses and MIDI outputs stay in English as well.
- Thai and English are written in the source code and can't be changed with a file.
- The app can't draw scripts that run from right to left or whose letters join or stack: Arabic, Hebrew, Persian, Urdu, Hindi, Bengali, Tamil, Khmer, Burmese, Lao. Latin, Greek, Cyrillic, Chinese, Japanese and Korean work.

## See it on the screen

This isn't needed for a pull request. If you have [Rust](https://rustup.rs), you can look at your language in the app before you send it. Run these from the top folder of the repository:

```sh
cargo test texts                                                # checks every file here, and says what is wrong and where
cargo run                                                       # the app: choose your language in Settings > General
LIVESTEMS_VIEW=lang:es cargo run -- --screenshot shots/es.png   # only a picture of it
```

## When the texts in the app change

For whoever changes the source: `cargo test texts` fails when `template.json` is out of step. This writes it again, and puts every language's file in the same order with an empty line for each new text:

```sh
LIVESTEMS_TEXTS=write cargo test texts
```

A translation whose English has changed moves to `unused` at the end of its file, for its translator to use again or throw away.
