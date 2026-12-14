import assert from "node:assert/strict";
import { test } from "node:test";

import { poTemplate } from "./i18n-template.mjs";

const entries = (template) => template.trimEnd().split("\n\n").slice(1);

test("an entry is its id and its English text", () => {
  assert.deepEqual(entries(poTemplate({ "ui.save": { en: "Save", ko: "저장" } })), [
    'msgid "ui.save"\nmsgstr "Save"',
  ]);
});

test("a note becomes an extracted comment and placeholders are flagged", () => {
  const template = poTemplate({
    "ui.saved": { en: "Saved {file}", ko: "{file} 저장", note: "Shown after saving.\n{file} is a file name." },
  });
  assert.deepEqual(entries(template), [
    '#. Shown after saving.\n#. {file} is a file name.\n#, python-brace-format\nmsgid "ui.saved"\nmsgstr "Saved {file}"',
  ]);
});

test("a Linux override is a second entry with the linux context", () => {
  const template = poTemplate({
    "ui.restart": { en: "Restart Windows", ko: "Windows 다시 시작", linux: { en: "Restart Linux", ko: "Linux 다시 시작" } },
  });
  assert.deepEqual(entries(template), [
    'msgid "ui.restart"\nmsgstr "Restart Windows"',
    '#. Shown on Linux in place of the entry with the same id and no context.\nmsgctxt "linux"\nmsgid "ui.restart"\nmsgstr "Restart Linux"',
  ]);
});

test("quotes, backslashes and line breaks are escaped", () => {
  const template = poTemplate({ "ui.path": { en: 'Open "C:\\ROM"\nnow', ko: "" } });
  assert.deepEqual(entries(template), ['msgid "ui.path"\nmsgstr "Open \\"C:\\\\ROM\\"\\nnow"']);
});
