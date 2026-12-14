# Yorumlayici ile gercek calistirma karsilastirmasi

Uretildi: `node scripts/run-compare.mjs` (2026-12-14 20:33:17 UTC)

- Gercek: `zet-compiler` (kaynak: main (fb075a0 Merge pull request #1 from cekYc/playground-wasm)) + `cargo run --release`, calisma zamani `kaynak/zet-setup/runtime`.
- Yorumlayici: `web/dist/zet_wasm.wasm` (tarayicinin yukledigi dosya), Node v24.20.0.
- Iki taraf da ayni stdin ve argumanlarla calistirildi. Karsilastirilan: durum, stdout ve stderr (bayt bayt).
- `Util.now` iceren zaman satirlarindaki sayilar maskelendi; panik mesajindaki `src/app.rs:satir:sutun` normallestirildi.
- Gercekte derlenmeyen (rustc) programlarda yalnizca durum karsilastirilir.

**Sonuc: 31/31 programda ayni.**

| Program | Gercek | Yorumlayici | Durum | stdout | stderr | Sure (gercek / yorumlayici) |
|---|---|---|---|---|---|---|
| testler/t01_aritmetik.zt | ok | ok | evet | evet | evet | 10.4 s / 29 ms |
| testler/t02_ondalik.zt | ok | ok | evet | evet | evet | 3.4 s / 14 ms |
| testler/t03_metin.zt | ok | ok | evet | evet | evet | 3.2 s / 13 ms |
| testler/t04_diziler.zt | ok | ok | evet | evet | evet | 3.1 s / 14 ms |
| testler/t05_struct_tuple_match.zt | ok | ok | evet | evet | evet | 3.3 s / 14 ms |
| testler/t06_result.zt | ok | ok | evet | evet | evet | 3.4 s / 12 ms |
| testler/t07_validate_girdi.zt | ok | ok | evet | evet | evet | 3.4 s / 11 ms |
| testler/t08_json.zt | ok | ok | evet | evet | evet | 3.5 s / 12 ms |
| testler/t09_panik_bolme.zt | panic | panic @ t09_panik_bolme.zt:2 | evet | evet | evet | 3.5 s / 11 ms |
| testler/t10_panik_dizi.zt | panic | panic @ t10_panik_dizi.zt:5 | evet | evet | evet | 3.4 s / 11 ms |
| testler/t11_scope_spawn.zt | ok | ok | evet | evet | evet | 3.5 s / 10 ms |
| testler/t12_rustc_return.zt | rustc (`error[E0317]: `if` may be missing an `else` clause`) | rustc (calistirmadan once) @ t12_rustc_return.zt:2 | evet | - | - | 0.8 s / 10 ms |
| testler/t13_rustc_tip.zt | rustc (`error[E0308]: mismatched types`) | rustc @ t13_rustc_tip.zt:3 | evet | - | - | 0.9 s / 8 ms |
| testler/t14_rustc_match.zt | rustc (`error[E0004]: non-exhaustive patterns: `i32::MIN..=0_i32`, `2_i32` and`) | rustc (calistirmadan once) @ t14_rustc_match.zt:3 | evet | - | - | 0.7 s / 8 ms |
| testler/t15_tip_cikarimi.zt | ok | ok | evet | evet | evet | 3.3 s / 9 ms |
| testler/t16_ozyineleme.zt | ok | ok | evet | evet | evet | 3.0 s / 36 ms |
| testler/t17_async_ozyineleme.zt | ok | ok | evet | evet | evet | 3.3 s / 8 ms |
| testler/t18_main_arguman.zt | ok | ok | evet | evet | evet | 3.5 s / 7 ms |
| testler/t19_util_cagrilari.zt | ok | ok | evet | evet | evet | 3.4 s / 7 ms |
| testler/t20_rustc_const.zt | rustc (`error[E0384]: cannot assign twice to immutable variable `LIMIT``) | rustc @ t20_rustc_const.zt:3 | evet | - | - | 0.8 s / 6 ms |
| testler/t21_det_hazir_cagri.zt | ok | ok | evet | evet | evet | 3.2 s / 6 ms |
| testler/t22_buyuk_harf.zt | ok | ok | evet | evet | evet | 3.3 s / 6 ms |
| testler/t23_ozyineleme_spawn.zt | ok | ok | evet | evet | evet | 3.3 s / 6 ms |
| testler/t24_zaman_asimi.zt | ok | ok | evet | evet | evet | 3.7 s / 6 ms |
| zet-lang-source/array_test.zt | ok | ok | evet | evet | evet | 7.6 s / 8 ms |
| zet-lang-source/match_test.zt | ok | ok | evet | evet | evet | 2.7 s / 9 ms |
| zet-lang-source/module_test/main.zt | ok | ok | evet | evet | evet | 2.9 s / 2 ms |
| zet-lang-source/test_all.zt | ok | ok | evet | evet | evet | 6.3 s / 3355 ms |
| zet-setup/ornek.zt | ok | ok | evet | evet | evet | 2.9 s / 3 ms |
| zet-setup/runtime/run.zt | ok | ok | evet | evet | evet | 3.0 s / 3 ms |
| ornekler/01_taint_dogrulama.zt | ok | ok | evet | evet | evet | 3.0 s / 6 ms |

Sure: gercek taraf cargo ile derlemeyi de icerir; yorumlayici ayni programi derlemeden calistirir.
