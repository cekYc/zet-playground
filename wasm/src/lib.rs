//! Zet Playground WASM modulu.
//!
//! wasm-bindgen kullanmadan, duz C ABI ile disa acilir (ek arac gerekmez):
//!   zet_alloc(len) -> ptr          JS istek JSON'unu buraya yazar
//!   zet_compile(ptr, len) -> 0|1   istegi isler, sonucu saklar (bellegi serbest birakir)
//!   zet_result_ptr() / zet_result_len()
//! Istek:  {"main": "yol.zt", "files": {"yol.zt": "...", ...}, "all_errors": false, "want_ast": false}
//! Sonuc:  driver::Output JSON'u.
//! Panik olursa `env.zet_host_panic(ptr, len)` ile mesaj JS'e iletilir.

pub mod driver;
pub mod interp;
pub mod lex;
pub mod locate;

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Deserialize;

#[derive(Deserialize)]
struct RawRequest {
    main: String,
    files: BTreeMap<String, String>,
    #[serde(default)]
    all_errors: bool,
    #[serde(default)]
    want_ast: bool,
    #[serde(default)]
    run: Option<RawRun>,
}

#[derive(Deserialize)]
struct RawRun {
    #[serde(default)]
    stdin: String,
    #[serde(default)]
    args: String,
    #[serde(default)]
    max_steps: Option<u64>,
}

/// Program ciktisini ve saati JS'ten saglayan ev sahibi.
#[cfg(target_arch = "wasm32")]
struct WasmHost;

#[cfg(target_arch = "wasm32")]
impl interp::Host for WasmHost {
    fn write(&mut self, stream: u32, text: &str) {
        unsafe { zet_host_out(stream, text.as_ptr(), text.len()) };
    }
    fn now_ms(&mut self) -> i64 {
        unsafe { zet_host_now() as i64 }
    }
}

/// Yerel (wasm disi) kullanim icin: ciktiyi bellekte toplar.
#[derive(Default)]
pub struct BufferHost {
    pub events: Vec<(u32, String)>,
}

impl interp::Host for BufferHost {
    fn write(&mut self, stream: u32, text: &str) {
        self.events.push((stream, text.to_string()));
    }
    fn now_ms(&mut self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

/// JSON istegini isler, JSON sonucu doner. Program ciktisi `host`'a akar.
pub fn compile_json(request: &str, host: &mut dyn interp::Host) -> String {
    let raw: RawRequest = match serde_json::from_str(request) {
        Ok(raw) => raw,
        Err(error) => {
            return serde_json::json!({ "fatal": format!("Gecersiz istek: {error}") }).to_string();
        }
    };
    let output = driver::compile(
        &driver::Request {
            main: raw.main,
            files: raw.files,
            all_errors: raw.all_errors,
            want_ast: raw.want_ast,
            run: raw.run.map(|r| driver::RunRequest {
                stdin: r.stdin,
                args: r.args,
                max_steps: r.max_steps.unwrap_or(50_000_000),
            }),
        },
        host,
    );
    serde_json::to_string(&output).unwrap_or_else(|error| {
        serde_json::json!({ "fatal": format!("Sonuc yazilamadi: {error}") }).to_string()
    })
}

static RESULT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn zet_host_panic(ptr: *const u8, len: usize);
    fn zet_host_out(stream: u32, ptr: *const u8, len: usize);
    fn zet_host_now() -> f64;
}

#[cfg(target_arch = "wasm32")]
fn install_panic_hook() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let message = info.to_string();
            unsafe { zet_host_panic(message.as_ptr(), message.len()) };
        }));
    });
}

#[no_mangle]
pub extern "C" fn zet_alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// # Safety
/// `ptr`/`len`, `zet_alloc(len)` ile alinmis ve JS tarafindan doldurulmus olmali.
#[no_mangle]
pub unsafe extern "C" fn zet_compile(ptr: *mut u8, len: usize) -> u32 {
    #[cfg(target_arch = "wasm32")]
    install_panic_hook();
    let bytes = Vec::from_raw_parts(ptr, len, len.max(1));
    let request = String::from_utf8_lossy(&bytes).into_owned();
    drop(bytes);
    #[cfg(target_arch = "wasm32")]
    let result = compile_json(&request, &mut WasmHost);
    #[cfg(not(target_arch = "wasm32"))]
    let result = compile_json(&request, &mut BufferHost::default());
    let mut slot = RESULT.lock().unwrap_or_else(|e| e.into_inner());
    *slot = result.into_bytes();
    1
}

#[no_mangle]
pub extern "C" fn zet_result_ptr() -> *const u8 {
    RESULT.lock().unwrap_or_else(|e| e.into_inner()).as_ptr()
}

#[no_mangle]
pub extern "C" fn zet_result_len() -> usize {
    RESULT.lock().unwrap_or_else(|e| e.into_inner()).len()
}
