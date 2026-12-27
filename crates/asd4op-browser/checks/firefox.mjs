// `chromium.mjs` for firefox, over WebDriver BiDi.

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// A value as the protocol writes it. Something that is in it twice has no value the second time.
function plain({ type, value }) {
  if (value === undefined) return undefined;
  if (type === "array") return value.map(plain);
  if (type === "object") return Object.fromEntries(value.map(([name, inner]) => [name, plain(inner)]));
  if (type === "number") return Number(value);
  return value;
}

const NAMED = {
  Enter: "\uE007", Escape: "\uE00C", Tab: "\uE004", Backspace: "\uE003", ArrowUp: "\uE013", ArrowDown: "\uE015",
};

export async function openPage(address, { width = 1280, height = 900, scale = 1, onLoad = "", phone = false, waits = true } = {}) {
  const profile = mkdtempSync(join(tmpdir(), "asd4op-firefox-"));
  // No display, and a sound device that throws everything away. It takes sound as fast as it comes, so
  // time goes faster for the engine than for the page.
  // Mozilla's own builds only know PulseAudio. FIREFOX_SOUND=pulse is for a machine where that has no
  // device but such a one.
  const usesPulse = process.env.FIREFOX_SOUND === "pulse";
  const settings = { "media.volume_scale": "0.0", ...(usesPulse ? {} : { "media.cubeb.backend": "alsa" }) };
  // A touch screen, and no mouse.
  const touch = { "dom.w3c_touch_events.enabled": 1, "ui.primaryPointerCapabilities": 1, "ui.allPointerCapabilities": 1 };
  const lines = Object.entries({ ...settings, ...(phone ? touch : {}) })
    .map(([name, value]) => `user_pref("${name}", ${JSON.stringify(value)});\n`);
  writeFileSync(join(profile, "user.js"), lines.join(""));
  const devices = join(profile, "devices.conf");
  writeFileSync(devices, "pcm.!default { type null }\n");
  const env = {
    ...process.env,
    ALSA_CONFIG_PATH: devices,
    ...(usesPulse ? {} : { PULSE_SERVER: "/nonexistent" }),
    PIPEWIRE_REMOTE: "/nonexistent",
  };
  delete env.DISPLAY;
  delete env.WAYLAND_DISPLAY;
  const flags = ["--headless", "--no-remote", "--profile", profile, "--remote-debugging-port", "0"];
  const browser = spawn(process.env.FIREFOX ?? "firefox", flags, { env, stdio: ["ignore", "ignore", "pipe"] });
  const debug = await new Promise((found, failed) => {
    let said = "";
    browser.stderr.on("data", (data) => {
      said += data;
      const line = said.match(/WebDriver BiDi listening on (ws:\S+)/);
      if (line) found(line[1]);
    });
    browser.on("exit", () => failed(new Error(said)));
  });
  const socket = new WebSocket(`${debug}/session`);
  await new Promise((open) => (socket.onopen = open));

  const waiting = new Map();
  const log = [];
  let last = 0;
  socket.onmessage = ({ data }) => {
    const { id, type, method, params, result, message } = JSON.parse(data);
    if (method === "log.entryAdded") log.push(params.text);
    if (!waiting.has(id)) return;
    const { done, failed } = waiting.get(id);
    waiting.delete(id);
    if (type === "error") failed(new Error(message));
    else done(result);
  };
  const send = (method, params = {}) =>
    new Promise((done, failed) => {
      last += 1;
      waiting.set(last, { done, failed });
      socket.send(JSON.stringify({ id: last, method, params }));
    });

  await send("session.new", { capabilities: {} });
  await send("session.subscribe", { events: ["log.entryAdded"] });
  const { contexts } = await send("browsingContext.getTree");
  const [{ context }] = contexts;
  const evaluate = async (expression) => {
    const answer = await send("script.evaluate", { expression, target: { context }, awaitPromise: true });
    if (answer.type === "exception") throw new Error(answer.exceptionDetails.text);
    return plain(answer.result);
  };
  const resize = (width, height, devicePixelRatio) =>
    send("browsingContext.setViewport", { context, viewport: { width, height }, devicePixelRatio });
  const act = (id, type, actions) =>
    send("input.performActions", { context, actions: [{ id, type, actions }] });

  // The page it starts with is one of its own, which it does not let others resize.
  await send("browsingContext.navigate", { context, url: "about:blank", wait: "complete" });
  await resize(width, height, scale);
  if (onLoad) await send("script.addPreloadScript", { functionDeclaration: `() => {${onLoad}}` });
  await send("browsingContext.navigate", { context, url: address, wait: "complete" });
  for (let n = 0; waits && n < 200 && !(await evaluate("Boolean(window.asd4op)")); n += 1) {
    await new Promise((later) => setTimeout(later, 50));
  }
  const move = (x, y) =>
    act("mouse", "pointer", [{ type: "pointerMove", x: Math.round(x), y: Math.round(y) }]);
  return {
    log,
    evaluate,
    resize,
    async mouse(type, x, y, { deltaX = 0, deltaY = 0 } = {}) {
      if (type === "mouseMoved") return move(x, y);
      const at = { x: Math.round(x), y: Math.round(y) };
      return act("wheel", "wheel", [{ type: "scroll", ...at, deltaX, deltaY }]);
    },
    press: (_x, _y, button = 0) => act("mouse", "pointer", [{ type: "pointerDown", button }]),
    release: (_x, _y, button = 0) => act("mouse", "pointer", [{ type: "pointerUp", button }]),
    async finger(what, id, x, y) {
      const at = { x: Math.round(x), y: Math.round(y) };
      const actions = {
        Start: [{ type: "pointerMove", ...at }, { type: "pointerDown", button: 0 }],
        Move: [{ type: "pointerMove", ...at }],
        End: [{ type: "pointerUp", button: 0 }],
      }[what];
      const parameters = { pointerType: "touch" };
      const source = { id: `finger${id}`, type: "pointer", parameters, actions };
      return send("input.performActions", { context, actions: [source] });
    },
    key: (type, _code, key) => act("keyboard", "key", [{ type, value: NAMED[key] ?? key }]),
    async screenshot() {
      const { data } = await send("browsingContext.captureScreenshot", { context });
      return Buffer.from(data, "base64");
    },
    async close() {
      const gone = new Promise((exit) => browser.on("exit", exit));
      await send("browser.close").catch(() => {});
      await gone;
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    },
  };
}
