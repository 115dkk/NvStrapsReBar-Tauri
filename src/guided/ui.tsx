import { useEffect, useId, useRef, useState, type ReactNode, type Ref } from "react";
import { useI18n } from "../i18n";
import { Icon, type IconName } from "./icons";

/** Presentational pieces of the guided interface (design system nv- classes). */

/** The status in words; `value` is a second fact (the BAR size), set apart by a rule. */
export const StatusChip = ({ tone, children, value }: { tone: "ok" | "warn" | "bad" | "muted"; children: ReactNode; value?: ReactNode }) => (
        <span className="nv-chip" role="status">
                <i className={`nv-dot${tone === "muted" ? "" : ` ${tone}`}`} aria-hidden="true" />
                <span>{children}</span>
                {value && <span className="nv-chip-value">{value}</span>}
        </span>
);

/** The label above a step's title: the step number in a badge, the step's name, and a note. */
export const StepLabel = ({ number, name, note }: { number: number; name: ReactNode; note?: ReactNode }) => {
        const { t } = useI18n();
        return (
                <>
                        <span className="nv-step-number">{t("ui.stepNumber", { number })}</span>
                        <span className="nv-step-name">{name}</span>
                        {note && <span className="nv-step-note">{note}</span>}
                </>
        );
};

/** An explanation behind an information button; it opens on hover, on keyboard focus and on a press, and Escape closes it. */
export const InfoTip = ({ label, children }: { label: string; children: ReactNode }) => {
        const id = useId();
        const [closed, setClosed] = useState(false);
        return (
                <span className={closed ? "nv-tip closed" : "nv-tip"} onMouseLeave={() => setClosed(false)}>
                        <button
                                type="button"
                                className="nv-tip-button"
                                aria-label={label}
                                aria-describedby={`${id}-tip`}
                                onBlur={() => setClosed(false)}
                                onKeyDown={(event) => {
                                        if (event.key === "Escape") setClosed(true);
                                }}
                        >
                                <Icon name="info" />
                        </button>
                        <span className="nv-tip-text" role="tooltip" id={`${id}-tip`}>{children}</span>
                </span>
        );
};

export type StageNumber = 1 | 2 | 3 | 4 | 5;

const stageIds = [
        ["ui.stagePrepare", "ui.stagePrepareDetail"],
        ["ui.stageInstall", "ui.stageInstallDetail"],
        ["ui.stageTurnOn", "ui.stageTurnOnDetail"],
        ["ui.stageFinish", "ui.stageFinishDetail"],
] as const;

/** Passive progress output. It is never navigation. */
export const StageTracker = ({ current, note }: { current: StageNumber; note?: ReactNode }) => {
        const { t } = useI18n();
        return (
                <aside className="nv-stages" aria-label={t("ui.setupProgress")}>
                        <ol>
                                {stageIds.map(([nameId, detailId], index) => {
                                        const number = index + 1;
                                        const state = number < current ? "done" : number === current ? "current" : "todo";
                                        return (
                                                <li key={nameId} className={`nv-stage ${state}`} aria-current={state === "current" ? "step" : undefined}>
                                                        <span className="nv-stage-mark" aria-hidden="true">{state === "done" ? <Icon name="check" /> : number}</span>
                                                        <span className="nv-stage-name">{t(nameId)}</span>
                                                        <span className="nv-stage-sub">
                                                                <span className="nv-sr">{t(state === "done" ? "ui.stageStateDone" : state === "current" ? "ui.stageStateNow" : "ui.stageStateNext")} </span>{t(detailId)}
                                                        </span>
                                                </li>
                                        );
                                })}
                        </ol>
                        <p className="nv-stages-note"><Icon name="info" /><span>{note ?? t("ui.closeAndContinueLater")}</span></p>
                </aside>
        );
};

export type ActionBarProps = {
        hint?: ReactNode;
        primary?: {
                label: ReactNode;
                onClick: () => void;
                icon?: IconName;
                disabled?: boolean;
                busy?: boolean;
                buttonRef?: Ref<HTMLButtonElement>;
        };
        secondary?: { label: ReactNode; onClick: () => void; disabled?: boolean }[];
        center?: boolean;
};

