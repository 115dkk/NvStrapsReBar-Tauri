import { useEffect, useId, useState, type ReactNode, type Ref, type RefObject } from "react";
import { formatBytes, formatPciSelector, hasOperationalConfiguration, hex, pciTargetSizes, ruleMatchesGpu } from "../configuration-workspace/model";
import { useConfigurationWorkspaceController } from "../configuration-workspace/context";
import { translateMessage, useI18n } from "../i18n";
import type { ConfigDraft, GpuDevice, GpuRule } from "../types";
import { Select } from "./select";
import {
        applyGpuChoice,
        automaticSelector,
        changeItems,
        expansionOn,
        expansionState,
        gpuChoice,
        leavesAlone,
        maskRule,
        otherRules,
        pciLocation,
        shortGpuName,
        sizeText,
        withExpansion,
        type ChangeItem,
        type ExpansionState,
        type GpuChoice,
} from "./bar-settings-model";
import { Icon } from "./icons";
import { GpuRow, InfoTip, Notice, Result, SwitchRow, TaskHead } from "./ui";

type Translate = ReturnType<typeof useI18n>["t"];

/** The size a choice gives: "Automatic" resolves to what the global mode gives this GPU. */
const resolvedText = (t: Translate, draft: ConfigDraft, gpu: GpuDevice, choice: GpuChoice) => {
        if (choice === "exclude") return t("ui.barSizeExcluded");
        if (choice !== "auto") return sizeText(choice);
        const automatic = automaticSelector(draft, gpu);
        return leavesAlone(automatic) ? t("ui.barSizeExcluded") : sizeText(automatic!);
};

const choiceText = (t: Translate, draft: ConfigDraft, gpu: GpuDevice, choice: GpuChoice) =>
        choice === "auto" ? t("ui.barSizeAutoWith", { size: resolvedText(t, draft, gpu, "auto") }) : resolvedText(t, draft, gpu, choice);

/** Short GPU name; cards of the same model are told apart by their slot. */
const gpuLabel = (t: Translate, gpu: GpuDevice, devices: GpuDevice[]) => {
        const name = shortGpuName(gpu.name);
        const twins = devices.filter((other) => shortGpuName(other.name) === name).length > 1;
        return twins ? t("ui.gpuNameWithSlot", { gpu: name, location: pciLocation(gpu) }) : name;
};

const changeText = (t: Translate, item: ChangeItem, devices: GpuDevice[]) => {
        switch (item.kind) {
                case "expansion":
                        return t(item.on ? "ui.changeExpansionOn" : "ui.changeExpansionOff");
                case "gpu": {
                        let from = resolvedText(t, item.fromDraft, item.gpu, item.from);
                        let to = resolvedText(t, item.toDraft, item.gpu, item.to);
                        // Same size, different source: say which one is automatic.
                        if (from === to) {
                                from = choiceText(t, item.fromDraft, item.gpu, item.from);
                                to = choiceText(t, item.toDraft, item.gpu, item.to);
                        }
                        return t("ui.changeGpuSize", { gpu: gpuLabel(t, item.gpu, devices), from, to });
                }
                case "advanced":
                        return t("ui.changeAdvanced");
                case "otherRules":
                        return t("ui.changeOtherRules");
                case "settings":
                        return t("ui.changeSettings");
        }
};

