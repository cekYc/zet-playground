#!/usr/bin/env node
// Playground'un WASM derleyicisini komut satirinda calistirir (tarayicidaki
// dosyanin aynisi: web/dist/zet_wasm.wasm). CLI'nin yazacagi satirlari yazar.
//
//   node scripts/zet-wasm.mjs dosya.zt [--json] [--all] [--rust]
//   node scripts/zet-wasm.mjs dosya.zt --run [--stdin girdi.txt]   (yorumlayici)
import { loadCompiler, requestForFile } from "./common.mjs";

const args = process.argv.slice(2);
const file = args.find((a) => !a.startsWith("--"));
if (!file) {
  console.error("Kullanim: node scripts/zet-wasm.mjs <dosya.zt> [--json] [--all] [--rust]");
  process.exit(2);
}
const zet = await loadCompiler();
const request = requestForFile(file, { allErrors: args.includes("--all") });
const runMode = args.includes("--run");
if (runMode) {
  const stdinArg = args.indexOf("--stdin");
  const fs = await import("node:fs");
  request.run = { stdin: stdinArg >= 0 ? fs.readFileSync(args[stdinArg + 1], "utf8") : "", args: "" };
}
const out = zet.compile(request, {
  onOutput: (stream, text) => {
    if (stream === 1) process.stdout.write(text);
    else if (stream === 2) process.stderr.write(text);
  },
});
if (runMode && !out.fatal) {
  const r = out.run;
  if (!r) {
    for (const line of out.transcript) process.stderr.write(line.text + "\n");
    process.exit(1);
  }
  if (r.status !== "ok") {
    const loc = r.location ? `${r.location.file}:${r.location.line}` : "?";
    process.stderr.write(`[yorumlayici] ${r.status} @ ${loc}: ${r.message}\n`);
  }
  process.stderr.write(`[yorumlayici] ${r.steps} adim\n`);
  process.exit(r.status === "ok" ? 0 : 1);
}

if (args.includes("--json")) {
  console.log(JSON.stringify(out, null, 2));
} else if (out.fatal) {
  console.error(out.fatal);
  process.exit(101);
} else {
  for (const line of out.transcript) {
    (line.stream === "stdout" ? process.stdout : process.stderr).write(line.text + "\n");
  }
  for (const d of out.diagnostics) {
    const loc = d.location;
    const where = loc ? `${loc.file}:${loc.line}:${loc.col + 1} (${loc.precision})` : "(konum yok)";
    process.stderr.write(`  -> ${d.kind} @ ${where}\n`);
  }
  if (args.includes("--rust") && out.rust) process.stdout.write(out.rust);
  process.exit(out.ok ? 0 : 1);
}
