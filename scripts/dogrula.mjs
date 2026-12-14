#!/usr/bin/env node
// Tarayicidaki "CLI ile dogrula" dugmesinin Node karsiligi (`npm test`).
// web/dist'teki zet_wasm.wasm ve examples.json'u, testler/beklenen/ altindaki gercek
// zet-compiler ve `cargo run` ciktilariyla karsilastirir. CLI ya da cargo gerekmez;
// once `npm run build`.
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { DIST, EXPECTED, ROOT, loadCompiler } from "./common.mjs";

const { verifyCompile, verifyRuns } = await import(pathToFileURL(path.join(ROOT, "web", "src", "dogrula.js")));
const readJson = (file) => JSON.parse(fs.readFileSync(file, "utf8"));

const data = readJson(path.join(DIST, "examples.json"));
const zet = await loadCompiler();

const compile = verifyCompile(zet, data, readJson(path.join(EXPECTED, "cli-expected.json")));
const runs = verifyRuns(zet, data, readJson(path.join(EXPECTED, "run-expected.json")));

console.log(`Derleme: ${compile.same}/${compile.total} ornek CLI ile bayt bayt ayni`);
for (const r of compile.rows.filter((x) => !x.ok)) {
  const what = r.detail ? `coktu: ${r.detail}` : Object.keys(r.checks).filter((k) => !r.checks[k]).join(", ") + " farkli";
  console.log(`  FARK ${r.ex.id}: ${what}`);
}
console.log(`Calistirma: ${runs.same}/${runs.total} program gercek calistirmayla ayni`);
for (const r of runs.rows.filter((x) => !x.ok)) {
  console.log(`  FARK ${r.ex.id}: durum ${r.status} (beklenen ${r.want}), stdout ${r.stdoutOk}, stderr ${r.stderrOk}`);
}

const ok = compile.total > 0 && runs.total > 0 && compile.same === compile.total && runs.same === runs.total;
process.exit(ok ? 0 : 1);