const GpuSizeRow = ({ gpu, draft, devices, disabled, onChoose }: { gpu: GpuDevice; draft: ConfigDraft; devices: GpuDevice[]; disabled: boolean; onChoose: (choice: GpuChoice) => void }) => {
        const { t } = useI18n();
        const choice = gpuChoice(draft, gpu);
        const value = choice === "auto" ? "auto" : choice === "exclude" ? "exclude" : String(choice);
        const outside = typeof choice === "number" && pciTargetSizes[choice] === undefined;
        const mask = maskRule(draft, gpu);
        const detail = (
                <span className="nv-tagged">
                        {t("ui.gpuSlot", { location: pciLocation(gpu) })}
                        {mask && <span className="nv-tag">{t(mask.overrideBarSizeMask ? "ui.maskRuleAllow" : "ui.maskRuleListed")}</span>}
                </span>
        );
        // 256 MiB is the size without Resizable BAR.
        const expanded = Number(gpu.currentBarSize) > 256 * 1024 * 1024;
        return (
                <GpuRow name={gpu.name} detail={detail}>
                        <span className="nv-field nv-field-inline">
                                <span className="nv-label">{t("ui.now")}</span>
                                <span className={expanded ? "nv-size expanded" : "nv-size legacy"}>{formatBytes(gpu.currentBarSize)}</span>
                        </span>
                        <span className="nv-muted nv-gpu-arrow" aria-hidden="true"><Icon name="arrow" /></span>
                        <label className="nv-field nv-field-inline">
                                <span className="nv-label">{t("ui.afterRestart")}</span>
                                <Select
                                        label={t("ui.gpuSizeFor", { gpu: gpuLabel(t, gpu, devices) })}
                                        value={value}
                                        disabled={disabled}
                                        onChange={(next) => onChoose(next === "auto" || next === "exclude" ? next : Number(next))}
                                        options={[
                                                { value: "auto", label: choiceText(t, draft, gpu, "auto") },
                                                ...pciTargetSizes.map((size, selector) => ({ value: String(selector), label: size })),
                                                ...(outside ? [{ value: String(choice), label: sizeText(choice as number) }] : []),
                                                { value: "exclude", label: t("ui.barSizeExcluded") },
                                        ]}
                                />
                        </label>
                </GpuRow>
        );
};

/** Names a rule by its scope; a rule for a GPU in this PC uses that GPU's name. */
const ruleName = (t: Translate, rule: GpuRule, devices: GpuDevice[]) => {
        const device = hex(rule.deviceId);
        if (rule.matchScope === "device") return t("ui.ruleDevice", { device });
        if (rule.matchScope === "subsystem") return t("ui.ruleSubsystem", { device, subsystem: `${hex(rule.subsystemDeviceId)}:${hex(rule.subsystemVendorId)}` });
        const present = devices.find((gpu) => ruleMatchesGpu(rule, gpu));
        return present ? t("ui.otherGpuRuleNamed", { gpu: shortGpuName(present.name), location: pciLocation(rule) }) : t("ui.otherGpuRule", { device, location: pciLocation(rule) });
};

const AdvancedSettings = ({ draft, patch, setDraft, turing, devices, disabled }: {
        draft: ConfigDraft;
        patch: (value: Partial<ConfigDraft>) => void;
        setDraft: (draft: ConfigDraft) => void;
        turing: GpuDevice[];
        devices: GpuDevice[];
        disabled: boolean;
}) => {
        const { t } = useI18n();
        const id = useId();
        const others = otherRules(draft, turing);
        const sizedRules = draft.rules.some((rule) => rule.barSizeSelector !== null && rule.barSizeSelector < 254);
        return (
                <details className="nv-disclosure" data-testid="advanced-settings">
                        <summary><Icon name="chevron" /><span className="nv-summary-text"><span>{t("ui.advancedOptions")}</span><span className="nv-supporting">{t("ui.advancedBarSummary")}</span></span></summary>
                        <div className="nv-group nv-disclosure-body">
                                <SwitchRow
                                        title={t("ui.useListedSizes")}
                                        checked={draft.globalMode !== 0}
                                        // Without chosen sizes, turning the list off would turn expansion off; the main switch does that.
                                        disabled={disabled || (draft.globalMode !== 0 && !sizedRules && draft.targetPciBarSize === 0)}
                                        onChange={(checked) => patch({ globalMode: checked ? 2 : 0 })}
                                />
                                {draft.globalMode !== 0 && (
                                        <SwitchRow
                                                title={t("ui.expandUnlistedGpus")}
                                                checked={draft.globalMode === 2}
                                                disabled={disabled}
                                                onChange={(checked) => patch({ globalMode: checked ? 2 : 1 })}
                                        />
                                )}
                                <div className="nv-field">
                                        <label className="nv-label" htmlFor={`${id}-limit`}>{t("ui.motherboardSizeLimit")}</label>
                                        <Select
                                                id={`${id}-limit`}
                                                label={t("ui.motherboardSizeLimit")}
                                                describedBy={`${id}-limit-detail`}
                                                value={String(draft.targetPciBarSize)}
                                                disabled={disabled}
                                                onChange={(next) => patch({ targetPciBarSize: Number(next) })}
                                                options={[
                                                        { value: "0", label: t("ui.defaultNoPciResize") },
                                                        ...Array.from({ length: 31 }, (_, index) => ({ value: String(index + 1), label: formatPciSelector(index + 1) })),
                                                        { value: "32", label: t("ui.anySupportedSize") },
                                                        { value: "64", label: t("ui.selectedGpusOnly") },
                                                        { value: "65", label: t("ui.gpuStrapsOnly") },
                                                ]}
                                        />
                                        <span className="nv-supporting" id={`${id}-limit-detail`}>{t("ui.targetPciBarSizeGuidance")}</span>
                                </div>
                                <SwitchRow
                                        title={t("ui.checkSetupVariableChanges")}
                                        detail={t("ui.compareTheSetupVariableFingerprintBeforeApplyingConfiguration")}
                                        checked={draft.guardSetupChanges}
                                        disabled={disabled}
                                        onChange={(checked) => patch({ guardSetupChanges: checked })}
                                />
                                <SwitchRow
                                        title={t("ui.overrideBarSizeMaskGlobally")}
                                        detail={t("ui.advertiseTheConfiguredSizeWhenCapabilityMasksDiffer")}
                                        checked={draft.overrideBarSizeMask}
                                        disabled={disabled}
                                        onChange={(checked) => patch({ overrideBarSizeMask: checked })}
                                />
                                <SwitchRow title={t("ui.reapplyAfterSleep")} checked={!draft.skipS3Resume} disabled={disabled} onChange={(checked) => patch({ skipS3Resume: !checked })} />
                                {others.length > 0 && (
                                        <section className="nv-group" aria-labelledby={`${id}-others`}>
                                                <h3 className="nv-label" id={`${id}-others`}>{t("ui.otherGpuRules")}</h3>
                                                {others.map(({ rule, index }) => (
                                                        <GpuRow key={index} name={ruleName(t, rule, devices)} detail={rule.barSizeSelector === null ? t("ui.barSizeAuto") : rule.barSizeSelector >= 254 ? t("ui.barSizeExcluded") : sizeText(rule.barSizeSelector)}>
                                                                <button type="button" className="nv-btn nv-btn-text" disabled={disabled} onClick={() => setDraft({ ...draft, rules: draft.rules.filter((_, current) => current !== index) })}>{t("ui.removeRule")}</button>
                                                        </GpuRow>
                                                ))}
                                        </section>
                                )}
                        </div>
                </details>
        );
};

