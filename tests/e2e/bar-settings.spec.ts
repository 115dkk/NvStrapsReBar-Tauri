import { expect, test, type Page } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { button, choice, choose, chooseLanguage, chosen, missingMessages, noHorizontalOverflow, open, type PreviewState } from "./support";

const evidence = ".superloopy/evidence/frontend/20261002T200500Z-bar-settings-switch";
mkdirSync(evidence, { recursive: true });

async function openBarSettings(page: Page, state: PreviewState = "expanded", locale: "en" | "ko" = "en") {
        await open(page, state, locale);
        await page.getByRole("button", { name: locale === "ko" ? "BAR 설정" : "BAR Settings" }).first().click();
        await expect(page.getByTestId("bar-page")).toBeVisible();
}

const saveBar = (page: Page) => page.getByRole("region", { name: /^(Unsaved changes|저장하지 않은 변경)$/ });

test("a size change shows the save bar, saves through one confirmation, and returns focus", async ({ page }) => {
        await page.setViewportSize({ width: 1180, height: 760 });
        await openBarSettings(page);
        await expect(page.getByRole("heading", { level: 1 })).toHaveText("BAR Settings");
        await expect(page.getByRole("switch", { name: "Resizable BAR expansion" })).toHaveAttribute("aria-checked", "true");
        const gpu = page.locator(".nv-gpu");
        await expect(gpu.locator(".nv-supporting")).toHaveText("Slot 01:00.0");
        await expect(gpu.locator(".nv-label")).toHaveText(["Now", "After restart"]);
        await expect(gpu.locator(".nv-size")).toHaveText("8 GiB");
        const size = chosen(page, "RTX 2080 SUPER size");
        await expect(size).toHaveText("Automatic (8 GiB)");
        await expect(saveBar(page)).toHaveCount(0);
        expect(await noHorizontalOverflow(page)).toBe(true);
        await page.screenshot({ path: `${evidence}/en-bar-settings-1180.png` });

        await choose(page, "RTX 2080 SUPER size", "4 GiB");
        await expect(choice(page, "RTX 2080 SUPER size")).toBeFocused();
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("RTX 2080 SUPER 8 GiB → 4 GiB");
        const save = saveBar(page).getByRole("button", { name: "Save", exact: true });
        await expect(save).toBeEnabled();
        await page.screenshot({ path: `${evidence}/en-bar-settings-changed-1180.png` });

        await save.click();
        const dialog = page.getByRole("dialog", { name: "Save BAR settings" });
        await expect(dialog).toContainText("The settings are saved and read back. They apply after a restart.");
        await expect(dialog.getByRole("button", { name: "Close" })).toBeFocused();
        await page.keyboard.press("Escape");
        await expect(dialog).toHaveCount(0);
        await expect(save).toBeFocused();

        await save.click();
        await page.getByRole("dialog").getByRole("button", { name: "Save", exact: true }).click();
        await expect(page.getByText("BAR Settings saved", { exact: true })).toBeVisible();
        await expect(saveBar(page)).toHaveCount(0);
        await expect(size).toHaveText("4 GiB");
        await expect(page.getByText(/UEFI variable/)).toHaveCount(0);
        await button(page, "Back to home").click();
        await expect(page.getByRole("heading", { name: "Resizable BAR is on" })).toBeVisible();
});

test("revert restores the saved settings and turning expansion back on restores the sizes", async ({ page }) => {
        await openBarSettings(page);
        const size = chosen(page, "RTX 2080 SUPER size");
        await choose(page, "RTX 2080 SUPER size", "No expansion");
        await expect(saveBar(page)).toContainText("RTX 2080 SUPER 8 GiB → No expansion");
        await saveBar(page).getByRole("button", { name: "Revert" }).click();
        await expect(saveBar(page)).toHaveCount(0);
        await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
        await expect(size).toHaveText("Automatic (8 GiB)");

        const expansion = page.getByRole("switch", { name: "Resizable BAR expansion" });
        await expansion.click();
        await expect(expansion).toHaveAttribute("aria-checked", "false");
        // Sizes only matter while expansion is on.
        await expect(page.getByRole("heading", { name: "Size for each GPU" })).toHaveCount(0);
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("Expansion off");
        await expansion.click();
        await expect(saveBar(page)).toHaveCount(0);
        await expect(size).toHaveText("Automatic (8 GiB)");
});

