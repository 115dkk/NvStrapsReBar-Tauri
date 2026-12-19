import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { previewGameSettingsBridge as bridge, resetPreviewGameSettings } from "./preview-bridge";

const state = async (name: string) => (await bridge.load()).games.find((game) => game.name === name)!.state;

describe("preview driver settings", () => {
        beforeEach(() => resetPreviewGameSettings());
        afterEach(() => { vi.unstubAllGlobals(); });

        it("lists installed games independently and creates and undoes an unlisted profile", async () => {
                const before = await bridge.load();
                expect(before.installed).toEqual([
                        { name: "Chrono Ark", source: "steam", executables: ["ChronoArk.exe"] },
                        { name: "Cyberpunk 2077", source: "gog", executables: ["Cyberpunk2077.exe"] },
                        { name: "Hades II", source: "steam", executables: ["Hades2.exe"] },
                ]);
                const receipt = await bridge.addGame("Chrono Ark", ["D:\\Games\\ChronoArk.exe"]);
                expect(receipt.profileName).toBe("Chrono Ark");
                expect(receipt.state).toEqual({ on: true, source: "thisPc", changed: true });
                expect(receipt.undo?.profiles).toBe(1);
                const added = await bridge.load();
                expect(added.games).toContainEqual({ name: "Chrono Ark", apps: ["chronoark.exe"], state: receipt.state });
                expect((await bridge.setGame("Chrono Ark", false)).state.on).toBe(false);
                const restored = await bridge.undo(receipt.undo!.revision);
                expect(restored.games).toEqual(before.games);
                expect(restored.installed).toEqual(before.installed);
                expect(restored.undo).toBeNull();
        });

        it("reuses the profile owning an executable and suffixes collisions", async () => {
                expect((await bridge.addGame("Other name", ["CS2.EXE"])).profileName).toBe("Counter-Strike 2");
                expect((await bridge.addGame("Elden Ring", ["new.exe"])).profileName).toBe("Elden Ring (NvStrapsReBar)");
        });

        it.each([
                ["write-fails", "nvidia_driver_settings_failed"],
                ["readback-fails", "nvidia_driver_readback_mismatch"],
        ])("leaves no created profile when %s", async (mode, code) => {
                vi.stubGlobal("sessionStorage", { getItem: () => mode });
                await expect(bridge.addGame("Chrono Ark", ["ChronoArk.exe"])).rejects.toMatchObject({ code });
                const catalog = await bridge.load();
                expect(catalog.games.some((game) => game.name === "Chrono Ark")).toBe(false);
                expect(catalog.undo).toBeNull();
        });

        it("turns a game on and back to the driver default", async () => {
                expect(await state("Elden Ring")).toEqual({ on: false, source: "driver", changed: false });
                const on = await bridge.setGame("Elden Ring", true);
                expect(on.state).toEqual({ on: true, source: "thisPc", changed: true });
                const off = await bridge.setGame("Elden Ring", false);
                expect(off.state).toEqual({ on: false, source: "driver", changed: false });
                expect(off.backup).toEqual(on.backup);
        });

        it("writes an explicit off for a game NVIDIA or All games turns on", async () => {
                expect((await bridge.setGame("Cyberpunk 2077", false)).state).toEqual({ on: false, source: "thisPc", changed: true });
                await expect(bridge.setAllGames(true, false)).rejects.toMatchObject({ code: "nvidia_driver_settings_failed" });
                await bridge.setAllGames(true, true);
                expect(await state("Counter-Strike 2")).toEqual({ on: true, source: "allGames", changed: false });
                expect((await bridge.setGame("Counter-Strike 2", false)).state.on).toBe(false);
        });

        it("undoes every changed profile to its earlier value, once recorded", async () => {
                expect((await bridge.load()).undo).toBeNull();
                await bridge.setGame("Elden Ring", true);
                await bridge.setGame("Cyberpunk 2077", false);
                await bridge.setGame("Elden Ring", false);
                await bridge.setAllGames(true, true);
                const shown = (await bridge.load()).undo!;
                expect(shown.profiles).toBe(3);
                await expect(bridge.undo("stale")).rejects.toMatchObject({ code: "nvidia_driver_settings_failed" });
                const undone = await bridge.undo(shown.revision);
                expect(undone.allGames.on).toBe(false);
                expect(undone.games.every((game) => !game.state.changed)).toBe(true);
                expect(undone.games.find((game) => game.name === "Cyberpunk 2077")!.state).toEqual({ on: true, source: "nvidia", changed: false });
        });
});
