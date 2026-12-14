#!/usr/bin/env node
// Playground'u derler: web/dist/ (statik site) uretir.
//
//   1. wasm/   -> zet_wasm.wasm   (cargo, wasm32-unknown-unknown)
//   2. ornekler + depo .zt dosyalari -> examples.json
//   3. web/src -> app.js (esbuild + CodeMirror), app.css, index.html, font, ikon
//   4. testler/beklenen -> cli-expected.json, run-expected.json ("CLI ile dogrula" icin)
//
// Buyuk ciktilar OneDrive disinda tutulur: Rust target ve node_modules
// $ZET_PLAYGROUND_CACHE (varsayilan ~/.cache/zet-playground) altina gider.
//
//   node scripts/build.mjs [--no-wasm]
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { CACHE, COMPILER_SRC, DIST, EXPECTED, ROOT, readZtTree } from "./common.mjs";

const args = new Set(process.argv.slice(2));
const log = (msg) => console.log(`[build] ${msg}`);
const run = (cmd, cmdArgs, opts = {}) => {
  // npm Windows'ta bir .cmd dosyasi: yalnizca onu kabuk uzerinden calistir.
  const viaShell = cmd === "npm" && process.platform === "win32";
  const r = viaShell
    ? spawnSync([cmd, ...cmdArgs].join(" "), { stdio: "inherit", shell: true, ...opts })
    : spawnSync(cmd, cmdArgs, { stdio: "inherit", ...opts });
  if (r.status !== 0) {
    console.error(`[build] HATA: ${cmd} ${cmdArgs.join(" ")} (cikis ${r.status})`);
    process.exit(1);
  }
};
const git = (...a) => (spawnSync("git", ["-C", COMPILER_SRC, ...a], { encoding: "utf8" }).stdout || "").trim();
// Alt modul ayrik HEAD'de cekildiginde (or. GitHub Actions) dal adi .gitmodules'tan okunur.
const compilerBranch = () => {
  const head = git("rev-parse", "--abbrev-ref", "HEAD");
  if (head && head !== "HEAD") return head;
  const r = spawnSync("git", ["config", "-f", path.join(ROOT, ".gitmodules"), "submodule.kaynak/zet-lang-source.branch"], { encoding: "utf8" });
  return (r.stdout || "").trim() || "?";
};

fs.mkdirSync(DIST, { recursive: true });

// 1. WASM ----------------------------------------------------------------
if (!args.has("--no-wasm")) {
  const targets = spawnSync("rustup", ["target", "list", "--installed"], { encoding: "utf8" }).stdout || "";
  if (!targets.includes("wasm32-unknown-unknown")) {
    log("wasm32 hedefi kuruluyor: rustup target add wasm32-unknown-unknown");
    run("rustup", ["target", "add", "wasm32-unknown-unknown"]);
  }
  const targetDir = path.join(CACHE, "target-wasm");
  log(`WASM derleniyor (CARGO_TARGET_DIR=${targetDir})`);
  run("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown"], {
    cwd: path.join(ROOT, "wasm"),
    env: { ...process.env, CARGO_TARGET_DIR: targetDir },
  });
  fs.copyFileSync(
    path.join(targetDir, "wasm32-unknown-unknown", "release", "zet_wasm.wasm"),
    path.join(DIST, "zet_wasm.wasm"),
  );
  log(`zet_wasm.wasm: ${(fs.statSync(path.join(DIST, "zet_wasm.wasm")).size / 1024).toFixed(0)} KB`);
}

