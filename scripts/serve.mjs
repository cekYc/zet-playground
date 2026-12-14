#!/usr/bin/env node
// web/dist'i yerelde sunar ve tarayiciyi acar. Bagimliligi yok.
//
//   node scripts/serve.mjs [--port 5178] [--no-open]
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { spawn } from "node:child_process";
import { DIST } from "./common.mjs";

const args = process.argv.slice(2);
const portArg = args.indexOf("--port");
let port = Number(portArg >= 0 ? args[portArg + 1] : process.env.PORT || 5178);
const open = !args.includes("--no-open") && !process.env.CI && !process.env.ZET_NO_OPEN;

if (!fs.existsSync(path.join(DIST, "index.html"))) {
  console.error("web/dist bulunamadi. Once derleyin: npm run build (Rust ve Node gerekir).");
  console.error("Derlemeden denemek icin canli surum: https://cekyc.github.io/zet-playground/");
  process.exit(1);
}

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
};

const server = http.createServer((req, res) => {
  const url = new URL(req.url, "http://localhost");
  let rel = decodeURIComponent(url.pathname);
  if (rel.endsWith("/")) rel += "index.html";
  const file = path.resolve(DIST, "." + rel);
  if (!file.startsWith(path.resolve(DIST) + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
    res.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
    res.end("Bulunamadi");
    return;
  }
  res.writeHead(200, {
    "content-type": TYPES[path.extname(file)] || "application/octet-stream",
    "cache-control": "no-store",
  });
  fs.createReadStream(file).pipe(res);
});

server.on("error", (error) => {
  if (error.code === "EADDRINUSE" && port < 5200) {
    port += 1;
    server.listen(port, "127.0.0.1");
  } else {
    console.error(error.message);
    process.exit(1);
  }
});
server.listen(port, "127.0.0.1", () => {});
server.on("listening", () => {
  const url = `http://localhost:${port}/`;
  console.log(`Zet Playground: ${url}   (durdurmak icin Ctrl+C)`);
  if (open) {
    const [cmd, cmdArgs] =
      process.platform === "win32" ? ["cmd", ["/c", "start", "", url]] :
      process.platform === "darwin" ? ["open", [url]] : ["xdg-open", [url]];
    spawn(cmd, cmdArgs, { stdio: "ignore", detached: true }).on("error", () => {}).unref();
  }
});
