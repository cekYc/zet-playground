#!/usr/bin/env node
// Playground (WASM) ile komut satiri derleyicisini (zet-compiler) karsilastirir.
//
// Her .zt dosyasi icin:
//   - gercek `zet-compiler <dosya>` calistirilir (cargo'ya ulasmadan durmasi icin
//     PATH'te cargo yok; uretilen app.rs yine de yazilir),
//   - ayni baytlar tarayicinin kullandigi web/dist/zet_wasm.wasm ile derlenir,
//   - stdout, stderr ve uretilen Rust kodu birebir karsilastirilir.
// Iki tur: LF (tarayicidaki editor LF kullanir) ve CRLF (Windows calisma kopyasi).
// Sonuc: KARSILASTIRMA.md
//
//   node scripts/compare.mjs            (ZET_CLI=... ile baska bir zet-compiler)
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { CACHE, ROOT, COMPILER_SRC, cliSource, EXPECTED, hideHome, loadCompiler, readZtTree } from "./common.mjs";

const exe = process.platform === "win32" ? "zet-compiler.exe" : "zet-compiler";
const CLI = process.env.ZET_CLI || path.join(CACHE, "target-cli", "release", exe);
if (!fs.existsSync(CLI)) {
  console.error(`zet-compiler bulunamadi: ${CLI}\nOnce: npm run build:cli  (ya da ZET_CLI=<yol>)`);
  process.exit(2);
}

const SETS = [
  { name: "zet-lang-source", dir: COMPILER_SRC },
  { name: "zet-setup", dir: path.join(ROOT, "kaynak", "zet-setup") },
  // Playground'un kendi ornekleri; playground'da oldugu gibi std/ modulleri yaninda.
  { name: "ornekler", dir: path.join(ROOT, "ornekler"), extra: prefixed("std", readZtTree(path.join(COMPILER_SRC, "std"))) },
  // Yorumlayici testleri (playground'da "Calistirma" grubu).
  { name: "testler", dir: path.join(ROOT, "testler", "calisma") },
];

function prefixed(prefix, files) {
  return Object.fromEntries(Object.entries(files).map(([k, v]) => [`${prefix}/${k}`, v]));
}

const zet = await loadCompiler();
const cliVersion = spawnSync(CLI, ["--version"], { encoding: "utf8" }).stdout.trim();

const work = path.join(CACHE, "compare");
const dummyRuntime = path.join(work, "dummy-runtime");
fs.rmSync(work, { recursive: true, force: true });
fs.mkdirSync(dummyRuntime, { recursive: true });
fs.writeFileSync(path.join(dummyRuntime, "Cargo.toml"), '[package]\nname = "dummy"\nversion = "0.0.0"\n');

const systemDir = process.env.SystemRoot ? path.join(process.env.SystemRoot, "System32") : "/usr/bin/false-dir";
const cliEnv = {
  SystemRoot: process.env.SystemRoot || "",
  PATH: systemDir, // cargo bulunamasin: CLI derleme asamasindan sonra durur
  ZET_RUNTIME_DIR: dummyRuntime,
  TEMP: process.env.TEMP || "",
  TMP: process.env.TMP || "",
};

const POST_STDOUT = /\[Zet v[\d.]+\] .* derleniyor ve calistiriliyor\.\.\.\n$/;
const POST_STDERR = /Cargo baslatilamadi: [^\n]*\n$/;

