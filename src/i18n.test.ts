import { describe, expect, it } from "vitest";
import { messages, type MessageCatalog } from "./i18n-catalog";
import {
        formatNumber,
        localeTag,
        LOCALE_OPTIONS,
        messageTemplate,
        resolveLocale,
        translate,
        translateMessage,
        messageIds,
} from "./i18n";
import { stepTitleIds } from "./deployment-workspace/messages";
import { TRANSLATED_LANGUAGES } from "./locales";
import { parsePo, type PoMessages } from "./locales/po";

const placeholdersOf = (text: string) =>
        [...text.matchAll(/\{([A-Za-z][A-Za-z0-9]*)\}/g)].map((match) => match[1]).sort();

/** Every Linux override carries both locales and the same placeholders as its shared text. */
const expectValidLinuxOverrides = (catalog: MessageCatalog) => {
        for (const [id, entry] of Object.entries(catalog)) {
                if (!entry.linux) continue;
                for (const locale of ["en", "ko"] as const) {
                        expect(typeof entry.linux[locale], `${id} linux.${locale}`).toBe("string");
                        expect(entry.linux[locale].trim(), `${id} linux.${locale}`).not.toBe("");
                        expect(placeholdersOf(entry.linux[locale]), `${id} linux.${locale}`).toEqual(placeholdersOf(entry[locale]));
                }
        }
};

const linuxFixture: MessageCatalog = {
        "ui.fixtureRestart": { en: "Restart Windows", ko: "Windows 다시 시작", linux: { en: "Restart Linux", ko: "Linux 다시 시작" } },
        "ui.fixtureSaved": { en: "Saved {file}", ko: "{file} 저장", linux: { en: "Saved {file} on Linux", ko: "Linux에 {file} 저장" } },
        "ui.fixtureShared": { en: "Save", ko: "저장" },
};

const translationFiles = import.meta.glob<string>(["./locales/*.po", "!./locales/en.po"], {
        eager: true, query: "?raw", import: "default",
});

function expectValidTranslation(file: string, translation: PoMessages, catalog: MessageCatalog) {
        for (const context of ["shared", "linux"] as const) {
                for (const [id, text] of Object.entries(translation[context])) {
                        const key = `${file} ${id} (${context})`;
                        expect(Object.hasOwn(catalog, id), `${key}: unknown id`).toBe(true);
                        const entry = catalog[id];
                        const english = context === "linux" ? entry.linux?.en : entry.en;
                        expect(english, `${key}: missing Linux override`).toBeDefined();
                        expect(placeholdersOf(text), key).toEqual(placeholdersOf(english!));
                }
        }
}

describe("translated language files", () => {
        it("checks every translation, including languages not yet listed in the menu", () => {
                for (const [file, source] of Object.entries(translationFiles)) {
                        expectValidTranslation(file, parsePo(source), messages);
                }
                for (const code of Object.keys(TRANSLATED_LANGUAGES)) {
                        const file = `./locales/${code}.po`;
                        expect(Object.hasOwn(translationFiles, file), file).toBe(true);
                }
        });

        it("accepts partial translations but rejects unknown ids, invalid contexts and changed placeholders", () => {
                const check = (translation: PoMessages) => expectValidTranslation("de.po", translation, linuxFixture);
                expect(() => check({ shared: { "ui.fixtureShared": "Speichern" }, linux: { "ui.fixtureSaved": "{file} unter Linux gespeichert" } })).not.toThrow();
                expect(() => check({ shared: { constructor: "Unbekannt" }, linux: {} })).toThrow("de.po constructor");
                expect(() => check({ shared: {}, linux: { "ui.fixtureShared": "Speichern" } })).toThrow("de.po ui.fixtureShared");
                expect(() => check({ shared: { "ui.fixtureSaved": "Gespeichert" }, linux: {} })).toThrow("de.po ui.fixtureSaved");
                expect(() => check({ shared: {}, linux: { "ui.fixtureSaved": "{path} gespeichert" } })).toThrow("de.po ui.fixtureSaved");
        });
});

const guardedSources = import.meta.glob(
        [
                "./**/*.ts",
                "./**/*.tsx",
                "!./**/*.test.ts",
                "!./**/*.test.tsx",
                "!./i18n-catalog.ts",
        ],
        { eager: true, query: "?raw", import: "default" },
) as Record<string, string>;

