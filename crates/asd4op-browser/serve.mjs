// Serves the files of one folder on this computer only: `node serve.mjs FOLDER [PORT]`.

import { createServer } from "node:http";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join } from "node:path";
import { pathToFileURL } from "node:url";

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json",
  ".txt": "text/plain; charset=utf-8",
  ".wasm": "application/wasm",
};

// What the page has to do with, and no more. A site that shows the synth sends the same.
export const POLICY =
  "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; style-src 'self'; " +
  "img-src 'self'; font-src 'self'; media-src 'self'";

// `change` may give another content for a file of that name. Resolves to the address.
export async function serve(folder, port = 0, change = (_name, content) => content) {
  // Only these, whatever folder the address names, so none leads out of it.
  const names = new Set(readdirSync(folder));
  const server = createServer(({ url }, response) => {
    const path = url.split("?")[0].split("/").at(-1) || "index.html";
    if (!names.has(path)) return response.writeHead(404).end();
    const type = TYPES[extname(path)] ?? TYPES[".txt"];
    const headers = { "content-type": type, "cache-control": "no-store", "content-security-policy": POLICY };
    response.writeHead(200, headers).end(change(path, readFileSync(join(folder, path))));
  });
  await new Promise((ready) => server.listen(port, "127.0.0.1", ready));
  return `http://127.0.0.1:${server.address().port}/`;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [folder, port = "4303"] = process.argv.slice(2);
  console.log(await serve(folder, Number(port)));
}