/** The primary action always sits at the far right of the same bar. */
export const ActionBar = ({ hint, primary, secondary = [], center = false }: ActionBarProps) => (
        <footer className={center ? "nv-actionbar nv-actionbar-center" : "nv-actionbar"}>
                <p className="nv-actionbar-hint">{hint}</p>
                <div className="nv-actionbar-actions">
                        {secondary.map((action, index) => (
                                <button key={index} type="button" className="nv-btn nv-btn-text" disabled={action.disabled} onClick={action.onClick}>{action.label}</button>
                        ))}
                        {primary && (
                                <button
                                        ref={primary.buttonRef}
                                        type="button"
                                        className="nv-btn nv-btn-primary"
                                        disabled={primary.disabled || primary.busy}
                                        aria-busy={primary.busy || undefined}
                                        onClick={primary.onClick}
                                >
                                        {primary.busy && <span className="nv-spinner" aria-hidden="true" />}
                                        {primary.label}
                                        {primary.icon && !primary.busy && <Icon name={primary.icon} />}
                                </button>
                        )}
                </div>
        </footer>
);

export const TaskHead = ({ label, title, lead, titleRef }: { label?: ReactNode; title: ReactNode; lead?: ReactNode; titleRef?: Ref<HTMLHeadingElement> }) => (
        <div className="nv-task-head">
                {label && <p className="nv-step-label">{label}</p>}
                <h1 className="nv-title" ref={titleRef} tabIndex={-1}>{title}</h1>
                {lead && <p className="nv-lead">{lead}</p>}
        </div>
);

/** One install screen: stage label, heading, body, and the fixed action bar. */
export const TaskPanel = ({ label, title, lead, children, bar, titleRef }: {
        label: ReactNode;
        title: ReactNode;
        lead?: ReactNode;
        children?: ReactNode;
        bar: ReactNode;
        titleRef?: Ref<HTMLHeadingElement>;
}) => (
        <main className="nv-task" data-testid="install-task">
                <div className="nv-task-scroll">
                        <div className="nv-task-body">
                                <TaskHead label={label} title={title} lead={lead} titleRef={titleRef} />
                                {children}
                        </div>
                </div>
                {bar}
        </main>
);

export const Steps = ({ children, label }: { children: ReactNode; label?: string }) => (
        <ol className="nv-steps" aria-label={label}>{children}</ol>
);

export const Step = ({ title, detail, children }: { title: ReactNode; detail?: ReactNode; children?: ReactNode }) => (
        <li>
                <span>
                        <span className="nv-strong">{title}</span>
                        {detail && <><br /><span className="nv-supporting">{detail}</span></>}
                        {children}
                </span>
        </li>
);

export const Fact = ({ icon, title, detail, tone }: { icon: IconName; title: ReactNode; detail?: ReactNode; tone?: "ok" | "warn" }) => (
        <li className={tone ? `nv-fact ${tone}` : "nv-fact"}>
                <Icon name={icon} />
                <span className="nv-fact-text">
                        <span className="nv-strong">{title}</span>
                        {detail && <span className="nv-supporting">{detail}</span>}
                </span>
        </li>
);

export const Facts = ({ children }: { children: ReactNode }) => <ul className="nv-facts">{children}</ul>;

export type CheckState = "done" | "running" | "waiting" | "alert";

export const Check = ({ state, label, word }: { state: CheckState; label: ReactNode; word: ReactNode }) => (
        <li className={`nv-check ${state}`}>
                <span className="nv-check-mark" aria-hidden="true">
                        {state === "done" ? <Icon name="check" /> : state === "running" ? <span className="nv-spinner" /> : state === "alert" ? <Icon name="alert" /> : null}
                </span>
                <span>{label}</span>
                <span className="nv-check-state">{word}</span>
        </li>
);

export const Result = ({ title, detail }: { title: ReactNode; detail?: ReactNode }) => (
        <div className="nv-result" role="status">
                <Icon name="checkCircle" large />
                <div className="nv-fact-text">
                        <span className="nv-strong">{title}</span>
                        {detail && <span className="nv-supporting">{detail}</span>}
                </div>
        </div>
);

