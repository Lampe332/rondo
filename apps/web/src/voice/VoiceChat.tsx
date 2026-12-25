// Reading aloud in a chat: the buttons at an answer, the small bar while something is read, the
// tab "Vorlesen" of the chat's panel and the reading of new answers while they are written.

import { useEffect, useRef, useState } from "react";
import type { Msg } from "../api";
import { authorId } from "../group/data";
import { t } from "../i18n";
import { Icon } from "../ui";
import "./mark";
import { beginLive, feedLive, pauseReading, readAloud, reading, resumeReading, stopReading, useReading } from "./player";
import { resumeAt } from "./speech";
import { setAuto, showVoicePanel, useAuto } from "./store";
import { VoiceFields } from "./VoiceFields";
import "./voice.css";

/** Read, pause, go on, stop: the last actions of an answer. */
export function SpeakButtons({ m, characterId }: { m: Msg; characterId: number }) {
  const r = useReading();
  const status = r.id === m.id ? r.status : "idle";
  if (!m.content.trim()) return null;
  const what = status === "playing" ? t("voice.pause") : status === "paused" ? t("voice.resume") : t("voice.read");
  return (
    <>
      <button
        type="button"
        className={`icon-btn${status === "idle" ? "" : " vo-on"}`}
        title={what}
        aria-label={what}
        onClick={() => (status === "playing" ? pauseReading() : status === "paused" ? resumeReading() : readAloud(m.id, m.content, characterId))}
      >
        <Icon name={status === "playing" ? "pause" : status === "paused" ? "play" : "speaker"} small />
      </button>
      {status !== "idle" && (
        <button type="button" className="icon-btn vo-stop" title={t("voice.stop")} aria-label={t("voice.stop")} onClick={stopReading}>
          <Icon name="stop" small />
        </button>
      )}
    </>
  );
}

/** While a message is read: pause and stop within reach wherever the chat is scrolled to. */
export function ReadingBar() {
  const r = useReading();
  if (typeof r.id !== "number") return null;
  if (r.problem) {
    return (
      <div className="vo-bar" role="alert">
        <span>{r.problem === "none" ? t("voice.problem.none") : t("voice.problem.failed")}</span>
        <button
          type="button"
          className="btn sm ghost"
          onClick={() => {
            stopReading();
            showVoicePanel();
          }}
        >
          {t("voice.problem.open")}
        </button>
        <button type="button" className="icon-btn" aria-label={t("voice.close")} title={t("voice.close")} onClick={stopReading}>
          <Icon name="close" small />
        </button>
      </div>
    );
  }
  const paused = r.status === "paused";
  return (
    <div className="vo-bar" role="group" aria-label={t("voice.bar")}>
      <span>{paused ? t("voice.bar.paused") : t("voice.bar.reading")}</span>
      <button type="button" className="icon-btn" aria-label={paused ? t("voice.resume") : t("voice.pause")} title={paused ? t("voice.resume") : t("voice.pause")} onClick={paused ? resumeReading : pauseReading}>
        <Icon name={paused ? "play" : "pause"} small />
      </button>
      <button type="button" className="icon-btn" aria-label={t("voice.stop")} title={t("voice.stop")} onClick={stopReading}>
        <Icon name="stop" small />
      </button>
    </div>
  );
}

type Shown = { chatId: number; character: { id: number; name: string }; messages: Msg[]; generating: number | null };

/** Reads new answers while they are written, and ends reading when its message changes or goes. */
function useReadAlong(chat: Shown) {
  const { chatId, messages, generating } = chat;
  const auto = useAuto(chatId);
  const main = chat.character.id;
  const before = useRef<{ chatId: number; generating: number | null; last: Msg | undefined; auto: boolean } | null>(null);

  useEffect(() => {
    const last = messages.at(-1);
    const was = before.current?.chatId === chatId ? before.current : null;
    before.current = { chatId, generating, last, auto };
    // The first look at a chat starts nothing, even while the model writes in it.
    if (!was) return;
    const now = reading();
    const started = generating !== null && was.generating !== generating;
    const m = messages.find((x) => x.id === (started ? generating : now.id));

    if (last && last.role === "user" && last.id !== was.last?.id) stopReading();
    if (started) {
      stopReading();
      if (auto && m) {
        // "Weiter schreiben" goes on behind the text that was there.
        const old = was.last?.id === m.id ? was.last.content.trimStart() : "";
        beginLive(m.id, old && m.content.trimStart().startsWith(old) ? resumeAt(old) : 0, authorId(m, main));
      }
    } else if (generating !== null && auto && !was.auto) {
      // Switched on while an answer is written: from the next sentence on.
      const now = messages.find((x) => x.id === generating);
      beginLive(generating, now?.content.trimStart().length ?? 0, now ? authorId(now, main) : main);
    } else if (was.auto && !auto && generating !== null && now.id === generating) {
      stopReading();
    }

    const at = reading();
    if (typeof at.id !== "number" || at.status === "idle") return;
    const read = messages.find((x) => x.id === at.id);
    if (!read) return stopReading();
    if (at.id !== generating) {
      // The end of an answer may cut a few words off it; any other change ends reading.
      const text = read.content.trimStart();
      const cut = was.generating === at.id && at.text.startsWith(text.trimEnd());
      if (!cut && !text.startsWith(at.text.trimEnd())) return stopReading();
    }
    feedLive(at.id, read.content, at.id !== generating);
  }, [chatId, messages, generating, auto, main]);

  useEffect(() => stopReading, [chatId]);
}

/** Reading aloud for the chat on screen, whether its panel is open or not. */
export function VoiceChat({ chat }: { chat: Shown }) {
  useReadAlong(chat);

  // Escape ends reading, unless a window, a menu or an edit needs it first.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || reading().id === null) return;
      if (!document.querySelector('[role="menu"], [role="dialog"], [role="listbox"], .msg-edit')) stopReading();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  return null;
}

/** The tab "Vorlesen": reading new answers aloud, and the voice of each figure of this chat. */
export function VoicePanel({ chatId, figures }: { chatId: number; figures: { id: number; name: string }[] }) {
  const auto = useAuto(chatId);
  const [picked, setPicked] = useState<number | null>(null);
  const who = figures.find((f) => f.id === picked) ?? figures[0];
  return (
    <div className="cv-tab vo-panel">
        <section className="cv-sec">
          <label className="switch-row">
            <span className="sw-text">
              <b>{t("voice.autoRead")}</b>
              <span>{t("voice.autoRead.help")}</span>
            </span>
            <input type="checkbox" role="switch" className="switch" checked={auto} onChange={(e) => setAuto(chatId, e.target.checked)} />
          </label>
        </section>
        <section className="cv-sec">
          <h3>{t("voice.of", { name: who.name })}</h3>
          {figures.length > 1 && (
            <div className="vo-who" role="group" aria-label={t("voice.who")}>
              {figures.map((f) => (
                <button key={f.id} type="button" aria-pressed={f.id === who.id} onClick={() => setPicked(f.id)}>
                  {f.name}
                </button>
              ))}
            </div>
          )}
          <VoiceFields key={who.id} characterId={who.id} name={who.name} />
        </section>
        <p className="help">
          {t("voice.device")}{" "}
          <a className="link" href="#/settings/chat">
            {t("voice.toDefault")}
          </a>
        </p>
    </div>
  );
}
