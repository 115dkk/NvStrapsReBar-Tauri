import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { APP_VERSION } from "../app-version";
import { useConfigurationWorkspaceController } from "../configuration-workspace/context";
import { formatBytes } from "../configuration-workspace/model";
import { useDeploymentWorkspaceController } from "../deployment-workspace/context";
import { LOCALE_OPTIONS, useI18n } from "../i18n";
import { Icon } from "./icons";
import { navigationLocked, useGuidedNavigation } from "./navigation";
import { pageAvailable } from "./routing";
import { StatusChip } from "./ui";

/** Largest BAR1 among the observed GPUs, used by the status chip. */
const largestBar = (sizes: (string | null)[]) => {
        const values = sizes.filter((value): value is string => Boolean(value)).map(Number).filter(Number.isFinite);
        return values.length ? formatBytes(String(Math.max(...values))) : null;
};

export const ResizableBarChip = () => {
        const { t } = useI18n();
        const { rebarStatus } = useConfigurationWorkspaceController();
        const size = largestBar(rebarStatus.gpus.map((row) => row.gpu.bar1TotalBytes));
        switch (rebarStatus.tone) {
                case "expanded":
                        return <StatusChip tone="ok" value={size}>{t("ui.chipOn")}</StatusChip>;
                case "legacy":
                        return <StatusChip tone="warn" value={size}>{t("ui.chipOff")}</StatusChip>;
                case "mixed":
                        return <StatusChip tone="warn">{t("ui.chipMixed")}</StatusChip>;
                case "loading":
                        return <StatusChip tone="muted">{t("ui.chipChecking")}</StatusChip>;
                default:
                        return <StatusChip tone="warn">{t("ui.chipUnknown")}</StatusChip>;
        }
};

export const AppBar = () => {
        const { t, locale, setLocale, os } = useI18n();
        const navigation = useGuidedNavigation();
        const config = useConfigurationWorkspaceController();
        const { load, setShowLicenses, licenseButton } = config;
        const { view } = useDeploymentWorkspaceController();
        const [open, setOpen] = useState(false);
        const menuButton = useRef<HTMLButtonElement>(null);
        const menu = useRef<HTMLDivElement>(null);
        const locked = navigationLocked(config, view);
        const hasRecord = Boolean(view.plan);

        useEffect(() => {
                if (!open) return;
                menu.current?.querySelector<HTMLButtonElement>("button:not([disabled])")?.focus();
                const close = (event: MouseEvent) => {
                        if (!menu.current?.contains(event.target as Node) && !menuButton.current?.contains(event.target as Node)) setOpen(false);
                };
                addEventListener("mousedown", close);
                return () => removeEventListener("mousedown", close);
        }, [open]);
        useEffect(() => {
                if (locked) setOpen(false);
        }, [locked]);

        const choose = (action: () => void) => {
                setOpen(false);
                menuButton.current?.focus();
                action();
        };
        const onMenuKey = (event: KeyboardEvent<HTMLDivElement>) => {
                const items = [...(menu.current?.querySelectorAll<HTMLButtonElement>("button:not([disabled])") ?? [])];
                const index = items.indexOf(document.activeElement as HTMLButtonElement);
                if (event.key === "Escape") {
                        event.preventDefault();
                        setOpen(false);
                        menuButton.current?.focus();
                } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                        event.preventDefault();
                        const next = event.key === "ArrowDown" ? (index + 1) % items.length : (index - 1 + items.length) % items.length;
                        items[next]?.focus();
                } else if (event.key === "Home" || event.key === "End") {
                        event.preventDefault();
                        (event.key === "Home" ? items[0] : items.at(-1))?.focus();
                } else if (event.key === "Tab") {
                        setOpen(false);
                }
        };

        return (
                <header className="nv-appbar">
                        {navigation.page === "home" ? (
                                <div className="nv-brand"><Icon name="chip" /><span>NvStrapsReBar</span></div>
                        ) : (
                                // Away from home the brand is the way back: an outlined button that says so.
                                <button type="button" className="nv-brand nv-brand-back" aria-label={t("ui.backToHome")} disabled={locked} onClick={() => navigation.go("home")}>
                                        <span className="nv-brand-home"><Icon name="back" />{t("ui.home")}</span>
                                        <span className="nv-brand-name"><Icon name="chip" /><span>NvStrapsReBar</span></span>
                                </button>
                        )}
                        <div className="nv-appbar-spacer" />
                        <ResizableBarChip />
                        <button
                                ref={(element) => {
                                        menuButton.current = element;
                                        // The licenses dialog returns focus to the menu button.
                                        licenseButton.current = element;
                                }}
                                type="button"
                                className="nv-iconbtn"
                                aria-label={t("ui.menu")}
                                aria-haspopup="menu"
                                aria-expanded={open}
                                disabled={locked}
                                onClick={() => setOpen((value) => !value)}
                        >
                                <Icon name="more" />
                        </button>
                        {open && (
                                <div ref={menu} className="nv-menu" role="menu" aria-label={t("ui.menu")} onKeyDown={onMenuKey}>
                                        {navigation.page !== "home" && <button type="button" role="menuitem" onClick={() => choose(() => navigation.go("home"))}><Icon name="home" />{t("ui.home")}</button>}
                                        <button type="button" role="menuitem" onClick={() => choose(() => void load(true))}><Icon name="restart" />{t("ui.menuRefresh")}</button>
                                        <button type="button" role="menuitem" disabled={!hasRecord} onClick={() => choose(() => navigation.go("record"))}><Icon name="clock" />{t("ui.menuInstallRecord")}</button>
                                        <button type="button" role="menuitem" onClick={() => choose(navigation.startNewPreparation)}><Icon name="file" />{t("ui.menuNewPreparation")}</button>
                                        <button type="button" role="menuitem" disabled={view.profiles.length === 0} onClick={() => choose(() => navigation.go("profiles"))}><Icon name="folder" />{t("ui.menuOpenPreparation")}</button>
                                        {pageAvailable("external", os) && <button type="button" role="menuitem" onClick={() => choose(() => navigation.go("external"))}><Icon name="usb" />{t("ui.externalCrumb")}</button>}
                                        <hr />
                                        <div role="group" aria-label={t("ui.language")}>
                                                <div className="nv-menu-label" aria-hidden="true">{t("ui.language")}</div>
                                                {LOCALE_OPTIONS.map(({ value, label }) => (
                                                        <button key={value} type="button" role="menuitemradio" aria-checked={locale === value} lang={value} onClick={() => choose(() => setLocale(value))}>
                                                                <Icon name={locale === value ? "check" : "globe"} />{label}
                                                        </button>
                                                ))}
                                        </div>
                                        <hr />
                                        <button type="button" role="menuitem" onClick={() => choose(() => setShowLicenses(true))}><Icon name="doc" />{t("ui.licenses")}</button>
                                        <hr />
                                        <div className="nv-menu-label nv-menu-version">{t("ui.menuVersion", { version: APP_VERSION })}</div>
                                </div>
                        )}
                </header>
        );
};