const SettingsFile = () => {
        const { t } = useI18n();
        const { snap, busy, settingsFile, exportSettings, importSettings } = useConfigurationWorkspaceController();
        return (
                <details className="nv-disclosure" data-testid="settings-file" open={Boolean(settingsFile) || undefined}>
                        <summary><Icon name="chevron" /><span className="nv-summary-text"><span>{t("ui.settingsFile")}</span><span className="nv-supporting">{t("ui.settingsFileSummary")}</span></span></summary>
                        <div className="nv-group nv-disclosure-body">
                                <p className="nv-supporting">{t("ui.settingsFileHint")}</p>
                                <div className="nv-button-row">
                                        <button type="button" className="nv-btn nv-btn-quiet" disabled={busy || !snap?.config} onClick={() => void exportSettings()}><Icon name="save" />{t("ui.saveSettingsToFile")}</button>
                                        <button type="button" className="nv-btn nv-btn-quiet" disabled={busy} onClick={() => void importSettings()}><Icon name="folder" />{t("ui.loadSettingsFromFile")}</button>
                                </div>
                                {settingsFile?.kind === "exported" && <Result title={t("ui.settingsFileSaved")} detail={<span className="nv-mono">{settingsFile.path}</span>} />}
                                {settingsFile?.kind === "imported" && <Result title={t("ui.settingsFileLoaded")} detail={t("ui.reviewTheLoadedDraftThenSave")} />}
                        </div>
                </details>
        );
};

const AccessRequired = () => {
        const { t } = useI18n();
        const { snap, busy, elevate, load } = useConfigurationWorkspaceController();
        if (!snap) return null;
        const elevated = snap.platform.elevated;
        return (
                <section className="nv-card" aria-labelledby="load-settings">
                        <h2 className="nv-section" id="load-settings">{t("ui.loadSavedSettings")}</h2>
                        <p className="nv-body nv-muted">{t(elevated ? "ui.readPcToLoadSettings" : "ui.reopenAdminToLoadSettings")}</p>
                        <div>
                                {elevated ? (
                                        <button type="button" className="nv-btn nv-btn-primary" disabled={busy} onClick={() => void load(true)}><Icon name="restart" />{t("ui.menuRefresh")}</button>
                                ) : (
                                        <button type="button" className="nv-btn nv-btn-primary" disabled={busy} onClick={() => void elevate()}><Icon name="key" />{t("ui.reopenAsAdministrator")}</button>
                                )}
                        </div>
                </section>
        );
};

