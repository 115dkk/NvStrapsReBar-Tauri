import { expect, test, type Page } from "@playwright/test";
import { button, choose, open } from "./support";

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const saveBar = (page: Page) => page.getByRole("region", { name: "Unsaved changes" });
const shown = (page: Page) => page.locator(".nv-root[data-page]");

test("back and forward move between pages, as the mouse's side buttons do (#89)", async ({ page }) => {
        await open(page, "expanded");
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        await page.getByRole("button", { name: "BAR Settings" }).first().click();
        await expect(heading(page)).toHaveText("BAR Settings");
        await page.goBack();
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        await page.goForward();
        await expect(heading(page)).toHaveText("BAR Settings");

        // A page opened from the menu comes after the current one; back returns to it.
        await page.getByRole("button", { name: "Menu" }).click();
        await page.getByRole("menuitem", { name: "Home" }).click();
        await page.getByRole("button", { name: "When you change the BIOS or hardware" }).click();
        await expect(heading(page)).toHaveText("What to do when you change the BIOS or hardware");
        await page.goBack();
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        await page.goBack();
        await expect(heading(page)).toHaveText("BAR Settings");
});

test("going to the page already shown adds no history step", async ({ page }) => {
        await open(page, "expanded");
        await page.getByRole("button", { name: "BAR Settings" }).first().click();
        await button(page, "Back to home").click();
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        // Home has no active link to itself. The external page is still in its own menu.
        const openExternal = async () => {
                await button(page, "Menu").click();
                await page.getByRole("menuitem", { name: "Without changing the BIOS" }).click();
                await expect(page.getByTestId("external-page")).toBeVisible();
        };
        await openExternal();
        await openExternal();
        await page.goBack();
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        await page.goBack();
        await expect(heading(page)).toHaveText("BAR Settings");
});

// The first page is the one the system state picks. A new preparation or a started install change
// that pick, and back must still return to the page the user left.
test("back from a new preparation returns home", async ({ page }) => {
        await open(page, "expanded");
        await page.getByRole("button", { name: "Menu" }).click();
        await page.getByRole("menuitem", { name: "Prepare another BIOS file" }).click();
        await expect(shown(page)).toHaveAttribute("data-page", "install");
        await page.goBack();
        await expect(shown(page)).toHaveAttribute("data-page", "home");
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        await page.goForward();
        await expect(shown(page)).toHaveAttribute("data-page", "install");
});

test("back from an install that has started returns home", async ({ page }) => {
        await open(page, "not-observed");
        await button(page, "Get started").click();
        await button(page, "Choose file").click();
        await expect(page.getByRole("heading", { name: "Check the install and recovery methods" })).toBeVisible();
        await button(page, "Confirm and make the file").click();
        await expect(page.getByRole("heading", { name: "Save to USB" })).toBeVisible();
        await page.goBack();
        await expect(shown(page)).toHaveAttribute("data-page", "home");
});

test("while a save confirmation is open, back keeps the page", async ({ page }) => {
        await open(page, "expanded");
        await page.getByRole("button", { name: "BAR Settings" }).first().click();
        await choose(page, "RTX 2080 SUPER size", "4 GiB");
        await saveBar(page).getByRole("button", { name: "Save", exact: true }).click();
        const dialog = page.getByRole("dialog");
        await expect(dialog).toBeVisible();
        await page.goBack();
        await expect(heading(page)).toHaveText("BAR Settings");
        await expect(dialog).toBeVisible();
        await dialog.getByRole("button", { name: "Close" }).click();
        await expect(dialog).toHaveCount(0);
        await page.goBack();
        await expect(heading(page)).toHaveText("Resizable BAR is on");
});

// Chromium, the engine of WebView2, takes the mouse's side buttons as history steps itself. On
// Linux wry turns them into `history.back()` and `history.forward()` (synthetic_mouse_events.rs).
test("each press of the mouse's back or forward button moves one page", async ({ page }) => {
        const cdp = await page.context().newCDPSession(page);
        const press = async (button: "back" | "forward") => {
                const pressed = button === "back" ? 8 : 16;
                await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", x: 400, y: 400, button, buttons: pressed, clickCount: 1 });
                await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: 400, y: 400, button, buttons: 0, clickCount: 1 });
        };
        await open(page, "expanded");
        await page.getByRole("button", { name: "BAR Settings" }).first().click();
        await button(page, "Back to home").click();
        await page.getByRole("button", { name: "When you change the BIOS or hardware" }).click();
        await expect(heading(page)).toHaveText("What to do when you change the BIOS or hardware");
        await press("back");
        await expect(heading(page)).toHaveText("Resizable BAR is on");
        await press("back");
        await expect(heading(page)).toHaveText("BAR Settings");
        await press("forward");
        await expect(heading(page)).toHaveText("Resizable BAR is on");
});
