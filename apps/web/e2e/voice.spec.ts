// Reading aloud. The browser's speech is replaced before the page loads: nothing is ever heard, and
// a sentence lasts until the test ends it. Answers of the model come as socket events of the test.

import type { Page } from "@playwright/test";
import { api, deleteChat, fixture, library, newChat } from "./api";
import { expect, isPhone, test } from "./fixtures";

type Said = { text: string; voice: string; rate: number; pitch: number };
type FakeVoice = { name: string; lang: string; localService: boolean; default?: boolean };
type Fake = { said: Said[]; end: () => void; active: () => boolean };

const VOICES: FakeVoice[] = [
  { name: "Microsoft Zira - English (United States)", lang: "en-US", localService: true, default: true },
  { name: "Microsoft Seraphina Online (Natural) - German (Germany)", lang: "de-DE", localService: false },
  { name: "Microsoft Hedda - German (Germany)", lang: "de-DE", localService: true },
  { name: "Microsoft Stefan - German (Germany)", lang: "de-DE", localService: true },
];
const HEDDA = VOICES[2].name;
const STEFAN = VOICES[3].name;

/** The list comes late and with `voiceschanged`, as in Chromium. */
async function fakeSpeech(page: Page, voices = VOICES) {
  await page.addInitScript((list) => {
    const target = new EventTarget();
    const all = list.map((v) => ({ default: false, ...v, voiceURI: v.name }));
    let ready = false;
    window.setTimeout(() => {
      ready = true;
      target.dispatchEvent(new Event("voiceschanged"));
    }, 250);
    type U = { text: string; voice: { name: string } | null; rate: number; pitch: number; onend: ((e: Event) => void) | null; onerror: ((e: unknown) => void) | null };
    let queue: U[] = [];
    const said: unknown[] = [];
    const synth = Object.assign(target, {
      paused: false,
      onvoiceschanged: null,
      getVoices: () => (ready ? all : []),
      speak(u: U) {
        queue.push(u);
        said.push({ text: u.text, voice: u.voice?.name ?? "", rate: u.rate, pitch: u.pitch });
      },
      cancel() {
        const gone = queue;
        queue = [];
        window.setTimeout(() => gone.forEach((u) => u.onerror?.({ error: "interrupted" })), 0);
      },
      pause() {},
      resume() {},
    });
    Object.defineProperty(synth, "speaking", { get: () => queue.length > 0 });
    Object.defineProperty(synth, "pending", { get: () => queue.length > 1 });
    Object.defineProperty(window, "speechSynthesis", { value: synth, configurable: true });
    Object.defineProperty(window, "SpeechSynthesisUtterance", {
      configurable: true,
      value: class {
        voice = null;
        lang = "";
        rate = 1;
        pitch = 1;
        onend = null;
        onerror = null;
        constructor(public text: string) {}
      },
    });
    Object.defineProperty(window, "__speech", {
      value: { said, end: () => queue.shift()?.onend?.(new Event("end")), active: () => queue.length > 0 },
    });
  }, voices);
}

const speech = <T>(page: Page, fn: (s: Fake) => T) =>
  page.evaluate(`(${fn.toString()})(window.__speech)`) as Promise<T>;
const said = (page: Page) => speech(page, (s) => s.said);
const texts = async (page: Page) => (await said(page)).map((s) => s.text);
const silent = (page: Page) => expect.poll(() => speech(page, (s) => s.active())).toBe(false);
/** Ends the running sentence and waits for the next one, until nothing is left. */
async function hearAll(page: Page) {
  for (let i = 0; i < 40; i++) {
    if (!(await speech(page, (s) => s.active()))) return;
    await speech(page, (s) => s.end());
    await page.waitForTimeout(20);
  }
}
/** What the browser marks right now. */
const marked = (page: Page) =>
  page.evaluate(() => [...((CSS as unknown as { highlights: Map<string, Set<Range>> }).highlights.get("vo-now") ?? [])].map(String).join(""));

