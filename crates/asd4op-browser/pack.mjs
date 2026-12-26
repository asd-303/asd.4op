// Copies the page into a folder in which every file but `index.html` has its content in its name, so that
// a server may let browsers keep them forever: `node pack.mjs FOLDER asd4op.wasm [TEXT...]`.
//
// `files.json` there says which is which: the one to import is `entry`.

import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, extname, join } from "node:path";

const [folder, wasm, ...texts] = process.argv.slice(2);
const page = new URL("page/", import.meta.url);
rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });

const named = {};
// The others are named in a file as "./other.js", or without the "./" in the HTML.
const withNames = (text) =>
  Object.entries(named).reduce((text, [name, full]) => {
    const quoted = [`"./${name}"`, `"${name}"`];
    return text.replaceAll(quoted[0], `"./${full}"`).replaceAll(quoted[1], `"${full}"`);
  }, text);
function put(name, content) {
  const hash = createHash("sha256").update(content).digest("hex").slice(0, 12);
  const kind = extname(name);
  named[name] = `${basename(name, kind)}.${hash}${kind}`;
  writeFileSync(join(folder, named[name]), content);
}

put("asd4op.wasm", readFileSync(wasm));
// Each after those that it names.
for (const name of ["asd4op.css", "notes.js", "audio.js", "asd4op.js", "index.css", "index.js"]) {
  put(name, withNames(readFileSync(new URL(name, page), "utf8")));
}
writeFileSync(join(folder, "index.html"), withNames(readFileSync(new URL("index.html", page), "utf8")));
for (const text of texts) writeFileSync(join(folder, basename(text)), readFileSync(text));
const files = { entry: named["asd4op.js"], all: Object.values(named) };
writeFileSync(join(folder, "files.json"), `${JSON.stringify(files, null, 2)}\n`);