// 2. Ornekler --------------------------------------------------------------
const ORNEK_TITLES = {
  "01_taint_dogrulama.zt": "Taint: validate ile doğru kullanım",
  "02_taint_ihlali.zt": "Taint: doğrulanmamış girdi (ihlal)",
  "03_taint_parametre.zt": "Taint: Untrusted parametre ve lekenin yayılması",
  "04_taint_temiz_veri.zt": "Taint: temiz veriyi validate etmek",
  "05_determinizm.zt": "Determinizm: det fonksiyonda I/O",
  "06_call_anahtar_sozcugu.zt": "Determinizm: saf fonksiyona call",
  "07_scope_spawn.zt": "Kapsam: scope dışında spawn",
  "08_tanimsiz_degisken.zt": "Kapsam: tanımsız değişken",
  "09_sozdizimi_hatasi.zt": "Sözdizimi hatası",
  "10_main_yok.zt": "main fonksiyonu yok",
  "11_eksik_modul.zt": "Modül: eksik import",
  "12_taint_zaman_asimi.zt": "Taint: zaman aşımlı okuma (timeout)",
};
const BLANK = `// Kendi Zet kodunu yaz. std/ modulleri (http, db, env, file) import edilebilir.
// Ornek: import std.env

nondet fn main() -> Void {
    let ad = call input("Adiniz: ")
    validate ad {
        success: {
            println("Merhaba, \${ad}!")
        }
    }
}
`;
const lfTree = (dir) => readZtTree(dir, { lf: true });
const sets = {
  ornekler: {
    title: "Playground örnekleri",
    files: {
      ...lfTree(path.join(ROOT, "ornekler")),
      ...Object.fromEntries(Object.entries(lfTree(path.join(COMPILER_SRC, "std"))).map(([k, v]) => [`std/${k}`, v])),
      "playground.zt": BLANK,
    },
  },
  "zet-lang-source": { title: "zet-lang-source", files: lfTree(COMPILER_SRC) },
  "zet-setup": { title: "zet-setup", files: lfTree(path.join(ROOT, "kaynak", "zet-setup")) },
};
const readOpt = (f) => (fs.existsSync(f) ? fs.readFileSync(f, "utf8").replace(/\r\n/g, "\n") : undefined);
const girdi = (name) => readOpt(path.join(ROOT, "testler", "girdi", `${name}.stdin`));
const TEST_TITLES = {
  "t01_aritmetik.zt": "Aritmetik ve taşma (--release)",
  "t02_ondalik.zt": "Ondalık sayılar ve yazımı",
  "t03_metin.zt": "Metin işlemleri",
  "t04_diziler.zt": "Diziler, döngüler ve dizi elemanları",
  "t05_struct_tuple_match.zt": "Struct, tuple ve match",
  "t06_result.zt": "Result, catch ve ?",
  "t07_validate_girdi.zt": "input, validate ve boş girdi",
  "t08_json.zt": "json()",
  "t09_panik_bolme.zt": "Panik: sıfıra bölme",
  "t10_panik_dizi.zt": "Panik: dizi sınırı",
  "t11_scope_spawn.zt": "scope ve spawn",
  "t12_rustc_return.zt": "rustc: eksik return",
  "t13_rustc_tip.zt": "rustc: tip uyumsuzluğu",
  "t14_rustc_match.zt": "rustc: kapsayıcı olmayan match",
  "t15_tip_cikarimi.zt": "Tip çıkarımı",
  "t16_ozyineleme.zt": "Özyineleme (det main)",
  "t17_async_ozyineleme.zt": "nondet özyineleme",
  "t18_main_arguman.zt": "main argümanı",
  "t19_util_cagrilari.zt": "Util, DB ve Console çağrıları",
  "t20_rustc_const.zt": "rustc: const'a atama",
  "t21_det_hazir_cagri.zt": "det fonksiyonda Util.to_float ve DB.log",
  "t22_buyuk_harf.zt": "Büyük harfli değişkende metot",
  "t23_ozyineleme_spawn.zt": "Karşılıklı özyineleme ve scope içinde spawn",
  "t24_zaman_asimi.zt": "Zaman aşımlı çağrılar (timeout)",
};
const examples = [{ id: "yeni", set: "ornekler", path: "playground.zt", title: "Boş sayfa (kendi kodun)", group: "Yeni", note: "std/ modülleri import edilebilir", stdin: "Eray\n" }];
for (const file of Object.keys(sets.ornekler.files).filter((f) => !f.includes("/") && f !== "playground.zt").sort()) {
  examples.push({
    id: `ornekler/${file}`,
    set: "ornekler",
    path: file,
    title: ORNEK_TITLES[file] || file,
    group: "Denetimler (playground örnekleri)",
    note: `ornekler/${file}`,
    stdin: girdi(file.replace(/\.zt$/, "")),
  });
}
const testDir = path.join(ROOT, "testler", "calisma");
sets.testler = { title: "testler/calisma", files: lfTree(testDir) };
for (const file of Object.keys(sets.testler.files).sort()) {
  const base = path.join(testDir, file.replace(/\.zt$/, ""));
  examples.push({
    id: `testler/${file}`,
    set: "testler",
    path: file,
    title: TEST_TITLES[file] || file,
    group: "Çalıştırma (yorumlayıcı, gerçek çıktıyla karşılaştırıldı)",
    note: `testler/calisma/${file}`,
    stdin: readOpt(base + ".stdin"),
    args: readOpt(base + ".args"),
  });
}
// Kutuphane kopyalari (web_app/std, runtime/std) secicide tekrar edilmez; import icin VFS'te durur.
const skip = (p) => /^(web_app\/std|runtime\/std)\//.test(p);
for (const setName of ["zet-lang-source", "zet-setup"]) {
  for (const file of Object.keys(sets[setName].files).sort()) {
    if (skip(file)) continue;
    const isStd = file.startsWith("std/");
    examples.push({
      id: `${setName}/${file}`,
      set: setName,
      path: file,
      title: file,
      group: isStd ? `${setName} · std modülleri (main yok)` : `${setName} deposu`,
      note: `kaynak/${setName}/${file}`,
      stdin: girdi(path.basename(file, ".zt")),
    });
  }
}
const manifest = fs.readFileSync(path.join(COMPILER_SRC, "Cargo.toml"), "utf8");
const data = {
  compiler_version: (manifest.match(/^version\s*=\s*"([^"]+)"/m) || [])[1] || "?",
  compiler_branch: compilerBranch(),
  compiler_commit: git("rev-parse", "--short", "HEAD") || "?",
  default_example: "ornekler/02_taint_ihlali.zt",
  sets,
  examples,
};
fs.writeFileSync(path.join(DIST, "examples.json"), JSON.stringify(data));
log(`examples.json: ${examples.length} ornek`);

