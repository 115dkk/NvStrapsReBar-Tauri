import { describe, expect, it } from "vitest";
import { historyState, pageEntry } from "./page-history";
import { GUIDED_PAGES } from "./routing";

describe("page history entries", () => {
        it("reads back every page it writes, and the page the system state picks", () => {
                for (const page of [...GUIDED_PAGES, null]) {
                        expect(pageEntry(historyState({ page, index: 3 }))).toEqual({ page, index: 3 });
                }
        });

        it("ignores states the app did not write", () => {
                for (const state of [null, undefined, "bar", 7, {}, { nvPage: "bar" }, { nvPage: "settings", nvIndex: 1 }, { nvPage: "bar", nvIndex: 1.5 }, { nvPage: "bar", nvIndex: "1" }]) {
                        expect(pageEntry(state)).toBeNull();
                }
        });
});