test("a second GPU change adds a localized count beside the first change", async ({ page }) => {
        await openBarSettings(page, "mixed");
        await choose(page, "RTX 2080 SUPER size", "4 GiB");
        const summary = saveBar(page).locator(".nv-savebar-text");
        await expect(summary).toHaveText("RTX 2080 SUPER 8 GiB → 4 GiB");
        await expect(summary.locator(".nv-tag")).toHaveCount(0);
        await choose(page, "Quadro RTX 4000 size", "2 GiB");
        await expect(summary).toContainText("RTX 2080 SUPER 8 GiB → 4 GiB");
        await expect(summary.locator(".nv-tag")).toHaveText("and 1 more");
        await chooseLanguage(page, "한국어");
        await expect(summary.locator(".nv-tag")).toHaveText("외 1개");
});

test("turning expansion off is confirmed as turning it off", async ({ page }) => {
        await openBarSettings(page);
        await page.getByRole("switch", { name: "Resizable BAR expansion" }).click();
        await saveBar(page).getByRole("button", { name: "Save", exact: true }).click();
        const dialog = page.getByRole("dialog", { name: "Turn off Resizable BAR expansion" });
        await expect(dialog).toContainText("Expansion turns off after a restart.");
        await dialog.getByRole("button", { name: "Turn off" }).click();
        await expect(page.getByText("BAR Settings saved", { exact: true })).toBeVisible();
        await expect(page.getByRole("switch", { name: "Resizable BAR expansion" })).toHaveAttribute("aria-checked", "false");
});

test("advanced settings keep every firmware option, each described by its on state", async ({ page }) => {
        await page.setViewportSize({ width: 1180, height: 760 });
        await openBarSettings(page);
        const advanced = page.getByTestId("advanced-settings").locator("summary");
        await expect(advanced.locator(".nv-summary-text > span")).toHaveText([
                "Advanced options",
                "Motherboard-side BAR size, BIOS change detection, sleep resume",
        ]);
        await advanced.click();
        await expect(page.getByRole("switch", { name: "Expand GPUs the app lists to their recommended size" })).toHaveAttribute("aria-checked", "true");
        const unlisted = page.getByRole("switch", { name: "Also expand unlisted RTX 20 and GTX 16 GPUs to 2 GiB" });
        await expect(unlisted).toHaveAttribute("aria-checked", "false");
        await unlisted.click();
        await expect(chosen(page, "RTX 2080 SUPER size")).toHaveText("Automatic (8 GiB)");
        await expect(page.getByRole("switch", { name: "Turn off expansion if BIOS settings change" })).toHaveAttribute("aria-checked", "true");
        await expect(page.getByRole("switch", { name: "Allow sizes not listed by the GPU" })).toHaveAttribute("aria-checked", "false");
        const sleep = page.getByRole("switch", { name: "Reapply settings after sleep (S3)" });
        await expect(sleep).toHaveAttribute("aria-checked", "true");
        await sleep.click();
        await expect(page.getByText("Check that graphics work after waking from sleep (S3).")).toBeVisible();
        await choose(page, "Motherboard-side BAR size", "1 GiB");
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("Advanced settings");
        expect(await noHorizontalOverflow(page)).toBe(true);
        await page.screenshot({ path: `${evidence}/en-bar-settings-advanced-1180.png` });
});

