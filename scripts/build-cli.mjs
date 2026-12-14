#!/usr/bin/env node
// Karsilastirma icin referans `zet-compiler`'i derler, ayri bir git worktree'de.
// Varsayilan kaynak `playground-wasm` dali: playground'un WASM'i da bu daldan derlenir
// (v0.6.5 + hata duzeltmeleri, RAPOR.md Bolum 5).
// Degistirilmemis v0.6.5 ile karsilastirmak icin: node scripts/build-cli.mjs main
// Cikti: $ZET_PLAYGROUND_CACHE/target-cli/release/zet-compiler(.exe) ve kaynak.txt
//
//   node scripts/build-cli.mjs [git-ref]     (varsayilan: playground-wasm)
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { CACHE, COMPILER_SRC } from "./common.mjs";

const ref = process.argv[2] || "playground-wasm";
const worktree = path.join(CACHE, "zet-cli-reference");
const run = (cmd, args, opts = {}) => {
  const r = spawnSync(cmd, args, { stdio: "inherit", ...opts });
  if (r.status !== 0) process.exit(r.status || 1);
};

if (!fs.existsSync(path.join(worktree, "Cargo.toml"))) {
  spawnSync("git", ["-C", COMPILER_SRC, "worktree", "prune"], { stdio: "inherit" });
  run("git", ["-C", COMPILER_SRC, "worktree", "add", "--detach", worktree, ref]);
} else {
  run("git", ["-C", worktree, "checkout", "--detach", ref]);
}
const commit = spawnSync("git", ["-C", worktree, "log", "--oneline", "-1"], { encoding: "utf8" }).stdout.trim();
console.log(`[build-cli] ${ref}: ${commit}`);
run("cargo", ["build", "--release", "--bin", "zet-compiler"], {
  cwd: worktree,
  env: { ...process.env, CARGO_TARGET_DIR: path.join(CACHE, "target-cli") },
});
// Karsilastirma raporlari CLI'nin hangi kaynaktan derlendigini buradan okur.
fs.writeFileSync(path.join(CACHE, "target-cli", "kaynak.txt"), `${ref} (${commit})\n`);
console.log(`[build-cli] hazir: ${path.join(CACHE, "target-cli", "release")}`);
