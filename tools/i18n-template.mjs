import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/**
 * Writes the translation template, `src/locales/en.po`, from the catalog in `src/i18n-catalog.ts`.
 *
 * The catalog stays the source of the English and Korean text. The template is what a translation
 * platform reads: a monolingual gettext file whose `msgid` is the message id and whose `msgstr` is
 * the English text. A Linux override is a second entry with the same id and `msgctxt "linux"`.
 * An entry's `note` becomes an extracted comment, and an entry with `{placeholders}` carries the
 * `python-brace-format` flag, which makes Weblate check that a translation keeps them.
 *
 * `node tools/i18n-template.mjs` writes the file; `--check` fails when it is out of date.
 */

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const TEMPLATE_PATH = "src/locales/en.po";
const LINUX_NOTE = "Shown on Linux in place of the entry with the same id and no context.";
const PLACEHOLDER = /\{[A-Za-z][A-Za-z0-9]*\}/;
const ESCAPES = { "\\": "\\\\", '"': '\\"', "\n": "\\n", "\t": "\\t", "\r": "\\r" };

const quote = (text) => `"${text.replace(/[\\"\n\t\r]/g, (character) => ESCAPES[character])}"`;

const entry = ({ id, text, context, notes }) =>
  [
    ...notes.flatMap((note) => note.split("\n")).map((line) => `#. ${line}`),
    ...(PLACEHOLDER.test(text) ? ["#, python-brace-format"] : []),
    ...(context ? [`msgctxt ${quote(context)}`] : []),
    `msgid ${quote(id)}`,
    `msgstr ${quote(text)}`,
  ].join("\n");

/** The template text for a catalog. */
export function poTemplate(catalog) {
  const header = [
    "# English text of the NvStrapsReBar app, generated from src/i18n-catalog.ts.",
    "# Do not edit: run `npm run i18n:template` after changing the catalog.",
    "# SPDX-License-Identifier: MIT",
    'msgid ""',
    'msgstr ""',
    quote("Project-Id-Version: NvStrapsReBar\n"),
    quote("Language: en\n"),
    quote("MIME-Version: 1.0\n"),
    quote("Content-Type: text/plain; charset=UTF-8\n"),
    quote("Content-Transfer-Encoding: 8bit\n"),
  ].join("\n");
  const entries = Object.entries(catalog).flatMap(([id, message]) => {
    const notes = message.note ? [message.note] : [];
    return [
      entry({ id, text: message.en, notes }),
      ...(message.linux ? [entry({ id, text: message.linux.en, context: "linux", notes: [...notes, LINUX_NOTE] })] : []),
    ];
  });
  return `${[header, ...entries].join("\n\n")}\n`;
}

async function main(argv) {
  const { messages } = await import(pathToFileURL(path.join(ROOT, "src/i18n-catalog.ts")).href);
  const expected = poTemplate(messages);
  const file = path.join(ROOT, TEMPLATE_PATH);
  if (!argv.includes("--check")) {
    writeFileSync(file, expected);
    return;
  }
  let current = null;
  try {
    current = readFileSync(file, "utf8").replaceAll("\r\n", "\n");
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  if (current !== expected) {
    console.error(`${TEMPLATE_PATH} does not match src/i18n-catalog.ts. Run \`npm run i18n:template\`.`);
    process.exitCode = 1;
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  await main(process.argv.slice(2));
}
