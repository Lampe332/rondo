// The page says it when something did not work, and offers nothing on a phone that only works on the PC:
// a refused export never opens the save dialog, a look that was not saved stays visible with a retry,
// backup limits and model downloads carry a note on the phone, a failed "Nur unzensierte" turns back,
// and the filter column does not jump over the page as a dialog when the window gets narrow.
// Needs no model: the refusals come from page.route. RP_E2E_SHOTS (a folder) keeps the phone's pictures.

import { mkdirSync } from "node:fs";
import { join } from "node:path";
import type { Page, Route } from "@playwright/test";
import { api, charId, deleteChat, fixture, library, newChat, token } from "./api";
import { expect, isPhone, openLook, test } from "./fixtures";
import { recordSavePicker, saves } from "./save-picker";

const MARA = "Mara Voss";
const chats: number[] = [];

test.beforeAll(async () => {
  if (!(await library()).characters.some((c) => c.name === MARA)) await api("POST", "/characters/import", fixture("mara_voss.json"));
});

test.afterAll(async () => {
  for (const id of chats) await deleteChat(id);
});

const shotsDir = process.env.RP_E2E_SHOTS;
async function shot(page: Page, name: string) {
  if (!shotsDir || !isPhone(page)) return;
  mkdirSync(shotsDir, { recursive: true });
  await page.screenshot({ path: join(shotsDir, `${name}.png`) });
}

const refuse = (route: Route) => route.fulfill({ status: 500, contentType: "application/json", body: JSON.stringify({ error: { code: "internal", message: "disk full" } }) });

/** Opens a page as the Android app does: everything that is only for the PC is locked there. */
async function openInApp(page: Page, hash: string) {
  await page.goto(`/?token=${token}&shell=android#${hash}`);
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
}

test("Export: eine abgelehnte Anfrage öffnet keinen Speichern-Dialog und nennt den Fehler", async ({ page, open }) => {
  await recordSavePicker(page);
  await page.route(/\/api\/characters\/[^/]+\/export/, refuse);
  await open(`/char/${await charId(MARA)}/settings`);
  await page.getByRole("button", { name: "Exportieren …" }).click();
  const dialog = page.getByRole("dialog", { name: "Figur exportieren" });
  await dialog.getByRole("button", { name: "Exportieren", exact: true }).click();
  await expect(dialog.getByRole("alert")).toBeVisible();
  expect(await saves(page)).toHaveLength(0);
  await shot(page, "export");

  // The next try works and writes the whole file.
  await page.unroute(/\/api\/characters\/[^/]+\/export/);
  await dialog.getByRole("button", { name: "Exportieren", exact: true }).click();
  await expect(dialog).toHaveCount(0);
  const [s] = await saves(page);
  expect(s.closed).toBe(true);
  expect(Buffer.from(s.base64, "base64").length).toBeGreaterThan(100);
});

test("Aussehen: ein Speicherfehler bleibt stehen, „Erneut versuchen“ speichert", async ({ page, open }) => {
  const id = await newChat(await charId(MARA));
  chats.push(id);
  await open(`/chat/${id}`);
  await openLook(page);
  const panel = page.getByRole("dialog", { name: "Zu diesem Chat" });
  await expect(panel).toBeVisible();
  let refused = 0;
  await page.route(/\/api\/chats\/[^/]+\/look/, (route) => {
    if (route.request().method() === "GET") return route.continue();
    refused++;
    return refuse(route);
  });
  await panel.getByRole("slider", { name: "Schriftgröße" }).fill("23");
  const alert = panel.getByRole("alert");
  await expect(alert).toContainText("Das Aussehen ist nicht gespeichert");
  expect(refused).toBeGreaterThan(0);
  await alert.scrollIntoViewIfNeeded();
  await shot(page, "aussehen");

  await page.unroute(/\/api\/chats\/[^/]+\/look/);
  await alert.getByRole("button", { name: "Erneut versuchen" }).click();
  await expect(alert).toHaveCount(0);
  await expect.poll(async () => (await api<{ look: { size?: number } | null }>("GET", `/chats/${id}/look`)).look?.size).toBe(23);
});

