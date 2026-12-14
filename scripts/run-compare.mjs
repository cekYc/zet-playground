#!/usr/bin/env node
// Yorumlayiciyi (B secenegi) gercek calistirmayla karsilastirir.
//
// Her program icin:
//   - gercek: `zet-compiler <dosya> [arg...]` (ZET_RUNTIME_DIR=kaynak/zet-setup/runtime)
//     -> codegen + `cargo run --release`. stdin ayni girdiyle beslenir.
//   - yorumlayici: tarayicinin yukledigi web/dist/zet_wasm.wasm, ayni girdiyle.
//   - durum (ok/panic/rustc/...), stdout ve stderr karsilastirilir.
// Sonuc: CALISTIRMA.md
//
//   node scripts/run-compare.mjs [filtre]
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { CACHE, ROOT, COMPILER_SRC, cliSource, EXPECTED, loadCompiler, readZtTree } from "./common.mjs";

const exe = process.platform === "win32" ? "zet-compiler.exe" : "zet-compiler";
const CLI = process.env.ZET_CLI || path.join(CACHE, "target-cli", "release", exe);
const RUNTIME = path.join(ROOT, "kaynak", "zet-setup", "runtime");
const filter = process.argv[2] || "";
if (!fs.existsSync(CLI)) {
  console.error(`zet-compiler bulunamadi: ${CLI}\nOnce: npm run build:cli`);
  process.exit(2);
}

// Calistirilacak programlar. Sunucu baslatan ornekler (backend_test*, web_app) sonsuza
// dek bekledigi icin gercek tarafta calistirilmaz.
const stdinOf = (name) => {
  const f = path.join(ROOT, "testler", "girdi", `${name}.stdin`);
  return fs.existsSync(f) ? fs.readFileSync(f, "utf8") : "";
};
const PROGRAMS = [
  ...fs
    .readdirSync(path.join(ROOT, "testler", "calisma"))
    .filter((f) => f.endsWith(".zt"))
    .sort()
    .map((f) => {
      const base = path.join(ROOT, "testler", "calisma", f.replace(/\.zt$/, ""));
      const read = (ext) => (fs.existsSync(base + ext) ? fs.readFileSync(base + ext, "utf8") : "");
      return { set: "testler", root: path.join(ROOT, "testler", "calisma"), rel: f, stdin: read(".stdin"), args: read(".args") };
    }),
  ...["array_test.zt", "match_test.zt", "module_test/main.zt", "test_all.zt"].map((rel) => ({
    set: "zet-lang-source",
    root: COMPILER_SRC,
    rel,
    stdin: stdinOf(path.basename(rel, ".zt")),
    args: "",
  })),
  ...["ornek.zt", "runtime/run.zt"].map((rel) => ({
    set: "zet-setup",
    root: path.join(ROOT, "kaynak", "zet-setup"),
    rel,
    stdin: "",
    args: "",
  })),
  { set: "ornekler", root: path.join(ROOT, "ornekler"), rel: "01_taint_dogrulama.zt", stdin: stdinOf("01_taint_dogrulama"), args: "" },
].filter((p) => `${p.set}/${p.rel}`.includes(filter));

// Zamana bagli satirlar (Util.now) iki tarafta farkli olur: sayilar maskelenir.
const MASKS = [/(Gecen sure|Sure|Bos zaman olcumu): -?\d+ ms/g, /Zaman damgasi: \d+/g];
const mask = (s) => MASKS.reduce((acc, re) => acc.replace(re, (m) => m.replace(/-?\d+/g, "N")), s);
// Panik basligi: yeni Rust is parcacigi kimligini de yazar (`thread 'main' (39804)`) ve
// Windows'ta yol `src\app.rs:satir:sutun` olur. Yorumlayici ikisini de bilemez.
const normPanic = (s) =>
  s.replace(/thread '([^']+)'(?: \(\d+\))? panicked at src[\\/]app\.rs(?::\d+:\d+)?:/g, "thread '$1' panicked at src/app.rs:");
