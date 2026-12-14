# Zet Playground

Zet kodunu tarayıcıda yaz, derleyicinin denetimlerini anında gör: **taint (leke) analizi**, determinizm ve kapsam. **▶ Çalıştır** ile programı tarayıcıda çalıştır. Derleyicinin ön ucu (parser, analizler, kod üretici) ve bir Zet yorumlayıcısı WebAssembly'ye derlendi. Sunucu yok, her şey tarayıcıda çalışıyor.

**Canlı:** https://cekyc.github.io/zet-playground/ (kurulum gerekmez)

Doğrulama sayfası: https://cekyc.github.io/zet-playground/#dogrula. Bütün örnekleri tarayıcıda derler ve çalıştırır, sonra gerçek `zet-compiler` çıktılarıyla karşılaştırır.

## Yerelde açmak

Derleyici ve örnek depolar `kaynak/` altında alt modül olarak duruyor. Bu yüzden depoyu alt modülleriyle birlikte klonlamak gerekiyor:

```powershell
git clone --recurse-submodules https://github.com/cekYc/zet-playground.git
```

```powershell
cd zet-playground; npm run build; npm start
```

Gerekenler: Rust (rustup) ve Node 18+. `npm run build` WASM'ı ve arayüzü `web/dist/` klasörüne derler; `wasm32-unknown-unknown` hedefi yoksa onu kendisi kurar. `npm start` siteyi `http://localhost:5178` adresinde açar; port doluysa sıradaki boş portu kullanır.

## Ne var

- **Editör (CodeMirror 6):** Zet için sözdizimi renklendirme. Yazarken otomatik derlenir (Ctrl+Enter ile elle de derlenir).
- **Satır içi hatalar:** Hatalı ifadenin altı çizilir, satırın altında mesaj gösterilir. Taint, determinizm, kapsam, sözdizimi, modül ve `main` hataları kapsanır. Modüllerdeki hatalar, modülün salt okunur sekmesinde gösterilir.
- **Örnekler:**
  - `ornekler/`: playground için yazılmış, her denetimi gösteren 12 dosya.
  - `zet-lang-source` ve `zet-setup` depolarındaki bütün `.zt` dosyaları.
  - Boş bir sayfa. Bütün örneklerde `std/` modülleri import edilebilir.
- **Sekmeler:**
  - Denetimler
  - CLI çıktısı: `zet-compiler`'ın yazacağı satırlar, birebir.
  - Üretilen Rust: CLI'nin `.zet/runtime/src/app.rs` dosyasına yazdığı kod.
  - Fonksiyonlar: det/nondet ayrımı ve Untrusted parametreler.
  - AST
- **▶ Çalıştır** (Ctrl+Shift+Enter): Programı tarayıcıda, ayrı bir iş parçacığında (Web Worker) çalışan yorumlayıcıyla çalıştırır.
  - Çıktı canlı akar; sonsuz döngü **Durdur** ile kesilir.
  - `input()` için "Program girdisi" kutusu var: her satır bir çağrıya gider, girdi bitince gerçek programdaki gibi boş satır okunur.
  - `main(girdi: Untrusted)` için bir argüman alanı var.
  - Panikler Rust'ınkiyle aynı mesajla stderr'e yazılır ve editörde ilgili satır işaretlenir.
  - rustc'nin reddedeceği programlar (codegen'in ürettiği Rust derlenmiyorsa) "rustc bu programı derlemez" diye bildirilir.
- **CLI ile doğrula** (durum çubuğunda): Bütün örnekleri bu tarayıcıda derler ve çalıştırır. Sonuçları komut satırı derleyicisinin çıktısıyla ve gerçek `cargo run` çıktısıyla bayt bayt karşılaştırır. Beklenen çıktılar `testler/beklenen/` altında, depoda duruyor.

Yorumlayıcının gerçek `zet run` ile nasıl karşılaştırıldığı ve sınırları için [RAPOR.md](RAPOR.md) ile [CALISTIRMA.md](CALISTIRMA.md)'ye bak.

## Komutlar

```powershell
npm run build
```
WASM'ı ve arayüzü derler; sonuç `web/dist/` klasörüne yazılır.

```powershell
npm test
```
"CLI ile doğrula" düğmesinin Node karşılığı. `web/dist/` içindeki WASM'ı `testler/beklenen/` altındaki gerçek CLI ve `cargo run` çıktılarıyla karşılaştırır: 51 örnek derlenir, 31 program çalıştırılır. CLI ya da cargo gerekmez.

```powershell
npm run build:cli
```
Karşılaştırma için referans `zet-compiler`'ı derler. Kaynak, `kaynak/zet-lang-source` alt modülünün çekili olduğu commit; playground'un WASM'ı da ondan derlenir (şu an `main`: v0.6.5 ve hata düzeltmeleri, `RAPOR.md` Bölüm 5). Değiştirilmemiş v0.6.5 ile karşılaştırmak için `npm run build:cli -- v0.6.5`.

```powershell
npm run compare
```
Playground'u `zet-compiler` ile karşılaştırır. Sonucu `KARSILASTIRMA.md` dosyasına, CLI çıktılarını da `testler/beklenen/cli-expected.json` dosyasına yazar.

