import { useEffect, useMemo, useState, type ReactNode, type Ref, type RefObject } from "react";
import { previewMode } from "../bridge";
import { useConfigurationWorkspaceController } from "../configuration-workspace/context";
import { useDeploymentWorkspaceController } from "../deployment-workspace/context";
import type { GameProfile, InstalledGame } from "../game-settings/contract";
import { indexGames, matchInstalled, searchGames, sourceMessageId } from "../game-settings/model";
import { choosePath } from "../native-dialogs";
import { useGameSettings, type GameSettingsController, type GamesOutcome } from "../game-settings/use-game-settings";
import { localeTag, translateMessage, useI18n, type Locale } from "../i18n";
import { Icon } from "./icons";
import { OPTIONAL_FINAL_STEP } from "./routing";
import type { GameSettingsError } from "../game-settings/model";
import { ActionBar, Caution, ConfirmDialog, FileCard, Notice, Result, SwitchRow, TaskHead } from "./ui";

type Translate = ReturnType<typeof useI18n>["t"];

const savedAt = (locale: Locale, unixMs: string) =>
        new Intl.DateTimeFormat(localeTag(locale), { dateStyle: "medium", timeStyle: "short" }).format(Number(unixMs));

const outcomeText = (t: Translate, outcome: GamesOutcome) => {
        if (!outcome) return "";
        if (outcome.kind === "game") return t(outcome.on ? "ui.gameTurnedOn" : "ui.gameTurnedOff", { game: outcome.name });
        if (outcome.kind === "allGames") return t(outcome.on ? "ui.allGamesTurnedOn" : "ui.allGamesTurnedOff");
        return t("ui.gamesUndone");
};

/** The next action, then the backend's message with the log path for a test report. */
const ErrorNotice = ({ title, error }: { title: ReactNode; error: GameSettingsError }) => {
        const { t } = useI18n();
        return (
                <Notice title={title}>
                        {t(error.id)}
                        {error.detail && <><br /><span className="nv-mono nv-error-detail">{error.detail}</span></>}
                </Notice>
        );
};

const STORE_NAMES = { steam: "Steam", epic: "Epic Games", gog: "GOG" } as const;

/**
 * One row of the page: a driver profile, or an installed game the driver has no profile for
 * (`unlisted`). Turning an unlisted game on makes its profile.
 */
type Listed = { key: string; game: GameProfile; store?: InstalledGame["source"]; unlisted: boolean };

const listInstalled = (installed: InstalledGame[], games: GameProfile[]): Listed[] => {
        const rows = new Map<string, Listed>();
        for (const entry of matchInstalled(installed, games)) {
                const row: Listed = entry.profile
                        ? { key: entry.profile.name, game: entry.profile, store: entry.installed.source, unlisted: false }
                        : {
                                  key: `installed:${entry.installed.source}:${entry.installed.name}`,
                                  game: { name: entry.installed.name, apps: entry.installed.executables, state: { on: false, source: "driver", changed: false } },
                                  store: entry.installed.source,
                                  unlisted: true,
                          };
                if (!rows.has(row.key)) rows.set(row.key, row);
        }
        // Games that are on or were changed here come first.
        const rank = (row: Listed) => (row.game.state.on || row.game.state.changed ? 0 : 1);
        return [...rows.values()].sort((left, right) => rank(left) - rank(right) || left.game.name.localeCompare(right.game.name));
};

/** Installed games shown before "show more". */
const INSTALLED_SHOWN = 8;

const GameRow = ({ item, pending, disabled, onChange }: { item: Listed; pending: boolean | undefined; disabled: boolean; onChange: (item: Listed, on: boolean) => void }) => {
        const { t } = useI18n();
        const { game } = item;
        const apps = game.apps.length > 1 ? t("ui.gameAppsMore", { app: game.apps[0]!, count: game.apps.length - 1 }) : game.apps[0];
        const source = sourceMessageId(game.state);
        return (
                <li>
                        <SwitchRow
                                title={game.name}
                                tag={[item.store && STORE_NAMES[item.store], item.unlisted ? t("ui.gameNoDriverProfile") : source && t(source)]}
                                detail={apps}
                                checked={pending ?? game.state.on}
                                busy={pending !== undefined}
                                disabled={disabled}
                                onChange={(on) => onChange(item, on)}
                        />
                </li>
        );
};

