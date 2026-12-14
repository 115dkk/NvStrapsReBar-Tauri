export type PoMessages = {
        readonly shared: Readonly<Record<string, string>>;
        readonly linux: Readonly<Record<string, string>>;
};

type Field = "msgctxt" | "msgid" | "msgstr";
const escapes: Readonly<Record<string, string>> = { "\\": "\\", '"': '"', n: "\n", t: "\t", r: "\r" };

/** Read one singular entry, including any wrapped strings after a keyword. */
function parseEntry(block: string) {
        const fields: Partial<Record<Field, string>> = {};
        let field: Field | undefined;
        for (const raw of block.split(/\r?\n/)) {
                const line = raw.trim();
                if (line.startsWith("#,") && line.slice(2).split(",").some((flag) => flag.trim() === "fuzzy")) return;
                if (line.startsWith("#")) continue;
                if (/^msgid_plural\b/.test(line)) return;
                const match = /^(?:(msgctxt|msgid|msgstr)\s+)?"(.*)"$/.exec(line);
                if (!match) continue;
                if (match[1]) field = match[1] as Field;
                if (!field) continue;
                const text = match[2].replace(/\\([\\"ntr])/g, (_, key: string) => escapes[key]);
                fields[field] = (fields[field] ?? "") + text;
        }
        return fields;
}

/** Read the subset of gettext used by our monolingual translation files. */
export function parsePo(text: string): PoMessages {
        const shared: Record<string, string> = Object.create(null);
        const linux: Record<string, string> = Object.create(null);
        for (const block of text.split(/\r?\n[ \t]*\r?\n/)) {
                const entry = parseEntry(block);
                if (!entry?.msgid || !entry.msgstr) continue;
                if (entry.msgctxt === undefined) shared[entry.msgid] = entry.msgstr;
                if (entry.msgctxt === "linux") linux[entry.msgid] = entry.msgstr;
        }
        return { shared, linux };
}
