import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { previewMode } from "../bridge";
import { useConfigurationWorkspaceController } from "../configuration-workspace/context";
import { DeploymentWorkspaceProvider } from "../deployment-workspace/context";
import { useDeploymentWorkspace } from "../deployment-workspace/use-deployment-workspace";
import { shouldResumeExternal } from "../external-boot/resume";
import { useI18n } from "../i18n";
import type { SystemSnapshot } from "../types";
import { AppBar } from "./app-bar";
import { GuidedDialogs } from "./dialogs";
import { LicensesDialog } from "./licenses-dialog";
import { Home } from "./home";
import { InstallPage } from "./install";
import { GuidedNavigationProvider, initialInstallUi, navigationLocked, type GuidedNavigation, type InstallUi } from "./navigation";
import { usePageHistory } from "./page-history";
import { ExternalBootPage } from "./external-boot";
import { GamesPage } from "./games";
import { BarPage, ChangesPage, ProfilesPage, RecordPage } from "./pages";
import { installInProgress, resolvePage, type GuidedPage, type InstallScreen } from "./routing";

/**
 * Guided interface root. The system state picks the first page: an install in
 * progress opens its current step, everything else opens home. There is no
 * fixed navigation; home rows and the menu reach every other page.
 */
export const GuidedApp = ({ snapshot }: { snapshot: SystemSnapshot }) => {
        const { t, locale, os } = useI18n();
        const config = useConfigurationWorkspaceController();
        const { showLicenses, closeLicenses, licenseButton } = config;
        // The session survives page changes; a new system snapshot still replaces it.
        const deployment = useDeploymentWorkspace(snapshot);
        const { view, commands } = deployment;
        // A restart in the middle of the external route opens that page again.
        const [firstPage] = useState<GuidedPage | null>(() => (shouldResumeExternal() ? "external" : null));
        const [chosenPage, setChosenPage] = useState(firstPage);
        const [installUi, setInstallUiState] = useState<InstallUi>(initialInstallUi);
        const [screen, setScreen] = useState<InstallScreen | null>(null);
        const titleRef = useRef<HTMLHeadingElement>(null);
        const automatic: GuidedPage = installInProgress(view) || installUi.startNew ? "install" : "home";
        // Games and the external route exist only on Windows; elsewhere they open home.
        const page = resolvePage(chosenPage ?? automatic, os);
        const shownPage = useRef(page);
        useEffect(() => {
                shownPage.current = page;
        }, [page]);
        const push = usePageHistory(firstPage, navigationLocked(config, view), setChosenPage);

        // Once an install is under way it keeps the window, also while a refresh reloads the records.
        useEffect(() => {
                if (chosenPage === null && automatic === "install") setChosenPage("install");
        }, [chosenPage, automatic]);
        const go = useCallback((next: GuidedPage) => {
                if (next !== shownPage.current) push(next, shownPage.current);
                setChosenPage(next);
        }, [push]);
        const setInstallUi = useCallback((patch: Partial<InstallUi>) => setInstallUiState((current) => ({ ...current, ...patch })), []);
        const startNewPreparation = useCallback(() => {
                commands.setFirmwarePath("");
                commands.setRouteConfirmed(false);
                setInstallUiState({ ...initialInstallUi, startNew: true, startNewCreations: view.profileCreations });
                if (shownPage.current !== "install") push("install", shownPage.current);
                setChosenPage("install");
        }, [commands, view.profileCreations, push]);
        const navigation = useMemo<GuidedNavigation>(
                () => ({ page, go, installUi, setInstallUi, startNewPreparation }),
                [page, go, installUi, setInstallUi, startNewPreparation],
        );

        // Move focus to the new heading whenever the page or install screen changes.
        useEffect(() => {
                requestAnimationFrame(() => titleRef.current?.focus({ preventScroll: true }));
        }, [page, screen]);
        // A refresh can remove the focused control without changing the screen; keep focus on the page.
        useEffect(() => {
                requestAnimationFrame(() => {
                        if (document.activeElement === document.body) titleRef.current?.focus({ preventScroll: true });
                });
        }, [snapshot, view.profilesLoaded]);
        // Until the records are read, the first page is unknown; a record switch also waits.
        const loading = !view.profilesLoaded && (chosenPage === null || page === "install");
        const onScreen = useCallback((next: InstallScreen) => setScreen(next), []);

        return (
                <DeploymentWorkspaceProvider value={deployment}>
                        <GuidedNavigationProvider value={navigation}>
                                <div className="nv-app nv-root" lang={locale} data-page={page}>
                                        {previewMode && <div className="nv-preview-band" role="status">{t("ui.previewDataBrowserFixture")}</div>}
                                        <AppBar />
                                        {loading ? <div className="nv-loading" role="status"><span className="nv-spinner" aria-hidden="true" /><span className="nv-visually-hidden">{t("ui.chipChecking")}</span></div>
                                                : page === "install" ? <InstallPage titleRef={titleRef} onScreen={onScreen} />
                                                : page === "external" ? <ExternalBootPage titleRef={titleRef} />
                                                : page === "bar" ? <BarPage titleRef={titleRef} />
                                                        : page === "games" ? <GamesPage titleRef={titleRef} />
                                                                : page === "changes" ? <ChangesPage titleRef={titleRef} />
                                                                        : page === "record" ? <RecordPage titleRef={titleRef} />
                                                                                : page === "profiles" ? <ProfilesPage titleRef={titleRef} />
                                                                                        : <Home titleRef={titleRef} />}
                                        <GuidedDialogs />
                                        {showLicenses && <LicensesDialog onClose={closeLicenses} returnFocus={licenseButton} />}
                                </div>
                        </GuidedNavigationProvider>
                </DeploymentWorkspaceProvider>
        );
};