const AdministratorCard = () => {
        const { t } = useI18n();
        const { busy, elevate } = useConfigurationWorkspaceController();
        return (
                <section className="nv-card" aria-labelledby="games-admin">
                        <h2 className="nv-section" id="games-admin">{t("ui.gamesAdminTitle")}</h2>
                        <p className="nv-body nv-muted">{t("ui.gamesAdminDetail")}</p>
                        <div>
                                <button type="button" className="nv-btn nv-btn-primary" disabled={busy} onClick={() => void elevate()}><Icon name="key" />{t("ui.reopenAsAdministrator")}</button>
                        </div>
                </section>
        );
};

/** Search over the driver's profiles and the installed games it has no profile for. */
const GameSearch = ({ items, profiles, version, row }: { items: Listed[]; profiles: number; version: string; row: (item: Listed) => ReactNode }) => {
        const { t, n } = useI18n();
        const [query, setQuery] = useState("");
        const byGame = useMemo(() => new Map(items.map((item) => [item.game, item])), [items]);
        const index = useMemo(() => indexGames(items.map((item) => item.game)), [items]);
        const found = useMemo(() => searchGames(index, query), [index, query]);
        const shown = found.shown.map((game) => byGame.get(game)!);
        const total = found.total;
        const searching = query.trim() !== "";
        return (
                <section className="nv-group" aria-labelledby="find-game">
                        <h2 className="nv-section" id="find-game">{t("ui.findGame")}</h2>
                        <input
                                type="search"
                                className="nv-input"
                                aria-labelledby="find-game"
                                aria-describedby="find-game-count"
                                placeholder={t("ui.findGamePlaceholder")}
                                autoComplete="off"
                                spellCheck={false}
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                        />
                        <p className="nv-supporting" id="find-game-count" aria-live="polite">
                                {!searching
                                        ? t("ui.gamesInDriver", { version, count: n(profiles) })
                                        : total === 0
                                                ? t("ui.gamesNoMatch")
                                                : total > shown.length
                                                        ? t("ui.gamesShownOf", { shown: n(shown.length), total: n(total) })
                                                        : t("ui.gamesFound", { count: n(total) })}
                        </p>
                        {shown.length > 0 && <ul className="nv-games" aria-labelledby="find-game">{shown.map(row)}</ul>}
                </section>
        );
};

/** The undo of the app's changes, the full copy of the driver settings, and the log. */
const UndoSection = ({ games, locked }: { games: GameSettingsController; locked: boolean }) => {
        const { t, locale, n } = useI18n();
        if (games.load.status !== "ready") return null;
        const { backup, logPath, undo } = games.load.catalog;
        return (
                <details className="nv-disclosure" data-testid="games-backup">
                        <summary><Icon name="chevron" />{t("ui.gamesBackupSummary")}</summary>
                        <div className="nv-group nv-disclosure-body">
                                {undo ? (
                                        <div className="nv-group">
                                                <p className="nv-body">{t("ui.gamesUndoCount", { count: n(undo.profiles) })}</p>
                                                <div className="nv-button-row">
                                                        <button type="button" className="nv-btn nv-btn-quiet" disabled={locked || games.gameBusy} onClick={() => games.setDialog("undo")}><Icon name="undo" />{t("ui.gamesUndo")}</button>
                                                </div>
                                        </div>
                                ) : (
                                        <p className="nv-supporting">{t("ui.gamesUndoFirst")}</p>
                                )}
                                {backup && <FileCard icon="archive" name={t("ui.gamesCopyName")} mono={false} meta={<><span>{t("ui.gamesBackupMeta", { date: savedAt(locale, backup.createdAtUnixMs), version: backup.driverVersion })}</span><br /><span className="nv-mono">{backup.path}</span></>} />}
                                {logPath && <FileCard icon="doc" name={t("ui.gamesLogName")} mono={false} meta={<><span>{t("ui.gamesLogMeta")}</span><br /><span className="nv-mono">{logPath}</span></>} />}
                        </div>
                </details>
        );
};

