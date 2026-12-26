import { start } from "./asd4op.js";

const preset = new URLSearchParams(location.search).get("preset") ?? undefined;
const synth = await start(document.getElementById("synth"), { preset });
synth?.focus();
// For the checks.
window.asd4op = synth;
