import { parsePo, type PoMessages } from "./po";

/** A language translated outside the catalog. `tag` is the BCP 47 tag used for number and date formats. */
export type TranslatedLanguage = { readonly name: string; readonly tag: string; readonly source: string };

/**
 * Languages the app offers besides English and Korean. A language file in this directory is not
 * shown until it is listed here: add `import de from "./de.po?raw";` and
 * `de: { name: "Deutsch", tag: "de-DE", source: de }`.
 */
export const TRANSLATED_LANGUAGES = {} as const satisfies Readonly<Record<string, TranslatedLanguage>>;

const cache = new WeakMap<TranslatedLanguage, PoMessages>();
export function translatedMessages(language: TranslatedLanguage): PoMessages {
        const cached = cache.get(language);
        if (cached) return cached;
        const messages = parsePo(language.source);
        cache.set(language, messages);
        return messages;
}
