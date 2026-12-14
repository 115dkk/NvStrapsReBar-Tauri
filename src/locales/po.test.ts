import { describe, expect, it } from "vitest";
import { messages, type MessageCatalog } from "../i18n-catalog";
import template from "./en.po?raw";
import { translatedMessages } from "./index";
import { parsePo } from "./po";

describe("parsePo", () => {
        it("reads comments, wrapped fields, blank lines and CRLF without mixing contexts", () => {
                const lines = [
                        "# translator comment about fuzzy matches",
                        "#. extracted comment",
                        "#, python-brace-format",
                        'msgid "ui."',
                        '"restart"',
                        'msgstr ""',
                        '"Restart "',
                        '"Windows"',
                        "  ",
                        'msgctxt "lin"',
                        '"ux"',
                        'msgid "ui.restart"',
                        'msgstr "Restart Linux"',
                ];
                expect(parsePo(lines.join("\r\n"))).toEqual({
                        shared: { "ui.restart": "Restart Windows" },
                        linux: { "ui.restart": "Restart Linux" },
                });
        });

        it("unescapes backslashes, quotes and control characters exactly once", () => {
                const text = String.raw`msgid "test"
msgstr "C:\\new\\file \"quoted\"\n\t\r"`;
                expect(parsePo(text).shared.test).toBe('C:\\new\\file "quoted"\n\t\r');
        });

        it("skips headers, empty or fuzzy translations, obsolete lines, plurals and other contexts", () => {
                const text = `msgid ""
msgstr ""
"Language: de\\n"

msgid "empty"
msgstr ""

#, python-brace-format, fuzzy, c-format
msgid "pending"
msgstr "Pending"

#~ msgid "old"
#~ msgstr "Old"

msgid "one"
msgid_plural "many"
msgstr[0] "One"
msgstr[1] "Many"

msgctxt "windows"
msgid "other"
msgstr "Other"

msgctxt ""
msgid "explicitEmptyContext"
msgstr "Other"

msgid "keep"
msgstr "Keep"`;
                expect(parsePo(text)).toEqual({ shared: { keep: "Keep" }, linux: {} });
        });

        it("treats prototype names as ordinary ids", () => {
                const { shared, linux } = parsePo('msgid "__proto__"\nmsgstr "Value"\n\nmsgctxt "linux"\nmsgid "constructor"\nmsgstr "Linux value"');
                expect(shared.__proto__).toBe("Value");
                expect(shared.constructor).toBeUndefined();
                expect(linux.constructor).toBe("Linux value");
                expect(linux.toString).toBeUndefined();
        });

        it("round trips the entire English template with no extra entries", () => {
                const catalog: MessageCatalog = messages;
                const { shared, linux } = parsePo(template);
                const ids = Object.keys(catalog);
                for (const id of ids) {
                        expect(shared[id], id).toBe(catalog[id].en);
                        expect(linux[id], `${id} linux`).toBe(catalog[id].linux?.en);
                }
                expect(Object.keys(shared).sort()).toEqual(ids.sort());
                expect(Object.keys(linux).sort()).toEqual(ids.filter((id) => catalog[id].linux));
        });
});

it("reuses the parsed messages for each language", () => {
        const language = { name: "Deutsch", tag: "de-DE", source: 'msgid "save"\nmsgstr "Speichern"' };
        const first = translatedMessages(language);
        expect(first.shared.save).toBe("Speichern");
        expect(translatedMessages(language)).toBe(first);
});
