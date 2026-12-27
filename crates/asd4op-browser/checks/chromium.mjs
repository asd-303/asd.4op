// Runs a page in a chromium without a window or a sound device, with a profile of its own.

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// `phone` is a screen for fingers without a mouse.
export async function openPage(address, { width = 1280, height = 900, scale = 1, onLoad = "", phone = false, waits = true } = {}) {
  const profile = mkdtempSync(join(tmpdir(), "asd4op-chromium-"));
  // Without a display there seems to be no mouse either. The numbers are chromium's own: 1 for none of a
  // kind, 2 for one that can hover or is coarse, and 4 for one that is fine.
  const [hover, pointer] = phone ? [1, 2] : [2, 4];
  const pointers = `primaryHoverType=${hover},availableHoverTypes=${hover},` +
    `primaryPointerType=${pointer},availablePointerTypes=${pointer}`;
  const flags = [
    "--headless=new", "--no-first-run", "--disable-gpu", "--disable-audio-output", "--mute-audio",
    "--remote-debugging-port=0", `--user-data-dir=${profile}`, `--force-device-scale-factor=${scale}`,
    `--window-size=${width},${height}`, `--blink-settings=${pointers}`, "about:blank",
  ];
  const env = { ...process.env };
  delete env.DISPLAY;
  delete env.WAYLAND_DISPLAY;
  const browser = spawn(process.env.CHROMIUM ?? "chromium", flags, { env, stdio: ["ignore", "ignore", "pipe"] });
  const debug = await new Promise((found, failed) => {
    let said = "";
    browser.stderr.on("data", (data) => {
      said += data;
      const line = said.match(/DevTools listening on (ws:\S+)/);
      if (line) found(line[1]);
    });
    browser.on("exit", () => failed(new Error(said)));
  });
  const { host } = new URL(debug);
  const targets = await (await fetch(`http://${host}/json`)).json();
  const socket = new WebSocket(targets.find(({ type }) => type === "page").webSocketDebuggerUrl);
  await new Promise((open) => (socket.onopen = open));

  const waiting = new Map();
  const log = [];
  let last = 0;
  socket.onmessage = ({ data }) => {
    const { id, method, params, result, error } = JSON.parse(data);
    if (id) {
      const { done, failed } = waiting.get(id);
      waiting.delete(id);
      if (error) failed(new Error(error.message));
      else done(result);
    } else if (method === "Runtime.exceptionThrown") {
      log.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    } else if (method === "Runtime.consoleAPICalled") {
      log.push(params.args.map(({ value, description }) => value ?? description).join(" "));
    } else if (method === "Log.entryAdded") {
      log.push(params.entry.text);
    }
  };
  const send = (method, params = {}) =>
    new Promise((done, failed) => {
      last += 1;
      waiting.set(last, { done, failed });
      socket.send(JSON.stringify({ id: last, method, params }));
    });

  const evaluate = async (expression) => {
    const parameters = { expression, awaitPromise: true, returnByValue: true };
    const { result, exceptionDetails } = await send("Runtime.evaluate", parameters);
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description);
    return result.value;
  };
  const mouse = (type, x, y, more = {}) =>
    send("Input.dispatchMouseEvent", { type, x, y, ...more });
  // Buttons are counted as a page does it: 0 is the left one, 1 the middle one and 2 the right one.
  let held = 0;
  const button = (type, x, y, which) => {
    const [name, bit] = [["left", 1], ["middle", 4], ["right", 2]][which];
    held = type === "mousePressed" ? held | bit : held & ~bit;
    return mouse(type, x, y, { button: name, buttons: held, clickCount: 1 });
  };
  const key = (type, code, key = "") =>
    send("Input.dispatchKeyEvent", { type, code, key, ...(key.length === 1 ? { text: key } : {}) });

  const fingers = new Map();
  // `what` is Start, Move, End or Cancel, the last for all of them.
  const finger = (what, id, x, y) => {
    if (what === "End") fingers.delete(id);
    else if (what === "Cancel") fingers.clear();
    else fingers.set(id, { id, x, y });
    // Chromium only lets all of them go at once.
    if (what === "End" && fingers.size) return undefined;
    return send("Input.dispatchTouchEvent", { type: `touch${what}`, touchPoints: [...fingers.values()] });
  };

  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");
  if (onLoad) await send("Page.addScriptToEvaluateOnNewDocument", { source: onLoad });
  const resize = (width, height, deviceScaleFactor) =>
    send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor, mobile: phone });
  await resize(width, height, scale);
  if (phone) {
    await send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  }
  await send("Page.navigate", { url: address });
  for (let n = 0; waits && n < 200 && !(await evaluate("Boolean(window.asd4op)").catch(() => false)); n += 1) {
    await new Promise((later) => setTimeout(later, 50));
  }
  return {
    log,
    evaluate,
    resize,
    send,
    finger,
    // As a phone's keyboard does it, without keys.
    write: (text) => send("Input.insertText", { text }),
    mouse,
    key,
    press: (x, y, which = 0) => button("mousePressed", x, y, which),
    release: (x, y, which = 0) => button("mouseReleased", x, y, which),
    // Everything that nothing holds any more is gone after it. Only this browser can be asked for that.
    async collectGarbage() {
      for (let n = 0; n < 4; n += 1) {
        await send("HeapProfiler.collectGarbage");
        await new Promise((later) => setTimeout(later, 300));
      }
    },
    async screenshot() {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      return Buffer.from(data, "base64");
    },
    async close() {
      const gone = new Promise((exit) => browser.on("exit", exit));
      await send("Browser.close").catch(() => {});
      await gone;
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    },
  };
}