describe("i18n locale policy", () => {
        it("prefers a valid persisted override", () => {
                expect(resolveLocale("en", ["ko-KR"])).toBe("en");
                expect(resolveLocale("ko", ["en-US"])).toBe("ko");
        });

        it("uses only the highest-priority system language", () => {
                expect(resolveLocale(null, ["en-US", "ko-KR"])).toBe("en");
                expect(resolveLocale(null, ["ko-KR", "en-US"])).toBe("ko");
                expect(resolveLocale(null, ["ja-JP", "ko-KR", "en-US"])).toBe("en");
                expect(resolveLocale("unsupported", ["en-GB"])).toBe("en");
        });

        it("matches a registered primary language code, never just a prefix", () => {
                const known = ["en", "ko", "de"] as const;
                expect(resolveLocale("de", ["ko-KR"], known)).toBe("de");
                expect(resolveLocale("unknown", ["de-AT"], known)).toBe("de");
                expect(resolveLocale(null, ["DE"], known)).toBe("de");
                expect(resolveLocale(null, ["kok-IN", "de-DE"], known)).toBe("en");
                expect(resolveLocale(null, [], known)).toBe("en");
        });

        it("puts English and Korean first and uses their regional number and date formats", () => {
                expect(LOCALE_OPTIONS.slice(0, 2)).toEqual([{ value: "en", label: "English" }, { value: "ko", label: "한국어" }]);
                expect(localeTag("en")).toBe("en-US");
                expect(localeTag("ko")).toBe("ko-KR");
                expect(formatNumber("en", 1234567)).toBe("1,234,567");
                expect(formatNumber("ko", 1234567)).toBe("1,234,567");
        });

        it("keeps formatted counts in both rule messages", () => {
                expect(translate("en", "ui.ruleExactMatches", { count: "1,234" })).toBe("Matches: 1,234");
                expect(translate("ko", "ui.ruleExactMatches", { count: "1,234" })).toBe("일치하는 곳 1,234개");
                expect(translate("en", "ui.rulesAbsentFromImage", { count: "1,234" })).toBe("Rules absent from this image, which cannot be selected: 1,234");
                expect(translate("ko", "ui.rulesAbsentFromImage", { count: "1,234" })).toBe("이 이미지에 없는 규칙 1,234개는 선택할 수 없습니다.");
        });

        it("formats typed messages without using display text as a key", () => {
                expect(translate("ko", "ui.ruleMatchScope", { rule: 3 })).toBe(
                        "3번 규칙 일치 범위",
                );
                expect(
                        translate("ko", "ui.editorProcessLaunched", {
                                processId: 4171,
                        }),
                ).toBe(
                        "편집기를 실행했습니다(프로세스 4171). 정책을 편집한 뒤 결과를 기록하세요.",
                );
                expect(
                        translate("ko", "ui.legacyProfileCreated", {
                                ruleCount: 2,
                        }),
                ).toContain("패치 2개");
                expect(
                        translate("ko", "ui.hardwareCheckDifferences", {
                                differenceCount: 1,
                        }),
                ).toContain("1개 항목");
        });

        it("localizes firmware injection recovery without losing capacity values", () => {
                expect(
                        translate(
                                "en",
                                "ui.firmwareInjectionInsufficientDxeSpace",
                                {
                                        availableBytes: 3_016,
                                        requiredBytes: 34_904,
                                },
                        ),
                ).toBe(
                        "There is not enough room for the driver (3016 bytes free; 34904 needed). Select another official BIOS version for this motherboard.",
                );
                expect(
                        translate(
                                "ko",
                                "ui.firmwareInjectionRecompressedContainerTooLarge",
                                {
                                        availableBytes: 90_112,
                                        requiredBytes: 91_744,
                                },
                        ),
                ).toBe(
                        "변경한 BIOS 데이터가 너무 큽니다(크기 91744바이트, 여유 90112바이트). 이 메인보드용 다른 공식 BIOS 버전을 선택하세요.",
                );
                expect(
                        translate(
                                "ko",
                                "ui.firmwareInjectionIncompleteDxeTargetCensus",
                        ),
                ).toContain("BIOS 이미지의 일부를 읽지 못했습니다.");
                expect(
                        translate(
                                "ko",
                                "ui.firmwareInjectionUnsupportedDxeTarget",
                        ),
                ).toContain("이 형식의 BIOS 이미지는 만들 수 없습니다.");
                expect(
                        translate(
                                "en",
                                "ui.firmwareInjectionAmbiguousDxeTargets",
                        ),
                ).toContain("Add the driver to all boot and recovery areas");
                expect(
                        translate(
                                "ko",
                                "ui.firmwareInjectionAmbiguousDxeTargets",
                        ),
                ).toContain("프로필을 다시 만드세요");
                expect(
                        translate(
                                "ko",
                                "ui.patchEveryDetectedDxeFirmwareDomain",
                        ),
                ).toBe("모든 부팅·복구 영역에 드라이버 추가");
                expect(
                        translate(
                                "ko",
                                "ui.patchEveryDxeDomainExplanation",
                        ),
                ).toContain("컴퓨터가 켜지지 않아도 BIOS를 복구할 수 있는");
        });

        it("has complete non-empty English and Korean catalogs", () => {
                expect(messageIds.length).toBeGreaterThan(350);
                for (const id of messageIds) {
                        expect(messages[id].en.trim()).not.toBe("");
                        expect(messages[id].ko.trim()).not.toBe("");
                        const placeholders = (text: string) =>
                                [...text.matchAll(/\{([A-Za-z][A-Za-z0-9]*)\}/g)]
                                        .map((match) => match[1]).sort();
                        expect(placeholders(messages[id].ko), id).toEqual(
                                placeholders(messages[id].en),
                        );
                }
        });

        it("keeps every Linux override complete and its placeholders identical to the shared text", () => {
                expectValidLinuxOverrides(messages);
                expect(() => expectValidLinuxOverrides(linuxFixture)).not.toThrow();
                expect(() =>
                        expectValidLinuxOverrides({
                                "ui.fixtureBroken": { en: "Saved {file}", ko: "{file} 저장", linux: { en: "Saved", ko: "{file} 저장" } },
                        }),
                ).toThrow();
                expect(() =>
                        expectValidLinuxOverrides({
                                "ui.fixtureHalf": { en: "Restart", ko: "다시 시작", linux: { en: "Restart Linux", ko: " " } },
                        }),
                ).toThrow();
        });

        it("uses a Linux override only on Linux and falls back to the shared text", () => {
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "en", "linux")).toBe("Restart Linux");
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "ko", "linux")).toBe("Linux 다시 시작");
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "en", "windows")).toBe("Restart Windows");
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "ko")).toBe("Windows 다시 시작");
                expect(messageTemplate(linuxFixture, "ui.fixtureShared", "en", "linux")).toBe("Save");
                expect(messageTemplate(linuxFixture, "ui.fixtureShared", "ko", "linux")).toBe("저장");
                // The real catalog without overrides reads the same on both systems.
                expect(translate("en", "ui.tryAgain", undefined, "linux")).toBe(translate("en", "ui.tryAgain"));
                expect(translate("ko", "ui.ruleMatchScope", { rule: 3 }, "linux")).toBe("3번 규칙 일치 범위");
                expect(translateMessage("ko", { id: "ui.ruleMatchScope", values: { rule: 3 } }, "linux")).toBe("3번 규칙 일치 범위");
                expect(translateMessage("en", { id: "ui.tryAgain" })).toBe("Try again");
        });

        it("falls back to English in the same context, never to a Windows translation on Linux", () => {
                const translated: PoMessages = {
                        shared: { "ui.fixtureRestart": "Windows neu starten", "ui.fixtureShared": "Speichern" },
                        linux: { "ui.fixtureSaved": "{file} unter Linux gespeichert" },
                };
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "de", "windows", translated)).toBe("Windows neu starten");
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "de", "linux", translated)).toBe("Restart Linux");
                expect(messageTemplate(linuxFixture, "ui.fixtureSaved", "de", "linux", translated)).toBe("{file} unter Linux gespeichert");
                expect(messageTemplate(linuxFixture, "ui.fixtureSaved", "de", "windows", translated)).toBe("Saved {file}");
                expect(messageTemplate(linuxFixture, "ui.fixtureShared", "de", "linux", translated)).toBe("Speichern");
                expect(messageTemplate(linuxFixture, "ui.fixtureRestart", "ko", "windows", translated)).toBe("Windows 다시 시작");
                expect(messageTemplate(linuxFixture, "ui.fixtureSaved", "en", "linux", translated)).toBe("Saved {file} on Linux");
        });

        it("keeps everyday settings copy free of implementation and safety narration", () => {
                for (const id of [
                        "ui.settingsIntroDetail",
                        "ui.settingsSaveUsesTheCurrentTopologyAndConfigurationTokensThenReadsTheValueBack",
                        "ui.builtInGpuListOnlyDescription",
                        "ui.builtInGpuListFallbackDescription",
                        "ui.gpuRulesExplained",
                        "ui.checkCurrentBootRustDxeStatus",
                        "ui.sourceFirmwareInspectedSizeAndSha256Recorded",
                ] as const) {
                        for (const locale of ["en", "ko"] as const) {
                                expect(messages[id][locale]).not.toMatch(
                                        /Rust|DXE|SHA-256|read.back|fingerprint|telemetry|proven|conservative|검증된|보수적|안전|다시 읽|지문|텔레메트리/i,
                                );
                        }
                }
                expect(translate("en", "ui.settingsIntroDetail")).toContain("restart Windows");
                expect(translate("ko", "ui.settingsIntroDetail")).toContain("Windows를 다시 시작");
        });

        it("localizes the bundled lzma-sdk-rs attribution and upstream credit", () => {
                expect(translate("en", "ui.licenseUseLzmaSdkRs")).toContain(
                        "7-Zip SDK",
                );
                expect(translate("en", "ui.licenseUseLzmaSdkRs")).toContain(
                        "public domain",
                );
                expect(translate("ko", "ui.licenseUseLzmaSdkRs")).toBe(
                        "BIOS 이미지의 압축 영역 풀기와 다시 묶기, 일부 코드는 7-Zip SDK(퍼블릭 도메인) 기반",
                );
        });

        it("uses factual copy instead of accuracy or safety claims", () => {
                const english = Object.values(messages).map((entry) => entry.en);
                const korean = Object.values(messages).map((entry) => entry.ko);
                for (const copy of [
                        "EXACT MACHINE / RECOVERABLE ARTIFACT",
                        "Exact firmware image",
                        "Exact MSI board recognized",
                        "NO AUTO-FLASH",
                        "Backend-recommended deployment configuration",
                        "All plan steps have receipts.",
                        "Pinned compatibility rule",
                        "Machine preflight",
                        "Preflight & export",
                        "Manual boundary",
                        "Create machine-bound profile",
                        "OPERATOR ATTESTATION",
                ])
                        expect(english).not.toContain(copy);
                for (const copy of [
                        "정확한 컴퓨터 / 복구 가능한 아티팩트",
                        "정확한 펌웨어 이미지",
                        "정확한 MSI 보드 확인됨",
                        "자동 플래시 안 함",
                        "백엔드 권장 BAR 설정",
                        "고정된 호환성 규칙",
                        "컴퓨터 사전 점검",
                        "사전 점검 및 내보내기",
                        "수동 작업 범위",
                ])
                        expect(korean).not.toContain(copy);
        });

        it("reserves Korean 경로 for literal filesystem locations", () => {
                const ids = messageIds.filter((id) => messages[id].ko.includes("경로"));
                expect(ids).toEqual(["ui.chooseAVendorBiosImageOrEnterAnAbsolutePath"]);
                expect(translate("ko", "ui.recordTheFirmwareRecoveryRoute")).toBe("펌웨어 복구 방법 기록");
                expect(translate("ko", "ui.flashWithTheDocumentedVendorRoute")).toBe("제조사 안내에 따라 BIOS 설치");
                expect(translate("ko", "ui.deploymentPackageDestination")).toBe("패키지 저장 폴더");
        });

        it("uses a fact-first motherboard capability label in both locales", () => {
                expect(translate("en", "ui.motherboardResizableBarSupport")).toBe(
                        "Motherboard native ReBAR:",
                );
                expect(translate("ko", "ui.motherboardResizableBarSupport")).toBe(
                        "메인보드 자체 ReBAR:",
                );
                expect(
                        translate("ko", "ui.motherboardResizableBarSupportState", {
                                status: "지원됨",
                        }),
                ).toBe("메인보드 자체 ReBAR: 지원됨");
        });

        it("maps every deployment step from StepId rather than a wire title", () => {
                expect(Object.keys(stepTitleIds)).toHaveLength(14);
                for (const id of Object.values(stepTitleIds)) {
                        expect(translate("en", id)).not.toBe(id);
                        expect(translate("ko", id)).not.toBe(id);
                }
        });

        it("guards renderer code against English-keyed localization and behavior", () => {
                expect(Object.keys(guardedSources)).toEqual(
                        expect.arrayContaining([
                                "./App.tsx",
                                "./guided/guided-app.tsx",
                                "./guided/install-progress.tsx",
                                "./bridge.ts",
                                "./deployment-workspace/session.ts",
                                "./deployment-workspace/preview-adapter.ts",
                                "./deployment-workspace/tauri-adapter.ts",
                                "./hardware-support.ts",
                                "./resizable-bar-status.ts",
                        ]),
                );
                for (const [file, source] of Object.entries(guardedSources)) {
                        expect(source, `${file} uses a display string as a translation key`).not.toMatch(
                                /\bt\(\s*["'`](?!ui\.)/,
                        );
                        expect(source, `${file} compares behavior with English display text`).not.toMatch(
                                /(?:===|!==|\bcase)\s*["'`][A-Z][A-Za-z]+(?:\s+[A-Za-z]+)+/,
                        );
                        expect(source, `${file} searches behavior with English display text`).not.toMatch(
                                /\.(?:includes|startsWith|endsWith)\(\s*["'`][A-Z][^"'`]*\s+[^"'`]*/,
                        );
                }
        });
});