test("mixed apertures lead to BAR settings and stay usable at the minimum window in Korean", async ({ page }) => {
        await page.setViewportSize({ width: 900, height: 620 });
        await open(page, "mixed", "ko");
        await expect(page.getByRole("heading", { name: "일부 GPU만 확장되어 있습니다" })).toBeVisible();
        await button(page, "BAR 설정 열기").click();
        await expect(page.getByTestId("bar-page")).toBeVisible();
        await expect(choice(page, "Quadro RTX 4000 다시 시작 후 크기")).toBeVisible();
        await choose(page, "Quadro RTX 4000 다시 시작 후 크기", "4 GiB");
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("Quadro RTX 4000 8 GiB → 4 GiB");
        expect(await noHorizontalOverflow(page)).toBe(true);
        await page.screenshot({ path: `${evidence}/ko-bar-settings-mixed-900x620.png` });
        await saveBar(page).getByRole("button", { name: "저장", exact: true }).click();
        const dialog = page.getByRole("dialog", { name: "BAR 설정 저장" });
        await expect(dialog).toContainText("저장한 뒤 다시 읽어 확인합니다. 다시 시작하면 적용됩니다.");
        await dialog.getByRole("button", { name: "저장", exact: true }).click();
        await expect(page.getByText("BAR 설정 저장됨", { exact: true })).toBeVisible();
        expect(await missingMessages(page)).toEqual([]);
});

test("expanded Turing evidence without UEFI read access asks to reopen as administrator instead of inventing a draft", async ({ page }) => {
        await openBarSettings(page, "expanded-no-access");
        await expect(page.getByRole("heading", { name: "Load the saved settings" })).toBeVisible();
        await expect(page.getByTestId("bar-page").getByRole("button", { name: "Reopen as administrator" })).toBeVisible();
        await expect(page.getByRole("switch")).toHaveCount(0);
        await expect(saveBar(page)).toHaveCount(0);
});

test("the settings file section saves and loads; a loaded file becomes a reviewable draft", async ({ page }) => {
        await openBarSettings(page);
        const file = page.getByTestId("settings-file");
        await expect(file).not.toHaveAttribute("open");
        await expect(file.locator("summary .nv-summary-text > span")).toHaveText(["Settings file", "Save to a file or load from one"]);
        await file.locator("summary").click();
        await expect(file).toHaveAttribute("open", "");
        await file.getByRole("button", { name: "Save to file" }).click();
        await expect(page.getByText("Settings saved to file", { exact: true })).toBeVisible();
        await file.getByRole("button", { name: "Load from file" }).click();
        await expect(page.getByText("Settings loaded from file", { exact: true })).toBeVisible();
        await page.getByTestId("advanced-settings").locator("summary").click();
        await expect(chosen(page, "Motherboard-side BAR size")).toHaveText("1 GiB");
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("Advanced settings");
        await chooseLanguage(page, "한국어");
        await expect(file).toContainText("설정 파일");
        await expect(chosen(page, "메인보드 쪽 BAR 크기")).toHaveText("1 GiB");
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("고급 설정");
        expect(await missingMessages(page)).toEqual([]);
});

test("expansion turned off after a BIOS change explains what to do next", async ({ page }) => {
        await open(page, "driver-cleared");
        await expect(page.getByRole("heading", { name: "NvStrapsReBar is running, but expansion is off" })).toBeVisible();
        await expect(page.getByText(/Changing BIOS settings or resetting CMOS turns expansion off/)).toBeVisible();
        await button(page, "Open BAR settings").click();
        await expect(page.getByText("NvStrapsReBar turned expansion off after a BIOS setup change or CMOS reset. Check your BIOS settings, then turn expansion back on and save.")).toBeVisible();
});

test("a stale configuration is a typed failure without false success", async ({ page }) => {
        await page.addInitScript(() => sessionStorage.setItem("nvstraps-preview-bar-settings-error", "stale_configuration"));
        await openBarSettings(page);
        await choose(page, "RTX 2080 SUPER size", "4 GiB");
        await saveBar(page).getByRole("button", { name: "Save", exact: true }).click();
        await page.getByRole("dialog").getByRole("button", { name: "Save", exact: true }).click();
        await expect(page.getByRole("alert")).toContainText("The saved BAR configuration changed. Refresh the system before applying this draft.");
        await expect(page.getByText("BAR Settings saved", { exact: true })).toHaveCount(0);
        await expect(saveBar(page)).toBeVisible();
});