test("Sicherungen: Speichergrenze und Aufräumen sind am Handy gesperrt und erklärt", async ({ page, open }) => {
  await open("/settings/backups");
  await expect(page.getByRole("radio").first()).toBeAttached();
  await openInApp(page, "/settings/backups");
  const note = page.getByText("Speichergrenze und Aufräumen").first();
  await expect(note).toBeVisible();
  await expect(page.locator(".set-panel").getByRole("radio")).toHaveCount(0);
  await note.scrollIntoViewIfNeeded();
  await shot(page, "sicherungen");
});

test("Modelle: Herunterladen und laufende Downloads sind am Handy gesperrt und erklärt", async ({ page, open }) => {
  const paused = { id: "d1", repo: "test/Modell-GGUF", name: "Modell-Q4_K_M", state: "paused", done: 1e9, total: 4e9, speed: 0, error: null, created: 1, folder: "C:\\Modelle", files: [] };
  await page.route(/\/api\/models\/downloads$/, (route) => route.fulfill({ json: { downloads: [paused], folder: "C:\\Modelle" } }));
  const go = page.getByRole("button", { name: /^(Fortsetzen|Abbrechen)/ });
  const get = page.locator("button", { hasText: /^\s*Herunterladen\s*$/ });
  await open("/settings/suggestions");
  await expect(go.first()).toBeVisible();
  await expect(get.first()).toBeAttached();
  await openInApp(page, "/settings/suggestions");
  await expect(page.getByText("Pausieren, fortsetzen und abbrechen geht nur am PC.")).toBeVisible();
  await expect(page.getByText("Herunterladen geht nur am PC").first()).toBeAttached();
  await expect(go).toHaveCount(0);
  await expect(get).toHaveCount(0);
  await page.getByText("Pausieren, fortsetzen und abbrechen geht nur am PC.").scrollIntoViewIfNeeded();
  await shot(page, "downloads");
  await page.getByText("Herunterladen geht nur am PC").first().scrollIntoViewIfNeeded();
  await shot(page, "herunterladen");
});

test("„Nur unzensierte“: gelingt das Umschalten nicht, steht der Schalter wieder zurück", async ({ page, open }) => {
  await open("/settings/suggestions");
  const box = page.locator('[data-spot="best-uncensored"] input');
  await expect(box).not.toBeChecked();
  await page.route(/\/api\/models\/catalog\?uncensored=1/, refuse);
  await page.locator('[data-spot="best-uncensored"]').click();
  const alert = page.getByRole("alert").first();
  await expect(alert).toBeVisible();
  await expect(box).not.toBeChecked();
  await alert.scrollIntoViewIfNeeded();
  await shot(page, "unzensiert");
  await page.unroute(/\/api\/models\/catalog\?uncensored=1/);
  await alert.getByRole("button", { name: "Erneut versuchen" }).click();
  await expect(box).toBeChecked();
  await expect(alert).toHaveCount(0);
});

test("Filterspalte: beim Verkleinern springt sie nicht als Dialog über die Seite", async ({ page, open }) => {
  test.skip(isPhone(page), "starts wide");
  await open("/settings/suggestions");
  const toggle = page.locator(".sug-toggle");
  if ((await toggle.getAttribute("aria-expanded")) !== "true") await toggle.click();
  await expect(page.locator(".sug-side")).toBeVisible();
  await page.setViewportSize({ width: 375, height: 812 });
  await expect(page.locator(".sug-side")).toHaveCount(0);
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("dialog[open], [role=dialog]")).toHaveCount(0);
  // Asked for, it still opens.
  await toggle.click();
  await expect(page.locator("dialog[open], [role=dialog]").first()).toBeVisible();
});
