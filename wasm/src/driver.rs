//! `zet-compiler` (src/main.rs, `execute`) akisinin tarayici icin kopyasi.
//!
//! Siralama, mesaj metinleri ve durma noktalari main.rs ile birebir aynidir:
//!   1. parse_program            -> "Syntax hatasi:" / "Parser erken durdu."
//!   2. resolve_imports           -> modul hatalari (dosya sistemi yerine sanal dosyalar)
//!   3. "[Zet Parser] ..." satiri
//!   4. her fonksiyon icin Determinizm -> Taint -> Scope; ilk hatada durur
//!   5. codegen (main yoksa codegen'in yazdigi iki satir)
//! Derleyicinin kendisi (parser, analizler, codegen) degistirilmeden kullanilir;
//! burada yalnizca main.rs'deki dosya sistemi/surec kodu yeniden yazildi.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use zet_runtime::analysis::determinism::{DeterminismAnalyzer, SymbolTable};
use zet_runtime::analysis::scope::ScopeAnalyzer;
use zet_runtime::analysis::taint::TaintAnalyzer;
use zet_runtime::ast::{FunctionDef, Purity, TopLevel, TypeRef};
use zet_runtime::codegen::Codegen;
use zet_runtime::parser;

use crate::interp::{self, FailKind, Host};
use crate::locate::{self, Located};

#[derive(Serialize, Clone)]
pub struct Line {
    pub stream: &'static str,
    pub text: String,
}

#[derive(Serialize, Clone)]
pub struct Diagnostic {
    /// "syntax" | "module" | "determinism" | "taint" | "scope" | "main"
    pub kind: &'static str,
    pub severity: &'static str,
    /// Hatanin ait oldugu fonksiyon (analiz hatalarinda).
    pub function: Option<String>,
    /// Derleyicinin urettigi ham mesaj.
    pub message: String,
    /// CLI'nin stderr'e yazdigi satir(lar), birebir.
    pub cli: String,
    /// CLI bu hatada mi durur? (`all_errors` kapaliyken her zaman true)
    pub cli_stops_here: bool,
    pub location: Option<Located>,
}

#[derive(Serialize)]
pub struct FunctionInfo {
    pub name: String,
    pub purity: &'static str,
    pub untrusted_params: Vec<String>,
    pub returns_untrusted: bool,
    pub location: Option<Located>,
}

#[derive(Serialize)]
pub struct Output {
    pub compiler_version: &'static str,
    /// "syntax" | "module" | "analysis" | "main" | "ok"
    pub stage: &'static str,
    pub ok: bool,
    /// CLI'nin bu noktaya kadar yazacagi stdout/stderr satirlari, birebir.
    pub transcript: Vec<Line>,
    pub diagnostics: Vec<Diagnostic>,
    pub toplevel_count: Option<usize>,
    pub function_count: Option<usize>,
    pub functions: Vec<FunctionInfo>,
    /// Derleyicinin urettigi Rust kodu (CLI'nin .zet/runtime/src/app.rs'e yazdigi).
    pub rust: Option<String>,
    pub ast: Option<String>,
    /// Ana dosyanin cozdugu moduller (sanal yol listesi).
    pub modules: Vec<String>,
    /// Program calistirildiysa sonucu (B secenegi: yorumlayici).
    pub run: Option<RunReport>,
}

#[derive(Serialize)]
pub struct RunReport {
    /// "ok" | "panic" | "rustc" | "unsupported" | "limit" | "stack"
    pub status: &'static str,
    pub message: Option<String>,
    pub location: Option<Located>,
    pub function: Option<String>,
    pub thread: Option<&'static str>,
    pub steps: u64,
    /// rustc hatasi calistirmadan once mi bulundu?
    pub precheck: bool,
}

pub struct RunRequest {
    pub stdin: String,
    pub args: String,
    pub max_steps: u64,
}

pub struct Request {
    pub main: String,
    pub files: BTreeMap<String, String>,
    pub all_errors: bool,
    pub want_ast: bool,
    pub run: Option<RunRequest>,
}

/// Sanal dosya sistemi: '/' ayracli, normallestirilmis yollar.
pub struct Vfs {
    files: BTreeMap<String, String>,
}

impl Vfs {
    pub fn new(files: &BTreeMap<String, String>) -> Self {
        Vfs {
            files: files.iter().map(|(k, v)| (normalize(k), v.clone())).collect(),
        }
    }
    pub fn get(&self, path: &str) -> Option<&String> {
        self.files.get(&normalize(path))
    }
    /// Klasor var mi? (icinde en az bir dosya olan klasorler; kok her zaman var)
    pub fn has_dir(&self, dir: &str) -> bool {
        let dir = normalize(dir);
        dir.is_empty() || self.files.keys().any(|k| k.starts_with(&format!("{dir}/")))
    }
}

pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn parent(path: &str) -> String {
    let path = normalize(path);
    match path.rfind('/') {
        Some(index) => path[..index].to_string(),
        None => String::new(),
    }
}

fn join(base: &str, parts: &[String]) -> String {
    let mut out = normalize(base);
    for part in parts {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out.push_str(".zt");
    out
}

/// Ayristirilmis bir kaynak dosya: konum bulmak icin metni saklanir.
pub struct Source {
    pub path: String,
    pub text: String,
    /// Bu dosyadaki fonksiyonlarin tam adlarina eklenen modul oneki.
    pub prefix: Vec<String>,
}

struct Ctx<'a> {
    vfs: &'a Vfs,
    sources: Vec<Source>,
}

/// main.rs `resolve_imports` ile ayni mantik; `fs` yerine sanal dosya sistemi.
/// Hata durumunda (mesaj, konum) doner.
fn resolve_imports(
    ctx: &mut Ctx,
    base_path: &str,
    prefix: &[String],
    toplevels: Vec<TopLevel>,
    loaded: &mut HashMap<String, Vec<TopLevel>>,
    importer: usize,
) -> Result<Vec<TopLevel>, (String, Option<Located>)> {
    let mut resolved = Vec::new();
    for item in toplevels {
        if let TopLevel::Import(path) = item {
            let file_path = join(base_path, &path);
            // Playground'da zet.toml/paket yok: package_imports her zaman bos.
            let canonical = normalize(&file_path);
            if loaded.contains_key(&canonical) {
                resolved.push(TopLevel::Import(path));
                continue;
            }

            let content = match ctx.vfs.get(&file_path) {
                Some(content) => content.clone(),
                None => {
                    let location = locate::import_location(&ctx.sources[importer], &path);
                    // Gercek dosya sistemi yok: CLI'nin Windows'ta (Turkce) yazdigi
                    // hata metnini taklit ediyoruz. CLI mutlak yol yazar, biz sanal yolu.
                    let os_error = if ctx.vfs.has_dir(&parent(&file_path)) {
                        "Sistem belirtilen dosyay\u{131} bulam\u{131}yor. (os error 2)"
                    } else {
                        "Sistem belirtilen yolu bulam\u{131}yor. (os error 3)"
                    };
                    return Err((format!("Modul okunamadi: {:?} - {}", file_path, os_error), location));
                }
            };
            let content = content.trim_start_matches('\u{feff}').to_string();
            let mut module_prefix = prefix.to_vec();
            module_prefix.extend(path.iter().cloned());
            ctx.sources.push(Source {
                path: canonical.clone(),
                text: content.clone(),
                prefix: module_prefix.clone(),
            });
            let source_index = ctx.sources.len() - 1;
            let items = match parser::parse_program(&content) {
                Ok((_, items)) => items,
                Err(error) => {
                    let location = locate::nom_error_offset(&content, &error)
                        .map(|offset| locate::early_stop_location(&ctx.sources[source_index], offset));
                    return Err((format!("Syntax hatasi ({:?}):\n{:?}", file_path, error), location));
                }
            };

            loaded.insert(canonical.clone(), Vec::new());
            let parent_dir = parent(&file_path);
            let resolved_items =
                resolve_imports(ctx, &parent_dir, &module_prefix, items, loaded, source_index)?;
            loaded.insert(canonical, resolved_items.clone());

            let module_name = path
                .last()
                .ok_or_else(|| ("Bos modul yolu kullanilamaz.".to_string(), None))?
                .clone();
            let mut nested = TopLevel::Module(module_name, resolved_items);
            for index in (0..path.len() - 1).rev() {
                nested = TopLevel::Module(path[index].clone(), vec![nested]);
            }
            resolved.push(nested);
        } else {
            resolved.push(item);
        }
    }
    Ok(merge_toplevels(resolved))
}

/// main.rs `merge_toplevels` ile ayni.
fn merge_toplevels(items: Vec<TopLevel>) -> Vec<TopLevel> {
    let mut merged: Vec<TopLevel> = Vec::new();
    for item in items {
        if let TopLevel::Module(name, inner) = item {
            if let Some(existing) = merged.iter_mut().find(|module| {
                if let TopLevel::Module(existing_name, _) = module {
                    existing_name == &name
                } else {
                    false
                }
            }) {
                if let TopLevel::Module(_, existing_inner) = existing {
                    existing_inner.extend(inner);
                    let new_inner = merge_toplevels(std::mem::take(existing_inner));
                    *existing_inner = new_inner;
                }
            } else {
                merged.push(TopLevel::Module(name, merge_toplevels(inner)));
            }
        } else {
            merged.push(item);
        }
    }
    merged
}