/** Stands in for the model: a ready engine, and events sent to the page. Nothing reaches the server's model. */
async function fakeModel(page: Page) {
  let send: (ev: object) => void = () => {};
  const sent: { type: string }[] = [];
  await page.route("**/api/engine", async (route) => {
    const res = await route.fetch();
    await route.fulfill({ response: res, json: { ...(await res.json()), status: "ready", note: null } });
  });
  await page.routeWebSocket(/\/ws\?/, (ws) => {
    const server = ws.connectToServer();
    ws.onMessage((m) => {
      const ev = JSON.parse(String(m)) as { type: string };
      if (ev.type === "open") return server.send(m);
      sent.push(ev);
    });
    send = (ev) => ws.send(JSON.stringify(ev));
  });
  return { send: (ev: object) => send(ev), sent };
}

const shot = async (page: Page, name: string) => {
  const dir = process.env.RP_VOICE_SHOTS;
  if (dir) await page.screenshot({ path: `${dir}/${name}-${test.info().project.name}.png` });
};

let mara = 0;
let imported = false;
let tour = "";
let chat = 0;

test.beforeAll(async () => {
  tour = (await api<{ step: string }>("GET", "/tutorial")).step;
  if (tour) await api("PUT", "/tutorial", { step: "done" });
  const find = async () => (await library()).characters.find((c) => c.name === "Mara Voss")?.id ?? 0;
  mara = await find();
  if (!mara) {
    await api("POST", "/characters/import", fixture("mara_voss.json"));
    mara = await find();
    imported = true;
  }
});
test.afterAll(async () => {
  if (imported) await api("DELETE", `/characters/${mara}`);
  imported = false;
  if (tour) await api("PUT", "/tutorial", { step: tour });
});
test.beforeEach(async () => {
  chat = await newChat(mara);
});
test.afterEach(async () => {
  await deleteChat(chat).catch(() => {});
});

const greeting = (page: Page) => page.locator("article[data-msg], [data-msg]").first();
const read = (page: Page) => greeting(page).getByRole("button", { name: "Vorlesen", exact: true });
const bar = (page: Page) => page.getByRole("group", { name: "Vorlesen", exact: true });
const openPanel = async (page: Page) => {
  // On a phone the button gives way to the text while the field has the focus.
  await page.locator(".box textarea").blur();
  await page.locator(isPhone(page) ? ".cv-panel-box" : ".cv-panel-btn").click();
  await page.locator("#cv-tab-voice").click();
  return page.getByRole("dialog", { name: "Zu diesem Chat" });
};