export const Notice = ({ title, children }: { title: ReactNode; children?: ReactNode }) => (
        <div className="nv-notice" role="alert">
                <Icon name="alert" />
                <div className="nv-fact-text"><strong>{title}</strong>{children && <span>{children}</span>}</div>
        </div>
);

export const Caution = ({ title, children }: { title: ReactNode; children: ReactNode }) => (
        <div className="nv-caution" role="note">
                <Icon name="alert" />
                <div className="nv-fact-text"><strong>{title}</strong><span>{children}</span></div>
        </div>
);

export const RouteCard = ({ icon, label, title, detail }: { icon: IconName; label?: ReactNode; title: ReactNode; detail?: ReactNode }) => (
        <div className="nv-route">
                <Icon name={icon} />
                <div className="nv-fact-text">
                        {label && <span className="nv-label">{label}</span>}
                        <span className="nv-strong">{title}</span>
                        {detail && <span className="nv-supporting">{detail}</span>}
                </div>
        </div>
);

export type Choice<T extends string> = { value: T; title: string; detail: string; disabled?: boolean; /** Why the choice cannot be used. */ problem?: string };

export const Choices = <T extends string>({ name, legend, value, choices, onChange }: { name: string; legend: string; value: T | null; choices: Choice<T>[]; onChange: (value: T) => void }) => (
        <fieldset className="nv-choices" style={{ border: 0, padding: 0, margin: 0 }}>
                <legend className="nv-sr">{legend}</legend>
                {choices.map((choice) => (
                        <label key={choice.value} className={`nv-choice compact${choice.disabled ? " disabled" : ""}`}>
                                <input type="radio" name={name} value={choice.value} checked={value === choice.value} disabled={choice.disabled} onChange={() => onChange(choice.value)} />
                                <span className="nv-choice-text"><span className="nv-strong nv-tagged">{choice.title}{choice.problem && <span className="nv-tag warn">{choice.problem}</span>}</span><span className="nv-supporting">{choice.detail}</span></span>
                        </label>
                ))}
        </fieldset>
);

