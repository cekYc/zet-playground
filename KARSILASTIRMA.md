# Playground ile zet-compiler karsilastirmasi

Uretildi: `node scripts/compare.mjs` (2026-12-14 17:34:26 UTC)

- CLI: `zet-compiler 0.6.5`, `~\.cache\zet-playground\target-cli\release\zet-compiler.exe` (kaynak: playground-wasm (acbf359 Buyuk harfli degiskende metot cagrisini MethodCall olarak ayristir))
- Playground: `web/dist/zet_wasm.wasm` (tarayicinin yukledigi dosyanin aynisi), Node v24.20.0
- Karsilastirilan: CLI'nin stdout'u ve stderr'i (cargo'yu cagirmadan onceki her sey) ve uretilen `app.rs` ile playground'un ayni ciktilari, bayt bayt.

**Sonuc: 118/118 calistirmada birebir ayni.**

Bu calistirmanin CLI ciktilari `testler/beklenen/cli-expected.json` dosyasina yazildi. Tarayicida dogrulamak icin durum cubugundaki **CLI ile dogrula** dugmesi; komut satirinda `npm test` (CLI gerekmez).

\* Modul bulunamadiginda CLI mutlak dosya yolunu ve isletim sisteminin hata metnini yazar; playground'da gercek dosya sistemi olmadigi icin bu iki parca karsilastirmadan once normallestirildi (mesajin geri kalani ayni).

## Satir sonlari: LF