// Mutlak yol ve isletim sistemi hata metni playground'da ayni olamaz (sanal dosya
// sistemi); bu iki parca karsilastirmadan once normallestirilir ve raporda isaretlenir.
function normalizePaths(text, scratch) {
  let changed = false;
  const out = text
    .replace(/(Modul okunamadi: )"((?:[^"\\]|\\.)*)"( - )([^\n]*)/g, (_, a, p, b) => {
      changed = true;
      return `${a}"${relPath(p, scratch)}"${b}<isletim sistemi hata metni>`;
    })
    .replace(/(Syntax hatasi \()"((?:[^"\\]|\\.)*)"(\):)/g, (_, a, p, b) => {
      changed = true;
      return `${a}"${relPath(p, scratch)}"${b}`;
    });
  return { text: out, changed };
}
function relPath(debugPath, scratch) {
  const plain = debugPath.replace(/\\\\/g, "\\").replace(/\\/g, "/");
  const root = scratch.replace(/\\/g, "/");
  return plain.startsWith(root) ? plain.slice(root.length).replace(/^\//, "") : plain;
}

const results = [];
// Tarayicidaki dogrulama ve `npm test` icin CLI ciktilari (LF turu): testler/beklenen/cli-expected.json
const expected = {};
for (const mode of ["lf", "crlf"]) {
  for (const set of SETS) {
    const scratch = path.join(work, mode, set.name);
    const files = { ...readZtTree(set.dir), ...(set.extra || {}) };
    const isExample = (rel) => !(set.extra && rel in set.extra);
    for (const [rel, content] of Object.entries(files)) {
      const lf = content.replace(/\r\n/g, "\n");
      const bytes = mode === "lf" ? lf : lf.replace(/\n/g, "\r\n");
      fs.mkdirSync(path.dirname(path.join(scratch, rel)), { recursive: true });
      fs.writeFileSync(path.join(scratch, rel), bytes);
    }
    for (const rel of Object.keys(files).filter(isExample).sort()) {
      const full = path.join(scratch, rel);
      const dir = path.dirname(full);
      const appRs = path.join(dir, ".zet", "runtime", "src", "app.rs");
      fs.rmSync(appRs, { force: true });

      const run = spawnSync(CLI, [path.basename(full)], { cwd: dir, env: cliEnv, encoding: "utf8" });
      const reachedCargo = POST_STDOUT.test(run.stdout);
      const cliStdout = run.stdout.replace(POST_STDOUT, "");
      const cliStderr = reachedCargo ? run.stderr.replace(POST_STDERR, "") : run.stderr;
      const cliRust = reachedCargo && fs.existsSync(appRs) ? fs.readFileSync(appRs, "utf8") : null;

      if (mode === "lf") {
        // Tarayicida sanal kok, ornek setinin koku: yollar ona gore normallesir.
        expected[`${set.name}/${rel}`] = {
          stdout: cliStdout,
          stderr: normalizePaths(cliStderr, scratch).text,
          rust: cliRust,
        };
      }

      // Playground: ayni klasor koku, ayni baytlar.
      const vfsRoot = dir;
      const out = zet.compile({ main: path.basename(full), files: readZtTree(vfsRoot) });
      if (out.fatal) {
        results.push({ mode, set: set.name, rel, fatal: out.fatal });
        continue;
      }
      const pgStdout = out.transcript.filter((l) => l.stream === "stdout").map((l) => l.text + "\n").join("");
      const pgStderr = out.transcript.filter((l) => l.stream === "stderr").map((l) => l.text + "\n").join("");

      const a = normalizePaths(cliStderr, dir);
      const b = normalizePaths(pgStderr, "");
      results.push({
        mode,
        set: set.name,
        rel,
        cliExit: run.status,
        cliOk: reachedCargo,
        pgOk: out.ok,
        stdoutEq: cliStdout === pgStdout,
        stderrEq: a.text === b.text,
        normalized: a.changed,
        cliStderrShown: a.text, // raporda mutlak yol yerine ornek klasorune gore yol
        rustEq: cliRust === (out.ok ? out.rust : null),
        rustLen: out.rust ? out.rust.length : 0,
        cliStdout,
        cliStderr,
        pgStdout,
        pgStderr,
        diags: out.diagnostics,
      });
    }
  }
}

// ─── Rapor ───────────────────────────────────────────────────────
const firstLine = (s) => (s.split("\n").find((l) => l.trim()) || "").replace(/\x1b\[\d+m/g, "").slice(0, 90);
const summary = (r) => {
  if (r.fatal) return "PLAYGROUND COKTU";
  if (r.cliOk) return "hata yok";
  return firstLine(r.cliStderrShown) || `cikis ${r.cliExit}`;
};
const loc = (r) => {
  const d = r.diags && r.diags[0];
  if (!d) return "";
  if (!d.location) return "-";
  return `${d.location.file}:${d.location.line} (${d.location.precision})`;
};
const ok = (r) => !r.fatal && r.stdoutEq && r.stderrEq && r.rustEq;
const mark = (b) => (b ? "evet" : "**HAYIR**");

let md = `# Playground ile zet-compiler karsilastirmasi\n\n`;
md += `Uretildi: \`node scripts/compare.mjs\` (${new Date().toISOString().slice(0, 19).replace("T", " ")} UTC)\n\n`;
md += `- CLI: \`${cliVersion}\`, \`${hideHome(CLI)}\` (kaynak: ${cliSource(CLI)})\n`;
md += `- Playground: \`web/dist/zet_wasm.wasm\` (tarayicinin yukledigi dosyanin aynisi), Node ${process.version}\n`;
md += `- Karsilastirilan: CLI'nin stdout'u ve stderr'i (cargo'yu cagirmadan onceki her sey) ve uretilen \`app.rs\` ile playground'un ayni ciktilari, bayt bayt.\n\n`;
const total = results.length;
const good = results.filter(ok).length;
md += `**Sonuc: ${good}/${total} calistirmada birebir ayni.**\n\n`;
md += `Bu calistirmanin CLI ciktilari \`testler/beklenen/cli-expected.json\` dosyasina yazildi. Tarayicida dogrulamak icin durum cubugundaki **CLI ile dogrula** dugmesi; komut satirinda \`npm test\` (CLI gerekmez).\n\n`;
const anyNorm = results.some((r) => r.normalized);
if (anyNorm) {
  md += `\\* Modul bulunamadiginda CLI mutlak dosya yolunu ve isletim sisteminin hata metnini yazar; playground'da gercek dosya sistemi olmadigi icin bu iki parca karsilastirmadan once normallestirildi (mesajin geri kalani ayni).\n\n`;
}
for (const mode of ["lf", "crlf"]) {
  md += `## Satir sonlari: ${mode.toUpperCase()}\n\n`;
  md += `| Dosya | CLI sonucu | stdout | stderr | Rust kodu | Playground konumu |\n|---|---|---|---|---|---|\n`;
  for (const r of results.filter((x) => x.mode === mode)) {
    md += `| ${r.set}/${r.rel} | ${summary(r).replace(/\|/g, "\\|")} | ${r.fatal ? "-" : mark(r.stdoutEq)} | ${r.fatal ? "-" : mark(r.stderrEq) + (r.normalized ? "\\*" : "")} | ${r.fatal ? "-" : r.cliOk ? mark(r.rustEq) + ` (${r.rustLen} karakter)` : r.rustEq ? "uretilmedi (ikisinde de)" : "**HAYIR**"} | ${loc(r)} |\n`;
  }
  md += `\n`;
}
const bad = results.filter((r) => !ok(r));
if (bad.length) {
  md += `## Farklar\n\n`;
  for (const r of bad) {
    md += `### ${r.mode} ${r.set}/${r.rel}\n\n`;
    if (r.fatal) md += `Playground coktu: ${r.fatal}\n\n`;
    else {
      md += "CLI stdout:\n```\n" + r.cliStdout + "```\nPlayground stdout:\n```\n" + r.pgStdout + "```\n";
      md += "CLI stderr:\n```\n" + r.cliStderr + "```\nPlayground stderr:\n```\n" + r.pgStderr + "```\n\n";
    }
  }
}
fs.writeFileSync(path.join(ROOT, "KARSILASTIRMA.md"), md);
fs.writeFileSync(
  path.join(EXPECTED, "cli-expected.json"),
  JSON.stringify({ cli_version: cliVersion, generated: new Date().toISOString(), entries: expected }),
);
console.log(`${good}/${total} birebir ayni. Rapor: KARSILASTIRMA.md`);
for (const r of bad) console.log(`  FARK: ${r.mode} ${r.set}/${r.rel}`);
process.exit(bad.length ? 1 : 0);
