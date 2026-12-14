// Playground'u gercek zet-compiler ile karsilastirir. Ayni kod iki yerde kullanilir:
//   - tarayicida "CLI ile dogrula" dugmesi (main.js),
//   - Node'da `npm test` (scripts/dogrula.mjs), GitHub Actions her yayindan once.
// Beklenen ciktilar testler/beklenen/ altinda: `npm run compare` (cli-expected.json)
// ve `npm run run-compare` (run-expected.json) gercek CLI'yi calistirarak uretir.

const streamText = (out, stream) =>
  out.transcript
    .filter((l) => l.stream === stream)
    .map((l) => l.text + "\n")
    .join("");

/// Modul bulunamadiginda CLI isletim sisteminin hata metnini yazar; sanal dosya
/// sisteminde ayni metin olamaz, yalnizca o kisim normallestirilir.
export function normalizeOsError(text) {
  return text.replace(/(Modul okunamadi: "(?:[^"\\]|\\.)*" - )[^\n]*/g, "$1<isletim sistemi hata metni>");
}

// run-compare.mjs ile ayni normallestirmeler: zaman olcumlerindeki sayilar ve
// panik basligindaki app.rs konumu.
const RUN_MASKS = [/(Gecen sure|Sure|Bos zaman olcumu): -?\d+ ms/g, /Zaman damgasi: \d+/g];
export const runMask = (t) => RUN_MASKS.reduce((acc, re) => acc.replace(re, (m) => m.replace(/-?\d+/g, "N")), t);
export const normPanic = (t) =>
  t.replace(/thread '([^']+)'(?: \(\d+\))? panicked at src[\\/]app\.rs(?::\d+:\d+)?:/g, "thread '$1' panicked at src/app.rs:");

/// Her ornegi derler; stdout, stderr ve uretilen Rust'i CLI'ninkiyle bayt bayt karsilastirir.
export function verifyCompile(compiler, data, expected) {
  const rows = [];
  let same = 0;
  for (const ex of data.examples) {
    const want = expected.entries[`${ex.set}/${ex.path}`];
    if (!want) continue;
    const out = compiler.compile({ main: ex.path, files: data.sets[ex.set].files });
    if (out.fatal) {
      rows.push({ ex, ok: false, detail: out.fatal });
      continue;
    }
    const checks = {
      stdout: streamText(out, "stdout") === want.stdout,
      stderr: normalizeOsError(streamText(out, "stderr")) === normalizeOsError(want.stderr),
      rust: (out.ok ? out.rust : null) === want.rust,
    };
    const ok = checks.stdout && checks.stderr && checks.rust;
    if (ok) same += 1;
    rows.push({ ex, ok, checks, out });
  }
  return { rows, same, total: rows.length };
}

/// Her programi yorumlayiciyla, gercek calistirmadaki girdiyle calistirir ve
/// `zet-compiler` + `cargo run --release` sonucuyla karsilastirir.
export function verifyRuns(compiler, data, expected) {
  const rows = [];
  let same = 0;
  for (const [key, want] of Object.entries(expected.entries)) {
    const ex = data.examples.find((e) => `${e.set}/${e.path}` === key);
    if (!ex) continue;
    const got = { 1: "", 2: "" };
    const out = compiler.compile(
      { main: ex.path, files: data.sets[ex.set].files, run: { stdin: want.stdin, args: want.args, max_steps: 200000000 } },
      { onOutput: (stream, text) => { if (stream in got) got[stream] += text; } },
    );
    const status = out.fatal ? "COKTU" : out.run ? out.run.status : "derleme hatasi";
    const statusOk = status === want.status;
    let stdoutOk = null;
    let stderrOk = null;
    let orderOnly = false;
    if (want.status !== "rustc" && want.status !== "derleme hatasi") {
      stdoutOk = runMask(got[1]) === runMask(want.stdout);
      stderrOk = normPanic(got[2]) === normPanic(want.stderr);
      // spawn edilen gorevlerin satir sirasi gercek calistirmada belirsiz.
      if (!stdoutOk && /\bspawn\b/.test(data.sets[ex.set].files[ex.path])) {
        const sorted = (t) => runMask(t).split("\n").sort().join("\n");
        if (sorted(got[1]) === sorted(want.stdout)) stdoutOk = orderOnly = true;
      }
    }
    const ok = statusOk && stdoutOk !== false && stderrOk !== false;
    if (ok) same += 1;
    rows.push({ ex, ok, status, want: want.status, stdoutOk, stderrOk, orderOnly });
  }
  return { rows, same, total: rows.length };
}
