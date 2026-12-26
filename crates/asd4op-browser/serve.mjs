// Serves the files of one folder on this computer only: `node serve.mjs FOLDER [PORT]`.

import { createServer } from "node:http";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join } from "node:path";

const [folder, port = "4303"] = process.argv.slice(2);
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};
// Only these, so no address leads out of the folder.
const names = new Set(readdirSync(folder).filter((name) => extname(name) in TYPES));

const server = createServer(({ url }, response) => {
  const path = url.split("?")[0].slice(1) || "index.html";
  if (!names.has(path)) return response.writeHead(404).end();
  const headers = { "content-type": TYPES[extname(path)], "cache-control": "no-store" };
  response.writeHead(200, headers).end(readFileSync(join(folder, path)));
});
server.listen(Number(port), "127.0.0.1", () => {
  console.log(`http://127.0.0.1:${server.address().port}/`);
});
