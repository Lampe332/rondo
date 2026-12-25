// Nothing typed gets lost: a refused message, a cancelled delete, a picture that fails after its
// character or persona exists, words typed while a save runs. And after a lost connection the
// downloads are read again. Works without a model: the page is told that one is ready.

import type { Page, WebSocketRoute } from "@playwright/test";
import { api, deleteChat, fixture, library, newChat } from "./api";
import { expect, test } from "./fixtures";

const FIGURE = "Moos";
const MADE = "Tilda Reet";
const PERSONA = "Jonte Probe";

let figure = 0;
let chat = 0;

const clean = async () => {
  const lib = await library();
  for (const c of lib.characters.filter((c) => c.name === MADE)) await api("DELETE", `/characters/${c.id}`);
  for (const p of lib.personas.filter((p) => p.name.startsWith(PERSONA))) await api("DELETE", `/personas/${p.id}`);
};

test.beforeEach(async ({ page }) => {
  await clean();
  if (!(await library()).characters.some((c) => c.name === FIGURE)) await api("POST", "/characters/import", fixture("moos.json"));
  figure = (await library()).characters.find((c) => c.name === FIGURE)!.id;
  const ready = { ...(await api<object>("GET", "/engine")), status: "ready", note: null, problem: null, unloaded: false };
  await page.route("**/api/engine", (route) => route.fulfill({ json: ready }));
});
test.afterEach(async () => {
  // A chat whose answer is just being stopped refuses for a moment.
  if (chat) await expect(() => deleteChat(chat)).toPass({ timeout: 10_000 });
  chat = 0;
  await api("PUT", "/general", { confirm_delete: false });
  await clean();
});

/** The page's socket goes through here; `onSend` decides about each message the page sends. */
async function sockets(page: Page, onSend: (ws: WebSocketRoute, pass: () => void) => void) {
  const open: WebSocketRoute[] = [];
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer();
    open.push(ws);
    ws.onMessage((m) => {
      if (JSON.parse(String(m)).type === "send") onSend(ws, () => server.send(m));
      else server.send(m);
    });
  });
  return open;
}

const input = (page: Page) => page.getByRole("textbox", { name: `Nachricht an ${FIGURE}` });
const send = (page: Page) => page.getByRole("button", { name: "Senden", exact: true }).click();
/** A small real picture: the one inside the test card. */
const picture = { name: "bild.png", mimeType: "image/png", buffer: Buffer.from(fixture("ilse_brandt.png")) };

test("Eine abgelehnte Nachricht steht wieder im Feld, vor dem inzwischen Getippten", async ({ page, open }) => {
  chat = await newChat(figure);
  let refuse: (() => void) | null = null;
  let through = false;
  await sockets(page, (ws, pass) => {
    if (through) pass();
    else refuse = () => ws.send(JSON.stringify({ type: "notice", code: "busy" }));
  });
  await open(`/chat/${chat}`);
  await input(page).fill("Der Knopf gehört mir.");
  await send(page);
  await expect.poll(() => refuse !== null).toBe(true);
  await expect(input(page)).toHaveValue("");
  await input(page).fill("Und der Weg?");
  refuse!();
  await expect(input(page)).toHaveValue("Der Knopf gehört mir.\n\nUnd der Weg?");
  // It is the stored draft again, too.
  await page.reload();
  await expect(input(page)).toHaveValue("Der Knopf gehört mir.\n\nUnd der Weg?");
  // Accepted: the chat holds it, the field stays empty, also after a reload.
  through = true;
  await send(page);
  await expect(page.getByText("Und der Weg?")).toBeVisible();
  await expect(input(page)).toHaveValue("");
  await page.reload();
  await expect(page.getByText("Und der Weg?")).toBeVisible();
  await expect(input(page)).toHaveValue("");
  const stop = page.getByRole("button", { name: "Antwort stoppen" });
  if (await stop.isVisible()) await stop.click();
});

test("Stirbt die Verbindung beim Senden, kommt der Text zurück", async ({ page, open }) => {
  chat = await newChat(figure);
  await sockets(page, (ws) => void ws.close({ code: 1012 }));
  await open(`/chat/${chat}`);
  await input(page).fill("Hörst du mich?");
  await send(page);
  await expect(input(page)).toHaveValue("Hörst du mich?", { timeout: 15_000 });
});