// cargo/rustc derleme uyarilari programin ciktisi degil: program calismadan once,
// bos satirla biten bloklar halinde yazilir. Bastaki `warning:` bloklarini at.
function stripCargoWarnings(s) {
  let rest = s;
  while (/^warning[:\[]/.test(rest)) {
    const end = rest.indexOf("\n\n");
    rest = end < 0 ? "" : rest.slice(end + 2);
  }
  return rest;
}

function link(dir) {
  // Her proje klasoru kendi .zet/target'ini kullanir (CLI'nin varsayilani). Farkli
  // klasorleri tek hedefe baglamak cargo'nun eski ikiliyi guncel sanmasina yol aciyordu.
  const target = path.join(dir, ".zet", "target");
  try {
    if (fs.lstatSync(target).isSymbolicLink()) fs.unlinkSync(target);
  } catch {}
}

function classifyReal(run) {
  const err = run.stderr || "";
  if (run.error && run.error.code === "ETIMEDOUT") return "zaman asimi";
  if (!/derleniyor ve calistiriliyor/.test(run.stdout || "")) return "derleme hatasi";
  if (/^error(\[E\d+\])?:/m.test(err)) return "rustc";
  if (/has overflowed its stack/.test(err)) return "stack";
  if (/panicked at/.test(err)) return "panic";
  return run.status === 0 ? "ok" : `cikis ${run.status}`;
}

const zet = await loadCompiler();
const work = path.join(CACHE, "run");
const results = [];
for (const p of PROGRAMS) {
  const scratchRoot = path.join(work, p.set);
  // Kaynak agacini kopyala (yalnizca .zt), .zet klasorleri korunur.
  for (const [rel, content] of Object.entries(readZtTree(p.root, { lf: true }))) {
    const dest = path.join(scratchRoot, rel);
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    if (!fs.existsSync(dest) || fs.readFileSync(dest, "utf8") !== content) fs.writeFileSync(dest, content);
  }
  const full = path.join(scratchRoot, p.rel);
  const dir = path.dirname(full);
  link(dir);

  const args = p.args.trim() ? p.args.trim().split(/\s+/) : [];
  process.stdout.write(`${p.set}/${p.rel} ... `);
  const t0 = Date.now();
  const real = spawnSync(CLI, [path.basename(full), ...args], {
    cwd: dir,
    env: { ...process.env, ZET_RUNTIME_DIR: RUNTIME },
    input: p.stdin,
    encoding: "utf8",
    timeout: 600000,
    maxBuffer: 64 * 1024 * 1024,
  });
  const realMs = Date.now() - t0;
  const realStatus = classifyReal(real);
  let realOut = (real.stdout || "")
    .replace(/^\[Zet Parser\][^\n]*\n/, "")
    .replace(/^\[Zet v[\d.]+\][^\n]*derleniyor ve calistiriliyor\.\.\.\n/, "");
  if (realStatus === "ok") realOut = realOut.replace(/\n$/, ""); // CLI'nin kendi println!()'i
  const realErr = stripCargoWarnings(real.stderr || "").replace(/Derleme veya calisma zamani hatasi!\n?$/, "");

  const events = { 1: "", 2: "" };
  const t1 = Date.now();
  const out = zet.compile(
    { main: path.basename(full), files: readZtTree(dir), run: { stdin: p.stdin, args: args.join(" "), max_steps: 200_000_000 } },
    { onOutput: (stream, text) => { if (stream in events) events[stream] += text; } },
  );
  const interpMs = Date.now() - t1;
  const interpStatus = out.fatal ? "COKTU" : out.run ? out.run.status : "derleme hatasi";

  const statusEq = interpStatus === realStatus;
  let stdoutEq;
  let stderrEq;
  if (realStatus === "rustc") {
    // Program hic calismaz: yalnizca durum karsilastirilir.
    stdoutEq = stderrEq = null;
  } else if (realStatus === "derleme hatasi") {
    // Zet derleyicisi reddetti: ayni metin playground'da zaten karsilastiriliyor (compare.mjs).
    stdoutEq = stderrEq = null;
  } else {
    stdoutEq = mask(realOut) === mask(events[1]);
    stderrEq = normPanic(realErr) === normPanic(events[2]);
  }
  // spawn edilen isler gercekte paralel calisir: satir sirasi degisebilir.
  let orderOnly = false;
  if (stdoutEq === false && /\bspawn\b/.test(fs.readFileSync(full, "utf8"))) {
    const sorted = (t) => mask(t).split("\n").sort().join("\n");
    if (sorted(realOut) === sorted(events[1])) {
      stdoutEq = true;
      orderOnly = true;
    }
  }
  const ok = statusEq && stdoutEq !== false && stderrEq !== false;
  console.log(`${ok ? "AYNI" : "FARKLI"} (gercek: ${realStatus} ${realMs} ms, yorumlayici: ${interpStatus} ${interpMs} ms)`);
  results.push({
    ...p,
    realStatus,
    interpStatus,
    statusEq,
    stdoutEq,
    stderrEq,
    orderOnly,
    ok,
    realMs,
    interpMs,
    steps: out.run ? out.run.steps : 0,
    realOut,
    realErr,
    interpOut: events[1],
    interpErr: events[2],
    interpMsg: out.run && out.run.message,
    interpLoc: out.run && out.run.location ? `${out.run.location.file}:${out.run.location.line}` : "",
    rustcLine: realStatus === "rustc" ? (realErr.match(/^error(\[E\d+\])?:[^\n]*/m) || [""])[0] : "",
    precheck: out.run && out.run.precheck,
  });
}

// ─── Rapor ───────────────────────────────────────────────────────
const good = results.filter((r) => r.ok).length;
const mark = (v) => (v === null ? "-" : v ? "evet" : "**HAYIR**");
let md = `# Yorumlayici ile gercek calistirma karsilastirmasi\n\n`;
md += `Uretildi: \`node scripts/run-compare.mjs\` (${new Date().toISOString().slice(0, 19).replace("T", " ")} UTC)\n\n`;
md += `- Gercek: \`zet-compiler\` (kaynak: ${cliSource(CLI)}) + \`cargo run --release\`, calisma zamani \`kaynak/zet-setup/runtime\`.\n`;
md += `- Yorumlayici: \`web/dist/zet_wasm.wasm\` (tarayicinin yukledigi dosya), Node ${process.version}.\n`;
md += `- Iki taraf da ayni stdin ve argumanlarla calistirildi. Karsilastirilan: durum, stdout ve stderr (bayt bayt).\n`;
md += `- \`Util.now\` iceren zaman satirlarindaki sayilar maskelendi; panik mesajindaki \`src/app.rs:satir:sutun\` normallestirildi.\n`;
md += `- Gercekte derlenmeyen (rustc) programlarda yalnizca durum karsilastirilir.\n\n`;
md += `**Sonuc: ${good}/${results.length} programda ayni.**\n\n`;
md += `| Program | Gercek | Yorumlayici | Durum | stdout | stderr | Sure (gercek / yorumlayici) |\n|---|---|---|---|---|---|---|\n`;
for (const r of results) {
  md += `| ${r.set}/${r.rel} | ${r.realStatus}${r.rustcLine ? ` (\`${r.rustcLine.replace(/\|/g, "\\|").slice(0, 70)}\`)` : ""} | ${r.interpStatus}${r.precheck ? " (calistirmadan once)" : ""}${r.interpLoc ? ` @ ${r.interpLoc}` : ""} | ${mark(r.statusEq)} | ${mark(r.stdoutEq)}${r.orderOnly ? " (sıra hariç¹)" : ""} | ${mark(r.stderrEq)} | ${(r.realMs / 1000).toFixed(1)} s / ${r.interpMs} ms |\n`;
}
md += `\nSure: gercek taraf cargo ile derlemeyi de icerir; yorumlayici ayni programi derlemeden calistirir.\n`;
if (results.some((r) => r.orderOnly)) {
  md += `\n¹ \`spawn\` edilen isler gercekte tokio ile paralel calisir ve satirlarin sirasi her calistirmada degisebilir; yorumlayici onlari sirayla calistirir. Bu programlarda satirlar ayni, sira karsilastirilmadi.\n`;
}
const bad = results.filter((r) => !r.ok);
if (bad.length) {
  md += `\n## Farklar\n\n`;
  for (const r of bad) {
    md += `### ${r.set}/${r.rel}\n\nGercek (${r.realStatus}) stdout:\n\`\`\`\n${r.realOut}\n\`\`\`\nYorumlayici (${r.interpStatus}) stdout:\n\`\`\`\n${r.interpOut}\n\`\`\`\n`;
    md += `Gercek stderr:\n\`\`\`\n${r.realErr.slice(0, 3000)}\n\`\`\`\nYorumlayici stderr:\n\`\`\`\n${r.interpErr}\n\`\`\`\n`;
    if (r.interpMsg) md += `Yorumlayici mesaji: ${r.interpMsg}\n`;
    md += `\n`;
  }
}
if (!filter) {
  fs.writeFileSync(path.join(ROOT, "CALISTIRMA.md"), md);
  // Tarayicidaki "CLI ile dogrula" ve `npm test` icin gercek calistirma sonuclari.
  const entries = {};
  for (const r of results) {
    entries[`${r.set}/${r.rel}`] = {
      status: r.realStatus,
      stdout: r.realOut,
      stderr: r.realErr,
      stdin: r.stdin,
      args: r.args.trim(),
    };
  }
  fs.writeFileSync(
    path.join(EXPECTED, "run-expected.json"),
    JSON.stringify({ generated: new Date().toISOString(), entries }),
  );
}
else fs.writeFileSync(path.join(CACHE, "run", "CALISTIRMA-filtre.md"), md);
console.log(`\n${good}/${results.length} ayni. Rapor: ${filter ? path.join(CACHE, "run", "CALISTIRMA-filtre.md") : "CALISTIRMA.md"}`);
process.exit(bad.length ? 1 : 0);
