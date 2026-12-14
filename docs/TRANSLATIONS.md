# Translations

The app's text is in `src/i18n-catalog.ts`: every message has an id, its English text and its
Korean text, and some have a second pair shown on Linux. English and Korean are written by the
maintainer in that file.

Other languages use gettext files in `src/locales`, one file per language (issue #89).

## Adding a language to the app

Save the translation as `src/locales/<code>.po`. Use the primary language code, such as `de` for
German. The language menu only lists translations registered in `src/locales/index.ts`.
Add an import at the top of that file:

```ts
import de from "./de.po?raw";
```

Then add this entry to `TRANSLATED_LANGUAGES`. Use the language's own name and a BCP 47 tag
for number and date formats:

```ts
de: { name: "Deutsch", tag: "de-DE", source: de },
```

The app uses a saved language if it is still available. Otherwise it checks the primary code of
the first system language only. For example, `de-AT` selects `de`. If there is no match, it uses
English.

Missing, empty and fuzzy translations fall back to English. On Linux, if a message has a Linux
version, the app uses its translation or the English Linux text. It never uses the shared text
for that message on Linux because it may refer to Windows.

`npm run check` checks every translation file, even before registration. It checks message ids,
Linux overrides and `{placeholders}` against the English catalog. It also checks that each
registered language has a file.

## The template

`src/locales/en.po` is the English text in the form a translation platform reads. It is generated
from the catalog and must not be edited by hand:

```
npm run i18n:template
```

`npm run check` fails when the file does not match the catalog (`npm run check:i18n`).

Each entry's `msgid` is the message id and its `msgstr` is the English text:

| In the catalog | In the template |
|---|---|
| `en` | `msgstr` of the entry |
| `linux.en` | A second entry with the same `msgid` and `msgctxt "linux"` |
| `note` | An extracted comment (`#.`), shown to the translator beside the text |
| A `{placeholder}` in the text | The `python-brace-format` flag, so the platform checks that a translation keeps it |

## Notes for translators

A short label such as "Save" or "On" can be translated several ways, and the translator does not
see the screen. When a message is ambiguous on its own, give it a `note` in the catalog that says
where it appears and what it does:

```ts
"ui.recommended": { en: "RECOMMENDED", ko: "권장", note: "Badge beside the option the app recommends, in capitals." },
```

The note is never shown in the app.

## Instructions for translators

This is the text shown to translators on the translation platform. Change it here first, then copy
it to the platform's "Translation instructions".

> Thank you for translating NvStrapsReBar.
>
> This app walks people through changing their motherboard's BIOS. A wrong word on a button can lead
> someone to flash the wrong file, so please translate only what you understand, and leave the rest
> empty. An empty string is shown in English, which is safer than a guess.
>
> **Before you start**
>
> - Read the comment beside the string. A short label such as "Save" or "On" comes with a note that
>   says where it appears. If a string is unclear and has no note, open an issue and the note will
>   be added.
> - Look at the screens. The [gallery](frontend-gallery/README.md) shows the app in English.
>
> **Rules for the text**
>
> - Keep placeholders exactly as they are. `{file}`, `{count}` and the like are replaced by the
>   app. You may move them within the sentence, but do not translate, remove or add one. A
>   translation with different placeholders is rejected.
> - Do not translate names. NvStrapsReBar, Resizable BAR, BIOS, UEFI, Secure Boot, GPU, NVIDIA,
>   Windows, Linux, and file names such as `DEPLOYMENT.txt` stay as written.
> - Keep BIOS menu labels in the form the BIOS shows them. "Above 4G Decoding", "CSM", "Re-Size BAR
>   Support" and "M-FLASH" are what the user has to find on their own BIOS screen. Translate them
>   only if the BIOS itself shows them in your language.
> - Write plainly. Short sentences, the everyday form of address your language uses for software,
>   no exclamation marks.
> - Some strings appear twice, once with the context `linux`. That one is shown on Linux in place
>   of the other. Translate both, and keep the Linux one about Linux.
>
> **Machine translation and AI**
>
> What matters is whether you can read the language and have checked the text, whichever tool
> produced it.
>
> - Text translated with AI is treated like text you wrote: you are responsible for it.
> - In a language that has a reviewer, pasting in machine output that nobody has read counts as
>   vandalism, and the maintainer may remove it.
> - A language without a reviewer may take machine translation, but it will not reach the app in
>   that state.
>
> **When a translation reaches the app**
>
> A language is added to the app once it has a reviewer who reads it and most of it is translated.
> Until then the work stays on the platform and is not lost. Strings that are still empty are shown
> in English.
>
> Languages are opened on request. To ask for one, or to offer to review one, open an issue.
>
> **Credit and license**
>
> Your translations are committed to the repository under your name, and translators are listed in
> the project's thanks and in the copyright lines of the translation files. By contributing you
> agree that your translation is released under the project's [MIT license](../LICENSE).
