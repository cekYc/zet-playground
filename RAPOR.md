# Zet Playground: rapor

14 Aralık 2026 · derleyici: `cekYc/zet-lang-source` v0.6.5 (`5948fc6`) ve düzeltmeleri, `main` (`fb075a0`)

## Özet

- **A tamam.** `npm start` ile yerelde açılıyor. Derleyicinin ön ucu (parser, ast, üç analiz, codegen) WASM olarak tarayıcıda çalışıyor. Hatalar ilgili satırda gösteriliyor; üretilen Rust kodu ve CLI çıktısı da görülebiliyor.
- **B tamam (Eray'ın seçimi).** ▶ Çalıştır, programı tarayıcıda bir Zet yorumlayıcısıyla (WASM, Web Worker) çalıştırıyor. Bölüm 4'te anlatılıyor.
- **Doğrulama, A (derleyici çıktısı):** Playground, komut satırındaki `zet-compiler` ile bayt bayt aynı. Node'da 118/118 çalıştırma (59 dosya × LF/CRLF), tarayıcının kendisinde de bütün örnekler (51/51). Ayrıntı: [KARSILASTIRMA.md](KARSILASTIRMA.md).
- **Doğrulama, B (çalıştırma):** Yorumlayıcı ile gerçek `zet run` (`cargo run --release`) aynı girdilerle karşılaştırıldı: **31/31 program aynı** (25 normal çalışma, 2 panik, 4 rustc reddi). Tarayıcının kendisinde de 31/31. Ayrıntı: [CALISTIRMA.md](CALISTIRMA.md).
- **Yayın:** Playground [cekYc/zet-playground](https://github.com/cekYc/zet-playground) deposunda, https://cekyc.github.io/zet-playground/ adresinde. GitHub Actions her push'ta siteyi kaynaktan derliyor, `npm test` ile doğruluyor ve sonra yayınlıyor (Bölüm 9).
- **Derleyici değişikliği:** 8 commit (Bölüm 5). `playground-wasm` dalında yapıldı ve [PR #1](https://github.com/cekYc/zet-lang-source/pull/1) ile [cekYc/zet-lang-source](https://github.com/cekYc/zet-lang-source) deposunun `main` dalına birleştirildi (`fb075a0`).
  1. Ön ucu kütüphane olarak açan küçük değişiklik (3 dosya).
  2. Eray'ın onayıyla, B sırasında bulunan 7 hatanın düzeltmesi, her biri ayrı bir commit (Bölüm 4.4). v0.6.5'te Zet denetimlerinden geçen ama rustc'de derlenmeyen programlar vardı: `Util.*`, `Console.read`, `DB.log`, `HTTP.get`, `let s = m[1]`, `nondet` özyineleme, `det` fonksiyonda `Util.to_float`/`DB.log`, büyük harfli değişkende metot ve `scope` içinde değer döndüren `spawn`. `{ timeout: N }` yazımı da hiç ayrıştırılamıyordu. Bunların hepsi artık derlenip çalışıyor. Depodaki `test_all.zt` de artık derleniyor.
  3. Sonuncusu (`scope` içinde `spawn`) onay verdiğin listede yoktu; düzeltirken buldum. Ayrı bir commit (`00f2c50`); diğerleriyle birlikte `main`'e birleştirildi.
- **Denetimlerdeki bilinçli değişiklik:** İki düzeltme taint analizinin gördüğü şeyi değiştiriyor. `{ timeout: N }` ile okunan `Console.read`/`HTTP.get` sonucu ve büyük harfli bir değişkenden metotla türetilen değer artık lekeli sayılıyor. Önceden bu kodlar ya ayrıştırılamıyor ya da taint analizinden "temiz" geçiyordu (Bölüm 5).

## 1. Bulgular

**`codegen.rs` ne üretiyor?** Tek bir Rust kaynak dosyası. İçeriği:
- Gömülü bir çalışma zamanı başlangıcı: `Untrusted`, `Console`, `HTTP`, `Util`, `input`, `ZetAdd`/`ZetMul` trait'leri.
- Her Zet fonksiyonu için bir Rust fonksiyonu. `nondet` olanlar `async fn` oluyor; `det` olanlar düz `fn`.
- `main` için bir giriş: `#[tokio::main]`, ya da `det main` ise düz `fn main`.
- `@get`/`@post` gibi öznitelikler için bir axum router (`_zet_build_router`).

codegen tokio ve axum'u yalnızca **metin olarak** yazıyor, bu crate'lere kendisi bağımlı değil.

**Bir Zet programı nasıl çalışıyor?** `zet run x.zt` şu adımları izliyor:
1. nom ile ayrıştırma
2. `import`'ları diskten çözme
3. Her fonksiyon için Determinizm → Taint → Scope denetimi; **ilk hatada `exit(1)`**
4. codegen
5. Üretilen kodu `.zet/runtime/src/app.rs` dosyasına yazma ve çalışma zamanı `Cargo.toml`'unu (`ZET_RUNTIME_DIR`) kopyalama
6. `cargo run --release --bin app`

Yani bir Zet programını çalıştırmak için Rust araç zinciri gerekiyor ve ilk derlemede tokio, axum, sqlx ve reqwest de derleniyor.

**wasm32'ye ne derlenebiliyor?**
- Derlenebilenler: `parser.rs`, `ast.rs`, `analysis/*` ve `codegen.rs`. Bunlar yalnızca nom ve std kullanıyor.
- Derlenemeyenler:
  - `main.rs`: dosya sistemi, process, LSP için tokio
  - `lsp.rs`: tower-lsp
  - `package.rs` ve `registry.rs`: ağ ve dosya sistemi
  - `app.rs`: çalışma zamanının kendisi

Crate olduğu gibi derlenmiyor, çünkü bağımlılıklar koşulsuz. Bunu `cli` özelliği ile çözdüm.

**Derleyicide ve depoda göze çarpanlar**

1. **Uyarı yok.** Taint ihlalleri de dahil her bulgu bir hata. CLI ilk hatada duruyor, kalan fonksiyonlara bakmıyor.
2. **AST'de konum bilgisi yok.** Hata mesajlarında satır geçmiyor. LSP prototipi bu yüzden bütün tanılamaları `Range::default()` ile 0:0'a koyuyor. LSP'nin analiz sırası da CLI'dan farklı: LSP determinizm → scope → taint sırasını kullanıyor, CLI ise determinizm → taint → scope.
3. **Sözdizimi hataları çok kaba.**
   - `parse_program`, `many1` kullanıyor; bu yüzden hata çoğu zaman "Parser erken durdu" olarak çıkıyor ve hatalı satır değil, hatalı **fonksiyonun başı** gösteriliyor.
   - İlk öğe hiç ayrışmazsa `Syntax hatasi:` mesajı nom hatasının Debug çıktısını, yani dosyanın geri kalanının tamamını basıyor.
4. **`web_app/server.zt` v0.6.5'te derlenmiyor.** DOCS.md'nin 475. satırı `validate` için bir `fail:` dalı belgeliyor, ama parser yalnızca `success:` kabul ediyor (`parse_validate`, ve `on_fail` her zaman boş). Playground bu dosyada hatayı CLI ile aynı biçimde veriyor ve tahmini konum olarak doğru satırı (20, `fail:`) gösteriyor.
5. **Modüllerde kalan kaynak sessizce atılıyor.** `resolve_imports`, modül dosyalarında `parse_program`'ın kalan girdisini kontrol etmiyor. Bir modülün ortasında sözdizimi hatası varsa, dosyanın geri kalanı hata vermeden yok sayılıyor. Ana dosyada bu kontrol var.
6. **`main` yoksa codegen `process::exit(1)` çağırıyor.** Bu bir kütüphane fonksiyonu için alışılmadık bir durum ve WASM'da çökmeye yol açar. Sarmalayıcı aynı koşulu önceden kontrol ediyor.
7. **Depodaki örneklerin hiçbiri bir denetim hatası göstermiyor.** Hepsi geçerli program, ya da `main`'siz kütüphane. Taint'i göstermek için `ornekler/` altına 12 örnek yazdım.

## 2. Programı çalıştırma seçenekleri

| | Artıları | Eksileri |
|---|---|---|
| **A. Yalnızca denetimler ve üretilen kod** (yapıldı) | Tamamen tarayıcıda çalışır, statik barındırılabilir (zet-lang sitesine, Vercel'e eklenebilir). Güvenlik riski ve sunucu maliyeti yok. Davranış CLI ile birebir aynı. | Program çıktısı görülmez. |
| **B. A'ya ek olarak WASM içinde bir yorumlayıcı** (seçildi, yapıldı: Bölüm 4) | Anında çalışır, statik kalır, tarayıcının sanal ortamında güvenlidir. `input()` bir giriş kutusuna bağlanabilir. | Dilin anlamını AST üzerinde ikinci kez yazmak gerekir: `ZetAdd` ile metin birleştirme, `Result`/`catch`, struct'lar, `match`, `spawn`/`scope`. Gerçek davranıştan (codegen + rustc) sapabilir. `__rust__`, `HTTP.get` (CORS), DB ve axum sunucuları çalışamaz. Dil her değiştiğinde yorumlayıcının da güncellenmesi gerekir. |
| **C. Sunucuda, yalıtılmış ortamda gerçek derleyici ile cargo** | Anlam birebir gerçek olur: `__rust__`, tokio ve sqlx dahil her şey çalışır. | Sunucu gerekir, statik barındırma olmaz. Her çalıştırma saniyeler sürer, ilk derleme dakikalar. `__rust__` keyfi yerel kod demek, bu yüzden ağı kapalı, CPU/bellek/süre sınırlı, güçlü bir yalıtım (container ya da gVisor/Firecracker) şart. İşletme maliyeti ve kötüye kullanım riski var. |

**Önerim B**, dilin saf alt kümesiyle sınırlı olarak:
- det/nondet fonksiyonlar, aritmetik, metin işlemleri, diziler, struct'lar, `match`, döngüler, `validate`, `Result`/`catch`
- `input` için bir giriş kutusu
- desteklenmeyen özelliklerde açık bir mesaj

Gerekçem: playground'un amacı ziyaretçiye hiçbir şey kurmadan dili ve taint analizini göstermek; bunun için de statik, ucuz ve güvenli olmalı. Gerçek davranıştan sapmayı, örnekleri CLI'da (C'deki gibi cargo ile) çalıştırıp çıktıları yorumlayıcıyla karşılaştıran testlerle yakalarız; bu, buradaki `compare.mjs`'in devamı olur. C, "tam çalıştırma" gerekirse daha sonra eklenebilir.

## 3. Yapılanlar (A)

```
tarayici: CodeMirror editor ──> zet-wasm.js ──> zet_wasm.wasm
                                                 ├─ zet-runtime (lib, --no-default-features)
                                                 │    parser · ast · analysis · codegen   (main, fb075a0)
                                                 └─ wasm/src: driver (main.rs'in akisi, sanal dosya sistemi)
                                                              locate (satir/sutun bulma)
                                                              interp (yorumlayici, B: Bolum 4)
```

- **`wasm/src/driver.rs`:** `main.rs`'deki `execute` akışının kopyası. Sıra, mesaj metinleri ve durma noktaları aynı; dosya sistemi yerine sanal dosyalar kullanılıyor. `resolve_imports`, `merge_toplevels` ve `extract_functions` mantığı main.rs'den kopyalandı, çünkü main.rs bir ikili ve kütüphane olarak kullanılamıyor.
- **`wasm/src/locate.rs`:** Konum bulma. Derleyici satır bilgisi vermediği için:
  1. Fonksiyonun ve her deyimin kaynak aralığı, derleyicinin kendi `parse_top_level` ve `parse_statement` fonksiyonlarıyla bulunuyor.
  2. Hatayı veren analizör, gövdenin "ilk k deyimi" ile tekrar tekrar çalıştırılıyor. Aynı mesajın ilk çıktığı deyim, hatalı deyim oluyor.
  3. O deyimin içinde mesajdaki ad aranıyor (`'x'`, `call f`, `spawn` gibi).

  Mesaj metni derleyicininkiyle aynı kalıyor; yalnızca konum ekleniyor. Her konuma bir kesinlik etiketi veriliyor:
  - `tam konum`: hatalı ad ya da anahtar sözcük bulundu
  - `deyim`: hatalı deyim bulundu
  - `fonksiyon`: yalnızca fonksiyon bulunabildi
  - `tahmini konum`: sözdizimi hatalarında, CLI'nin verdiği fonksiyon başının ötesinde, gövde deyim deyim taranarak bulunan ilk ayrışmayan yer
- **WASM arayüzü:** wasm-bindgen kullanılmadı, düz C ABI var (`zet_alloc`, `zet_compile`, `zet_result_ptr/len`). Ek araç gerekmiyor. WASM dosyası A'da 397 KB'tı, yorumlayıcıyla birlikte 540 KB. 1379 satırlık `test_all.zt` yaklaşık 16 ms'de, küçük bir hatalı dosya konum bulma dahil yaklaşık 0,2 ms'de derleniyor.
- **Arayüz:** zet-lang sitesinin renkleri ve Geist fontu kullanıldı. Var olanlar:
  - satır içi hata kutuları
  - modüller için salt okunur sekmeler
  - CLI çıktısı (ANSI renkleriyle), üretilen Rust kodu, fonksiyon listesi (det/nondet, Untrusted parametreler), AST
  - "Tüm hatalar" seçeneği: CLI'nin ulaşmadığı fonksiyonları da denetler; bunlar soluk ve "CLI bu hataya ulaşmaz" notuyla gösterilir
  - Ekran dar olduğunda (telefon) editör ve çıktı alt alta diziliyor.

## 4. B: tarayıcıda yorumlayıcı

### 4.1 Nasıl çalışıyor

- **`wasm/src/interp.rs`:** Derleyicinin denetimlerinden ve codegen'den geçmiş AST'yi doğrudan çalıştırıyor. Gerçek `zet run`, codegen'in ürettiği Rust programını `cargo run --release` ile çalıştırır; yorumlayıcı o programın davranışını taklit ediyor:
  - Değerler Rust'taki gibi kopyalanıyor (değer semantiği), bloklar kapsam açıyor. `for`, codegen'in ürettiği döngüyle aynı: başlangıç, bitiş ve adım bir kez hesaplanıyor, gövde döngü değişkenini değiştirebiliyor.
  - `i64` aritmetiği `--release`'teki gibi sarmalıyor. Sıfıra bölme, `i64::MIN / -1` ve dizi sınırı aşımı Rust'ın panik mesajlarıyla duruyor.
  - `+` ve `*` codegen'in `ZetAdd`/`ZetMul` kurallarına uyuyor (`"a" + 1` geçerli, `1 + "a"` değil).
  - `f64` ve diğer değerler Rust'ın `{}` biçimiyle yazılıyor; yorumlayıcı da Rust olduğu için birebir aynı (örneğin `0.30000000000000004`, `inf`, `NaN`).
  - `validate`, `input`/`inputln`, `json()` gerçek programla aynı metinleri, ANSI renk kodları dahil, yazıyor. `[VALIDATE FAIL]` stderr'e gidiyor.
  - `Result`/`error()`/`catch`/`?`, struct'lar, tuple'lar, `match`, modüller ve `main(girdi: Untrusted)` destekleniyor.
- **Girdi:** "Program girdisi" kutusundaki her satır bir `input()`'a gidiyor. Girdi bitince gerçek programdaki gibi boş satır okunuyor (EOF).
- **Web Worker:** Program ayrı bir iş parçacığında çalışıyor. Çıktı canlı akıyor, sonsuz döngü **Durdur** ile kesiliyor. Ayrıca bir adım sınırı (200 milyon), bir çıktı sınırı (2 MB) ve bir özyineleme derinliği sınırı (2000) var.
- **Konum:** Panik, rustc ve "desteklenmiyor" durumlarında editördeki satır turuncu işaretleniyor (A'daki deyim konum haritası kullanılıyor).

### 4.2 rustc'nin reddedeceği programlar

Zet denetimlerinden geçen her program gerçekten derlenmiyor: codegen'in ürettiği Rust kodunu rustc reddedebiliyor. Yorumlayıcı bu durumları "rustc bu programı derlemez" diye bildiriyor; gerçek programla aynı sonuç bu.

- **Çalıştırmadan önce (kesin):**
  - bilinmeyen fonksiyon (E0425)
  - `Util`, `Console`, `DB`, `HTTP` tiplerinde olmayan bir fonksiyon (E0599)
  - kapsayıcı olmayan `match` (E0004)
  - her yolda `return` olmayan fonksiyon (E0308)
  - `println`'e birden fazla argüman
  - bilinmeyen struct
- **Çalışırken (yalnızca çalışan yolda):**
  - tip uyumsuzlukları (E0308/E0277/E0369)
  - taşınmış değeri yeniden kullanmak (E0382)
  - `const`'a atama (E0384)

  Bu durumda o ana kadarki çıktı soluklaştırılıyor ve "gerçekte oluşmaz" notu gösteriliyor.

### 4.3 Doğrulama: gerçek `zet run` ile karşılaştırma

`npm run run-compare` her programı iki kez çalıştırıyor:
- **gerçek:** `main`'den (`fb075a0`) derlenen `zet-compiler` (playground'un WASM'ıyla aynı kaynak) ve `cargo run --release`, çalışma zamanı `kaynak/zet-setup/runtime`
- **yorumlayıcı:** tarayıcının yüklediği `web/dist/zet_wasm.wasm`

İkisine de aynı stdin ve argümanlar veriliyor. Durum (ok/panic/rustc), stdout ve stderr bayt bayt karşılaştırılıyor. Programlar:
- `testler/calisma/` altındaki 24 test: aritmetik ve taşma, ondalık sayılar, metin, diziler ve dizi elemanları, struct/tuple/match, Result, input/validate/EOF, json, iki panik, spawn, dört rustc durumu, tip çıkarımı, `det` ve `nondet` özyineleme, `main` argümanı, `Util`/`DB`/`Console` çağrıları (`det` fonksiyondan da), büyük harfli değişken, `scope` içinde değer döndüren `spawn`, `{ timeout: N }`
- depodan `array_test`, `match_test`, `module_test`, `test_all`, `ornek`, `run`
- `ornekler/01`

**Sonuç: 31/31 program aynı.** Dağılım: 25 normal çalışma (stdout ve stderr bayt bayt aynı), 2 panik (mesaj aynı), 4 rustc reddi (durum aynı). Tek istisna `spawn` içeren programlar (`t11`, `test_all`): satırlar aynı, sırası gerçek programda değişebildiği için sıra karşılaştırılmadı. Tarayıcıdaki "CLI ile doğrula" aynı karşılaştırmayı gerçek çıktılarla (`web/dist/run-expected.json`) tarayıcının kendisinde yapıyor: 31/31.

Bölüm 4.4'teki düzeltmelerden önce bu programların 8'i gerçekte derlenmiyordu ve yorumlayıcı da öyle bildiriyordu. O zamanki karşılaştırma da aynıydı (29/29): gerçek hata kodları yorumlayıcının bildirdikleriyle örtüşüyordu. Düzeltmelerden sonra hepsi gerçekte derlenip çalışıyor ve çıktıları yorumlayıcıyla bayt bayt aynı. Bunlara 1379 satırlık `test_all.zt` de dahil.

Karşılaştırma bir hatayı da ortaya çıkardı: ilk turda `let satir = m[1]` yorumlayıcıda çalışıyor ama gerçekte derlenmiyordu (E0507). Önce yorumlayıcıya taşıma kuralı eklendi, sonra kod üreticide düzeltildi.

Karşılaştırmada üç şey normalleştiriliyor:
- `Util.now` içeren zaman satırlarındaki sayılar
- panik başlığındaki `src\app.rs:satır:sütun` ve iş parçacığı kimliği. Rust artık `thread 'main' (39804) panicked` yazıyor; yorumlayıcı ikisini de bilemez.
- cargo/rustc'nin derleme uyarıları (programın çıktısı değil)

Sunucu başlatan örnekler (`backend_test*`, `web_app`) gerçek tarafta sonsuza dek beklediği için karşılaştırmaya alınmadı. Yorumlayıcıda bunlar `__rust__` nedeniyle "desteklenmiyor" diyor.

### 4.4 B sırasında bulunan derleyici hataları (v0.6.5) ve düzeltmeleri

İlk sekizinin düzeltmesi ayrı birer commit; `playground-wasm` dalında yapıldı ve `main`'e birleştirildi. Testleri `testler/calisma/` altında.

1. **Noktalı çağrılar derlenmiyordu** (`5f03dee`). codegen `call Util.now()` için `Util.now()` yazıyordu; doğrusu `Util::now()` (E0599). `Util.to_int`, `Console.read`, `DB.log`, `HTTP.get` de aynıydı. Test: `t19`.
2. **`{ timeout: N }` yazımı hiç ayrıştırılamıyordu** (`9eadbb2`). `parse_primary` düz çağrıyı önce deniyordu; `call X.y()` kısmı alınınca `{ timeout... }` artakalıyor ve sözdizimi hatası çıkıyordu. Sıra değiştirildi. Yazım böylece ilk kez kullanılabilir oldu. Bu yüzden taint analizi de güncellendi: bu yazımla çağrılan `Console.read`/`HTTP.get` de lekeli kaynak sayılıyor, yoksa sonuçları analizden "temiz" geçerdi. Test: `t24`; taint örneği: `ornekler/12`.
3. **Depodaki `test_all.zt` derlenmiyordu.** Sebebi 1. madde: cargo aşaması 20'den fazla E0599 ile duruyordu. Artık derlenip sonuna kadar çalışıyor.
4. **Dizi elemanını değer olarak kullanmak derlenmiyordu** (`9e54ce5`). `let s = m[1]` (`m` dizi dizisi, metin ya da struct dizisi) E0507 veriyordu. Artık indeksli erişim içeren yerler değer olarak kullanılınca `.clone()` ekleniyor: `m[1].clone()`, `m[0][1].clone()`, `noktalar[0].ad.clone()`. Metot alıcısı yer olarak kalıyor; `m[0].push(5)` dizideki elemanı değiştirmeye devam ediyor. Test: `t04`.
5. **`nondet` özyineleme derlenmiyordu** (`6a36382`). `nondet` fonksiyonlar `async fn` oluyor ve Rust'ta async özyineleme kutulama gerektiriyor (E0733). codegen artık `nondet → nondet` çağrı grafiğinde kendine ulaşabilen fonksiyonları buluyor ve onlara yapılan çağrıları `Box::pin(f(..)).await` olarak yazıyor. Karşılıklı özyineleme ve `spawn` ile birlikte de derleniyor. Özyinelemesiz programların kodu değişmiyor. Testler: `t17`, `t23`.
6. **`det` fonksiyonda `Util.to_float` ve `DB.log` derlenmiyordu** (`40ad357`). Belirlilik analizi bu ikisini saf sayıyor: `det` fonksiyonlarda serbestler ve `call` ile çağrılmaları hata. Ama çalışma zamanında `async fn` idiler ve codegen sonlarına `.await` ekliyordu (E0728). Artık senkron fonksiyonlar; `{ timeout: N }` ile çağrılırlarsa bir async bloğa sarılıyorlar. Analiz değişmedi. Test: `t21`.
7. **Büyük harfli bir değişkende metot çağrısı derlenmiyordu** (`acbf359`). Parser `Ad.trim()`'i `Ad.trim` adlı bir fonksiyon çağrısı olarak alıyordu. codegen sonuna `.await` ekliyordu (E0277), taint analizi de alıcının lekesini görmüyordu. Noktalı çağrı adı artık yalnızca `Console`, `DB`, `Util`, `HTTP` için kabul ediliyor; diğerleri küçük harfli değişkenlerdeki gibi metot çağrısı oluyor. Struct değişmezlerindeki `Modul.Tip { .. }` yazımına dokunulmadı. Test: `t22`.
8. **`scope` içinde değer döndüren `spawn` derlenmiyordu** (`00f2c50`). Bu madde onay verdiğin listede yoktu; 5. maddeyi test ederken buldum. `scope` bloğu `Vec<JoinHandle<()>>` tutuyor; `spawn f()` ile `i64` döndüren bir fonksiyon başlatılınca E0308 çıkıyordu. Görevin sonucu zaten kullanılamadığı için artık `let _ = ...;` ile atılıyor. Test: `t23`.
9. **Zararsız uyarılar:**
   - `main(girdi: Untrusted)` için `private_interfaces`
   - `match` ile bağlanan metinde gereksiz `.clone()`

### 4.5 Yorumlayıcının sınırları

- **`spawn` sırayla çalışıyor.** Gerçek programda tokio ile paralel çalışıyor ve satır sırası değişebiliyor; bir çalıştırmada 2, 3, 1 sırası görüldü. Satırların kendisi aynı.
- **Desteklenmeyenler:**
  - `__rust__` (gömülü Rust kodu); dolayısıyla `std/` modüllerindeki `http`, `db`, `env`, `file`
  - `HTTP.get`
  - web sunucuları
  - metotlarda yalnızca şunlar: `push`, `len`, `is_empty`, `to_uppercase`, `to_lowercase`, `trim`, `clone`, `to_string`, `abs`, `sqrt`, `floor`, `ceil`, `round`, `min`, `max`, `pow`

  Diğer Rust metotları "desteklenmiyor" diyor.
- **rustc denetimi tam değil.** Çalışırken yakalanan tip ve taşıma hataları yalnızca çalışan yolda bulunuyor. Rust'ın tip çıkarımı tam taklit edilmiyor: kısıtlanmamış tamsayılar Rust'ta `i32` olur, yorumlayıcıda hep `i64`; fark yalnızca 32 biti aşan, kısıtlanmamış hesaplarda görülür.
- **Özyineleme derinliği 2000 ile sınırlı.** Gerçek programda yığın daha derin olabilir.

## 5. Derleyicideki değişiklik

Değişiklikler `playground-wasm` dalında yapıldı ve [PR #1](https://github.com/cekYc/zet-lang-source/pull/1) ile `main`'e merge commit olarak birleştirildi (`fb075a0`). Merge commit, aşağıdaki commit kimliklerini koruyor. Commit'lerde imza ya da katkıda bulunan satırı yok. v0.6.5'in (`5948fc6`) üzerine gelen 8 commit:

| Commit | Dosya | Değişiklik | Neden |
|---|---|---|---|
| `254b249` | `Cargo.toml` | tokio, reqwest, axum, sqlx, tower-lsp ve tower-http `optional = true`. Yeni `[features] default = ["cli"]`, `cli = [...]`. İki ikiliye `required-features = ["cli"]`. | Ön ucu ağır bağımlılıklar olmadan, wasm32 için derleyebilmek. Varsayılan derleme değişmedi. |
| | `src/lib.rs` (yeni) | `pub mod analysis; ast; codegen; parser;` ve `pub const VERSION`. | Sarmalayıcının derleyiciyi kütüphane olarak kullanabilmesi. `main.rs` kendi modül ağacını kullanmaya devam ediyor. |
| | `src/parser.rs` | `parse_statement` ve `parse_top_level` artık `pub` (2 kelime). | Deyimlerin kaynak aralıklarını derleyicinin kendi parser'ıyla bulmak için. |
| `5f03dee` | `src/codegen.rs` | `Util.now()` → `Util::now()` (yalnızca `Console`, `DB`, `Util`, `HTTP`). | 4.4, 1. madde |
| `9e54ce5` | `src/codegen.rs` | İndeksli yerler değer olarak kullanılınca `.clone()`. | 4.4, 4. madde |
| `6a36382` | `src/codegen.rs` | Özyinelemeli `nondet` çağrılar `Box::pin(..)`. | 4.4, 5. madde |
| `00f2c50` | `src/codegen.rs` | `scope` içinde `spawn` sonucunu `let _ =` ile at. | 4.4, 8. madde |
| `40ad357` | `src/codegen.rs` | `Util::to_float` ve `DB::log` senkron, `.await` yok. | 4.4, 6. madde |
| `9eadbb2` | `src/parser.rs`, `src/analysis/taint.rs` | `parse_infra_expr` düz çağrıdan önce; infra ile çağrılan taint kaynakları lekeli. | 4.4, 2. madde |
| `acbf359` | `src/parser.rs` | Noktalı çağrı adı yalnızca hazır tipler için. | 4.4, 7. madde |

Denetimlere etkisi: yalnızca son iki commit, ve yalnızca v0.6.5'te ya ayrıştırılamayan ya da rustc'de derlenmeyen kodlarda (Bölüm 6). Diğerleri yalnızca üretilen Rust kodunu değiştiriyor.

Çalışma zamanı şablonu `zet-setup/runtime/Cargo.toml`'a dokunulmadı.

## 6. Doğrulama (A)

- **Node (`npm run compare`):**
  - Referans `zet-compiler`, playground'un WASM'ıyla aynı commit'ten (`main`, `fb075a0`) derlendi.
  - Her `.zt` dosyası CLI'da çalıştırıldı. CLI'nin cargo'ya ulaşmaması için PATH'te cargo bırakılmadı; böylece CLI derleme aşamasından sonra duruyor ama `app.rs`'i yine de yazıyor.
  - Aynı baytlar, tarayıcının yüklediği `web/dist/zet_wasm.wasm` ile derlendi.
  - stdout, stderr ve üretilen Rust kodu bayt bayt karşılaştırıldı: **118/118 aynı.**
  - Kapsam: `zet-lang-source` (17 dosya), `zet-setup` (6), `ornekler` (12) ve `testler/calisma` (24), her biri LF ve CRLF satır sonlarıyla.
- **Tarayıcı ("CLI ile doğrula" düğmesi):** Seçicideki 51 örnek tarayıcıda derlendi ve CLI çıktısıyla karşılaştırıldı: **51/51 aynı.**
- **Değiştirilmemiş v0.6.5 ile:** Aynı karşılaştırma değiştirilmemiş v0.6.5'ten (`5948fc6`, birleştirmeden önceki `main`) derlenen CLI ile de çalıştırıldı (`ZET_CLI=... node scripts/compare.mjs`). Amaç, dalın v0.6.5'ten tam olarak nerede ayrıldığını görmek.
  - **Tanılama (stdout ve stderr):** 118 çalıştırmanın 114'ünde aynı. Farklı olan 4'ü, `{ timeout: N }` kullanan iki dosyanın (`ornekler/12`, `t24`) LF ve CRLF halleri. v0.6.5 ikisinde de sözdizimi hatası veriyor. Dal ise `ornekler/12`'de taint hatasını, `t24`'te "hata yok" sonucunu veriyor.
  - **Üretilen Rust kodu:** İki CLI'nin yazdığı `app.rs`'ler 29 dosyada satır satır karşılaştırıldı (`t24`'ün v0.6.5'te kodu yok). 282 farklı satırın her biri bir düzeltmeye bağlanıyor, açıklanamayan fark yok:
    - 58 satır: çalışma zamanı başlangıcında `log`/`to_float` (dosya başına 2)
    - 25 satır: `Util.now(` → `Util::now(`
    - 34 satır: indeksli erişime `.clone()`
    - 15 satır: `scope` içinde `let _ =`
    - 8 satır: `Box::pin`
    - 1 satır: `t22`'deki `Ad.trim().await` → `Ad.trim()`
    - geri kalanı bunların eski halleri
- **Düzeltmelerle CLI:** Derleyici varsayılan özelliklerle derleniyor. Derlemede yalnızca `app.rs`'te önceden var olan bir uyarı çıkıyor (`unnecessary trailing semicolon`).
- **Tek normalleştirme:** Modül bulunamadığında CLI mutlak yolu ve işletim sisteminin hata metnini yazıyor. Playground'da gerçek dosya sistemi olmadığı için yalnızca bu iki parça karşılaştırmadan önce normalleştiriliyor.

## 7. Ne çalışıyor, ne çalışmıyor

**Çalışıyor**
- Sözdizimi, modül, determinizm, taint, kapsam ve `main` hataları. Hepsi CLI ile aynı metin ve aynı durma noktasıyla.
- Bu hataların editörde satır ve sütunla gösterilmesi.
- Üretilen Rust kodu, CLI'nin yazdığıyla aynı.
- `import` (depo içi göreli modüller ve `std/`), salt okunur modül sekmeleri.
- Panik durumu: derleyici çökerse mesaj gösteriliyor ve modül yeniden başlatılıyor. Örneklerde hiç panik görülmedi.
- Telefon görünümü.
- Programı çalıştırma (B): Bölüm 4. Gerçek `zet run` ile karşılaştırılarak doğrulandı.

**Çalışmıyor ya da sınırlı**
- Yorumlayıcının sınırları Bölüm 4.5'te.
- **Modül bulunamadı mesajı birebir değil:** CLI mutlak Windows yolunu yazıyor, playground sanal yolu. İşletim sistemi metni Windows/Türkçe'den taklit ediliyor.
- **Paket bağımlılıkları yok:** `zet.toml`, kayıt ve Git paketleri desteklenmiyor. Yalnızca depo içi modüller ve `std/` var.
- **Satır sonları:** Editör LF kullanıyor. Windows'ta CRLF bir dosyada sözdizimi hatası olursa, CLI'nin "kalan kaynak" metni `\r` içerir, playground'unki içermez. Aynı girdi verildiğinde ikisi aynı; bu, iki satır sonu türünde de doğrulandı.
- **Konum bulma sezgisel olarak sınırlı:**
  - Bir `if`/`while` başlığında struct değişmezi varsa deyim ağacı eşleşmeyebilir. O zaman konum fonksiyon adına düşer ve "fonksiyon" etiketiyle gösterilir. `{ timeout: N }` ayarı bu durumda doğru atlanıyor.
  - Sözdizimi hatalarındaki daha derin konum bir tahmin ve öyle etiketleniyor.
- **"Tüm hatalar" seçeneği CLI'da yok.** Yalnızca playground'a ait ve öyle işaretleniyor.
- **LSP (`zet --lsp`) kullanılmadı.** Playground kendi tanılamasını üretiyor.

## 8. Sonraki adımlar (önerilen)

1. **Yeni sürüm.** Düzeltmeler [PR #1](https://github.com/cekYc/zet-lang-source/pull/1) ile `main`'de. Bunları bir sürüm etiketiyle (ör. v0.6.6) yayınlamak senin kararın.
2. **Derleyiciye (isteğe bağlı, playground'dan bağımsız):**
   - AST'ye konum (span) eklemek. Bu hem LSP'yi gerçek konumlara kavuşturur hem de playground'daki konum bulma katmanını gereksiz kılar.
   - `validate ... fail:` dalını parser'a eklemek ya da DOCS ile örneği düzeltmek.
   - Modüllerde kalan kaynak kontrolü eklemek.
3. **zet-lang sitesine ekleme:** Playground artık GitHub Pages'te; zet-lang sitesinden bağlantı verilebilir. Sitenin içinde olsun istenirse `web/dist` statik olduğu için Next.js'te `public/playground/` altına eklenebilir. Bunu ancak senin onayınla yaparım.

## 9. Yayın

- **Depo:** [cekYc/zet-playground](https://github.com/cekYc/zet-playground), public, lisans CC BY-NC-SA 4.0 (derleyiciyle aynı). Derleyici (`main`, `fb075a0`) ve `zet-setup` alt modül olarak bağlı; böylece site her zaman sabitlenmiş derleyici commit'inden derleniyor. Derleyici `main`'i ilerlediğinde `git submodule update --remote kaynak/zet-lang-source` ile güncellenir.
- **Site:** https://cekyc.github.io/zet-playground/ (GitHub Pages). Sunucu yok: WASM, örnekler ve beklenen çıktılar statik dosya.
- **Derleme ve doğrulama (`.github/workflows/pages.yml`):** Her push'ta Ubuntu'da derleniyor. Önce `npm run build` WASM'ı ve arayüzü kaynaktan derliyor. Sonra `npm test` her örneği WASM ile derleyip çalıştırıyor ve sonuçları `testler/beklenen/` altındaki gerçek `zet-compiler` ve `cargo run` çıktılarıyla karşılaştırıyor. Yayın yalnızca bu adım geçerse yapılıyor. İlk çalıştırmada derleme 51/51, çalıştırma 31/31 çıktı; canlı sitedeki `#dogrula` sayfası da aynı sonucu verdi. Pull request'ler derlenip doğrulanıyor ama yayınlanmıyor.
- **Depoda olmayanlar:** `web/dist/` (Actions yeniden derliyor) ve `zet-lang` klonu. `zet-lang`'den yalnızca site ikonu alındı (`web/src/icon.svg`).
- **Beklenen çıktıları yenilemek:** Derleyici değişirse alt modülü güncelle, `npm run build:cli`, `npm run compare` ve `npm run run-compare` çalıştır, `testler/beklenen/` değişikliklerini commit'le. Bunlar gerçek CLI'yi ve cargo'yu gerektirdiği için CI'da değil, yerelde çalışıyor.
- **Lisans metinleri:** Sitedeki `app.js` CodeMirror 6 ve Lezer'i (MIT) içeriyor. Build bu paketlerin lisanslarını `ucuncu-taraf-lisanslari.txt` dosyasına yazıyor; Geist fontlarının OFL metni `fonts/OFL.txt`.