```powershell
npm run run-compare
```
Yorumlayıcıyı gerçek çalıştırmayla karşılaştırır: aynı programları `zet-compiler` ile (`cargo run --release`) ve yorumlayıcıyla, aynı girdiyle çalıştırır. Sonucu `CALISTIRMA.md` dosyasına, gerçek çıktıları da `testler/beklenen/run-expected.json` dosyasına yazar. İlk çalıştırmada her klasör için tokio, axum ve sqlx derlenir (klasör başına yaklaşık 1 dakika).

```powershell
npm run check -- ornekler/02_taint_ihlali.zt
```
WASM derleyiciyi komut satırında çalıştırır (`--run --stdin girdi.txt` ile programı da çalıştırır).

Büyük çıktılar depo klasöründe değil, `~/.cache/zet-playground` altında tutulur (Windows'ta `%USERPROFILE%\.cache\zet-playground`; `ZET_PLAYGROUND_CACHE` ile değiştirilebilir). Böylece eşitlenen bir klasörde (OneDrive gibi) derleme çıktısı birikmez:
- `target-wasm`, `target-cli`: Rust derleme çıktıları
- `node`: node_modules (CodeMirror, esbuild, Geist fontu)
- `compare`, `run`: karşılaştırma kopyaları (`run` altında gerçek programların cargo derleme çıktıları)
- `zet-cli-reference`: referans CLI için git worktree

## Klasörler

| Yol | İçerik |
|---|---|
| `kaynak/` | Alt modüller: `zet-lang-source` (`main` dalı, playground'un derlendiği derleyici) ve `zet-setup` (örnekler ve gerçek çalıştırma için çalışma zamanı) |
| `wasm/` | Rust sarmalayıcısı (`zet-wasm`). Derleyiciyi kütüphane olarak kullanır, C ABI ile dışa açılır (wasm-bindgen yok). `interp.rs`: yorumlayıcı. |
| `web/src/` | Arayüz: `main.js`, `zet-lang.js` (dil ve tema), `zet-wasm.js` (yükleyici; tarayıcı ve Node'da aynı), `run-worker.js` (çalıştırma iş parçacığı), `dogrula.js` (karşılaştırma; tarayıcı ve `npm test` aynı kodu kullanır) |
| `web/dist/` | Derlenmiş statik site (`npm run build` üretir, depoda yok) |
| `ornekler/` | Denetimleri gösteren örnek programlar |
| `testler/` | `calisma/`: yorumlayıcı testleri (gerçek çıktıyla karşılaştırılır; `.stdin`, `.args` girdileri); `girdi/`: örneklerin girdileri; `beklenen/`: gerçek CLI ve `cargo run` çıktıları |
| `scripts/` | `build`, `build-cli`, `serve`, `compare`, `run-compare`, `dogrula`, `zet-wasm` betikleri |
| `.github/workflows/` | `pages.yml`: her push'ta derler, `npm test` ile doğrular, `main` dalını GitHub Pages'e yayınlar |

## Derleyicide yapılan değişiklik

Değişiklikler [cekYc/zet-lang-source](https://github.com/cekYc/zet-lang-source) deposunda. `playground-wasm` dalında yapıldı ve [PR #1](https://github.com/cekYc/zet-lang-source/pull/1) ile `main`'e birleştirildi (`fb075a0`). Ayrıntılar [RAPOR.md](RAPOR.md)'de.

1. **`Cargo.toml`**
   - tokio, reqwest, axum, sqlx, tower-lsp ve tower-http, varsayılan olarak açık `cli` özelliğinin arkasına alındı.
   - İki ikili (`zet-compiler`, `app`) `required-features = ["cli"]` ile işaretlendi.
   - Varsayılan derleme önceki gibi davranıyor.
2. **`src/lib.rs` (yeni):** `ast`, `parser`, `analysis` ve `codegen` modüllerini kütüphane olarak dışa açıyor, ayrıca `VERSION` sabitini tanımlıyor. `cargo build --lib --no-default-features --target wasm32-unknown-unknown` ile derleniyor.
3. **`src/parser.rs`:** `parse_statement` ve `parse_top_level` fonksiyonları `pub` yapıldı. Playground satır ve sütunu bulmak için bunları kullanıyor.
4. **v0.6.5 hata düzeltmeleri** (7 ayrı commit, `5f03dee`..`acbf359`). Zet denetimlerinden geçen ama rustc'de derlenmeyen programları düzeltiyorlar:
   - `Util.now()` → `Util::now()`
   - `let s = m[1]` → `.clone()`
   - `nondet` özyineleme → `Box::pin`
   - `scope` içinde değer döndüren `spawn`
   - `det` fonksiyonda `Util.to_float`/`DB.log`
   - `{ timeout: N }` yazımının ayrıştırılması
   - büyük harfli değişkende metot çağrısı

   Son ikisi taint analizinin gördüğünü de değiştiriyor. Ayrıntı ve gerekçeler: `RAPOR.md` Bölüm 4.4 ve 5.

## Lisans

[CC BY-NC-SA 4.0](LICENSE), derleyiciyle aynı lisans. Playground derleyiciden türetilmiş bir çalışma. Derlenen site CodeMirror 6 ve Lezer'i (MIT) ve Geist fontlarını (OFL 1.1) içerir. Lisans metinlerini `npm run build` sitenin içine yazar: `ucuncu-taraf-lisanslari.txt` ve `fonts/OFL.txt`.