/// main.rs `extract_functions` ile ayni.
pub fn extract_functions(items: &[TopLevel], functions: &mut Vec<FunctionDef>, current_path: Vec<String>) {
    for item in items {
        match item {
            TopLevel::Function(function) => {
                let mut function = function.clone();
                let mut path = current_path.clone();
                path.push(function.name.clone());
                function.name = path.join("::");
                functions.push(function);
            }
            TopLevel::Module(name, inner) => {
                let mut path = current_path.clone();
                path.push(name.clone());
                extract_functions(inner, functions, path);
            }
            _ => {}
        }
    }
}

const MAIN_MISSING_1: &str = "\x1b[31m[Zet Hata]\x1b[0m 'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalidir.";
const MAIN_MISSING_2: &str = "\x1b[33mOrnek:\x1b[0m\n  nondet fn main() -> Void {\n      println(\"Merhaba Dunya!\")\n  }";

pub fn compile(request: &Request, host: &mut dyn Host) -> Output {
    let vfs = Vfs::new(&request.files);
    let mut out = Output {
        compiler_version: zet_runtime::VERSION,
        stage: "syntax",
        ok: false,
        transcript: Vec::new(),
        diagnostics: Vec::new(),
        toplevel_count: None,
        function_count: None,
        functions: Vec::new(),
        rust: None,
        ast: None,
        modules: Vec::new(),
        run: None,
    };

    let main_path = normalize(&request.main);
    let raw = vfs.get(&main_path).cloned().unwrap_or_default();
    let content = raw.trim_start_matches('\u{feff}').to_string();
    let mut ctx = Ctx {
        vfs: &vfs,
        sources: vec![Source { path: main_path.clone(), text: content.clone(), prefix: Vec::new() }],
    };

    // 1. Ayristirma
    let (remaining, toplevels) = match parser::parse_program(&content) {
        Ok(result) => result,
        Err(error) => {
            let cli = format!("Syntax hatasi:\n{error:?}");
            let location = locate::nom_error_offset(&content, &error)
                .map(|offset| locate::early_stop_location(&ctx.sources[0], offset));
            push_error(&mut out, "syntax", None, format!("{error:?}"), cli, location);
            return out;
        }
    };
    if !remaining.trim().is_empty() {
        let shown: String = remaining.trim().chars().take(200).collect();
        let cli = format!("Parser erken durdu. Kalan kaynak:\n{shown}");
        let offset = content.len() - remaining.len();
        let location = locate::early_stop_location(&ctx.sources[0], offset);
        push_error(&mut out, "syntax", None, "Parser erken durdu.".to_string(), cli, Some(location));
        return out;
    }

    // 2. Moduller
    out.stage = "module";
    let mut loaded = HashMap::new();
    let base_path = parent(&main_path);
    let resolved = match resolve_imports(&mut ctx, &base_path, &[], toplevels, &mut loaded, 0) {
        Ok(resolved) => resolved,
        Err((message, location)) => {
            out.modules = ctx.sources.iter().skip(1).map(|s| s.path.clone()).collect();
            push_error(&mut out, "module", None, message.clone(), message, location);
            return out;
        }
    };
    out.modules = ctx.sources.iter().skip(1).map(|s| s.path.clone()).collect();

    // 3. Fonksiyonlar
    let mut all_functions = Vec::new();
    extract_functions(&resolved, &mut all_functions, Vec::new());
    out.toplevel_count = Some(resolved.len());
    out.function_count = Some(all_functions.len());
    out.transcript.push(Line {
        stream: "stdout",
        text: format!(
            "[Zet Parser] {} ana bilesen, toplam {} fonksiyon bulundu.",
            resolved.len(),
            all_functions.len()
        ),
    });
    if request.want_ast {
        out.ast = Some(format!("{resolved:#?}"));
    }

    let locator = locate::Locator::new(&ctx.sources);
    for function in &all_functions {
        out.functions.push(FunctionInfo {
            name: function.name.clone(),
            purity: match function.purity {
                Purity::Deterministic => "det",
                Purity::Nondeterministic => "nondet",
            },
            untrusted_params: function
                .params
                .iter()
                .filter(|p| p.param_type == TypeRef::Untrusted)
                .map(|p| p.name.clone())
                .collect(),
            returns_untrusted: function.return_type == TypeRef::Untrusted,
            location: locator.function_header(&function.name),
        });
    }

    let mut function_map = HashMap::new();
    for function in &all_functions {
        function_map.insert(function.name.clone(), function.clone());
    }
    let symbols = SymbolTable { functions: function_map };

    // 4. Analizler (CLI sirasi: Determinizm, Taint, Scope; ilk hatada durur)
    out.stage = "analysis";
    let mut stopped = false;
    for function in &all_functions {
        let checks: [(&'static str, &'static str, Box<dyn Fn(&FunctionDef) -> Result<(), String> + '_>); 3] = [
            ("determinism", "Determinizm", Box::new(|f: &FunctionDef| DeterminismAnalyzer::check(f, &symbols))),
            ("taint", "Taint", Box::new(|f: &FunctionDef| TaintAnalyzer::check(f, &symbols))),
            ("scope", "Scope", Box::new(|f: &FunctionDef| ScopeAnalyzer::new().analyze(f))),
        ];
        for (kind, label, check) in checks.iter() {
            if let Err(error) = check(function) {
                let cli = format!("[ZET HATA] {label} ({}): {error}", function.name);
                let location = locator.analysis_error(function, &error, kind, &symbols, check.as_ref());
                if !stopped {
                    out.transcript.push(Line { stream: "stderr", text: cli.clone() });
                }
                out.diagnostics.push(Diagnostic {
                    kind,
                    severity: "error",
                    function: Some(function.name.clone()),
                    message: error,
                    cli,
                    cli_stops_here: !stopped,
                    location,
                });
                stopped = true;
                // CLI bu fonksiyonun diger analizlerine gecmez.
                break;
            }
        }
        if stopped && !request.all_errors {
            return out;
        }
    }
    if stopped {
        return out;
    }

    // 5. Kod uretimi. codegen, main yoksa process::exit(1) cagirir (WASM'da
    // cokme demek); ayni kosulu once burada kontrol edip ayni metni yaziyoruz.
    out.stage = "main";
    let has_main = resolved
        .iter()
        .any(|item| matches!(item, TopLevel::Function(f) if f.name == "main"));
    if !has_main {
        out.transcript.push(Line { stream: "stderr", text: MAIN_MISSING_1.to_string() });
        out.transcript.push(Line { stream: "stderr", text: MAIN_MISSING_2.to_string() });
        out.diagnostics.push(Diagnostic {
            kind: "main",
            severity: "error",
            function: None,
            message: "'main' fonksiyonu bulunamadi! Her Zet programinda bir 'main' fonksiyonu olmalidir.".to_string(),
            cli: format!("{MAIN_MISSING_1}\n{MAIN_MISSING_2}"),
            cli_stops_here: true,
            location: None,
        });
        return out;
    }
    let mut generator = Codegen::new();
    out.rust = Some(generator.generate(&resolved));
    out.stage = "ok";
    out.ok = true;

    // 6. Calistirma (B secenegi). CLI bu noktada cargo run --release yapar.
    if let Some(run) = &request.run {
        let mut locations = HashMap::new();
        collect_locations(&locator, &resolved, &mut Vec::new(), &mut locations);
        let options = interp::Options {
            stdin: run.stdin.clone(),
            args: run.args.clone(),
            max_steps: run.max_steps,
            max_depth: 2000,
            max_output: 2 * 1024 * 1024,
        };
        let outcome = interp::run(&resolved, &options, host);
        out.run = Some(match outcome.failure {
            None => RunReport {
                status: "ok",
                message: None,
                location: None,
                function: None,
                thread: None,
                steps: outcome.steps,
                precheck: false,
            },
            Some(f) => {
                let location = locations
                    .get(&f.stmt)
                    .cloned()
                    .or_else(|| locator.function_header(&f.function));
                RunReport {
                    status: match f.kind {
                        FailKind::Panic => "panic",
                        FailKind::Rustc => "rustc",
                        FailKind::Unsupported => "unsupported",
                        FailKind::Limit => "limit",
                        FailKind::Stack => "stack",
                    },
                    message: Some(f.message),
                    location,
                    function: Some(f.function),
                    thread: Some(f.thread),
                    steps: outcome.steps,
                    precheck: outcome.precheck,
                }
            }
        });
    }
    out
}

fn collect_locations(
    locator: &locate::Locator,
    items: &[TopLevel],
    path: &mut Vec<String>,
    out: &mut HashMap<usize, Located>,
) {
    for item in items {
        match item {
            TopLevel::Function(f) => {
                path.push(f.name.clone());
                out.extend(locator.statement_locations(&path.join("::"), f));
                path.pop();
            }
            TopLevel::Module(name, inner) => {
                path.push(name.clone());
                collect_locations(locator, inner, path, out);
                path.pop();
            }
            _ => {}
        }
    }
}

fn push_error(
    out: &mut Output,
    kind: &'static str,
    function: Option<String>,
    message: String,
    cli: String,
    location: Option<Located>,
) {
    out.transcript.push(Line { stream: "stderr", text: cli.clone() });
    out.diagnostics.push(Diagnostic {
        kind,
        severity: "error",
        function,
        message,
        cli,
        cli_stops_here: true,
        location,
    });
}