/** The save removes the saved variable when the saved settings did something and the draft does nothing. */
const removesSettings = (baseline: ConfigDraft, draft: ConfigDraft) => hasOperationalConfiguration(baseline) && !hasOperationalConfiguration(draft);

/** One confirmation with one factual line; Close sits on the left and has focus. */
const SaveDialog = () => {
        const { t } = useI18n();
        const { showConfirm, baseline, draft, dialog, setShowConfirm, save } = useConfigurationWorkspaceController();
        if (!showConfirm) return null;
        const removes = removesSettings(baseline, draft);
        return (
                <div className="nv-scrim" role="presentation">
                        <div ref={dialog} className="nv-dialog" role="dialog" aria-modal="true" aria-labelledby="bar-save-title" aria-describedby="bar-save-detail">
                                <h2 id="bar-save-title">{t(removes ? "ui.turnOffDialogTitle" : "ui.saveBarDialogTitle")}</h2>
                                <p className="nv-body" id="bar-save-detail">{t(removes ? "ui.turnOffDialogDetail" : "ui.saveBarDialogDetail")}</p>
                                <div className="nv-dialog-actions">
                                        <button type="button" className="nv-btn nv-btn-quiet" autoFocus onClick={() => setShowConfirm(false)}>{t("ui.close")}</button>
                                        <button type="button" className="nv-btn nv-btn-primary" onClick={() => void save()}>{t(removes ? "ui.turnOff" : "ui.save")}</button>
                                </div>
                        </div>
                </div>
        );
};

const Caution = ({ children }: { children: ReactNode }) => (
        <div className="nv-caution" role="note"><Icon name="alert" /><div className="nv-fact-text"><span>{children}</span></div></div>
);

