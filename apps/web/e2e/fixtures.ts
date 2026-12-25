// Shared test fixture: every test runs in its project's theme and opens pages with the token.

import { test as base, expect, type Locator, type Page } from "@playwright/test";
import { setTheme, token } from "./api";

export type Options = { theme: string };

export const test = base.extend<Options & { open: (hash: string) => Promise<void> }>({
  theme: ["graphit", { option: true }],
  open: async ({ page, theme }, use) => {
    await setTheme(theme);
    await use(async (hash: string) => {
      // On a phone a window that just closed still takes its step out of the history (phone/back.ts);
      // a page opened in that moment would be cut off.
      await page
        .waitForFunction(() => {
          const open = document.querySelectorAll('[role="menu"], dialog[open]:not(.ph-sheet, .tu), .cc.open, .cv-panel, .find-bar').length;
          return (history.state?.phStep ?? 0) <= open;
        }, null, { timeout: 2_000 })
        .catch(() => {});
      await page.goto(`/?token=${token}#${hash.replace(/^#/, "")}`);
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
    });
  },
});

export { expect };

export const isPhone = (page: Page) => (page.viewportSize()?.width ?? 0) < 768;

/** The model-state pill: in the sidebar on a desktop, in the top bar on a phone. */
export const modelStatus = (page: Page) =>
  isPhone(page) ? page.locator("header.top").getByRole("status") : page.getByRole("complementary").getByRole("status");

/**
 * Screenshot comparison of the visible screen. Everything that changes from run to run is masked:
 * clock times, counters and the model's measurements (they depend on the CPU and earlier runs),
 * including the benchmark's table and recommendations.
 */
export async function snap(page: Page, name: string, extra: Locator[] = []) {
  await page.evaluate(() => document.fonts.ready);
  await expect(page).toHaveScreenshot(`${name}.png`, {
    mask: [
      page.getByText(/\d{1,2}:\d{2}/),
      page.locator("dd, .tile-big, .cache-meter, .toast"),
      // The benchmark's measurements (and whether one of them is set) differ from run to run.
      page.locator(".bm-note, .bm-picks, .bm-table-wrap"),
      page.getByText(/Tokens\/s/),
      ...extra,
    ],
  });
}

/** Opens the chat's panel on its tab "Aussehen". On a phone its button sits in the message field while nothing is typed there. */
export async function openLook(page: Page) {
  if (isPhone(page)) await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.locator(".cv-panel-btn:visible, .cv-panel-box:visible").first().click();
  await page.locator("#cv-tab-look").click();
}

/** Runs one of the actions behind "Mehr" at a message. */
export async function messageAction(message: Locator, name: string) {
  await message.getByRole("button", { name: "Mehr zu dieser Nachricht" }).click();
  await message.page().getByRole("menuitem", { name }).click();
}