| Dosya | CLI sonucu | stdout | stderr | Rust kodu | Playground konumu |
|---|---|---|---|---|---|
| zet-lang-source/array_test.zt | hata yok | evet | evet | evet (4971 karakter) |  |
| zet-lang-source/backend_test.zt | hata yok | evet | evet | evet (5775 karakter) |  |
| zet-lang-source/backend_test2.zt | hata yok | evet | evet | evet (10705 karakter) |  |
| zet-lang-source/backend_test3.zt | hata yok | evet | evet | evet (6837 karakter) |  |
| zet-lang-source/match_test.zt | hata yok | evet | evet | evet (5375 karakter) |  |
| zet-lang-source/module_test/main.zt | hata yok | evet | evet | evet (5310 karakter) |  |
| zet-lang-source/module_test/utils/math.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/db.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/env.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/file.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/http.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/test_all.zt | hata yok | evet | evet | evet (55149 karakter) |  |
| zet-lang-source/web_app/server.zt | Parser erken durdu. Kalan kaynak: | evet | evet | uretilmedi (ikisinde de) | server.zt:20 (estimate) |
| zet-lang-source/web_app/std/db.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/web_app/std/env.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/web_app/std/file.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/web_app/std/http.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/ornek.zt | hata yok | evet | evet | evet (5620 karakter) |  |
| zet-setup/runtime/run.zt | hata yok | evet | evet | evet (4707 karakter) |  |
| zet-setup/runtime/std/db.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/runtime/std/env.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/runtime/std/file.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/runtime/std/http.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| ornekler/01_taint_dogrulama.zt | hata yok | evet | evet | evet (4929 karakter) |  |
| ornekler/02_taint_ihlali.zt | [ZET HATA] Taint (main): 'ad' lekeli (Untrusted) bir değişken! Kullanmadan önce `validate  | evet | evet | uretilmedi (ikisinde de) | 02_taint_ihlali.zt:7 (exact) |
| ornekler/03_taint_parametre.zt | [ZET HATA] Taint (isle): 'kopya' lekeli (Untrusted) bir değişken! Kullanmadan önce `valida | evet | evet | uretilmedi (ikisinde de) | 03_taint_parametre.zt:10 (exact) |
| ornekler/04_taint_temiz_veri.zt | [ZET HATA] Taint (main): 'sabit' zaten temiz (trusted) bir değişken. `validate` bloğu yaln | evet | evet | uretilmedi (ikisinde de) | 04_taint_temiz_veri.zt:6 (exact) |
| ornekler/05_determinizm.zt | [ZET HATA] Determinizm (zamanli_topla): 'zamanli_topla' fonksiyonu `deterministic` olarak  | evet | evet | uretilmedi (ikisinde de) | 05_determinizm.zt:10 (exact) |
| ornekler/06_call_anahtar_sozcugu.zt | [ZET HATA] Determinizm (main): `call kare(...)` hatalı: 'kare' saf (deterministic) bir fon | evet | evet | uretilmedi (ikisinde de) | 06_call_anahtar_sozcugu.zt:9 (exact) |
| ornekler/07_scope_spawn.zt | [ZET HATA] Scope (main): `spawn` yalnızca bir `scope` bloğu içinde kullanılabilir! Zombi s | evet | evet | uretilmedi (ikisinde de) | 07_scope_spawn.zt:13 (exact) |
| ornekler/08_tanimsiz_degisken.zt | [ZET HATA] Scope (alan): Tanımsız değişken: 'kare' | evet | evet | uretilmedi (ikisinde de) | 08_tanimsiz_degisken.zt:9 (exact) |
| ornekler/09_sozdizimi_hatasi.zt | Parser erken durdu. Kalan kaynak: | evet | evet | uretilmedi (ikisinde de) | 09_sozdizimi_hatasi.zt:10 (estimate) |
| ornekler/10_main_yok.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| ornekler/11_eksik_modul.zt | Modul okunamadi: "yardimcilar/metin.zt" - <isletim sistemi hata metni> | evet | evet\* | uretilmedi (ikisinde de) | 11_eksik_modul.zt:5 (exact) |
| ornekler/12_taint_zaman_asimi.zt | [ZET HATA] Taint (main): 'sehir' lekeli (Untrusted) bir değişken! Kullanmadan önce `valida | evet | evet | uretilmedi (ikisinde de) | 12_taint_zaman_asimi.zt:7 (exact) |
| testler/t01_aritmetik.zt | hata yok | evet | evet | evet (5996 karakter) |  |
| testler/t02_ondalik.zt | hata yok | evet | evet | evet (5648 karakter) |  |
| testler/t03_metin.zt | hata yok | evet | evet | evet (5684 karakter) |  |
| testler/t04_diziler.zt | hata yok | evet | evet | evet (8466 karakter) |  |
| testler/t05_struct_tuple_match.zt | hata yok | evet | evet | evet (6337 karakter) |  |
| testler/t06_result.zt | hata yok | evet | evet | evet (5379 karakter) |  |
| testler/t07_validate_girdi.zt | hata yok | evet | evet | evet (5944 karakter) |  |
| testler/t08_json.zt | hata yok | evet | evet | evet (6533 karakter) |  |
| testler/t09_panik_bolme.zt | hata yok | evet | evet | evet (4839 karakter) |  |
| testler/t10_panik_dizi.zt | hata yok | evet | evet | evet (4865 karakter) |  |
| testler/t11_scope_spawn.zt | hata yok | evet | evet | evet (5213 karakter) |  |
| testler/t12_rustc_return.zt | hata yok | evet | evet | evet (4775 karakter) |  |
| testler/t13_rustc_tip.zt | hata yok | evet | evet | evet (4751 karakter) |  |
| testler/t14_rustc_match.zt | hata yok | evet | evet | evet (4830 karakter) |  |
| testler/t15_tip_cikarimi.zt | hata yok | evet | evet | evet (5149 karakter) |  |
| testler/t16_ozyineleme.zt | hata yok | evet | evet | evet (5070 karakter) |  |
| testler/t17_async_ozyineleme.zt | hata yok | evet | evet | evet (4817 karakter) |  |
| testler/t18_main_arguman.zt | hata yok | evet | evet | evet (5038 karakter) |  |
| testler/t19_util_cagrilari.zt | hata yok | evet | evet | evet (5483 karakter) |  |
| testler/t20_rustc_const.zt | hata yok | evet | evet | evet (4731 karakter) |  |
| testler/t21_det_hazir_cagri.zt | hata yok | evet | evet | evet (4917 karakter) |  |
| testler/t22_buyuk_harf.zt | hata yok | evet | evet | evet (4763 karakter) |  |
| testler/t23_ozyineleme_spawn.zt | hata yok | evet | evet | evet (5556 karakter) |  |
| testler/t24_zaman_asimi.zt | hata yok | evet | evet | evet (5752 karakter) |  |

## Satir sonlari: CRLF

| Dosya | CLI sonucu | stdout | stderr | Rust kodu | Playground konumu |
|---|---|---|---|---|---|
| zet-lang-source/array_test.zt | hata yok | evet | evet | evet (4971 karakter) |  |
| zet-lang-source/backend_test.zt | hata yok | evet | evet | evet (5775 karakter) |  |
| zet-lang-source/backend_test2.zt | hata yok | evet | evet | evet (10705 karakter) |  |
| zet-lang-source/backend_test3.zt | hata yok | evet | evet | evet (6837 karakter) |  |
| zet-lang-source/match_test.zt | hata yok | evet | evet | evet (5375 karakter) |  |
| zet-lang-source/module_test/main.zt | hata yok | evet | evet | evet (5310 karakter) |  |
| zet-lang-source/module_test/utils/math.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/db.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/env.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/file.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/std/http.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/test_all.zt | hata yok | evet | evet | evet (55149 karakter) |  |
| zet-lang-source/web_app/server.zt | Parser erken durdu. Kalan kaynak: | evet | evet | uretilmedi (ikisinde de) | server.zt:20 (estimate) |
| zet-lang-source/web_app/std/db.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/web_app/std/env.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/web_app/std/file.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-lang-source/web_app/std/http.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/ornek.zt | hata yok | evet | evet | evet (5620 karakter) |  |
| zet-setup/runtime/run.zt | hata yok | evet | evet | evet (4707 karakter) |  |
| zet-setup/runtime/std/db.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/runtime/std/env.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/runtime/std/file.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| zet-setup/runtime/std/http.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| ornekler/01_taint_dogrulama.zt | hata yok | evet | evet | evet (4929 karakter) |  |
| ornekler/02_taint_ihlali.zt | [ZET HATA] Taint (main): 'ad' lekeli (Untrusted) bir değişken! Kullanmadan önce `validate  | evet | evet | uretilmedi (ikisinde de) | 02_taint_ihlali.zt:7 (exact) |
| ornekler/03_taint_parametre.zt | [ZET HATA] Taint (isle): 'kopya' lekeli (Untrusted) bir değişken! Kullanmadan önce `valida | evet | evet | uretilmedi (ikisinde de) | 03_taint_parametre.zt:10 (exact) |
| ornekler/04_taint_temiz_veri.zt | [ZET HATA] Taint (main): 'sabit' zaten temiz (trusted) bir değişken. `validate` bloğu yaln | evet | evet | uretilmedi (ikisinde de) | 04_taint_temiz_veri.zt:6 (exact) |
| ornekler/05_determinizm.zt | [ZET HATA] Determinizm (zamanli_topla): 'zamanli_topla' fonksiyonu `deterministic` olarak  | evet | evet | uretilmedi (ikisinde de) | 05_determinizm.zt:10 (exact) |
| ornekler/06_call_anahtar_sozcugu.zt | [ZET HATA] Determinizm (main): `call kare(...)` hatalı: 'kare' saf (deterministic) bir fon | evet | evet | uretilmedi (ikisinde de) | 06_call_anahtar_sozcugu.zt:9 (exact) |
| ornekler/07_scope_spawn.zt | [ZET HATA] Scope (main): `spawn` yalnızca bir `scope` bloğu içinde kullanılabilir! Zombi s | evet | evet | uretilmedi (ikisinde de) | 07_scope_spawn.zt:13 (exact) |
| ornekler/08_tanimsiz_degisken.zt | [ZET HATA] Scope (alan): Tanımsız değişken: 'kare' | evet | evet | uretilmedi (ikisinde de) | 08_tanimsiz_degisken.zt:9 (exact) |
| ornekler/09_sozdizimi_hatasi.zt | Parser erken durdu. Kalan kaynak: | evet | evet | uretilmedi (ikisinde de) | 09_sozdizimi_hatasi.zt:10 (estimate) |
| ornekler/10_main_yok.zt | [Zet Hata] 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalid | evet | evet | uretilmedi (ikisinde de) | - |
| ornekler/11_eksik_modul.zt | Modul okunamadi: "yardimcilar/metin.zt" - <isletim sistemi hata metni> | evet | evet\* | uretilmedi (ikisinde de) | 11_eksik_modul.zt:5 (exact) |
| ornekler/12_taint_zaman_asimi.zt | [ZET HATA] Taint (main): 'sehir' lekeli (Untrusted) bir değişken! Kullanmadan önce `valida | evet | evet | uretilmedi (ikisinde de) | 12_taint_zaman_asimi.zt:7 (exact) |
| testler/t01_aritmetik.zt | hata yok | evet | evet | evet (5996 karakter) |  |
| testler/t02_ondalik.zt | hata yok | evet | evet | evet (5648 karakter) |  |
| testler/t03_metin.zt | hata yok | evet | evet | evet (5684 karakter) |  |
| testler/t04_diziler.zt | hata yok | evet | evet | evet (8466 karakter) |  |
| testler/t05_struct_tuple_match.zt | hata yok | evet | evet | evet (6337 karakter) |  |
| testler/t06_result.zt | hata yok | evet | evet | evet (5379 karakter) |  |
| testler/t07_validate_girdi.zt | hata yok | evet | evet | evet (5944 karakter) |  |
| testler/t08_json.zt | hata yok | evet | evet | evet (6533 karakter) |  |
| testler/t09_panik_bolme.zt | hata yok | evet | evet | evet (4839 karakter) |  |
| testler/t10_panik_dizi.zt | hata yok | evet | evet | evet (4865 karakter) |  |
| testler/t11_scope_spawn.zt | hata yok | evet | evet | evet (5213 karakter) |  |
| testler/t12_rustc_return.zt | hata yok | evet | evet | evet (4775 karakter) |  |
| testler/t13_rustc_tip.zt | hata yok | evet | evet | evet (4751 karakter) |  |
| testler/t14_rustc_match.zt | hata yok | evet | evet | evet (4830 karakter) |  |
| testler/t15_tip_cikarimi.zt | hata yok | evet | evet | evet (5149 karakter) |  |
| testler/t16_ozyineleme.zt | hata yok | evet | evet | evet (5070 karakter) |  |
| testler/t17_async_ozyineleme.zt | hata yok | evet | evet | evet (4817 karakter) |  |
| testler/t18_main_arguman.zt | hata yok | evet | evet | evet (5038 karakter) |  |
| testler/t19_util_cagrilari.zt | hata yok | evet | evet | evet (5483 karakter) |  |
| testler/t20_rustc_const.zt | hata yok | evet | evet | evet (4731 karakter) |  |
| testler/t21_det_hazir_cagri.zt | hata yok | evet | evet | evet (4917 karakter) |  |
| testler/t22_buyuk_harf.zt | hata yok | evet | evet | evet (4763 karakter) |  |
| testler/t23_ozyineleme_spawn.zt | hata yok | evet | evet | evet (5556 karakter) |  |
| testler/t24_zaman_asimi.zt | hata yok | evet | evet | evet (5752 karakter) |  |