// 3. Arayuz ----------------------------------------------------------------
const nodeDir = path.join(CACHE, "node");
const webPkg = path.join(ROOT, "web", "package.json");
fs.mkdirSync(nodeDir, { recursive: true });
const cachedPkg = path.join(nodeDir, "package.json");
const needInstall =
  !fs.existsSync(path.join(nodeDir, "node_modules", "esbuild")) ||
  !fs.existsSync(cachedPkg) ||
  fs.readFileSync(cachedPkg, "utf8") !== fs.readFileSync(webPkg, "utf8");
if (needInstall) {
  log(`npm paketleri kuruluyor: ${nodeDir}`);
  fs.copyFileSync(webPkg, cachedPkg);
  const lock = path.join(ROOT, "web", "package-lock.json");
  if (fs.existsSync(lock)) fs.copyFileSync(lock, path.join(nodeDir, "package-lock.json"));
  run("npm", ["install", "--no-audit", "--no-fund"], { cwd: nodeDir });
  fs.copyFileSync(path.join(nodeDir, "package-lock.json"), lock);
}
const nodeModules = path.join(nodeDir, "node_modules");
const esbuild = await import(pathToFileURL(path.join(nodeModules, "esbuild", "lib", "main.js")));
const bundle = await esbuild.build({
  entryPoints: [path.join(ROOT, "web", "src", "main.js")],
  outfile: path.join(DIST, "app.js"),
  bundle: true,
  format: "esm",
  minify: true,
  target: "es2020",
  nodePaths: [nodeModules],
  legalComments: "none",
  logLevel: "warning",
  metafile: true,
});
await esbuild.build({
  entryPoints: [path.join(ROOT, "web", "src", "run-worker.js")],
  outfile: path.join(DIST, "run-worker.js"),
  bundle: true,
  format: "iife",
  minify: true,
  target: "es2020",
  legalComments: "none",
  logLevel: "warning",
});
fs.copyFileSync(path.join(ROOT, "web", "src", "style.css"), path.join(DIST, "app.css"));
fs.copyFileSync(path.join(ROOT, "web", "src", "index.html"), path.join(DIST, "index.html"));
fs.copyFileSync(path.join(ROOT, "web", "src", "icon.svg"), path.join(DIST, "icon.svg"));
fs.mkdirSync(path.join(DIST, "fonts"), { recursive: true });
const geist = path.join(nodeModules, "geist");
fs.copyFileSync(path.join(geist, "dist", "fonts", "geist-sans", "Geist-Variable.woff2"), path.join(DIST, "fonts", "Geist-Variable.woff2"));
fs.copyFileSync(path.join(geist, "dist", "fonts", "geist-mono", "GeistMono-Variable.woff2"), path.join(DIST, "fonts", "GeistMono-Variable.woff2"));
fs.copyFileSync(path.join(geist, "LICENSE.txt"), path.join(DIST, "fonts", "OFL.txt"));
// app.js'ye giren paketlerin lisans metinleri (CodeMirror, Lezer ve bagimliliklari: MIT).
const bundled = new Set();
for (const input of Object.keys(bundle.metafile.inputs)) {
  const m = input.replace(/\\/g, "/").match(/node_modules\/((?:@[^/]+\/)?[^/]+)\//);
  if (m) bundled.add(m[1]);
}
let notices = "Zet Playground: app.js'nin icerdigi ucuncu taraf paketlerin lisanslari.\n" +
  "Geist ve Geist Mono fontlari SIL Open Font License 1.1 ile dagitilir: fonts/OFL.txt\n";
for (const pkg of [...bundled].sort()) {
  const dir = path.join(nodeModules, pkg);
  const licenseFile = fs.readdirSync(dir).find((f) => /^licen[cs]e/i.test(f));
  const version = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8")).version;
  notices += `\n${"=".repeat(72)}\n${pkg} ${version}\n${"=".repeat(72)}\n\n`;
  notices += licenseFile ? fs.readFileSync(path.join(dir, licenseFile), "utf8").trim() + "\n" : "(lisans dosyasi yok)\n";
}
fs.writeFileSync(path.join(DIST, "ucuncu-taraf-lisanslari.txt"), notices);
log(`app.js: ${(fs.statSync(path.join(DIST, "app.js")).size / 1024).toFixed(0)} KB (${bundled.size} paket, lisanslar: ucuncu-taraf-lisanslari.txt)`);

// 4. Beklenen CLI ciktilari ----------------------------------------------------
for (const name of ["cli-expected.json", "run-expected.json"]) {
  const src = path.join(EXPECTED, name);
  if (fs.existsSync(src)) fs.copyFileSync(src, path.join(DIST, name));
  else log(`${path.relative(ROOT, src)} yok: "CLI ile dogrula" bu ciktilar olmadan calismaz (npm run compare / run-compare)`);
}
log(`hazir: ${path.relative(ROOT, DIST)}  ->  npm start`);