test("Löschen abgebrochen: der Karten-Entwurf bleibt, auch nach dem Neuladen", async ({ page, open }) => {
  await api("PUT", "/general", { confirm_delete: true });
  await open(`/char/${figure}`);
  const text = page.getByRole("textbox", { name: /^Beschreibung/ });
  const typed = "Ein Waldgeist mit neuem Hut.";
  await text.fill(typed);
  await page.getByRole("button", { name: `„${FIGURE}“ löschen` }).click();
  await page.getByRole("button", { name: "Abbrechen" }).click();
  await expect(text).toHaveValue(typed);
  await expect(page.getByText("Ungespeicherte Änderungen").first()).toBeVisible();
  await page.reload();
  await expect(text).toHaveValue(typed);
  // Deleted at once and undone: the draft is back with the card.
  await api("PUT", "/general", { confirm_delete: false });
  await page.reload();
  await page.getByRole("button", { name: `„${FIGURE}“ löschen` }).click();
  await page.getByRole("button", { name: "Rückgängig" }).click();
  await page.evaluate((id) => (location.hash = `#/char/${id}`), figure);
  await expect(text).toHaveValue(typed);
});

test("Ersteller: scheitert das Bild, legt erneutes Speichern keine zweite Figur an", async ({ page, open }) => {
  let failed = 0;
  await page.route("**/api/characters/*/avatar", (route) => {
    if (route.request().method() !== "PUT" || failed > 0) return route.continue();
    failed += 1;
    return route.fulfill({ status: 500, json: { error: "storage" } });
  });
  await open("/chars/new");
  await page.locator(".cb-steps").getByRole("button", { name: "Bauen" }).click();
  await page.locator("#cb-name").fill(MADE);
  await page.locator(".cb-main").getByLabel(/^Beschreibung/).fill("Eine freundliche Reetdachdeckerin.");
  await page.locator('[data-spot="builder-picture"] input[type="file"]').setInputFiles(picture);
  const save = page.getByRole("button", { name: "Figur speichern" });
  await save.click();
  await expect(page.getByText(/Speichern hat nicht geklappt/)).toBeVisible();
  await save.click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`${MADE} ist in deiner Bibliothek`);
  const made = (await library()).characters.filter((c) => c.name === MADE);
  expect(made).toHaveLength(1);
  expect(made[0]).toMatchObject({ has_avatar: true });
});

test("Persona: scheitert das Bild, wird nur das Bild wiederholt", async ({ page, open }) => {
  let failed = 0;
  await page.route("**/api/personas/*/avatar", (route) => {
    if (route.request().method() !== "PUT" || failed > 0) return route.continue();
    failed += 1;
    return route.fulfill({ status: 500, json: { error: "storage" } });
  });
  await open("/personas/new");
  await page.getByRole("textbox", { name: /^Name/ }).fill(PERSONA);
  await page.locator('input[type="file"]').first().setInputFiles(picture);
  await page.getByRole("button", { name: "Anlegen" }).click();
  await expect(page).toHaveURL(/#\/personas\/\d+$/);
  await page.getByRole("button", { name: "Speichern", exact: true }).click();
  const made = async () => (await library()).personas.filter((p) => p.name === PERSONA);
  await expect.poll(made).toMatchObject([{ has_avatar: true }]);
});

test("Nach einer Trennung werden die Downloads neu geladen", async ({ page, open }) => {
  let state = "running";
  const file = { path: "probe.gguf", size: 100, finished: false };
  await page.route("**/api/models/downloads", (route) =>
    route.fulfill({
      json: { folder: "", downloads: [{ id: "1", repo: "probe/probe", name: "probe", state, done: 10, total: 100, speed: 0, error: null, created: 0, folder: "", files: [file] }] },
    }),
  );
  const open1 = await sockets(page, (_ws, pass) => pass());
  await open("/");
  await expect(page.locator(".dl-count:visible").first()).toHaveText("1");
  state = "done"; // finished while the connection was down: no event
  await open1.at(-1)!.close({ code: 1012 });
  await expect(page.locator(".dl-count")).toHaveCount(0, { timeout: 15_000 });
});

test("Während des Speicherns Getipptes bleibt als Entwurf", async ({ page, open }) => {
  let go = () => {};
  const held = new Promise<void>((resolve) => (go = resolve));
  let asked = false;
  await page.route(`**/api/characters/${figure}`, async (route) => {
    if (route.request().method() === "PUT") {
      asked = true;
      await held;
    }
    await route.continue();
  });
  await open(`/char/${figure}`);
  const text = page.getByRole("textbox", { name: /^Beschreibung/ });
  const first = `Ein Waldgeist am Grenzpfad (${Date.now()}).`;
  await text.fill(first);
  await page.getByRole("button", { name: "Speichern", exact: true }).click();
  await expect.poll(() => asked).toBe(true);
  await text.fill(`${first} Er sammelt Knöpfe.`);
  go();
  await expect.poll(async () => (await api<{ card: { description: string } }>("GET", `/characters/${figure}`)).card.description).toBe(first);
  await expect(page.getByRole("button", { name: "Speichern", exact: true })).toBeEnabled();
  await expect(text).toHaveValue(`${first} Er sammelt Knöpfe.`);
});