test("the size choice works from the keyboard as a select does (#91)", async ({ page }) => {
        await openBarSettings(page);
        const control = choice(page, "RTX 2080 SUPER size");
        const list = page.getByRole("listbox");
        const active = list.locator("li.active");
        await control.focus();
        await page.keyboard.press("ArrowDown");
        await expect(list).toBeVisible();
        await expect(control).toHaveAttribute("aria-expanded", "true");
        await expect(list.getByRole("option", { selected: true })).toHaveText("Automatic (8 GiB)");
        await expect(active).toHaveText("Automatic (8 GiB)");
        // The list opens downwards with the control's edges, and no option breaks over two lines.
        const listBox = (await list.boundingBox())!;
        const controlBox = (await control.boundingBox())!;
        expect(listBox.y).toBeGreaterThanOrEqual(controlBox.y + controlBox.height);
        expect(Math.abs(listBox.x - controlBox.x)).toBeLessThan(1);
        expect(Math.abs(listBox.width - controlBox.width)).toBeLessThan(1);
        expect((await active.boundingBox())!.height).toBeLessThan(40);
        expect(await active.locator("span").evaluate((label) => label.scrollWidth <= label.clientWidth)).toBe(true);
        await page.keyboard.press("End");
        await expect(active).toHaveText("No expansion");
        await expect(control).toHaveAttribute("aria-activedescendant", (await active.getAttribute("id"))!);
        await page.keyboard.press("Escape");
        await expect(list).toHaveCount(0);
        await expect(control).toBeFocused();
        await expect(chosen(page, "RTX 2080 SUPER size")).toHaveText("Automatic (8 GiB)");
        await expect(saveBar(page)).toHaveCount(0);

        // Typing opens the list at the first match; Enter takes it.
        await page.keyboard.press("4");
        await expect(active).toHaveText("4 GiB");
        await page.keyboard.press("Enter");
        await expect(list).toHaveCount(0);
        await expect(control).toBeFocused();
        await expect(chosen(page, "RTX 2080 SUPER size")).toHaveText("4 GiB");
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("RTX 2080 SUPER 8 GiB → 4 GiB");

        // A click outside closes the list without choosing.
        await control.click();
        await expect(list).toBeVisible();
        await page.getByRole("heading", { level: 1 }).click();
        await expect(list).toHaveCount(0);
        await expect(chosen(page, "RTX 2080 SUPER size")).toHaveText("4 GiB");
});

test("Space opens a closed size list without choosing, and on an open list chooses once (#91)", async ({ page }) => {
        await openBarSettings(page);
        const control = choice(page, "RTX 2080 SUPER size");
        const list = page.getByRole("listbox");
        const active = list.locator("li.active");
        await control.focus();
        await page.keyboard.press("Space");
        await expect(list).toBeVisible();
        await expect(active).toHaveText("Automatic (8 GiB)");
        await expect(chosen(page, "RTX 2080 SUPER size")).toHaveText("Automatic (8 GiB)");
        await expect(saveBar(page)).toHaveCount(0);
        await page.keyboard.press("ArrowDown");
        await expect(active).toHaveText("64 MiB");
        await page.keyboard.press("Space");
        await expect(list).toHaveCount(0);
        await expect(chosen(page, "RTX 2080 SUPER size")).toHaveText("64 MiB");
        // The keyup of that Space must not open the list again.
        await page.waitForTimeout(300);
        await expect(list).toHaveCount(0);
        await expect(control).toBeFocused();
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("RTX 2080 SUPER 8 GiB → 64 MiB");
});

