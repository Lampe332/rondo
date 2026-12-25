// The statistics page (dictionary `stats`) in English, Spanish and Russian holds no German, on a
// desktop and a phone. Names of characters, stories and models stay as they are.

import { leftoverTests, type Screen } from "./leftovers";

const screens: Screen[] = (["desktop", "phone"] as const).map((form) => ({
  name: "Statistik",
  form,
  hash: "/stats",
  region: async (page) => {
    const region = page.locator(".st-page");
    await region.locator(".st-body, .st-never").first().waitFor();
    return region;
  },
  skip: [".st-who b", ".st-longest b", ".st-face"],
}));
leftoverTests("stats", screens);
