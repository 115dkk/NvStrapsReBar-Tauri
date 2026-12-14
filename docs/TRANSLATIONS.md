# Translations

The app's text is in `src/i18n-catalog.ts`: every message has an id, its English text and its
Korean text, and some have a second pair shown on Linux. English and Korean are written by the
maintainer in that file.

Other languages are being prepared (issue #89). They will be translated on a translation platform
and stored as gettext files, one per language, in `src/locales`. The app does not read those files
yet.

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
