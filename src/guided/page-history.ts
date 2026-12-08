import { useCallback, useEffect, useRef } from "react";
import { GUIDED_PAGES, type GuidedPage } from "./routing";

/**
 * Page changes go into the webview's history, so the mouse's back and forward buttons and the
 * keyboard's history keys move between pages as they do in any other window.
 *
 * An entry holds the page (`null` for the page the system state picks) and its place in this
 * run's history, so a step can be undone while page changes wait.
 */
export type PageEntry = { page: GuidedPage | null; index: number };

export const historyState = ({ page, index }: PageEntry) => ({ nvPage: page, nvIndex: index });

/** The entry a history state holds, or `null` when the state is not one of the app's. */
export const pageEntry = (state: unknown): PageEntry | null => {
        if (typeof state !== "object" || state === null) return null;
        const { nvPage, nvIndex } = state as { nvPage?: unknown; nvIndex?: unknown };
        if (typeof nvIndex !== "number" || !Number.isInteger(nvIndex)) return null;
        if (nvPage !== null && !GUIDED_PAGES.includes(nvPage as GuidedPage)) return null;
        return { page: nvPage as GuidedPage | null, index: nvIndex };
};

/**
 * Keeps the shown page and the history in step. `show` receives the page of the entry the user
 * went back or forward to. While `locked` is set (a save, a confirmation or a restart prompt is
 * open) the step is undone and the page stays.
 */
export const usePageHistory = (first: GuidedPage | null, locked: boolean, show: (page: GuidedPage | null) => void) => {
        const index = useRef(0);
        const lockedNow = useRef(locked);
        useEffect(() => {
                lockedNow.current = locked;
        }, [locked]);
        const firstPage = useRef(first);
        const showPage = useRef(show);
        useEffect(() => {
                // After a reload the entries before this one keep their places, so this one keeps its own.
                index.current = pageEntry(history.state)?.index ?? 0;
                history.replaceState(historyState({ page: firstPage.current, index: index.current }), "");
                const onPop = (event: PopStateEvent) => {
                        const entry = pageEntry(event.state);
                        if (!entry) return;
                        if (lockedNow.current) {
                                if (entry.index !== index.current) history.go(index.current - entry.index);
                                return;
                        }
                        index.current = entry.index;
                        showPage.current(entry.page);
                };
                addEventListener("popstate", onPop);
                return () => removeEventListener("popstate", onPop);
        }, []);
        /**
         * A new page: a new entry after the current one. The entry being left first records the
         * page it showed. The first entry stands for the page the system state picks, and that can
         * change after the user leaves it (a new preparation or a started install pick the install
         * page), so going back would not return to the page the user left.
         */
        const push = useCallback((page: GuidedPage, leaving: GuidedPage) => {
                history.replaceState(historyState({ page: leaving, index: index.current }), "");
                index.current += 1;
                history.pushState(historyState({ page, index: index.current }), "");
        }, []);
        return push;
};
