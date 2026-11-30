// The Moogle in Mochi's place, in every window that draws a character. Fetched
// from Mission Control at run time (no art ships with Coucou); without it,
// Mochi is drawn.

import { BotEngine } from "./engine";
import { loadCompanion } from "./sprite";

export async function wearCompanion(): Promise<void> {
  BotEngine.companion = (await loadCompanion()) ?? BotEngine.companion;
}