/** Per-game Resizable BAR: one switch for all games, the games changed here, search, and the undo. */
export const GamesPage = ({ titleRef }: { titleRef: Ref<HTMLHeadingElement> }) => {
        const { t, locale, os, n } = useI18n();
        const games = useGameSettings();
        const { snap } = useConfigurationWorkspaceController();
        const { view, commands } = useDeploymentWorkspaceController();
        const elevated = Boolean(snap?.platform.elevated);
        const busy = Boolean(view.busyAction);
        const canRecord = view.activeStep?.id === OPTIONAL_FINAL_STEP;
        const recorded = view.plan?.steps.find((step) => step.id === OPTIONAL_FINAL_STEP)?.state === "completed";
        const catalog = games.load.status === "ready" ? games.load.catalog : null;
        const locked = !elevated || games.bulk !== null;
        const installed = useMemo(() => (catalog ? listInstalled(catalog.installed, catalog.games) : []), [catalog]);
        const [allInstalled, setAllInstalled] = useState(false);
        const shownInstalled = allInstalled ? installed : installed.slice(0, INSTALLED_SHOWN);
        // A changed game that the installed list already shows is not listed twice.
        const changed: Listed[] = catalog
                ? games.kept.filter((name) => !shownInstalled.some((item) => item.key === name)).flatMap((name) => catalog.games.filter((game) => game.name === name).map((game) => ({ key: game.name, game, unlisted: false })))
                : [];
        const searchable = useMemo<Listed[]>(
                () => (catalog ? [...catalog.games.map((game) => ({ key: game.name, game, unlisted: false })), ...installed.filter((item) => item.unlisted)] : []),
                [catalog, installed],
        );
        const change = (item: Listed, on: boolean) => void (item.unlisted ? games.addGame(item.key, item.game.name, item.game.apps) : games.setGame(item.game.name, on));
        const row = (item: Listed) => <GameRow key={item.key} item={item} pending={games.pendingGames[item.key]} disabled={locked} onChange={change} />;
        const addingFile = Object.keys(games.pendingGames).some((key) => key.startsWith("file:"));
        const addByFile = async () => {
                const path = previewMode ? "C:\\Games\\Preview Game\\PreviewGame.exe" : await choosePath({ kind: "file", title: t("ui.dialogChooseGameFile"), filters: [{ name: "exe", extensions: ["exe"] }] });
                if (!path) return;
                const file = path.split(/[\\/]/).at(-1)!;
                void games.addGame(`file:${file}`, file.replace(/\.exe$/i, ""), [path]);
        };
        const allGamesPending = games.bulk === "allGames";
        // A confirmed dialog returns focus to a switch that is disabled while the change runs.
        useEffect(() => {
                if (games.bulk === null && document.activeElement === document.body)
                        (titleRef as RefObject<HTMLHeadingElement> | null)?.current?.focus({ preventScroll: true });
        }, [games.bulk, titleRef]);

        return (
                <>
                        <main className="nv-home" data-testid="games-page">
                                <div className="nv-task-body" style={{ paddingTop: 32, gap: 24 }}>
                                        <TaskHead title={t("ui.gamesTitle")} lead={t("ui.gamesLead")} titleRef={titleRef} />
                                        {view.activity?.tone === "error" && <Notice title={t("ui.taskDidNotFinish")}>{translateMessage(locale, view.activity.message, os)}</Notice>}
                                        {recorded && <Result title={t("ui.gamesRecorded")} />}
                                        {games.error && <ErrorNotice title={t("ui.taskDidNotFinish")} error={games.error} />}
                                        {games.load.status === "loading" && (
                                                <div className="nv-games-loading" role="status"><span className="nv-spinner" aria-hidden="true" />{t("ui.gamesReading")}</div>
                                        )}
                                        {games.load.status === "failed" && (
                                                <>
                                                        <ErrorNotice title={t("ui.gamesReadFailed")} error={games.load.error} />
                                                        <div><button type="button" className="nv-btn nv-btn-quiet" onClick={() => void games.reload()}><Icon name="restart" />{t("ui.gamesReadAgain")}</button></div>
                                                </>
                                        )}
                                        {catalog && (
                                                <>
                                                        {!elevated && <AdministratorCard />}
                                                        {catalog.skippedProfiles > 0 && (
                                                                <Caution title={t("ui.gamesSkippedTitle", { count: n(catalog.skippedProfiles) })}>
                                                                        {t("ui.gamesSkippedDetail")}
                                                                        {catalog.logPath && <><br /><span className="nv-mono">{catalog.logPath}</span></>}
                                                                </Caution>
                                                        )}
                                                        <SwitchRow
                                                                card
                                                                title={t("ui.allGames")}
                                                                detail={t("ui.allGamesDetail")}
                                                                checked={allGamesPending ? !catalog.allGames.on : catalog.allGames.on}
                                                                busy={allGamesPending}
                                                                disabled={locked || games.gameBusy}
                                                                onChange={games.setAllGames}
                                                        />
                                                        {installed.length > 0 && (
                                                                <section className="nv-group" aria-labelledby="games-installed">
                                                                        <h2 className="nv-section" id="games-installed">{t("ui.gamesInstalledTitle")}</h2>
                                                                        <ul className="nv-games" aria-labelledby="games-installed">{shownInstalled.map(row)}</ul>
                                                                        {installed.length > INSTALLED_SHOWN && !allInstalled && (
                                                                                <div><button type="button" className="nv-btn nv-btn-text" onClick={() => setAllInstalled(true)}>{t("ui.gamesShowAllInstalled", { count: n(installed.length - INSTALLED_SHOWN) })}</button></div>
                                                                        )}
                                                                </section>
                                                        )}
                                                        {changed.length > 0 && (
                                                                <section className="nv-group" aria-labelledby="games-changed">
                                                                        <h2 className="nv-section" id="games-changed">{t("ui.gamesChangedTitle")}</h2>
                                                                        <ul className="nv-games" aria-labelledby="games-changed">{changed.map(row)}</ul>
                                                                </section>
                                                        )}
                                                        <GameSearch items={searchable} profiles={catalog.games.length} version={catalog.driver.version} row={row} />
                                                        <section className="nv-group" aria-labelledby="games-add-file">
                                                                <h2 className="nv-label" id="games-add-file">{t("ui.gamesAddByFileDetail")}</h2>
                                                                <div>
                                                                        <button type="button" className="nv-btn nv-btn-quiet" disabled={locked || addingFile} aria-busy={addingFile || undefined} onClick={() => void addByFile()}>
                                                                                {addingFile ? <span className="nv-spinner" aria-hidden="true" /> : <Icon name="file" />}{t("ui.gamesAddByFile")}
                                                                        </button>
                                                                </div>
                                                        </section>
                                                        <UndoSection games={games} locked={locked} />
                                                </>
                                        )}
                                        <p className="nv-visually-hidden" role="status">{outcomeText(t, games.outcome)}</p>
                                </div>
                        </main>
                        <ActionBar
                                center
                                hint={t("ui.gamesHint")}
                                secondary={canRecord ? [{ label: t("ui.recordGamesDone"), onClick: commands.openManualConfirmation, disabled: busy }] : []}
                        />
                        {games.dialog === "allGames" && (
                                <ConfirmDialog title={t("ui.allGamesDialogTitle")} confirmLabel={t("ui.allGamesTurnOn")} onClose={() => games.setDialog(null)} onConfirm={() => void games.confirmAllGames()}>
                                        {t("ui.allGamesDialogDetail")}
                                </ConfirmDialog>
                        )}
                        {games.dialog === "undo" && catalog?.undo && (
                                <ConfirmDialog title={t("ui.gamesUndoDialogTitle")} confirmLabel={t("ui.restore")} onClose={() => games.setDialog(null)} onConfirm={games.confirmUndo}>
                                        {t("ui.gamesUndoDialogDetail", { count: n(catalog.undo.profiles) })}
                                </ConfirmDialog>
                        )}
                </>
        );
};
