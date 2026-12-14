import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import {
        messages,
        type MessageCatalog,
        type MessageDescriptor,
        type MessageId,
        type MessageParameters,
        type MessageValues,
} from "./i18n-catalog";
import { TRANSLATED_LANGUAGES, translatedMessages, type TranslatedLanguage } from "./locales";
import type { PoMessages } from "./locales/po";
import type { HostOs } from "./platform";

export type Locale = "en" | "ko" | keyof typeof TRANSLATED_LANGUAGES;
const languagesByCode: Readonly<Record<string, TranslatedLanguage>> = TRANSLATED_LANGUAGES;
export const LOCALE_OPTIONS: readonly { value: Locale; label: string }[] = [
        { value: "en", label: "English" },
        { value: "ko", label: "한국어" },
        ...Object.entries(languagesByCode)
                .sort(([, a], [, b]) => a.name.localeCompare(b.name))
                .map(([code, language]) => ({ value: code as Locale, label: language.name })),
];
const localeCodes = LOCALE_OPTIONS.map(({ value }) => value);
export const LANGUAGE_STORAGE_KEY = "nvstraps-rebar.ui.language";

declare global {
        interface Window { __NVSTRAPS_I18N_MISSING__?: string[] }
}

export const messageIds = Object.freeze(Object.keys(messages) as MessageId[]);

export function resolveLocale<Code extends string = Locale>(
        stored: string | null | undefined,
        languages: readonly string[],
        known?: readonly Code[],
): Locale | Code {
        const codes: readonly (Locale | Code)[] = known ?? localeCodes;
        const primary = languages[0]?.split("-", 1)[0].toLowerCase();
        return codes.find((code) => code === stored) ?? codes.find((code) => code === primary) ?? "en";
}

export function localeTag(locale: Locale): string {
        if (locale === "en") return "en-US";
        if (locale === "ko") return "ko-KR";
        return languagesByCode[locale].tag;
}

export function formatNumber(locale: Locale, value: number): string {
        return new Intl.NumberFormat(localeTag(locale)).format(value);
}

/**
 * The text for one message. English and Korean come from the catalog: the Linux override on Linux
 * when the entry has one, otherwise the shared text. Another language comes from `translated`,
 * and a message it lacks is shown in English. Takes the tables so tests can use fixtures.
 */
export function messageTemplate(
        catalog: MessageCatalog,
        id: string,
        locale: string,
        os: HostOs = "windows",
        translated?: PoMessages,
): string {
        const entry = catalog[id];
        const linux = os === "linux" ? entry.linux : undefined;
        if (locale === "en" || locale === "ko") return (linux ?? entry)[locale];
        // The shared translation may name Windows. Keep the Linux text even when only English is available.
        if (linux) return translated?.linux[id] ?? linux.en;
        return translated?.shared[id] ?? entry.en;
}

const fill = (template: string, values: MessageValues | undefined) =>
        values
                ? template.replace(/\{([A-Za-z][A-Za-z0-9]*)\}/g, (token, key: string) =>
                          Object.prototype.hasOwnProperty.call(values, key)
                                  ? String(values[key])
                                  : token,
                  )
                : template;

function renderMessage(locale: Locale, id: MessageId, values: MessageValues | undefined, os: HostOs): string {
        const translated = locale === "en" || locale === "ko" ? undefined : translatedMessages(languagesByCode[locale]);
        return fill(messageTemplate(messages, id, locale, os, translated), values);
}

export function translate<Id extends keyof MessageParameters>(
        locale: Locale,
        id: Id,
        values: MessageParameters[Id],
        os?: HostOs,
): string;
export function translate<Id extends Exclude<MessageId, keyof MessageParameters>>(
        locale: Locale,
        id: Id,
        values?: undefined,
        os?: HostOs,
): string;
export function translate(
        locale: Locale,
        id: MessageId,
        values?: MessageValues,
        os: HostOs = "windows",
): string {
        return renderMessage(locale, id, values, os);
}

export const translateMessage = (
        locale: Locale,
        descriptor: MessageDescriptor,
        os: HostOs = "windows",
): string => {
        const values: MessageValues | undefined = "values" in descriptor ? descriptor.values : undefined;
        return renderMessage(locale, descriptor.id, values, os);
};

type TranslateFunction = {
        <Id extends keyof MessageParameters>(id: Id, values: MessageParameters[Id]): string;
        <Id extends Exclude<MessageId, keyof MessageParameters>>(id: Id): string;
};
type I18nValue = { locale: Locale; setLocale(locale: Locale): void; os: HostOs; setOs(os: HostOs): void; t: TranslateFunction; n(value: number): string };
const I18nContext = createContext<I18nValue | null>(null);
export function I18nProvider({ children }: { children: ReactNode }) {
        const [locale, updateLocale] = useState<Locale>(() => resolveLocale(localStorage.getItem(LANGUAGE_STORAGE_KEY), navigator.languages?.length ? navigator.languages : [navigator.language]));
        const setLocale = useCallback((next: Locale) => { localStorage.setItem(LANGUAGE_STORAGE_KEY, next); updateLocale(next); }, []);
        // The host OS comes from the system snapshot (App.tsx); Windows until one arrives.
        const [os, setOs] = useState<HostOs>("windows");
        useEffect(() => {
                document.documentElement.lang = locale;
                document.title = locale === "ko" ? "NvStrapsReBar — 펌웨어 배포" : "NvStrapsReBar";
        }, [locale]);
        const value = useMemo<I18nValue>(() => ({
                locale, setLocale, os, setOs,
                t: (id: MessageId, values?: MessageValues) => renderMessage(locale, id, values, os),
                n: (value) => formatNumber(locale, value),
        }), [locale, setLocale, os]);
        return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}
export function useI18n(): I18nValue { const value = useContext(I18nContext); if (!value) throw new Error("useI18n must be used inside I18nProvider"); return value; }
