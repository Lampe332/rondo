// The voice of one figure, or the one for everyone (`characterId` null): voice, pace, pitch, who
// reads the narration, and a sample to hear it.

import { useEffect, useId } from "react";
import { numberFormat, t } from "../i18n";
import { onOtherDevice } from "../phone/shell";
import { Icon } from "../ui";
import { readAloud, reading, stopReading, useReading } from "./player";
import { PITCH, RATE, useVoiceSettings, type Teller } from "./store";
import { groups, isOnline, suggested, useVoices, voiceName, voiceOf } from "./voices";
import "./voice.css";

/** The entry that leaves the choice to the level above. */
const INHERIT = "";

export function VoiceFields({ characterId, name }: { characterId: number | null; name?: string }) {
  const id = useId();
  const { state, list } = useVoices();
  const { own, all, set, reset } = useVoiceSettings(characterId);
  const playing = useReading().id === "sample";
  // Leaving the fields ends the sample.
  useEffect(
    () => () => {
      if (reading().id === "sample") stopReading();
    },
    [],
  );

  if (state === "loading") return <p className="help">{t("voice.loading")}</p>;
  if (state === "unsupported") return <p className="help">{t("voice.unsupported")}</p>;
  if (state === "none") {
    return (
      <div className="vo-none">
        <b>{t("voice.none")}</b>
        <p className="help">{onOtherDevice ? t("voice.none.phone") : t("voice.none.windows")}</p>
      </div>
    );
  }

  const main = voiceOf(all.voice, list);
  const teller = voiceOf(all.tellVoice, list, main);
  const auto = suggested(list);
  const tellAuto = suggested(list, main);
  const label = (v: SpeechSynthesisVoice) => (isOnline(v) ? t("voice.online", { name: voiceName(v) }) : voiceName(v));
  const automatic = (v: SpeechSynthesisVoice | null) => (v ? t("voice.auto", { name: voiceName(v) }) : t("voice.auto.none"));
  const options = groups(list).map((g) => (
    <optgroup key={g.code} label={g.name}>
      {g.voices.map((v) => (
        <option key={v.voiceURI} value={v.voiceURI}>
          {label(v)}
        </option>
      ))}
    </optgroup>
  ));
  const has = (uri: string | undefined) => uri !== undefined && list.some((v) => v.voiceURI === uri);
  const factor = (n: number) => `${numberFormat({ minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(n)}×`;

  const range = (key: "rate" | "pitch", title: string, spec: { min: number; max: number; step: number }) => (
    <div className="cv-field">
      <div className="cv-field-head">
        <label htmlFor={`${id}-${key}`}>{title}</label>
        <output htmlFor={`${id}-${key}`} className="num">
          {factor(all[key])}
        </output>
      </div>
      <input
        id={`${id}-${key}`}
        className="cv-range"
        type="range"
        min={spec.min}
        max={spec.max}
        step={spec.step}
        value={all[key]}
        aria-valuetext={factor(all[key])}
        onChange={(e) => set({ [key]: Number(e.target.value) })}
      />
    </div>
  );

  const tellers: [Teller, string][] = [
    ["same", t("voice.teller.same")],
    ["other", t("voice.teller.other")],
    ["off", t("voice.teller.off")],
  ];
  const online = (main && isOnline(main)) || (all.teller === "other" && teller && isOnline(teller));
  const sample = name ? t("voice.sample.name", { name }) : t("voice.sample");

  return (
    <div className="vo-fields">
      <div className="cv-field">
        <div className="cv-field-head">
          <label htmlFor={`${id}-voice`}>{t("voice.voice")}</label>
        </div>
        <select
          id={`${id}-voice`}
          className="input"
          data-spot-focus={characterId === null ? true : undefined}
          value={has(own.voice) ? own.voice : INHERIT}
          onChange={(e) => set({ voice: e.target.value || undefined })}
        >
          <option value={INHERIT}>{characterId === null ? automatic(auto) : main && !has(own.voice) ? t("voice.inherit", { name: voiceName(main) }) : t("voice.inherit.plain")}</option>
          {options}
        </select>
      </div>
      {range("rate", t("voice.rate"), RATE)}
      {range("pitch", t("voice.pitch"), PITCH)}
      <div className="cv-field">
        <div className="cv-field-head">
          <span id={`${id}-teller`}>{t("voice.teller")}</span>
        </div>
        <div className="seg cv-seg vo-seg" role="group" aria-labelledby={`${id}-teller`}>
          {tellers.map(([value, text]) => (
            <button key={value} type="button" aria-pressed={all.teller === value} onClick={() => set({ teller: value })}>
              {text}
            </button>
          ))}
        </div>
        <p className="help">{all.teller === "off" ? t("voice.teller.off.help") : t("voice.teller.help")}</p>
      </div>
      {all.teller === "other" && (
        <div className="cv-field">
          <div className="cv-field-head">
            <label htmlFor={`${id}-tell`}>{t("voice.tellVoice")}</label>
          </div>
          <select
            id={`${id}-tell`}
            className="input"
            value={has(all.tellVoice) ? all.tellVoice : INHERIT}
            onChange={(e) => set({ tellVoice: e.target.value })}
          >
            <option value={INHERIT}>{automatic(tellAuto)}</option>
            {options}
          </select>
          {teller === main && <p className="help">{t("voice.tellVoice.same")}</p>}
        </div>
      )}
      {online && <p className="help vo-online">{t("voice.online.help")}</p>}
      <div className="btn-row">
        <button type="button" className="btn sm" disabled={!main} onClick={() => (playing ? stopReading() : readAloud("sample", sample, characterId))}>
          <Icon name={playing ? "stop" : "speaker"} small />
          {playing ? t("voice.sample.stop") : t("voice.sample.play")}
        </button>
        {Object.keys(own).length > 0 && (
          <button type="button" className="btn sm ghost" onClick={reset}>
            {characterId === null ? t("voice.reset") : t("voice.reset.figure")}
          </button>
        )}
      </div>
    </div>
  );
}
