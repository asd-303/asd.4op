// Runs a page in a chromium without a window or a sound device, with a profile of its own.

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export async function openPage(address, { width = 1280, height = 900, scale = 1, onLoad = "" } = {}) {
  const profile = mkdtempSync(join(tmpdir(), "asd4op-chromium-"));
  const flags = [
    "--headless=new", "--no-first-run", "--disable-gpu", "--disable-audio-output", "--mute-audio",
    "--remote-debugging-port=0", `--user-data-dir=${profile}`, `--force-device-scale-factor=${scale}`,
    `--window-size=${width},${height}`, "about:blank",
  ];
  const env = { ...process.env };
  delete env.DISPLAY;
  delete env.WAYLAND_DISPLAY;
  const browser = spawn("/usr/bin/chromium", flags, { env, stdio: ["ignore", "ignore", "pipe"] });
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
  const left = { button: "left", clickCount: 1 };
  const key = (type, code, key = "") =>
    send("Input.dispatchKeyEvent", { type, code, key, ...(key.length === 1 ? { text: key } : {}) });

  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");
  if (onLoad) await send("Page.addScriptToEvaluateOnNewDocument", { source: onLoad });
  await send("Page.navigate", { url: address });
  for (let n = 0; n < 200 && !(await evaluate("Boolean(window.asd4op)").catch(() => false)); n += 1) {
    await new Promise((later) => setTimeout(later, 50));
  }
  return {
    log,
    evaluate,
    resize: (width, height, deviceScaleFactor) =>
      send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor, mobile: false }),
    mouse,
    key,
    press: (x, y) => mouse("mousePressed", x, y, left),
    release: (x, y) => mouse("mouseReleased", x, y, left),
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