/** One confirmation: Close on the left with focus, Escape closes, Tab stays inside, focus returns to the opener. */
export const ConfirmDialog = ({ title, children, confirmLabel, onClose, onConfirm }: { title: ReactNode; children: ReactNode; confirmLabel: ReactNode; onClose: () => void; onConfirm: () => void }) => {
        const { t } = useI18n();
        const id = useId();
        const dialog = useRef<HTMLDivElement>(null);
        const close = useRef(onClose);
        close.current = onClose;
        // Read during the first render, before autoFocus moves focus into the dialog.
        const [opener] = useState(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
        useEffect(() => {
                const onKey = (event: KeyboardEvent) => {
                        if (event.key === "Escape") {
                                event.preventDefault();
                                close.current();
                                return;
                        }
                        if (event.key !== "Tab" || !dialog.current) return;
                        const controls = [...dialog.current.querySelectorAll<HTMLElement>("button:not([disabled])")];
                        const first = controls[0], last = controls.at(-1);
                        if (!first || !last) return;
                        if (event.shiftKey && document.activeElement === first) {
                                event.preventDefault();
                                last.focus();
                        } else if (!event.shiftKey && document.activeElement === last) {
                                event.preventDefault();
                                first.focus();
                        }
                };
                addEventListener("keydown", onKey);
                return () => {
                        removeEventListener("keydown", onKey);
                        requestAnimationFrame(() => opener?.focus({ preventScroll: true }));
                };
        }, [opener]);
        return (
                <div className="nv-scrim" role="presentation">
                        <div ref={dialog} className="nv-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`} aria-describedby={`${id}-detail`}>
                                <h2 id={`${id}-title`}>{title}</h2>
                                <p className="nv-body" id={`${id}-detail`}>{children}</p>
                                <div className="nv-dialog-actions">
                                        <button type="button" className="nv-btn nv-btn-quiet" autoFocus onClick={onClose}>{t("ui.close")}</button>
                                        <button type="button" className="nv-btn nv-btn-primary" onClick={onConfirm}>{confirmLabel}</button>
                                </div>
                        </div>
                </div>
        );
};

export const FileCard = ({ icon = "file", name, meta, mono = true, action }: {
        icon?: IconName;
        name: ReactNode;
        meta?: ReactNode;
        mono?: boolean;
        action?: { label: ReactNode; onClick: () => void; disabled?: boolean };
}) => (
        <div className="nv-file">
                <Icon name={icon} />
                <div className="nv-file-body">
                        <span className={mono ? "nv-mono nv-strong" : "nv-strong"}>{name}</span>
                        {meta && <span className="nv-supporting">{meta}</span>}
                </div>
                {action && <button type="button" className="nv-btn nv-btn-text" disabled={action.disabled} onClick={action.onClick}>{action.label}</button>}
        </div>
);

export const ListRow = ({ icon, title, detail, onClick, disabled }: { icon: IconName; title: ReactNode; detail?: ReactNode; onClick: () => void; disabled?: boolean }) => (
        <li>
                <button type="button" className="nv-row" onClick={onClick} disabled={disabled}>
                        <Icon name={icon} />
                        <span className="nv-row-text">
                                <span className="nv-strong">{title}</span>
                                {detail && <span className="nv-supporting">{detail}</span>}
                        </span>
                        <span className="nv-row-chevron"><Icon name="chevron" /></span>
                </button>
        </li>
);

export const SizeCompare = ({ fromLabel, from, toLabel, to, achieved = false, label }: {
        fromLabel: ReactNode;
        from: string;
        toLabel: ReactNode;
        to: string;
        achieved?: boolean;
        label: string;
}) => (
        <div className="nv-compare" role="img" aria-label={label}>
                <div className="nv-compare-col"><span className="nv-label">{fromLabel}</span><span className={achieved ? "nv-value" : "nv-value from"} style={achieved ? { color: "var(--muted)" } : undefined}>{from}</span></div>
                <span className="nv-compare-arrow"><Icon name="arrow" large /></span>
                <div className="nv-compare-col"><span className="nv-label">{toLabel}</span><span className={achieved ? "nv-value achieved" : "nv-value to"}>{to}</span></div>
        </div>
);

export const GpuRow = ({ name, detail, children }: { name: ReactNode; detail?: ReactNode; children?: ReactNode }) => (
        <div className="nv-gpu">
                <Icon name="gpu" />
                <div className="nv-gpu-name"><span className="nv-strong">{name}</span>{detail && <span className="nv-supporting">{detail}</span>}</div>
                <span className="nv-sizes">{children}</span>
        </div>
);

/** A setting row that describes its on state, with a switch at the right. While a change runs the switch shows the requested state and a spinner. */
export const SwitchRow = ({ title, tag, detail, checked, disabled, busy = false, onChange, card = false }: {
        title: ReactNode;
        /** Short facts about the row, shown as badges beside the title. */
        tag?: ReactNode | ReactNode[];
        detail?: ReactNode;
        checked: boolean;
        disabled?: boolean;
        busy?: boolean;
        onChange: (checked: boolean) => void;
        card?: boolean;
}) => {
        const id = useId();
        const tags = (Array.isArray(tag) ? tag : [tag]).filter(Boolean);
        return (
                <div className={card ? "nv-card nv-switch-row" : "nv-switch-row"}>
                        <div className="nv-fact-text">
                                <span className="nv-strong nv-tagged"><span id={`${id}-title`}>{title}</span>{tags.length > 0 && <span className="nv-tagged" id={`${id}-tag`}>{tags.map((text, index) => <span key={index} className="nv-tag">{text}</span>)}</span>}</span>
                                {detail && <span className="nv-supporting" id={`${id}-detail`}>{detail}</span>}
                        </div>
                        {busy && <span className="nv-spinner nv-switch-busy" aria-hidden="true" />}
                        <button
                                type="button"
                                className="nv-switch"
                                role="switch"
                                aria-checked={checked}
                                aria-busy={busy || undefined}
                                aria-labelledby={`${id}-title`}
                                aria-describedby={[tags.length > 0 && `${id}-tag`, detail && `${id}-detail`].filter(Boolean).join(" ") || undefined}
                                disabled={disabled || busy}
                                onClick={() => onChange(!checked)}
                        />
                </div>
        );
};
