import { readdirSync } from "node:fs";

// The factory presets in the order of the arrow on the screen.
export const PRESET_NAMES = readdirSync(new URL("../../../presets", import.meta.url))
  .filter((name) => name.endsWith(".4op"))
  .map((name) => name.slice(0, -4))
  .sort((a, b) => (a.toLowerCase() < b.toLowerCase() ? -1 : 1));