test("Sätze in Reihenfolge, ohne Zeichen, markiert, ohne Sprung", async ({ page, open }) => {
  await fakeSpeech(page);
  await open(`/chat/${chat}`);
  await expect(read(page)).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(400);
  const before = await greeting(page).boundingBox();
  await read(page).click();
  await expect.poll(async () => (await texts(page)).length).toBe(1);
  await expect.poll(() => marked(page)).toContain("Die Tür schlägt hinter dir zu");
  expect(await greeting(page).boundingBox()).toEqual(before);
  await shot(page, "reading");
  await hearAll(page);
  const all = await said(page);
  expect(all[0].text).toMatch(/^Die Tür schlägt .* Mauern\.$/);
  expect(all[1].text).toMatch(/^Setz dich ans Feuer, .+\.$/);
  expect(all[2].text).toBe("Du tropfst mir den ganzen Boden voll.");
  expect(all[3].text).toMatch(/^Mara stellt eine Blechtasse .* riecht\.$/);
  expect(all[4].text).toMatch(/^Und dann erzählst du mir, .* treibt\.$/);
  expect(all).toHaveLength(5);
  expect(all.map((s) => s.text).join("")).not.toMatch(/[*"„“`]/);
  // A German voice of this device, neither the English default nor the online one.
  expect(new Set(all.map((s) => s.voice))).toEqual(new Set([HEDDA]));
  await expect(bar(page)).toHaveCount(0);
  expect(await marked(page)).toBe("");
});

test("Pause, Weiter, Stopp und Escape", async ({ page, open }) => {
  await fakeSpeech(page);
  await open(`/chat/${chat}`);
  await read(page).click();
  await expect.poll(async () => (await texts(page)).length).toBe(1);
  await speech(page, (s) => s.end());
  await expect.poll(async () => (await texts(page)).length).toBe(2);
  await bar(page).getByRole("button", { name: "Pause" }).click();
  await silent(page);
  await expect(bar(page)).toContainText("Pausiert");
  await bar(page).getByRole("button", { name: "Weiterlesen" }).click();
  await expect.poll(async () => (await texts(page)).length).toBe(3);
  const list = await texts(page);
  expect(list[2]).toBe(list[1]);
  await bar(page).getByRole("button", { name: "Vorlesen beenden" }).click();
  await silent(page);
  await expect(bar(page)).toHaveCount(0);
  await page.waitForTimeout(300);
  expect(await texts(page)).toHaveLength(3);

  await read(page).click();
  await expect(bar(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(bar(page)).toHaveCount(0);
  await silent(page);
});

test("Eigene Stimme je Figur, Erzählung getrennt oder still, Probe", async ({ page, open }) => {
  await fakeSpeech(page);
  await open(`/chat/${chat}`);
  const panel = await openPanel(page);
  const voice = panel.getByLabel("Stimme", { exact: true });
  await expect(voice.locator("optgroup").first()).toHaveAttribute("label", /Deutsch/);
  await expect(voice.locator("option", { hasText: "Seraphina" })).toHaveText(/online/);
  await voice.selectOption(STEFAN);
  await panel.getByRole("button", { name: "Eigene Stimme" }).click();
  await panel.getByLabel("Tempo").fill("1.2");
  await expect(panel.getByLabel("Stimme der Erzählung")).toBeVisible();
  await shot(page, "panel");
  await panel.getByRole("button", { name: "Probe hören" }).click();
  await expect.poll(async () => (await said(page)).map((s) => s.voice)).toEqual([HEDDA]);
  await hearAll(page);
  expect((await said(page)).map((s) => s.voice)).toEqual([HEDDA, STEFAN, STEFAN]);
  await panel.getByRole("button", { name: "Schließen" }).click();

  const from = (await said(page)).length;
  await read(page).click();
  await expect.poll(async () => (await said(page)).length).toBe(from + 1);
  await hearAll(page);
  const split = (await said(page)).slice(from);
  expect(split.map((s) => s.voice)).toEqual([HEDDA, STEFAN, STEFAN, HEDDA, STEFAN]);
  expect(split.every((s) => s.rate === 1.2)).toBe(true);

  // Only the speech; the choice is kept over a reload.
  await (await openPanel(page)).getByRole("button", { name: "Nicht lesen" }).click();
  await page.reload();
  await expect(read(page)).toBeVisible();
  await read(page).click();
  await expect.poll(async () => (await said(page)).length).toBe(1);
  await hearAll(page);
  const speechOnly = await said(page);
  expect(speechOnly).toHaveLength(3);
  expect(speechOnly[0].text).toMatch(/^Setz dich/);
  expect(speechOnly.every((s) => s.voice === STEFAN)).toBe(true);
});

const ID = 990001;

test("Antworten automatisch vorlesen, während sie entstehen", async ({ page, open }) => {
  await fakeSpeech(page);
  const model = await fakeModel(page);
  await open(`/chat/${chat}`);
  const panel = await openPanel(page);
  await panel.getByRole("switch", { name: /automatisch vorlesen/ }).check();
  await panel.getByRole("button", { name: "Schließen" }).click();
  await page.waitForTimeout(300);
  expect(await texts(page)).toEqual([]); // nothing old is read

  const answer = '*Sie dreht sich um... langsam.* "Dr. Kern wartet am 3. März. Komm mit!" Dann geht sie. "Bist du bereit?"';
  model.send({ type: "assistant_start", chat_id: chat, id: ID });
  for (let i = 0; i < answer.length; i += 4) {
    model.send({ type: "token", chat_id: chat, id: ID, text: answer.slice(i, i + 4) });
    await page.waitForTimeout(15);
    // The first sentence is said long before the answer is complete.
    if (i === 60) {
      await expect.poll(() => texts(page)).toEqual(["Sie dreht sich um, langsam."]);
      await expect.poll(() => marked(page)).toContain("Sie dreht sich um");
    }
  }
  await shot(page, "live");
  await hearAll(page);
  model.send({ type: "done", chat_id: chat, id: ID, content: answer, removed: false, stopped: false, timings: null, error: null });
  await page.waitForTimeout(200);
  await hearAll(page);
  await silent(page);
  expect(await texts(page)).toEqual(["Sie dreht sich um, langsam.", "Dr. Kern wartet am 3. März.", "Komm mit!", "Dann geht sie.", "Bist du bereit?"]);
  await expect(bar(page)).toHaveCount(0);

  // The next answer is cut off by the page change; nothing follows.
  model.send({ type: "assistant_start", chat_id: chat, id: ID + 1 });
  model.send({ type: "token", chat_id: chat, id: ID + 1, text: "Der Wind dreht. Die Lampe flackert. Es" });
  await expect.poll(async () => (await texts(page)).at(-1)).toBe("Der Wind dreht.");
  await page.evaluate(() => (location.hash = "#/settings/chat"));
  await silent(page);
  await page.waitForTimeout(300);
  expect((await texts(page)).at(-1)).toBe("Der Wind dreht.");
});

test("Neue Nachricht und anderer Chat beenden das Vorlesen", async ({ page, open }) => {
  await fakeSpeech(page);
  const model = await fakeModel(page);
  const other = await newChat(mara);
  try {
    await open(`/chat/${chat}`);
    await read(page).click();
    await expect(bar(page)).toBeVisible();
    const input = page.locator(".box textarea");
    await input.fill("Danke für den Tee.");
    await input.press(isPhone(page) ? "Control+Enter" : "Enter");
    if (!model.sent.length) await page.locator(".box").getByRole("button", { name: /Senden/ }).click();
    await expect.poll(() => model.sent.length).toBeGreaterThan(0);
    await silent(page);
    await expect(bar(page)).toHaveCount(0);

    await read(page).click();
    await expect(bar(page)).toBeVisible();
    await page.evaluate((id) => (location.hash = `#/chat/${id}`), other);
    await silent(page);
    await expect(bar(page)).toHaveCount(0);
  } finally {
    await deleteChat(other);
  }
});

test("Nur Online-Stimmen: nichts geht von selbst ins Internet", async ({ page, open }) => {
  await fakeSpeech(page, [VOICES[1]]);
  await open(`/chat/${chat}`);
  await read(page).click();
  const alert = page.getByRole("alert").filter({ hasText: "Keine Stimme zum Vorlesen" });
  await expect(alert).toBeVisible();
  expect(await texts(page)).toEqual([]);
  await shot(page, "problem");
  await alert.getByRole("button", { name: "Stimme wählen" }).click();
  const panel = page.getByRole("dialog", { name: "Zu diesem Chat" });
  await expect(panel.getByRole("button", { name: "Probe hören" })).toBeDisabled();
  await panel.getByLabel("Stimme", { exact: true }).selectOption(VOICES[1].name);
  await expect(panel).toContainText("Dienst im Internet");
  await expect(panel.getByRole("button", { name: "Probe hören" })).toBeEnabled();
});

test("Ohne Stimmen steht da, wo es sie gibt", async ({ page, open }) => {
  await fakeSpeech(page, []);
  await open("/settings/chat");
  await expect(page.getByText("Auf diesem Gerät ist keine Stimme installiert")).toBeVisible({ timeout: 15_000 });
  await page.getByText("Auf diesem Gerät ist keine Stimme installiert").scrollIntoViewIfNeeded();
  await shot(page, "none");
});

test("Vorgabe in den Einstellungen, eigene Stimme auf der Seite der Figur", async ({ page, open }) => {
  await fakeSpeech(page);
  await open("/settings/chat");
  const all = page.locator('[data-spot="chat-voice"]');
  await all.getByLabel("Stimme", { exact: true }).selectOption(STEFAN);
  await all.scrollIntoViewIfNeeded();
  await shot(page, "settings");
  await open(`/char/${mara}/settings`);
  const figure = page.locator('[data-spot="char-voice"]');
  await expect(figure.getByLabel("Stimme", { exact: true })).toContainText("Wie für alle Figuren (");
  await figure.getByRole("button", { name: "Probe hören" }).click();
  await expect.poll(async () => (await said(page)).at(0)?.voice).toBe(STEFAN);
  await figure.scrollIntoViewIfNeeded();
  await shot(page, "character");
});
