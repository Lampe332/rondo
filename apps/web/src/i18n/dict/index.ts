// Every dictionary, one file per area and language (`<area>.<lang>.ts`). German is the source of
// the keys; a key starts with its area's name, so two areas never share one.

import type { LangId } from "../lang";
import type { Partly } from "../types";
import { builderDe } from "./builder.de";
import { builderEn } from "./builder.en";
import { builderEs } from "./builder.es";
import { builderRu } from "./builder.ru";
import { cardsDe } from "./cards.de";
import { cardsEn } from "./cards.en";
import { cardsEs } from "./cards.es";
import { cardsRu } from "./cards.ru";
import { chatDe } from "./chat.de";
import { chatEn } from "./chat.en";
import { chatEs } from "./chat.es";
import { chatRu } from "./chat.ru";
import { commandsDe } from "./commands.de";
import { commandsEn } from "./commands.en";
import { commandsEs } from "./commands.es";
import { commandsRu } from "./commands.ru";
import { loreDe } from "./lore.de";
import { loreEn } from "./lore.en";
import { loreEs } from "./lore.es";
import { loreRu } from "./lore.ru";
import { memoryDe } from "./memory.de";
import { memoryEn } from "./memory.en";
import { memoryEs } from "./memory.es";
import { memoryRu } from "./memory.ru";
import { groupDe } from "./group.de";
import { groupEn } from "./group.en";
import { groupEs } from "./group.es";
import { groupRu } from "./group.ru";
import { modelsDe } from "./models.de";
import { modelsEn } from "./models.en";
import { modelsEs } from "./models.es";
import { modelsRu } from "./models.ru";
import { shellDe } from "./shell.de";
import { shellEn } from "./shell.en";
import { shellEs } from "./shell.es";
import { shellRu } from "./shell.ru";
import { statsDe } from "./stats.de";
import { statsEn } from "./stats.en";
import { statsEs } from "./stats.es";
import { statsRu } from "./stats.ru";
import { systemDe } from "./system.de";
import { systemEn } from "./system.en";
import { systemEs } from "./system.es";
import { systemRu } from "./system.ru";
import { tutorialDe } from "./tutorial.de";
import { tutorialEn } from "./tutorial.en";
import { tutorialEs } from "./tutorial.es";
import { tutorialRu } from "./tutorial.ru";
import { voiceDe } from "./voice.de";
import { voiceEn } from "./voice.en";
import { voiceEs } from "./voice.es";
import { voiceRu } from "./voice.ru";

export const de = { ...shellDe, ...commandsDe, ...chatDe, ...cardsDe, ...memoryDe, ...modelsDe, ...systemDe, ...builderDe, ...tutorialDe, ...loreDe, ...statsDe, ...groupDe, ...voiceDe };

export type Key = keyof typeof de;

export const others: Record<Exclude<LangId, "de">, Partly<typeof de>> = {
  en: { ...shellEn, ...commandsEn, ...chatEn, ...cardsEn, ...memoryEn, ...modelsEn, ...systemEn, ...builderEn, ...tutorialEn, ...loreEn, ...statsEn, ...groupEn, ...voiceEn },
  es: { ...shellEs, ...commandsEs, ...chatEs, ...cardsEs, ...memoryEs, ...modelsEs, ...systemEs, ...builderEs, ...tutorialEs, ...loreEs, ...statsEs, ...groupEs, ...voiceEs },
  ru: { ...shellRu, ...commandsRu, ...chatRu, ...cardsRu, ...memoryRu, ...modelsRu, ...systemRu, ...builderRu, ...tutorialRu, ...loreRu, ...statsRu, ...groupRu, ...voiceRu },
};