/** BAR settings: expansion switch, size for each GPU, advanced options and the settings file; a save bar appears on change. */
export const BarSettingsPage = ({ titleRef }: { titleRef: Ref<HTMLHeadingElement> }) => {
        const { t, locale, os } = useI18n();
        const config = useConfigurationWorkspaceController();
        const { snap, draft, baseline, dirty, report, busy, receipt, error, systemNotices, settingsFile, patch, setDraft, setReport, openSaveConfirmation, reviewButton } = config;
        // Turning expansion off clears the rules; turning it back on restores them until the draft is reverted, saved or replaced by a file.
        const [restore, setRestore] = useState<ExpansionState | null>(null);
        useEffect(() => setRestore(null), [baseline, settingsFile]);
        if (!snap) return null;

        const savePath = snap.barSettings.settingsAvailable ? "settings" : "configure";
        const loaded = savePath === "configure" || Boolean(snap.config && snap.barSettings.configToken !== null);
        const turing = snap.devices.filter((gpu) => gpu.isTuring);
        const on = expansionOn(draft);
        const items = dirty ? changeItems(baseline, draft, snap.devices) : [];
        const disabled = busy;
        const nothingToWrite = !hasOperationalConfiguration(baseline) && !hasOperationalConfiguration(draft);
        const canSave = dirty && Boolean(report?.valid) && report?.changed !== false && !nothingToWrite && !busy && snap.firmware.accessible;
        const warnings = report
                ? [
                          ...(draft.skipS3Resume && on ? (["ui.s3ResumeReconfigurationIsDisabledTestS3ResumeOnThisComputer"] as const) : []),
                          ...(report.affectedGpuIds.length === 0 && report.encodedSize > 0 ? (["ui.theCurrentSettingsDoNotSelectAnyDetectedNvidiaGpu"] as const) : []),
                  ]
                : [];
        // Off, the detail says what turning it on brings back.
        const shownMode = on ? draft.globalMode : (restore?.globalMode ?? 2);
        const expansionDetail = shownMode === 0 ? "ui.barExpansionDetailRules" : shownMode === 1 ? "ui.barExpansionDetailListed" : "ui.barExpansionDetailFallback";
        const focusTitle = () => requestAnimationFrame(() => (titleRef as RefObject<HTMLHeadingElement> | null)?.current?.focus({ preventScroll: true }));

        return (
                <>
                        <div className="nv-page">
                                <main className="nv-home" data-testid="bar-page">
                                        <div className="nv-task-body" style={{ paddingTop: 32, gap: 24, paddingBottom: dirty && loaded ? 120 : 32 }}>
                                                <TaskHead title={t("ui.barSettings")} lead={t("ui.barSettingsLead")} titleRef={titleRef} />
                                                {error && <Notice title={t("ui.taskDidNotFinish")}>{translateMessage(locale, error, os)}</Notice>}
                                                {systemNotices.map((notice) => <Caution key={notice.id}>{t(notice.id)}</Caution>)}
                                                {snap.barSettings.savedConfigurationState === "invalid" && loaded && <Caution>{t("ui.savedConfigurationInvalidNotice")}</Caution>}
                                                {receipt?.path === savePath && !dirty && (
                                                        <Result title={t(savePath === "settings" ? "ui.barSettingsSavedAndReadBack" : "ui.configurationWrittenAndReadBack")} detail={t("ui.appliesAfterRestart")} />
                                                )}
                                                {loaded ? (
                                                        <>
                                                                <SwitchRow
                                                                        card
                                                                        title={t("ui.barExpansion")}
                                                                        detail={t(expansionDetail)}
                                                                        checked={on}
                                                                        disabled={disabled}
                                                                        onChange={(checked) => {
                                                                                if (!checked) setRestore(expansionState(draft));
                                                                                setDraft(withExpansion(draft, checked, checked ? restore : null, baseline));
                                                                                if (checked) setRestore(null);
                                                                        }}
                                                                />
                                                                {on && (
                                                                        <section className="nv-group" aria-labelledby="gpu-sizes">
                                                                                <div className="nv-section-row">
                                                                                        <h2 className="nv-section" id="gpu-sizes">{t("ui.gpuSizesTitle")}</h2>
                                                                                        {turing.length > 0 && <InfoTip label={t("ui.aboutBarSize")}>{t("ui.barSizeNotVram")}</InfoTip>}
                                                                                </div>
                                                                                {turing.length ? (
                                                                                        turing.map((gpu) => (
                                                                                                <GpuSizeRow key={gpu.id} gpu={gpu} draft={draft} devices={turing} disabled={disabled} onChoose={(choice) => setDraft(applyGpuChoice(draft, gpu, choice, snap.devices))} />
                                                                                        ))
                                                                                ) : (
                                                                                        <p className="nv-supporting">{t("ui.noTuringGpuFound")}</p>
                                                                                )}
                                                                        </section>
                                                                )}
                                                                {dirty && report && !report.valid && <Notice title={t("ui.fixBeforeSaving")}>{report.errors.join(" ")}</Notice>}
                                                                {warnings.map((id) => <Caution key={id}>{t(id)}</Caution>)}
                                                                {on && <AdvancedSettings draft={draft} patch={patch} setDraft={setDraft} turing={turing} devices={snap.devices} disabled={disabled} />}
                                                                <SettingsFile />
                                                        </>
                                                ) : (
                                                        <AccessRequired />
                                                )}
                                        </div>
                                </main>
                                {dirty && loaded && (
                                        <div className="nv-savebar-dock">
                                                <div className="nv-savebar" role="region" aria-label={t("ui.unsavedChanges")}>
                                                        <span className="nv-strong nv-savebar-text nv-tagged" aria-live="polite">
                                                                {changeText(t, items[0]!, turing)}
                                                                {items.length > 1 && <span className="nv-tag">{t("ui.changesMore", { more: items.length - 1 })}</span>}
                                                        </span>
                                                        <button
                                                                type="button"
                                                                className="nv-btn nv-btn-text"
                                                                disabled={busy}
                                                                onClick={() => {
                                                                        setDraft(structuredClone(baseline));
                                                                        setReport(null);
                                                                        setRestore(null);
                                                                        focusTitle();
                                                                }}
                                                        >
                                                                {t("ui.revert")}
                                                        </button>
                                                        <button ref={reviewButton} type="button" className="nv-btn nv-btn-primary" disabled={!canSave} aria-busy={dirty && !report ? true : undefined} onClick={() => openSaveConfirmation(savePath)}>
                                                                {t("ui.save")}
                                                        </button>
                                                </div>
                                        </div>
                                )}
                        </div>
                        <SaveDialog />
                </>
        );
};
