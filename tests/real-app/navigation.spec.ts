import { expect } from "@playwright/test";
import { button, heading, test } from "./harness";

const identity = {
  boardManufacturer: "Micro-Star International Co., Ltd.",
  boardProduct: "MAG Z390 TOMAHAWK (MS-7B18)",
  boardVersion: "1.0",
  biosVendor: "American Megatrends Inc.",
  biosVersion: "1.A0",
  biosReleaseDate: "05/14/2021",
};

// Page changes go into the webview's history (src/guided/page-history.ts). WebView2 takes the
// mouse's side buttons as history steps itself; this presses them through the DevTools protocol,
// which feeds the same input path as the mouse (issue #89).
test("the mouse's back and forward buttons move one page each in WebView2", async ({ app }) => {
  await app.initialize(identity);
  await app.launch();
  const page = app.page;
  const cdp = await page.context().newCDPSession(page);
  const press = async (side: "back" | "forward") => {
    for (const type of ["mousePressed", "mouseReleased"] as const) {
      await cdp.send("Input.dispatchMouseEvent", {
        type, x: 300, y: 300, button: side, buttons: type === "mousePressed" ? (side === "back" ? 8 : 16) : 0, clickCount: 1,
      });
    }
  };
  await expect(heading(page, "You can turn on Resizable BAR")).toBeVisible();
  await button(page, "Get started").click();
  await expect(heading(page, "Choose the motherboard BIOS file")).toBeVisible();
  await press("back");
  await expect(heading(page, "You can turn on Resizable BAR")).toBeVisible();
  await press("forward");
  await expect(heading(page, "Choose the motherboard BIOS file")).toBeVisible();
  await press("back");
  await expect(heading(page, "You can turn on Resizable BAR")).toBeVisible();
});
