// Reading aloud alone, against a test server without a model (the main suite's global setup needs one):
//   npx playwright test -c e2e/voice.config.ts
// with RP_E2E_URL / RP_E2E_TOKEN of that server. RP_VOICE_SHOTS=<folder> writes pictures to look at.

import { defineConfig } from "@playwright/test";
import base from "../playwright.config";

export default defineConfig({ ...base, testDir: ".", testMatch: /voice\.spec\.ts$/, globalSetup: undefined, timeout: 40_000 });
