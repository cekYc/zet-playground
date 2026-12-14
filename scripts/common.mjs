// Betiklerin ortak yardimcilari (bagimliliksiz, yalnizca Node).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const DIST = path.join(ROOT, "web", "dist");
export const WASM_PATH = path.join(DIST, "zet_wasm.wasm");
export const COMPILER_SRC = path.join(ROOT, "kaynak", "zet-lang-source");
/// Gercek CLI ciktilari (npm run compare, npm run run-compare). Depoda tutulur;
/// build siteye kopyalar, tarayicidaki dogrulama ve `npm test` bunlari okur.
export const EXPECTED = path.join(ROOT, "testler", "beklenen");

/// OneDrive ile esitlenmeyen onbellek klasoru (Rust target, node_modules, karsilastirma kopyalari).
/// Kullanici klasorunu raporlarda `~` olarak gosterir.
export const hideHome = (text) => text.split(os.homedir()).join("~");

export const CACHE =
  process.env.ZET_PLAYGROUND_CACHE || path.join(os.homedir(), ".cache", "zet-playground");

/// Rapor icin: CLI hangi kaynaktan derlendi (build-cli.mjs'in yazdigi kaynak.txt).
export function cliSource(cli) {
  if (process.env.ZET_CLI) return "ZET_CLI ile verildi";
  const f = path.join(CACHE, "target-cli", "kaynak.txt");
  return fs.existsSync(f) ? fs.readFileSync(f, "utf8").trim() : "kaynagi bilinmiyor";
}

export async function loadCompiler() {
  const { ZetCompiler } = await import(pathToFileURL(path.join(ROOT, "web", "src", "zet-wasm.js")));
  if (!fs.existsSync(WASM_PATH)) {
    throw new Error(`${WASM_PATH} yok. Once: npm run build`);
  }
  return ZetCompiler.load(fs.readFileSync(WASM_PATH));
}

/// Bir klasorun altindaki tum .zt dosyalari: { "goreli/yol.zt": icerik }.
/// `.zet` ve `node_modules` atlanir.
export function readZtTree(dir, { lf = false } = {}) {
  const files = {};
  const walk = (current, rel) => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      if (entry.name === ".zet" || entry.name === "node_modules" || entry.name === ".git") continue;
      const full = path.join(current, entry.name);
      const relPath = rel ? `${rel}/${entry.name}` : entry.name;
      if (entry.isDirectory()) walk(full, relPath);
      else if (entry.name.endsWith(".zt")) {
        let text = fs.readFileSync(full, "utf8");
        if (lf) text = text.replace(/\r\n/g, "\n");
        files[relPath] = text;
      }
    }
  };
  walk(dir, "");
  return files;
}

/// CLI'nin yapacagi gibi: ana dosyanin klasoru kok, altindaki .zt dosyalari gorunur.
export function requestForFile(file, options = {}) {
  const dir = path.dirname(path.resolve(file));
  return {
    main: path.basename(file),
    files: readZtTree(dir, options),
    all_errors: !!options.allErrors,
    want_ast: !!options.wantAst,
  };
}