test("a pointer resting on an option at the list's edge leaves the list where it is (#89)", async ({ page }) => {
        await openBarSettings(page);
        await page.getByTestId("advanced-settings").locator("summary").click();
        await choice(page, "Motherboard-side BAR size").click();
        const list = page.getByRole("listbox");
        await expect(list).toBeVisible();
        const scrollTop = () => list.evaluate((element) => element.scrollTop);
        const before = await scrollTop();
        // The first option that the list's lower edge cuts through.
        const edge = await list.evaluate((element) => {
                const bottom = element.getBoundingClientRect().bottom;
                const item = [...element.children].find((child) => child.getBoundingClientRect().bottom > bottom)!;
                const box = item.getBoundingClientRect();
                return { x: box.left + box.width / 2, y: bottom - 4, label: item.textContent };
        });
        await page.mouse.move(edge.x, edge.y - 40);
        await page.mouse.move(edge.x, edge.y, { steps: 4 });
        await expect(list.locator("li.active")).toHaveText(edge.label!);
        await page.waitForTimeout(300);
        expect(await scrollTop()).toBe(before);
        // Keys still bring the active option into view.
        await page.keyboard.press("End");
        await expect.poll(scrollTop).toBeGreaterThan(before);
        expect(await list.evaluate((element) => {
                const item = element.querySelector("li.active")!.getBoundingClientRect();
                const box = element.getBoundingClientRect();
                return item.top >= box.top && item.bottom <= box.bottom;
        })).toBe(true);
});

test("the list opens upwards only when fewer than five rows fit below the control (#89)", async ({ page }) => {
        await page.setViewportSize({ width: 900, height: 620 });
        await openBarSettings(page);
        await page.getByTestId("advanced-settings").locator("summary").click();
        const control = choice(page, "Motherboard-side BAR size");
        // Scroll the page so the control sits near the window's lower edge.
        await control.evaluate((element) => element.scrollIntoView({ block: "end" }));
        const at = (await control.boundingBox())!;
        expect(620 - (at.y + at.height)).toBeLessThan(5 * 36 + 12 + 12);
        await control.click();
        const box = (await page.getByRole("listbox").boundingBox())!;
        expect(box.y + box.height).toBeLessThanOrEqual(at.y);
        expect(box.y).toBeGreaterThanOrEqual(0);
});

test("focused text fields and drop-down controls show it on their own border (#89)", async ({ page }) => {
        await openBarSettings(page);
        const accent = "rgb(138, 185, 248)";
        const control = choice(page, "RTX 2080 SUPER size");
        await page.getByRole("switch", { name: "Resizable BAR expansion" }).focus();
        await page.keyboard.press("Tab");
        const info = button(page, "About BAR size");
        await expect(info).toBeFocused();
        await expect(page.getByRole("tooltip")).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(page.getByRole("tooltip", { includeHidden: true })).toBeHidden();
        await expect(info).toBeFocused();
        await page.keyboard.press("Tab");
        await expect(control).toBeFocused();
        await expect(control).toHaveCSS("outline-style", "none");
        await expect(control).toHaveCSS("border-top-color", accent);
        await expect(control).toHaveCSS("box-shadow", `${accent} 0px 0px 0px 1px inset`);
});

test("the 35-option list fits the smallest window and never covers its control (#91)", async ({ page }) => {
        await page.setViewportSize({ width: 900, height: 620 });
        await openBarSettings(page);
        await page.getByTestId("advanced-settings").locator("summary").click();
        const control = choice(page, "Motherboard-side BAR size");
        await control.scrollIntoViewIfNeeded();
        await control.click();
        const list = page.getByRole("listbox");
        await expect(list).toBeVisible();
        const box = (await list.boundingBox())!;
        const at = (await control.boundingBox())!;
        expect(box.y).toBeGreaterThanOrEqual(0);
        expect(box.y + box.height).toBeLessThanOrEqual(620);
        expect(box.height).toBeLessThanOrEqual(320);
        expect(Math.abs(box.width - at.width)).toBeLessThan(1);
        expect(box.y >= at.y + at.height || box.y + box.height <= at.y).toBe(true);
        await expect(list.getByRole("option", { selected: true })).toBeInViewport();
        expect(await noHorizontalOverflow(page)).toBe(true);
        await page.screenshot({ path: `${evidence}/en-bar-settings-size-list-900.png` });
        await list.getByRole("option", { name: "1 GiB", exact: true }).click();
        await expect(chosen(page, "Motherboard-side BAR size")).toHaveText("1 GiB");
        await expect(saveBar(page).locator(".nv-savebar-text")).toHaveText("Advanced settings");
});
