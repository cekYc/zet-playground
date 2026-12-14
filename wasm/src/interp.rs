//! Zet yorumlayicisi (B secenegi): programi tarayicida, AST uzerinde calistirir.
//!
//! Gercek `zet run`, codegen'in urettigi Rust kodunu `cargo run --release` ile
//! calistirir. Bu yorumlayici o kodun anlamini taklit eder:
//!   - degerler kopyalanir (Rust'taki gibi deger semantigi), bloklar kapsam acar
//!   - i64 aritmetigi `--release` gibi sarmalar (wrapping); bolme/kalan sifira
//!     ve dizi tasmasi Rust'in panik mesajlariyla durur
//!   - `+` ve `*` codegen'deki ZetAdd/ZetMul kurallarina uyar
//!   - f64 yazimi Rust'in `{}` bicimiyle aynidir (bu kod da Rust)
//!   - validate, input, Console.read, Util.*, DB.log, json() ayni metinleri yazar
//! Rust derleyicisinin (rustc) reddedecegi programlar icin iki katman var:
//!   1. calistirmadan once kesin durumlar (bilinmeyen fonksiyon, kapsayici
//!      olmayan match, eksik return, async ozyineleme, println'e fazla arguman...)
//!   2. calisirken tip uyumsuzluklari (yalnizca calisan yolda yakalanir)
//! Desteklenmeyenler: `__rust__` (gomulu Rust), HTTP.get, gercek eszamanlilik
//! (spawn edilen is hemen ve sirayla calisir).

use std::collections::{HashMap, HashSet, VecDeque};

use zet_runtime::ast::*;

pub const RESET: &str = "\x1b[0m";
pub const CYAN: &str = "\x1b[36m";
pub const GREEN: &str = "\x1b[32m";
pub const BLUE: &str = "\x1b[34m";
pub const RED: &str = "\x1b[31m";

pub const STDOUT: u32 = 1;
pub const STDERR: u32 = 2;
/// Kullanici girdisinin yankisi (yalnizca arayuz icin; programin ciktisi degil).
pub const STDIN_ECHO: u32 = 3;

pub trait Host {
    fn write(&mut self, stream: u32, text: &str);
    fn now_ms(&mut self) -> i64;
}

// ─── Degerler ───────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub enum Value {
    Unit,
    Int(i64),
    /// `len()` sonucu (Rust'ta usize).
    Usize(u64),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(String),
    Untrusted(String),
    Array(Vec<Value>),
    Tuple(Vec<Value>),
    Struct(String, Vec<(String, Value)>),
    Res(Result<Box<Value>, String>),
}

impl Value {
    pub fn ty(&self) -> String {
        match self {
            Value::Unit => "()".into(),
            Value::Int(_) => "i64".into(),
            Value::Usize(_) => "usize".into(),
            Value::Float(_) => "f64".into(),
            Value::Bool(_) => "bool".into(),
            Value::Char(_) => "char".into(),
            Value::Str(_) => "String".into(),
            Value::Untrusted(_) => "Untrusted".into(),
            Value::Array(v) => format!("Vec<{}>", v.first().map(|x| x.ty()).unwrap_or_else(|| "_".into())),
            Value::Tuple(v) => format!("({})", v.iter().map(|x| x.ty()).collect::<Vec<_>>().join(", ")),
            Value::Struct(n, _) => n.rsplit("::").next().unwrap_or(n).to_string(),
            Value::Res(Ok(v)) => format!("Result<{}, String>", v.ty()),
            Value::Res(Err(_)) => "Result<_, String>".into(),
        }
    }

    /// Rust'taki `{}` (Display). Display'i olmayan tiplerde None.
    pub fn display(&self) -> Option<String> {
        match self {
            Value::Int(i) => Some(i.to_string()),
            Value::Usize(u) => Some(u.to_string()),
            Value::Float(f) => Some(format!("{}", f)),
            Value::Bool(b) => Some(b.to_string()),
            Value::Char(c) => Some(c.to_string()),
            Value::Str(s) => Some(s.clone()),
            _ => None,
        }
    }
}

/// Iki deger ayni Rust tipinde mi? (bos diziler her diziyle uyumlu)
fn same_type(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => match (x.first(), y.first()) {
            (Some(p), Some(q)) => same_type(p, q),
            _ => true,
        },
        (Value::Tuple(x), Value::Tuple(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_type(p, q)),
        (Value::Struct(n, _), Value::Struct(m, _)) => n == m,
        (Value::Res(Ok(x)), Value::Res(Ok(y))) => same_type(x, y),
        (Value::Res(_), Value::Res(_)) => true,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

fn last_segment(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn type_ref_name(t: &TypeRef) -> String {
    match t {
        TypeRef::Void => "()".into(),
        TypeRef::Integer => "i64".into(),
        TypeRef::Float => "f64".into(),
        TypeRef::Bool => "bool".into(),
        TypeRef::Char => "char".into(),
        TypeRef::Byte => "u8".into(),
        TypeRef::String => "String".into(),
        TypeRef::Untrusted => "Untrusted".into(),
        TypeRef::Result(inner) => format!("Result<{}, String>", type_ref_name(inner)),
        TypeRef::Array(inner) => format!("Vec<{}>", type_ref_name(inner)),
        TypeRef::Tuple(ts) => format!("({})", ts.iter().map(type_ref_name).collect::<Vec<_>>().join(", ")),
        TypeRef::Custom(n) => n.replace('.', "::"),
    }
}

fn matches_type(v: &Value, t: &TypeRef) -> bool {
    match (v, t) {
        (Value::Unit, TypeRef::Void) => true,
        (Value::Int(_), TypeRef::Integer) | (Value::Int(_), TypeRef::Byte) => true,
        (Value::Float(_), TypeRef::Float) => true,
        (Value::Bool(_), TypeRef::Bool) => true,
        (Value::Char(_), TypeRef::Char) => true,
        (Value::Str(_), TypeRef::String) => true,
        (Value::Untrusted(_), TypeRef::Untrusted) => true,
        (Value::Res(Ok(x)), TypeRef::Result(inner)) => matches_type(x, inner),
        (Value::Res(Err(_)), TypeRef::Result(_)) => true,
        (Value::Array(xs), TypeRef::Array(inner)) => xs.iter().all(|x| matches_type(x, inner)),
        (Value::Tuple(xs), TypeRef::Tuple(ts)) => xs.len() == ts.len() && xs.iter().zip(ts).all(|(x, t)| matches_type(x, t)),
        // Parser `String` gibi adlari Custom olarak uretir; codegen onlari aynen Rust tipine cevirir.
        (Value::Str(_), TypeRef::Custom(c)) if c == "String" => true,
        (Value::Usize(_), TypeRef::Custom(c)) if c == "usize" => true,
        (Value::Struct(n, _), TypeRef::Custom(c)) => last_segment(n) == last_segment(&c.replace('.', "::")),
        _ => false,
    }
}

// ─── Durdurma ───────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailKind {
    /// Rust panigi: gercek programda da olur (cikti stderr'e yazilir).
    Panic,
    /// rustc bu programi derlemezdi.
    Rustc,
    /// Playground yorumlayicisi bunu desteklemiyor.
    Unsupported,
    /// Adim/cikti siniri.
    Limit,
    /// Yigin tasmasi.
    Stack,
}

#[derive(Debug)]
pub struct Failure {
    pub kind: FailKind,
    pub message: String,
    /// Hatanin oldugu deyimin adresi (konum haritasi icin); 0 = bilinmiyor.
    pub stmt: usize,
    /// Hatanin oldugu fonksiyon (konum bulunamazsa basligi gosterilir).
    pub function: String,
    pub thread: &'static str,
}

pub enum Stop {
    Return(Value),
    Fail(Box<Failure>),
}

enum Flow {
    Normal,
    Break,
    Continue,
}

type Eval = Result<Value, Stop>;

#[derive(Clone)]
enum Seg {
    Idx(Value),
    Field(String),
    Tup(usize),
}

struct Var {
    value: Value,
    is_const: bool,
    /// Rust'ta tasinmis (move) parcalar: bos yol = degiskenin tamami.
    moved: Vec<Vec<String>>,
}

/// Rust'ta Copy olan degerler tasinmaz, kopyalanir.
fn is_copy(v: &Value) -> bool {
    match v {
        Value::Unit | Value::Int(_) | Value::Usize(_) | Value::Float(_) | Value::Bool(_) | Value::Char(_) => true,
        Value::Tuple(items) => items.iter().all(is_copy),
        _ => false,
    }
}

struct Frame {
    scopes: Vec<HashMap<String, Var>>,
    module: Vec<String>,
    returns: TypeRef,
    name: String,
}

pub struct Options {
    pub stdin: String,
    pub args: String,
    pub max_steps: u64,
    pub max_depth: usize,
    pub max_output: usize,
}

pub struct Outcome {
    pub failure: Option<Failure>,
    pub steps: u64,
    /// Calistirmadan once yakalanan rustc hatasi mi?
    pub precheck: bool,
}

const BUILTINS: &[&str] = &[
    "print", "println", "input", "inputln", "error", "__rust__", "Util.now", "Util.to_int",
    "Util.to_float", "Console.read", "HTTP.get", "DB.log",
];

/// Calisma zamaninda iliskili fonksiyonlari olan tipler (codegen `Util.now` -> `Util::now`).
const RUNTIME_TYPES: &[&str] = &["Console", "DB", "Util", "HTTP"];


pub struct Interp<'a, 'h> {
    host: &'h mut dyn Host,
    functions: HashMap<String, &'a FunctionDef>,
    fn_module: HashMap<String, Vec<String>>,
    structs: HashMap<String, &'a StructDef>,
    stdin: VecDeque<String>,
    args: String,
    steps: u64,
    max_steps: u64,
    depth: usize,
    max_depth: usize,
    out_bytes: usize,
    max_output: usize,
    cur_stmt: usize,
    frames: Vec<Frame>,
    in_spawn: usize,
    tokio_main: bool,
}

/// Programi calistirir. `toplevels`: modulleri cozulmus AST (derleyicinin
/// analizlerinden ve codegen'den gecmis olmali).
pub fn run(toplevels: &[TopLevel], options: &Options, host: &mut dyn Host) -> Outcome {
    let mut interp = Interp {
        host,
        functions: HashMap::new(),
        fn_module: HashMap::new(),
        structs: HashMap::new(),
        stdin: options.stdin.lines().map(|l| l.to_string()).collect(),
        args: options.args.clone(),
        steps: 0,
        max_steps: options.max_steps,
        depth: 0,
        max_depth: options.max_depth,
        out_bytes: 0,
        max_output: options.max_output,
        cur_stmt: 0,
        frames: Vec::new(),
        in_spawn: 0,
        tokio_main: true,
    };
    interp.collect(toplevels, &[]);
    if let Some(failure) = interp.precheck() {
        return Outcome { failure: Some(failure), steps: 0, precheck: true };
    }
    let failure = match interp.run_main() {
        Ok(()) => None,
        Err(Stop::Fail(f)) => Some(*f),
        Err(Stop::Return(_)) => None,
    };
    if let Some(f) = &failure {
        if matches!(f.kind, FailKind::Panic | FailKind::Stack) {
            let text = if f.kind == FailKind::Stack {
                format!("\nthread '{}' has overflowed its stack\nfatal runtime error: stack overflow\n", f.thread)
            } else {
                // Gercek programda konum app.rs icindedir; burada Zet kaynagini
                // bilemedigimiz icin <app.rs> yaziyoruz (arayuz Zet satirini ayrica gosterir).
                format!(
                    "\nthread '{}' panicked at src/app.rs:\n{}\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
                    f.thread, f.message
                )
            };
            interp.host.write(STDERR, &text);
        }
    }
    Outcome { failure, steps: interp.steps, precheck: false }
}

impl<'a, 'h> Interp<'a, 'h> {
    fn collect(&mut self, items: &'a [TopLevel], path: &[String]) {
        for item in items {
            match item {
                TopLevel::Function(f) => {
                    let mut full = path.to_vec();
                    full.push(f.name.clone());
                    let name = full.join("::");
                    self.functions.entry(name.clone()).or_insert(f);
                    self.fn_module.entry(name).or_insert_with(|| path.to_vec());
                }
                TopLevel::Struct(s) => {
                    let mut full = path.to_vec();
                    full.push(s.name.clone());
                    self.structs.entry(full.join("::")).or_insert(s);
                }
                TopLevel::Module(name, inner) => {
                    let mut p = path.to_vec();
                    p.push(name.clone());
                    self.collect(inner, &p);
                }
                TopLevel::Import(_) => {}
            }
        }
    }

    /// Ad cozumleme: once gecerli modul, sonra ustleri (codegen'deki `use super::*`).
    fn resolve<'m, T>(map: &'m HashMap<String, T>, module: &[String], name: &str) -> Option<(String, &'m T)> {
        let name = name.replace('.', "::");
        for keep in (0..=module.len()).rev() {
            let mut full = module[..keep].to_vec();
            full.push(name.clone());
            let key = full.join("::");
            if let Some(v) = map.get(&key) {
                return Some((key, v));
            }
        }
        None
    }

    fn current_function(&self) -> String {
        self.frames.last().map(|f| f.name.clone()).unwrap_or_default()
    }

    fn thread(&self) -> &'static str {
        if self.in_spawn > 0 {
            "tokio-runtime-worker"
        } else {
            "main"
        }
    }

    fn fail<T>(&self, kind: FailKind, message: impl Into<String>) -> Result<T, Stop> {
        Err(Stop::Fail(Box::new(Failure {
            kind,
            message: message.into(),
            stmt: self.cur_stmt,
            function: self.current_function(),
            thread: self.thread(),
        })))
    }
    fn rustc<T>(&self, message: impl Into<String>) -> Result<T, Stop> {
        self.fail(FailKind::Rustc, message)
    }
    fn panic<T>(&self, message: impl Into<String>) -> Result<T, Stop> {
        self.fail(FailKind::Panic, message)
    }
    fn unsupported<T>(&self, message: impl Into<String>) -> Result<T, Stop> {
        self.fail(FailKind::Unsupported, message)
    }

    fn tick(&mut self) -> Result<(), Stop> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return self.fail(
                FailKind::Limit,
                format!("Adım sınırı aşıldı ({} adım). Sonsuz döngü olabilir.", self.max_steps),
            );
        }
        Ok(())
    }

    fn write(&mut self, stream: u32, text: &str) -> Result<(), Stop> {
        self.out_bytes += text.len();
        if self.out_bytes > self.max_output {
            return self.fail(
                FailKind::Limit,
                format!("Çıktı sınırı aşıldı ({} KB).", self.max_output / 1024),
            );
        }
        self.host.write(stream, text);
        Ok(())
    }

    fn read_line(&mut self) -> Option<String> {
        let line = self.stdin.pop_front();
        if let Some(l) = &line {
            self.host.write(STDIN_ECHO, &format!("{l}\n"));
        }
        line
    }

    // ─── Ortam ──────────────────────────────────────────────

    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("cerceve")
    }
    fn push_scope(&mut self) {
        self.frame().scopes.push(HashMap::new());
    }
    fn pop_scope(&mut self) {
        self.frame().scopes.pop();
    }
    fn declare(&mut self, name: &str, value: Value, is_const: bool) {
        self.frame().scopes.last_mut().expect("kapsam").insert(name.to_string(), Var { value, is_const, moved: Vec::new() });
    }
    fn lookup(&self, name: &str) -> Option<&Var> {
        self.frames.last()?.scopes.iter().rev().find_map(|s| s.get(name))
    }
    fn lookup_mut(&mut self, name: &str) -> Option<&mut Var> {
        self.frames.last_mut()?.scopes.iter_mut().rev().find_map(|s| s.get_mut(name))
    }

    /// Bir yolun okunmasi: tasinmis bir parcaya dokunuyorsa rustc E0382.
    fn check_not_moved(&self, name: &str, path: &[String]) -> Result<(), Stop> {
        let Some(var) = self.lookup(name) else { return Ok(()) };
        for m in &var.moved {
            let overlap = m.iter().zip(path).all(|(a, b)| a == b);
            if overlap {
                let what = if m.is_empty() { format!("`{name}`") } else { format!("`{name}.{}`", m.join(".")) };
                return self.rustc(format!(
                    "rustc bu programı derlemez (E0382): {what} taşındıktan (move) sonra yeniden kullanılıyor. Rust'ta String, dizi ve struct değerleri `let b = a`, `[a]`, `spawn` gibi yerlerde kopyalanmaz, taşınır."
                ));
            }
        }
        Ok(())
    }

    fn mark_moved(&mut self, name: &str, path: Vec<String>) {
        if let Some(var) = self.lookup_mut(name) {
            var.moved.push(path);
        }
    }

    /// Rust'ta degeri tasiyan bir yerdeki ifade (let, atama, return, dizi/struct/tuple
    /// elemani, fonksiyon argumani olmayan yerler...). Bir degiskeni tasimak onu
    /// kullanilamaz yapar. Indeksli yerleri codegen kopyalar (`m[1].clone()`), tasimaz.
    fn eval_moved(&mut self, e: &'a Expr) -> Eval {
        let v = self.eval(e)?;
        if is_copy(&v) {
            return Ok(v);
        }
        match e {
            Expr::Identifier(n) => self.mark_moved(n, Vec::new()),
            Expr::FieldAccess(..) | Expr::TupleIndex(..) => {
                // Yerel degiskenden alan tasimak serbest (kismi tasima); indeks icinden degil.
                let mut cur = e;
                let mut path = Vec::new();
                loop {
                    match cur {
                        Expr::FieldAccess(b, f) => {
                            path.push(f.clone());
                            cur = b;
                        }
                        Expr::TupleIndex(b, k) => {
                            path.push(k.to_string());
                            cur = b;
                        }
                        // indeks iceren yer kopyalanir, kimse tasinmaz
                        Expr::Index(..) => break,
                        Expr::Identifier(n) => {
                            path.reverse();
                            self.mark_moved(n, path);
                            break;
                        }
                        _ => break,
                    }
                }
            }
            _ => {}
        }
        Ok(v)
    }

    // ─── Giris ──────────────────────────────────────────────

    fn run_main(&mut self) -> Result<(), Stop> {
        let Some(main) = self.functions.get("main").copied() else {
            return self.rustc("main fonksiyonu yok.");
        };
        self.tokio_main = matches!(main.purity, Purity::Nondeterministic) || !main.params.is_empty();
        let args = if main.params.is_empty() {
            vec![]
        } else {
            vec![Value::Untrusted(self.args.clone())]
        };
        self.call_user("main".to_string(), main, args)?;
        Ok(())
    }

    fn call_user(&mut self, name: String, f: &'a FunctionDef, args: Vec<Value>) -> Eval {
        if args.len() != f.params.len() {
            return self.rustc(format!(
                "rustc bu programı derlemez (E0061): `{}` {} argüman bekliyor, {} verildi.",
                name,
                f.params.len(),
                args.len()
            ));
        }
        for (p, v) in f.params.iter().zip(&args) {
            if !matches_type(v, &p.param_type) {
                return self.rustc(format!(
                    "rustc bu programı derlemez (E0308): `{}` fonksiyonunun `{}` parametresi {} bekliyor, {} verildi.",
                    name,
                    p.name,
                    type_ref_name(&p.param_type),
                    v.ty()
                ));
            }
        }
        if self.depth >= self.max_depth {
            return self.fail(FailKind::Stack, format!("Özyineleme derinliği {} sınırını aştı.", self.max_depth));
        }
        self.depth += 1;
        let mut scope = HashMap::new();
        for (p, v) in f.params.iter().zip(args) {
            scope.insert(p.name.clone(), Var { value: v, is_const: false, moved: Vec::new() });
        }
        let module = self.fn_module.get(&name).cloned().unwrap_or_default();
        self.frames.push(Frame { scopes: vec![scope], module, returns: f.return_type.clone(), name });
        let saved = self.cur_stmt;
        let result = self.exec_stmts(&f.body.statements);
        self.cur_stmt = saved;
        self.frames.pop();
        self.depth -= 1;
        match result {
            Ok(_) => Ok(Value::Unit),
            Err(Stop::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }

    // ─── Deyimler ───────────────────────────────────────────

    fn exec_block(&mut self, block: &'a Block) -> Result<Flow, Stop> {
        self.push_scope();
        let r = self.exec_stmts(&block.statements);
        self.pop_scope();
        r
    }

    fn exec_stmts(&mut self, stmts: &'a [Statement]) -> Result<Flow, Stop> {
        for s in stmts {
            match self.exec_stmt(s)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Normal)
    }

    fn exec_stmt(&mut self, stmt: &'a Statement) -> Result<Flow, Stop> {
        self.cur_stmt = stmt as *const Statement as usize;
        self.tick()?;
        match stmt {
            Statement::Let(l) => {
                let v = self.eval_moved(&l.value)?;
                self.declare(&l.name, v, false);
            }
            Statement::Const { name, value } => {
                let v = self.eval_moved(value)?;
                self.declare(name, v, true);
            }
            Statement::Assign { name, op, value } => {
                let v = if matches!(op, AssignOp::Assign) { self.eval_moved(value)? } else { self.eval(value)? };
                let Some(var) = self.lookup(name) else {
                    return self.rustc(format!("rustc bu programı derlemez (E0425): `{name}` değişkeni bulunamadı."));
                };
                if var.is_const {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0384): `{name}` bir const; değeri değiştirilemez."
                    ));
                }
                let old = var.value.clone();
                if !matches!(op, AssignOp::Assign) {
                    self.check_not_moved(name, &[])?;
                }
                let new = self.assign_op(*op, old.clone(), v, value)?;
                if !same_type(&old, &new) {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0308): `{name}` {} tipinde, {} atanamaz.",
                        old.ty(),
                        new.ty()
                    ));
                }
                let var = self.lookup_mut(name).expect("degisken");
                var.value = new;
                // `x = ...` tasinmis bir degiskeni yeniden baslatir.
                var.moved.clear();
            }
            Statement::IndexAssign { name, index, op, value } => {
                let v = if matches!(op, AssignOp::Assign) { self.eval_moved(value)? } else { self.eval(value)? };
                self.check_not_moved(name, &[])?;
                let idx = self.eval(index)?;
                if self.lookup(name).map(|v| v.is_const).unwrap_or(false) {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0596): `{name}` bir const; içeriği değiştirilemez."
                    ));
                }
                let old = self.read_path(name, &[Seg::Idx(idx.clone())])?;
                let new = self.assign_op(*op, old.clone(), v, value)?;
                if !same_type(&old, &new) {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0308): `{name}` elemanları {} tipinde, {} atanamaz.",
                        old.ty(),
                        new.ty()
                    ));
                }
                *self.path_mut(name, &[Seg::Idx(idx)])? = new;
            }
            Statement::ExprStmt(e) => {
                self.eval(e)?;
            }
            Statement::Return(value) => {
                let returns = self.frames.last().map(|f| f.returns.clone()).unwrap_or(TypeRef::Void);
                let is_result = matches!(returns, TypeRef::Result(_));
                let v = match value {
                    None => {
                        if is_result {
                            Value::Res(Ok(Box::new(Value::Unit)))
                        } else {
                            Value::Unit
                        }
                    }
                    Some(Expr::Call(n, args, _)) if is_result && n == "error" && !args.is_empty() => {
                        let msg = self.eval(&args[0])?;
                        let Some(text) = msg.display() else {
                            return self.rustc(format!(
                                "rustc bu programı derlemez (E0599): {} için `.to_string()` yok.",
                                msg.ty()
                            ));
                        };
                        Value::Res(Err(text))
                    }
                    Some(e) => {
                        let v = self.eval_moved(e)?;
                        if is_result {
                            Value::Res(Ok(Box::new(v)))
                        } else {
                            v
                        }
                    }
                };
                if !matches_type(&v, &returns) {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0308): fonksiyon {} döndürmeli, {} döndürülüyor.",
                        type_ref_name(&returns),
                        match &v {
                            Value::Res(Ok(inner)) => inner.ty(),
                            other => other.ty(),
                        }
                    ));
                }
                return Err(Stop::Return(v));
            }
            Statement::Break => return Ok(Flow::Break),
            Statement::Continue => return Ok(Flow::Continue),
            Statement::If { condition, then_block, else_block } => {
                if self.eval_bool(condition, "if")? {
                    return self.exec_block(then_block);
                } else if let Some(b) = else_block {
                    return self.exec_block(b);
                }
            }
            Statement::While { condition, body } => loop {
                self.cur_stmt = stmt as *const Statement as usize;
                self.tick()?;
                if !self.eval_bool(condition, "while")? {
                    break;
                }
                if let Flow::Break = self.exec_block(body)? {
                    break;
                }
            },
            Statement::For { var, start, end, step, body } => {
                self.push_scope();
                let r = self.exec_for(stmt, var, start, end, step.as_ref(), body);
                self.pop_scope();
                r?;
            }
            Statement::Match { expr, arms } => {
                let v = self.eval(expr)?;
                let borrows = arms.iter().any(|a| matches!(a.pattern, Pattern::Literal(Literal::Str(_))));
                for arm in arms {
                    if self.pattern_matches(&arm.pattern, &v)? {
                        if let (Pattern::Identifier(_), Expr::Identifier(n), false, false) =
                            (&arm.pattern, expr, borrows, is_copy(&v))
                        {
                            self.mark_moved(n, Vec::new());
                        }
                        self.push_scope();
                        if let Pattern::Identifier(n) = &arm.pattern {
                            self.declare(n, v.clone(), false);
                        }
                        let r = self.exec_block(&arm.body);
                        self.pop_scope();
                        return r;
                    }
                }
            }
            Statement::ScopeBlock { body, .. } => {
                // spawn edilen isler hemen ve sirayla calisir; scope sonunda hepsi bitmis olur.
                return self.exec_block(body);
            }
            Statement::ValidateBlock { target, success_scope, on_fail, .. } => {
                let Some(var) = self.lookup(target) else {
                    return self.rustc(format!("rustc bu programı derlemez (E0425): `{target}` bulunamadı."));
                };
                let raw = match &var.value {
                    Value::Untrusted(s) => s.clone(),
                    other => {
                        return self.rustc(format!(
                            "rustc bu programı derlemez (E0599): `{target}` {} tipinde; `validate` yalnızca Untrusted için çalışır.",
                            other.ty()
                        ))
                    }
                };
                self.check_not_moved(target, &[])?;
                // `target.validate()` degeri tuketir (self alir): sonra kullanilamaz.
                self.mark_moved(target, Vec::new());
                let trimmed = raw.trim().to_string();
                if trimmed.is_empty() {
                    if on_fail.statements.is_empty() {
                        self.write(STDERR, &format!("  {RED}[VALIDATE FAIL] Dogrulama basarisiz: bos girdi.{RESET}\n"))?;
                    } else {
                        return self.exec_block(on_fail);
                    }
                } else {
                    self.push_scope();
                    self.declare(target, Value::Str(trimmed), false);
                    let r = self.exec_block(success_scope);
                    self.pop_scope();
                    return r;
                }
            }
        }
        Ok(Flow::Normal)
    }

    fn exec_for(
        &mut self,
        stmt: &'a Statement,
        var: &str,
        start: &'a Expr,
        end: &'a Expr,
        step: Option<&'a Expr>,
        body: &'a Block,
    ) -> Result<(), Stop> {
        let s = self.eval(start)?;
        let e = self.eval(end)?;
        let st = match step {
            Some(x) => self.eval(x)?,
            None => Value::Int(1),
        };
        // codegen: let mut i = start; let _zet_end = end; let _zet_step = step; while (...) { ...; i += step }
        // Hepsi i64 olabilir; biri usize ise (ornegin `0..d.len()`) digerleri ya usize ya da
        // negatif olmayan bir sabit olmali (Rust sabitin tipini usize cikarir).
        let any_usize = [&s, &e, &st].iter().any(|v| matches!(v, Value::Usize(_)));
        let as_u = |v: &Value, ex: Option<&Expr>| -> Option<u64> {
            match v {
                Value::Usize(u) => Some(*u),
                Value::Int(i) if *i >= 0 && ex.map(is_int_literal).unwrap_or(true) => Some(*i as u64),
                _ => None,
            }
        };
        if any_usize {
            let (Some(su), Some(eu), Some(stu)) = (as_u(&s, Some(start)), as_u(&e, Some(end)), as_u(&st, step)) else {
                return self.rustc(format!(
                    "rustc bu programı derlemez (E0308): for döngüsünde tipler uyumsuz ({}..{} by {}).",
                    s.ty(),
                    e.ty(),
                    st.ty()
                ));
            };
            self.declare(var, Value::Usize(su), false);
            loop {
                self.cur_stmt = stmt as *const Statement as usize;
                self.tick()?;
                let cur = match self.lookup(var).map(|v| &v.value) {
                    Some(Value::Usize(i)) => *i,
                    _ => return self.rustc("rustc bu programı derlemez (E0308): for değişkeni usize olmalı."),
                };
                if !(stu > 0 && cur < eu) {
                    break;
                }
                if let Flow::Break = self.exec_block(body)? {
                    break;
                }
                let cur = match self.lookup(var).map(|v| &v.value) {
                    Some(Value::Usize(i)) => *i,
                    _ => return self.rustc("rustc bu programı derlemez (E0308): for değişkeni usize olmalı."),
                };
                self.lookup_mut(var).expect("for").value = Value::Usize(cur.wrapping_add(stu));
            }
            return Ok(());
        }
        let (Value::Int(_), Value::Int(end), Value::Int(step)) = (&s, &e, &st) else {
            return self.rustc(format!(
                "rustc bu programı derlemez (E0308): for döngüsü tamsayı bekliyor ({}..{} by {}).",
                s.ty(),
                e.ty(),
                st.ty()
            ));
        };
        let (end, step) = (*end, *step);
        self.declare(var, s, false);
        loop {
            self.cur_stmt = stmt as *const Statement as usize;
            self.tick()?;
            let cur = match self.lookup(var).map(|v| &v.value) {
                Some(Value::Int(i)) => *i,
                _ => return self.rustc("rustc bu programı derlemez (E0308): for değişkeni i64 olmalı."),
            };
            if !((step > 0 && cur < end) || (step < 0 && cur > end)) {
                break;
            }
            if let Flow::Break = self.exec_block(body)? {
                break;
            }
            let cur = match self.lookup(var).map(|v| &v.value) {
                Some(Value::Int(i)) => *i,
                _ => return self.rustc("rustc bu programı derlemez (E0308): for değişkeni i64 olmalı."),
            };
            self.lookup_mut(var).expect("for").value = Value::Int(cur.wrapping_add(step));
        }
        Ok(())
    }

    fn eval_bool(&mut self, e: &'a Expr, what: &str) -> Result<bool, Stop> {
        match self.eval(e)? {
            Value::Bool(b) => Ok(b),
            other => self.rustc(format!(
                "rustc bu programı derlemez (E0308): `{what}` koşulu bool olmalı, {} verildi.",
                other.ty()
            )),
        }
    }

    fn pattern_matches(&self, p: &Pattern, v: &Value) -> Result<bool, Stop> {
        let lit = match p {
            Pattern::Wildcard | Pattern::Identifier(_) => return Ok(true),
            Pattern::Literal(l) => l,
        };
        let ok = match (lit, v) {
            (Literal::Int(a), Value::Int(b)) => a == b,
            (Literal::Float(a), Value::Float(b)) => a == b,
            (Literal::Bool(a), Value::Bool(b)) => a == b,
            (Literal::Char(a), Value::Char(b)) => a == b,
            (Literal::Str(a), Value::Str(b)) => a == b,
            (Literal::Int(a), Value::Usize(b)) if *a >= 0 => *a as u64 == *b,
            _ => {
                return self.rustc(format!(
                    "rustc bu programı derlemez (E0308): match deseni {} değeriyle eşleştirilemez.",
                    v.ty()
                ))
            }
        };
        Ok(ok)
    }

    // ─── Ifadeler ───────────────────────────────────────────

    fn eval(&mut self, e: &'a Expr) -> Eval {
        self.tick()?;
        match e {
            Expr::Identifier(n) => match self.lookup(n) {
                Some(v) => {
                    let value = v.value.clone();
                    self.check_not_moved(n, &[])?;
                    Ok(value)
                }
                None => self.rustc(format!("rustc bu programı derlemez (E0425): `{n}` bulunamadı.")),
            },
            Expr::Literal(l) => Ok(match l {
                Literal::Int(i) => Value::Int(*i),
                Literal::Float(f) => Value::Float(*f),
                Literal::Str(s) => Value::Str(s.clone()),
                Literal::Bool(b) => Value::Bool(*b),
                Literal::Char(c) => Value::Char(*c),
            }),
            Expr::Interpolation(parts) => {
                let mut out = String::new();
                for part in parts {
                    match part {
                        InterpolPart::Lit(s) => out.push_str(s),
                        InterpolPart::Expr(x) => {
                            let v = self.eval(x)?;
                            out.push_str(&self.display(&v)?);
                        }
                    }
                }
                Ok(Value::Str(out))
            }
            Expr::Binary(l, op, r) => self.eval_binary(l, op, r),
            Expr::Unary(op, x) => {
                let v = self.eval(x)?;
                match (op, v) {
                    (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (UnaryOp::Not, Value::Int(i)) => Ok(Value::Int(!i)),
                    (UnaryOp::Not, Value::Usize(u)) => Ok(Value::Usize(!u)),
                    (UnaryOp::Neg, Value::Int(i)) => Ok(Value::Int(i.wrapping_neg())),
                    (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                    (op, v) => self.rustc(format!(
                        "rustc bu programı derlemez (E0600): `{}` operatörü {} tipine uygulanamaz.",
                        if matches!(op, UnaryOp::Not) { "!" } else { "-" },
                        v.ty()
                    )),
                }
            }
            Expr::Call(name, args, _) => self.eval_call(name, args),
            Expr::Spawn(x) => {
                self.in_spawn += 1;
                let r = self.eval(x);
                self.in_spawn -= 1;
                r?;
                // codegen: tokio::spawn(async move { ... }): kullanilan degiskenler goreve tasinir.
                let mut names = Vec::new();
                visit_expr(x, &mut |e| {
                    if let Expr::Identifier(n) = e {
                        names.push(n.clone());
                    }
                });
                for n in names {
                    if self.lookup(&n).map(|v| !is_copy(&v.value)).unwrap_or(false) {
                        self.mark_moved(&n, Vec::new());
                    }
                }
                Ok(Value::Unit)
            }
            Expr::Await(x) => self.eval(x),
            Expr::InlineRust(_) => self.unsupported(
                "`__rust__` (gömülü Rust kodu) tarayıcıda çalıştırılamaz. Bu program gerçek `zet run` ile çalışır.",
            ),
            Expr::Infra(call) => {
                let name = format!("{}.{}", call.service, call.method);
                if !BUILTINS.contains(&name.as_str()) {
                    return self.unsupported(&format!(
                        "`call {name}(...) {{ timeout: .. }}` yalnızca Console, DB, Util ve HTTP çağrıları için çalıştırılabilir."
                    ));
                }
                // codegen argumanlari format!("{}", x) ile metne cevirir
                let mut args = Vec::new();
                for a in &call.args {
                    let v = self.eval(a)?;
                    args.push(Value::Str(self.display(&v)?));
                }
                self.call_builtin(&name, args)
            }
            Expr::JsonField(src, key) => {
                let v = self.eval(src)?;
                let Value::Str(text) = v else {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0308): json() kaynağı String olmalı, {} verildi.",
                        v.ty()
                    ));
                };
                let out = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| {
                        v.get(key.as_str()).map(|x| {
                            if x.is_string() {
                                x.as_str().unwrap_or_default().to_string()
                            } else {
                                x.to_string()
                            }
                        })
                    })
                    .unwrap_or_else(|| "HATA".to_string());
                Ok(Value::Str(out))
            }
            Expr::ArrayLiteral(items) => {
                let mut out: Vec<Value> = Vec::with_capacity(items.len());
                for x in items {
                    let v = self.eval_moved(x)?;
                    if let Some(first) = out.first() {
                        if !same_type(first, &v) {
                            return self.rustc(format!(
                                "rustc bu programı derlemez (E0308): dizi elemanları aynı tipte olmalı ({} ve {}).",
                                first.ty(),
                                v.ty()
                            ));
                        }
                    }
                    out.push(v);
                }
                Ok(Value::Array(out))
            }
            Expr::TupleLiteral(items) => {
                let mut out = Vec::with_capacity(items.len());
                for x in items {
                    out.push(self.eval_moved(x)?);
                }
                Ok(Value::Tuple(out))
            }
            Expr::Index(..) | Expr::FieldAccess(..) | Expr::TupleIndex(..) => {
                if let Some((name, segs)) = self.place_of(e)? {
                    return self.read_path(&name, &segs);
                }
                // Yer olmayan taban (ornegin fonksiyon sonucu): once degeri hesapla.
                let (base, seg) = match e {
                    Expr::Index(b, i) => {
                        let bv = self.eval(b)?;
                        (bv, Seg::Idx(self.eval(i)?))
                    }
                    Expr::FieldAccess(b, f) => (self.eval(b)?, Seg::Field(f.clone())),
                    Expr::TupleIndex(b, k) => (self.eval(b)?, Seg::Tup(*k)),
                    _ => unreachable!(),
                };
                self.seg_get(&base, &seg).map(|v| v.clone())
            }
            Expr::MethodCall(obj, method, args) => self.eval_method(obj, method, args),
            Expr::StructLiteral(name, fields) => {
                let module = self.frames.last().map(|f| f.module.clone()).unwrap_or_default();
                let Some((full, def)) = Self::resolve(&self.structs, &module, name).map(|(k, v)| (k, *v)) else {
                    return self.rustc(format!("rustc bu programı derlemez (E0422): `{name}` struct'ı bulunamadı."));
                };
                let mut given: HashMap<&str, Value> = HashMap::new();
                for (k, x) in fields {
                    let v = self.eval_moved(x)?;
                    if !def.fields.iter().any(|f| &f.name == k) {
                        return self.rustc(format!("rustc bu programı derlemez (E0560): `{name}` içinde `{k}` alanı yok."));
                    }
                    given.insert(k.as_str(), v);
                }
                let mut values = Vec::new();
                for f in &def.fields {
                    let Some(v) = given.remove(f.name.as_str()) else {
                        return self.rustc(format!("rustc bu programı derlemez (E0063): `{name}` için `{}` alanı eksik.", f.name));
                    };
                    if !matches_type(&v, &f.param_type) {
                        return self.rustc(format!(
                            "rustc bu programı derlemez (E0308): `{}` alanı {} bekliyor, {} verildi.",
                            f.name,
                            type_ref_name(&f.param_type),
                            v.ty()
                        ));
                    }
                    values.push((f.name.clone(), v));
                }
                Ok(Value::Struct(full, values))
            }
            Expr::Try(x) => {
                let v = self.eval(x)?;
                match v {
                    Value::Res(Ok(inner)) => Ok(*inner),
                    Value::Res(Err(msg)) => {
                        let returns_result = self
                            .frames
                            .last()
                            .map(|f| matches!(f.returns, TypeRef::Result(_)))
                            .unwrap_or(false);
                        if !returns_result {
                            return self.rustc(
                                "rustc bu programı derlemez (E0277): `?` yalnızca Result döndüren (`-> T!`) fonksiyonlarda kullanılabilir.",
                            );
                        }
                        Err(Stop::Return(Value::Res(Err(msg))))
                    }
                    other => self.rustc(format!(
                        "rustc bu programı derlemez (E0277): `?` yalnızca Result değerlere uygulanır, {} verildi.",
                        other.ty()
                    )),
                }
            }
            Expr::Catch(x, fallback) => match self.eval(x)? {
                Value::Res(Ok(inner)) => Ok(*inner),
                Value::Res(Err(_)) => self.eval(fallback),
                other => self.rustc(format!(
                    "rustc bu programı derlemez (E0599): `catch` yalnızca Result değerlere uygulanır, {} verildi.",
                    other.ty()
                )),
            },
        }
    }

    /// codegen'in generate_expr_owned'i: degisken ise `.clone()`, degilse ifade tasinir.
    fn eval_owned(&mut self, e: &'a Expr) -> Eval {
        if matches!(e, Expr::Identifier(_)) {
            self.eval(e)
        } else {
            self.eval_moved(e)
        }
    }

    fn display(&self, v: &Value) -> Result<String, Stop> {
        match v.display() {
            Some(s) => Ok(s),
            None => self.rustc(format!(
                "rustc bu programı derlemez (E0277): {} yazdırılamaz (Display yok).",
                v.ty()
            )),
        }
    }

    // ─── Yer (place) ifadeleri: diziyi kopyalamadan okuma/yazma ───

    fn place_of(&mut self, e: &'a Expr) -> Result<Option<(String, Vec<Seg>)>, Stop> {
        match e {
            Expr::Identifier(n) => Ok(Some((n.clone(), Vec::new()))),
            Expr::Index(b, i) => {
                let Some((n, mut segs)) = self.place_of(b)? else { return Ok(None) };
                segs.push(Seg::Idx(self.eval(i)?));
                Ok(Some((n, segs)))
            }
            Expr::FieldAccess(b, f) => {
                let Some((n, mut segs)) = self.place_of(b)? else { return Ok(None) };
                segs.push(Seg::Field(f.clone()));
                Ok(Some((n, segs)))
            }
            Expr::TupleIndex(b, k) => {
                let Some((n, mut segs)) = self.place_of(b)? else { return Ok(None) };
                segs.push(Seg::Tup(*k));
                Ok(Some((n, segs)))
            }
            _ => Ok(None),
        }
    }

    fn index_of(&self, v: &Value) -> Result<u64, Stop> {
        // codegen: arr[(i as usize)]
        match v {
            Value::Int(i) => Ok(*i as u64),
            Value::Usize(u) => Ok(*u),
            Value::Float(f) => Ok(*f as u64),
            Value::Bool(b) => Ok(*b as u64),
            Value::Char(c) => Ok(*c as u64),
            other => self.rustc(format!(
                "rustc bu programı derlemez (E0606): {} usize'a dönüştürülemez (dizi indeksi).",
                other.ty()
            )),
        }
    }

    fn seg_get<'v>(&self, v: &'v Value, seg: &Seg) -> Result<&'v Value, Stop> {
        match (seg, v) {
            (Seg::Idx(i), Value::Array(items)) => {
                let idx = self.index_of(i)?;
                match items.get(idx as usize) {
                    Some(x) if idx <= usize::MAX as u64 => Ok(x),
                    _ => self.panic(format!("index out of bounds: the len is {} but the index is {}", items.len(), idx)),
                }
            }
            (Seg::Idx(_), other) => self.rustc(format!(
                "rustc bu programı derlemez (E0608): {} indekslenemez.",
                other.ty()
            )),
            (Seg::Field(f), Value::Struct(_, fields)) => match fields.iter().find(|(k, _)| k == f) {
                Some((_, x)) => Ok(x),
                None => self.rustc(format!("rustc bu programı derlemez (E0609): {} içinde `{f}` alanı yok.", v.ty())),
            },
            (Seg::Field(f), other) => self.rustc(format!(
                "rustc bu programı derlemez (E0609): {} tipinde `{f}` alanı yok.",
                other.ty()
            )),
            (Seg::Tup(k), Value::Tuple(items)) => match items.get(*k) {
                Some(x) => Ok(x),
                None => self.rustc(format!("rustc bu programı derlemez (E0609): {} içinde `.{k}` yok.", v.ty())),
            },
            (Seg::Tup(k), other) => self.rustc(format!(
                "rustc bu programı derlemez (E0609): {} tipinde `.{k}` yok.",
                other.ty()
            )),
        }
    }

    fn read_path(&self, name: &str, segs: &[Seg]) -> Eval {
        self.check_not_moved(name, &seg_names(segs))?;
        let Some(var) = self.lookup(name) else {
            return self.rustc(format!("rustc bu programı derlemez (E0425): `{name}` bulunamadı."));
        };
        let mut cur = &var.value;
        for seg in segs {
            cur = self.seg_get(cur, seg)?;
        }
        Ok(cur.clone())
    }

    /// Yolun gosterdigi degere degistirilebilir referans. Hata mesajlari
    /// icin once salt okunur dolasim yapilir.
    fn path_mut(&mut self, name: &str, segs: &[Seg]) -> Result<&mut Value, Stop> {
        self.check_not_moved(name, &seg_names(segs))?;
        // Gecerlilik (sinirlar, tipler) salt okunur dolasimla denetlenir.
        {
            let Some(var) = self.lookup(name) else {
                return self.rustc(format!("rustc bu programı derlemez (E0425): `{name}` bulunamadı."));
            };
            let mut cur = &var.value;
            for seg in segs {
                cur = self.seg_get(cur, seg)?;
            }
        }
        let mut indices = Vec::new();
        for seg in segs {
            indices.push(match seg {
                Seg::Idx(i) => Seg::Idx(Value::Usize(self.index_of(i)?)),
                other => other.clone(),
            });
        }
        let mut cur = &mut self.lookup_mut(name).expect("degisken").value;
        for seg in &indices {
            cur = match (seg, cur) {
                (Seg::Idx(Value::Usize(i)), Value::Array(items)) => &mut items[*i as usize],
                (Seg::Field(f), Value::Struct(_, fields)) => &mut fields.iter_mut().find(|(k, _)| k == f).expect("alan").1,
                (Seg::Tup(k), Value::Tuple(items)) => &mut items[*k],
                _ => unreachable!("denetlendi"),
            };
        }
        Ok(cur)
    }

    // ─── Operatorler ────────────────────────────────────────

    fn assign_op(&mut self, op: AssignOp, old: Value, v: Value, value_expr: &'a Expr) -> Eval {
        let bin = match op {
            AssignOp::Assign => return Ok(v),
            AssignOp::AddAssign => BinaryOp::Add,
            AssignOp::SubAssign => BinaryOp::Sub,
            AssignOp::MulAssign => BinaryOp::Mul,
            AssignOp::DivAssign => BinaryOp::Div,
            AssignOp::ModAssign => BinaryOp::Mod,
        };
        // `x += v` Rust'in yerlesik operatorudur (ZetAdd degil): yalnizca ayni sayisal tipler.
        let numeric = matches!(
            (&old, &v),
            (Value::Int(_), Value::Int(_)) | (Value::Float(_), Value::Float(_)) | (Value::Usize(_), Value::Usize(_))
        ) || (matches!(old, Value::Usize(_)) && is_int_literal(value_expr));
        if !numeric {
            return self.rustc(format!(
                "rustc bu programı derlemez (E0368): `{}=` {} ve {} için tanımlı değil.",
                op_symbol(&bin),
                old.ty(),
                v.ty()
            ));
        }
        self.binary_values(&bin, old, v, false, is_int_literal(value_expr))
    }

    fn eval_binary(&mut self, l: &'a Expr, op: &BinaryOp, r: &'a Expr) -> Eval {
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let lv = match self.eval(l)? {
                Value::Bool(b) => b,
                other => {
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0308): `{}` bool bekliyor, {} verildi.",
                        op_symbol(op),
                        other.ty()
                    ))
                }
            };
            if matches!(op, BinaryOp::And) && !lv {
                return Ok(Value::Bool(false));
            }
            if matches!(op, BinaryOp::Or) && lv {
                return Ok(Value::Bool(true));
            }
            return match self.eval(r)? {
                Value::Bool(b) => Ok(Value::Bool(b)),
                other => self.rustc(format!(
                    "rustc bu programı derlemez (E0308): `{}` bool bekliyor, {} verildi.",
                    op_symbol(op),
                    other.ty()
                )),
            };
        }
        // `+` ve `*` codegen'de a.z_add(b): degiskenler klonlanir, digerleri tasinir.
        let (lv, rv) = if matches!(op, BinaryOp::Add | BinaryOp::Mul) {
            (self.eval_owned(l)?, self.eval_owned(r)?)
        } else {
            (self.eval(l)?, self.eval(r)?)
        };
        self.binary_values(op, lv, rv, is_int_literal(l), is_int_literal(r))
    }

    fn binary_values(&mut self, op: &BinaryOp, lv: Value, rv: Value, l_lit: bool, r_lit: bool) -> Eval {
        use Value::*;
        // usize ile tamsayi sabiti: Rust sabitin tipini usize olarak cikarir.
        let (lv, rv) = match (&lv, &rv) {
            (Usize(_), Int(i)) if r_lit && *i >= 0 => (lv.clone(), Usize(*i as u64)),
            (Int(i), Usize(_)) if l_lit && *i >= 0 => (Usize(*i as u64), rv.clone()),
            _ => (lv, rv),
        };
        let bad = |s: &Self, lv: &Value, rv: &Value| -> Eval {
            s.rustc(format!(
                "rustc bu programı derlemez (E0277/E0369): `{}` işlemi {} ve {} için tanımlı değil.",
                op_symbol(op),
                lv.ty(),
                rv.ty()
            ))
        };
        match op {
            BinaryOp::Add => match (&lv, &rv) {
                // codegen: a.z_add(b) (ZetAdd trait'i)
                (Int(a), Int(b)) => Ok(Int(a.wrapping_add(*b))),
                (Float(a), Float(b)) => Ok(Float(a + b)),
                (Str(a), Str(b)) => Ok(Str(format!("{a}{b}"))),
                (Str(a), Int(_) | Float(_) | Bool(_) | Char(_)) => Ok(Str(format!("{a}{}", rv.display().unwrap_or_default()))),
                (Usize(a), Usize(b)) if l_lit || r_lit => Ok(Usize(a.wrapping_add(*b))),
                _ => bad(self, &lv, &rv),
            },
            BinaryOp::Mul => match (&lv, &rv) {
                (Int(a), Int(b)) => Ok(Int(a.wrapping_mul(*b))),
                (Float(a), Float(b)) => Ok(Float(a * b)),
                (Str(s), Int(n)) => {
                    // String::repeat(n as usize)
                    let n = *n as u64;
                    match (s.len() as u64).checked_mul(n) {
                        None => self.panic("capacity overflow"),
                        Some(total) if total > 16 * 1024 * 1024 => self.fail(
                            FailKind::Limit,
                            format!("Bellek sınırı: {total} baytlık metin oluşturulmak istendi."),
                        ),
                        Some(_) => Ok(Str(s.repeat(n as usize))),
                    }
                }
                (Usize(a), Usize(b)) if l_lit || r_lit => Ok(Usize(a.wrapping_mul(*b))),
                _ => bad(self, &lv, &rv),
            },
            BinaryOp::Sub | BinaryOp::Div | BinaryOp::Mod => match (&lv, &rv) {
                (Int(a), Int(b)) => match op {
                    BinaryOp::Sub => Ok(Int(a.wrapping_sub(*b))),
                    BinaryOp::Div => {
                        if *b == 0 {
                            self.panic("attempt to divide by zero")
                        } else if *a == i64::MIN && *b == -1 {
                            self.panic("attempt to divide with overflow")
                        } else {
                            Ok(Int(a / b))
                        }
                    }
                    _ => {
                        if *b == 0 {
                            self.panic("attempt to calculate the remainder with a divisor of zero")
                        } else if *a == i64::MIN && *b == -1 {
                            self.panic("attempt to calculate the remainder with overflow")
                        } else {
                            Ok(Int(a % b))
                        }
                    }
                },
                (Float(a), Float(b)) => Ok(Float(match op {
                    BinaryOp::Sub => a - b,
                    BinaryOp::Div => a / b,
                    _ => a % b,
                })),
                (Usize(a), Usize(b)) => match op {
                    BinaryOp::Sub => Ok(Usize(a.wrapping_sub(*b))),
                    BinaryOp::Div if *b == 0 => self.panic("attempt to divide by zero"),
                    BinaryOp::Div => Ok(Usize(a / b)),
                    _ if *b == 0 => self.panic("attempt to calculate the remainder with a divisor of zero"),
                    _ => Ok(Usize(a % b)),
                },
                _ => bad(self, &lv, &rv),
            },
            BinaryOp::Eq | BinaryOp::Neq | BinaryOp::Gt | BinaryOp::Lt | BinaryOp::Gte | BinaryOp::Lte => {
                let Some(ord) = self.compare(&lv, &rv)? else {
                    // NaN: yalnizca != dogru
                    return Ok(Bool(matches!(op, BinaryOp::Neq)));
                };
                use std::cmp::Ordering::*;
                Ok(Bool(match op {
                    BinaryOp::Eq => ord == Equal,
                    BinaryOp::Neq => ord != Equal,
                    BinaryOp::Gt => ord == Greater,
                    BinaryOp::Lt => ord == Less,
                    BinaryOp::Gte => ord != Less,
                    _ => ord != Greater,
                }))
            }
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => match (&lv, &rv) {
                (Int(a), Int(b)) => Ok(Int(bit(op, *a, *b))),
                (Usize(a), Usize(b)) => Ok(Usize(bit(op, *a as i64, *b as i64) as u64)),
                (Bool(a), Bool(b)) => Ok(Bool(bit(op, *a as i64, *b as i64) != 0)),
                _ => bad(self, &lv, &rv),
            },
            BinaryOp::Shl | BinaryOp::Shr => match (&lv, &rv) {
                // --release: kaydirma miktari 64 ile maskelenir (wrapping_shl/shr)
                (Int(a), Int(b)) => Ok(Int(if matches!(op, BinaryOp::Shl) {
                    a.wrapping_shl(*b as u32)
                } else {
                    a.wrapping_shr(*b as u32)
                })),
                _ => bad(self, &lv, &rv),
            },
            BinaryOp::And | BinaryOp::Or => unreachable!(),
        }
    }

    /// Rust'taki PartialOrd. Karsilastirilamayan tipler rustc hatasi; NaN -> None.
    fn compare(&self, a: &Value, b: &Value) -> Result<Option<std::cmp::Ordering>, Stop> {
        use Value::*;
        Ok(match (a, b) {
            (Int(x), Int(y)) => Some(x.cmp(y)),
            (Usize(x), Usize(y)) => Some(x.cmp(y)),
            (Float(x), Float(y)) => x.partial_cmp(y),
            (Bool(x), Bool(y)) => Some(x.cmp(y)),
            (Char(x), Char(y)) => Some(x.cmp(y)),
            (Str(x), Str(y)) => Some(x.cmp(y)),
            (Array(xs), Array(ys)) | (Tuple(xs), Tuple(ys)) => {
                for (x, y) in xs.iter().zip(ys) {
                    match self.compare(x, y)? {
                        Some(std::cmp::Ordering::Equal) => continue,
                        other => return Ok(other),
                    }
                }
                Some(xs.len().cmp(&ys.len()))
            }
            _ => {
                return self.rustc(format!(
                    "rustc bu programı derlemez (E0308/E0369): {} ile {} karşılaştırılamaz.",
                    a.ty(),
                    b.ty()
                ))
            }
        })
    }

    // ─── Cagrilar ───────────────────────────────────────────

    fn eval_call(&mut self, name: &str, args: &'a [Expr]) -> Eval {
        match name {
            "println" | "print" => {
                let text = match args {
                    [] => String::new(),
                    [x] => {
                        let v = self.eval(x)?;
                        self.display(&v)?
                    }
                    _ => {
                        return self.rustc(
                            "rustc bu programı derlemez: println/print tek argüman alır (format dizgesinde tek `{}` var).",
                        )
                    }
                };
                let nl = if name == "println" { "\n" } else { "" };
                self.write(STDOUT, &format!("{text}{nl}"))?;
                Ok(Value::Unit)
            }
            "error" => {
                let Some(x) = args.first() else {
                    return self.rustc("rustc bu programı derlemez (E0425): `error` fonksiyonu argümansız bulunamadı.");
                };
                let v = self.eval(x)?;
                Ok(Value::Res(Err(self.display(&v)?)))
            }
            "__rust__" => self.unsupported(
                "`__rust__` (gömülü Rust kodu) tarayıcıda çalıştırılamaz. Bu program gerçek `zet run` ile çalışır.",
            ),
            _ => {
                let mut values = Vec::with_capacity(args.len());
                let is_builtin = BUILTINS.contains(&name);
                for a in args {
                    // codegen: input/inputln argumanlari format!("{}", x) (odunc alir);
                    // digerleri generate_expr_owned (degiskenler klonlanir, digerleri tasinir).
                    let v = if is_builtin && (name == "input" || name == "inputln") { self.eval(a)? } else { self.eval_owned(a)? };
                    // input/inputln: codegen argumani format!("{}", x) ile metne cevirir
                    if is_builtin && (name == "input" || name == "inputln") {
                        let s = match a {
                            Expr::Literal(Literal::Str(_)) | Expr::Interpolation(_) => v,
                            _ => Value::Str(self.display(&v)?),
                        };
                        values.push(s);
                    } else {
                        values.push(v);
                    }
                }
                if is_builtin {
                    return self.call_builtin(name, values);
                }
                let module = self.frames.last().map(|f| f.module.clone()).unwrap_or_default();
                match Self::resolve(&self.functions, &module, name).map(|(k, f)| (k, *f)) {
                    Some((full, f)) => self.call_user(full, f, values),
                    None => self.rustc(format!("rustc bu programı derlemez (E0425): `{name}` fonksiyonu bulunamadı.")),
                }
            }
        }
    }

    fn call_builtin(&mut self, name: &str, args: Vec<Value>) -> Eval {
        let str_arg = |s: &Self, args: &[Value], i: usize| -> Result<String, Stop> {
            match args.get(i) {
                Some(Value::Str(x)) => Ok(x.clone()),
                Some(other) => s.rustc(format!(
                    "rustc bu programı derlemez (E0308): `{name}` String bekliyor, {} verildi.",
                    other.ty()
                )),
                None => s.rustc(format!("rustc bu programı derlemez (E0061): `{name}` için argüman eksik.")),
            }
        };
        let expect = |s: &Self, n: usize| -> Result<(), Stop> {
            if args.len() != n {
                return s.rustc(format!(
                    "rustc bu programı derlemez (E0061): `{name}` {n} argüman bekliyor, {} verildi.",
                    args.len()
                ));
            }
            Ok(())
        };
        match name {
            "input" | "inputln" => {
                expect(self, 1)?;
                let prompt = str_arg(self, &args, 0)?;
                let nl = if name == "inputln" { "\n" } else { "" };
                self.write(STDOUT, &format!("  {CYAN}[>] {prompt}{RESET}{nl}"))?;
                let line = self.read_line().unwrap_or_default();
                Ok(Value::Untrusted(line.trim().to_string()))
            }
            "Console.read" => {
                expect(self, 1)?;
                let prompt = str_arg(self, &args, 0)?;
                self.write(STDOUT, &format!("  {BLUE}[Console] {prompt}: {RESET}"))?;
                let line = self.read_line().unwrap_or_default();
                Ok(Value::Untrusted(line.trim().to_string()))
            }
            "Util.to_int" => {
                expect(self, 1)?;
                let s = str_arg(self, &args, 0)?;
                Ok(Value::Int(s.trim().parse::<i64>().unwrap_or(0)))
            }
            "Util.to_float" => {
                expect(self, 1)?;
                let s = str_arg(self, &args, 0)?;
                Ok(Value::Float(s.trim().parse::<f64>().unwrap_or(0.0)))
            }
            "Util.now" => {
                expect(self, 0)?;
                Ok(Value::Int(self.host.now_ms()))
            }
            "DB.log" => {
                expect(self, 1)?;
                let msg = str_arg(self, &args, 0)?;
                self.write(STDOUT, &format!("  {GREEN}[LOG] {msg}{RESET}\n"))?;
                Ok(Value::Unit)
            }
            "HTTP.get" => self.unsupported(
                "HTTP.get tarayıcıda çalıştırılamaz (ağ erişimi yok). Bu program gerçek `zet run` ile çalışır.",
            ),
            _ => self.rustc(format!("rustc bu programı derlemez (E0425): `{name}` bulunamadı.")),
        }
    }

    // ─── Metotlar ───────────────────────────────────────────

    fn eval_method(&mut self, obj: &'a Expr, method: &str, args: &'a [Expr]) -> Eval {
        let mut argv = Vec::with_capacity(args.len());
        // Rust: once alici, sonra argumanlar. Alici bir "yer" ise kopyalamadan kullan.
        let place = self.place_of(obj)?;
        for a in args {
            argv.push((self.eval(a)?, is_int_literal(a)));
        }
        if method == "push" {
            let Some((name, segs)) = place else {
                return self.unsupported("`push` yalnızca bir değişken (ya da onun elemanı) üzerinde desteklenir.");
            };
            let [(v, _)] = argv.as_slice() else {
                return self.rustc("rustc bu programı derlemez (E0061): `push` tek argüman alır.");
            };
            if self.lookup(&name).map(|x| x.is_const).unwrap_or(false) {
                return self.rustc(format!("rustc bu programı derlemez (E0596): `{name}` bir const; değiştirilemez."));
            }
            let target = self.path_mut(&name, &segs)?;
            let Value::Array(items) = target else {
                let ty = target.ty();
                return self.rustc(format!("rustc bu programı derlemez (E0599): {ty} için `push` yok."));
            };
            if let Some(first) = items.first() {
                if !same_type(first, v) {
                    let (a, b) = (first.ty(), v.ty());
                    return self.rustc(format!(
                        "rustc bu programı derlemez (E0308): Vec<{a}> dizisine {b} eklenemez."
                    ));
                }
            }
            items.push(v.clone());
            return Ok(Value::Unit);
        }
        let recv = match &place {
            Some((name, segs)) => self.read_path(name, segs)?,
            None => self.eval(obj)?,
        };
        use Value::*;
        let no_args = |s: &Self| -> Result<(), Stop> {
            if !argv.is_empty() {
                return s.rustc(format!("rustc bu programı derlemez (E0061): `{method}` argüman almaz."));
            }
            Ok(())
        };
        match (method, &recv) {
            ("len", Array(v)) => no_args(self).map(|_| Usize(v.len() as u64)),
            ("len", Str(s)) => no_args(self).map(|_| Usize(s.len() as u64)),
            ("is_empty", Array(v)) => no_args(self).map(|_| Bool(v.is_empty())),
            ("is_empty", Str(s)) => no_args(self).map(|_| Bool(s.is_empty())),
            ("to_uppercase", Str(s)) => no_args(self).map(|_| Str(s.to_uppercase())),
            ("to_lowercase", Str(s)) => no_args(self).map(|_| Str(s.to_lowercase())),
            ("trim", Str(s)) => no_args(self).map(|_| Str(s.trim().to_string())),
            ("clone", v) => no_args(self).map(|_| v.clone()),
            ("to_string", v) if v.display().is_some() => no_args(self).map(|_| Str(v.display().unwrap_or_default())),
            ("abs", Int(i)) => no_args(self).map(|_| Int(i.wrapping_abs())),
            ("abs", Float(f)) => no_args(self).map(|_| Float(f.abs())),
            ("sqrt", Float(f)) => no_args(self).map(|_| Float(f.sqrt())),
            ("floor", Float(f)) => no_args(self).map(|_| Float(f.floor())),
            ("ceil", Float(f)) => no_args(self).map(|_| Float(f.ceil())),
            ("round", Float(f)) => no_args(self).map(|_| Float(f.round())),
            ("min" | "max", Int(_) | Float(_)) => {
                let [(b, _)] = argv.as_slice() else {
                    return self.rustc(format!("rustc bu programı derlemez (E0061): `{method}` tek argüman alır."));
                };
                match (&recv, b) {
                    (Int(x), Int(y)) => Ok(Int(if method == "min" { (*x).min(*y) } else { (*x).max(*y) })),
                    (Float(x), Float(y)) => Ok(Float(if method == "min" { x.min(*y) } else { x.max(*y) })),
                    _ => self.rustc(format!(
                        "rustc bu programı derlemez (E0308): `{method}` için {} ve {} uyumsuz.",
                        recv.ty(),
                        b.ty()
                    )),
                }
            }
            ("pow", Int(a)) => match argv.as_slice() {
                // i64::pow(u32): yalnizca sabit argumanla derlenir
                [(Int(e), true)] if *e >= 0 && *e <= u32::MAX as i64 => Ok(Int(a.wrapping_pow(*e as u32))),
                _ => self.rustc("rustc bu programı derlemez (E0308): `pow` u32 bekliyor (sabit bir sayı yazın)."),
            },
            _ => self.unsupported(format!(
                "Playground yorumlayıcısı `{}.{method}()` metodunu desteklemiyor. Desteklenenler: push, len, is_empty, to_uppercase, to_lowercase, trim, clone, to_string, abs, sqrt, floor, ceil, round, min, max, pow.",
                recv.ty()
            )),
        }
    }

    // ─── Calistirmadan once: rustc'nin kesin reddedecegi durumlar ───

    fn precheck(&mut self) -> Option<Failure> {
        let mut names: Vec<&String> = self.functions.keys().collect();
        names.sort();
        let functions: Vec<(String, &'a FunctionDef)> =
            names.into_iter().map(|n| (n.clone(), self.functions[n])).collect();
        for (name, f) in &functions {
            let module = self.fn_module.get(name).cloned().unwrap_or_default();
            self.frames.push(Frame { scopes: vec![], module: module.clone(), returns: f.return_type.clone(), name: name.clone() });
            let r = self.precheck_block(&f.body, &module);
            self.frames.pop();
            if let Err(Stop::Fail(failure)) = r {
                return Some(*failure);
            }
            if !matches!(f.return_type, TypeRef::Void) && !diverges(&f.body) {
                return Some(Failure {
                    kind: FailKind::Rustc,
                    message: format!(
                        "rustc bu programı derlemez (E0308): `{name}` {} döndürmeli ama her yolda `return` yok.",
                        type_ref_name(&f.return_type)
                    ),
                    stmt: f.body.statements.last().map(|s| s as *const Statement as usize).unwrap_or(0),
                    function: name.clone(),
                    thread: "main",
                });
            }
        }
        None
    }

    fn precheck_block(&mut self, block: &'a Block, module: &[String]) -> Result<(), Stop> {
        for stmt in &block.statements {
            self.cur_stmt = stmt as *const Statement as usize;
            let mut problem: Option<String> = None;
            for e in stmt_exprs(stmt) {
                visit_expr(e, &mut |x| {
                    if problem.is_some() {
                        return;
                    }
                    match x {
                        Expr::Call(n, args, _) => {
                            // parser noktali cagri adini yalnizca hazir tipler icin kabul eder
                            if n.contains('.') && !BUILTINS.contains(&n.as_str()) {
                                let (ty, f) = n.split_once('.').unwrap_or((n.as_str(), ""));
                                problem = Some(format!("rustc bu programı derlemez (E0599): `{ty}` tipinde `{f}` diye bir fonksiyon yok."));
                            } else if (n == "println" || n == "print") && args.len() > 1 {
                                problem = Some(format!(
                                    "rustc bu programı derlemez: `{n}` tek argüman alır, {} verildi (format dizgesinde tek `{{}}` var).",
                                    args.len()
                                ));
                            } else if BUILTINS.contains(&n.as_str()) || n == "println" || n == "print" {
                            } else if Self::resolve(&self.functions, module, n).is_none() {
                                problem = Some(format!("rustc bu programı derlemez (E0425): `{n}` fonksiyonu bulunamadı."));
                            }
                        }
                        Expr::Infra(c) => {
                            let n = format!("{}.{}", c.service, c.method);
                            if !BUILTINS.contains(&n.as_str()) && RUNTIME_TYPES.contains(&c.service.as_str()) {
                                problem = Some(format!(
                                    "rustc bu programı derlemez (E0599): `{}` tipinde `{}` diye bir fonksiyon yok.",
                                    c.service, c.method
                                ));
                            }
                        }
                        Expr::StructLiteral(n, _) => {
                            if Self::resolve(&self.structs, module, n).is_none() {
                                problem = Some(format!("rustc bu programı derlemez (E0422): `{n}` struct'ı bulunamadı."));
                            }
                        }
                        _ => {}
                    }
                });
            }
            if let Statement::Match { arms, .. } = stmt {
                let catch_all = arms.iter().any(|a| matches!(a.pattern, Pattern::Wildcard | Pattern::Identifier(_)));
                let bools: HashSet<bool> = arms
                    .iter()
                    .filter_map(|a| match a.pattern {
                        Pattern::Literal(Literal::Bool(b)) => Some(b),
                        _ => None,
                    })
                    .collect();
                if !catch_all && bools.len() < 2 && problem.is_none() {
                    problem = Some(
                        "rustc bu programı derlemez (E0004): match tüm durumları kapsamıyor. Sonuna `_ => { ... }` kolu ekleyin."
                            .to_string(),
                    );
                }
            }
            if let Some(p) = problem {
                return self.rustc(p);
            }
            for b in child_blocks(stmt) {
                self.precheck_block(b, module)?;
            }
        }
        Ok(())
    }
}

fn seg_names(segs: &[Seg]) -> Vec<String> {
    let mut out = Vec::new();
    for s in segs {
        match s {
            Seg::Field(f) => out.push(f.clone()),
            Seg::Tup(k) => out.push(k.to_string()),
            // indeksli erisimden sonrasi tasima takibinde ayirt edilmez
            Seg::Idx(_) => break,
        }
    }
    out
}

fn is_int_literal(e: &Expr) -> bool {
    matches!(e, Expr::Literal(Literal::Int(_)))
}

fn bit(op: &BinaryOp, a: i64, b: i64) -> i64 {
    match op {
        BinaryOp::BitAnd => a & b,
        BinaryOp::BitOr => a | b,
        _ => a ^ b,
    }
}

fn op_symbol(op: &BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::Neq => "!=",
        BinaryOp::Gt => ">",
        BinaryOp::Lt => "<",
        BinaryOp::Gte => ">=",
        BinaryOp::Lte => "<=",
        BinaryOp::And => "&&",
        BinaryOp::Or => "||",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::Shl => "<<",
        BinaryOp::Shr => ">>",
    }
}

/// rustc'ye gore blok her yolda donuyor mu (`!` tipinde mi)?
fn diverges(block: &Block) -> bool {
    block.statements.iter().any(|s| match s {
        Statement::Return(_) => true,
        Statement::If { then_block, else_block: Some(e), .. } => diverges(then_block) && diverges(e),
        Statement::Match { arms, .. } => !arms.is_empty() && arms.iter().all(|a| diverges(&a.body)),
        Statement::ScopeBlock { body, .. } => diverges(body),
        _ => false,
    })
}

pub fn child_blocks(stmt: &Statement) -> Vec<&Block> {
    match stmt {
        Statement::If { then_block, else_block, .. } => {
            let mut v = vec![then_block];
            if let Some(b) = else_block {
                v.push(b);
            }
            v
        }
        Statement::While { body, .. } | Statement::For { body, .. } | Statement::ScopeBlock { body, .. } => vec![body],
        Statement::ValidateBlock { on_fail, success_scope, .. } => vec![on_fail.as_ref(), success_scope.as_ref()],
        Statement::Match { arms, .. } => arms.iter().map(|a| &a.body).collect(),
        _ => vec![],
    }
}

fn stmt_exprs(stmt: &Statement) -> Vec<&Expr> {
    match stmt {
        Statement::Let(l) => vec![&l.value],
        Statement::Const { value, .. } | Statement::Assign { value, .. } => vec![value],
        Statement::IndexAssign { index, value, .. } => vec![index, value],
        Statement::Match { expr, .. } => vec![expr],
        Statement::If { condition, .. } | Statement::While { condition, .. } => vec![condition],
        Statement::For { start, end, step, .. } => {
            let mut v = vec![start, end];
            if let Some(s) = step {
                v.push(s);
            }
            v
        }
        Statement::ExprStmt(e) | Statement::Return(Some(e)) => vec![e],
        _ => vec![],
    }
}

fn visit_expr<'e>(e: &'e Expr, f: &mut dyn FnMut(&'e Expr)) {
    f(e);
    match e {
        Expr::Binary(l, _, r) | Expr::Index(l, r) | Expr::Catch(l, r) => {
            visit_expr(l, f);
            visit_expr(r, f);
        }
        Expr::Unary(_, x) | Expr::Spawn(x) | Expr::Await(x) | Expr::JsonField(x, _) | Expr::TupleIndex(x, _)
        | Expr::FieldAccess(x, _) | Expr::Try(x) => visit_expr(x, f),
        Expr::Call(_, args, _) | Expr::ArrayLiteral(args) | Expr::TupleLiteral(args) => {
            for a in args {
                visit_expr(a, f);
            }
        }
        Expr::Infra(c) => {
            for a in &c.args {
                visit_expr(a, f);
            }
        }
        Expr::Interpolation(parts) => {
            for p in parts {
                if let InterpolPart::Expr(x) = p {
                    visit_expr(x, f);
                }
            }
        }
        Expr::MethodCall(o, _, args) => {
            visit_expr(o, f);
            for a in args {
                visit_expr(a, f);
            }
        }
        Expr::StructLiteral(_, fields) => {
            for (_, x) in fields {
                visit_expr(x, f);
            }
        }
        Expr::Identifier(_) | Expr::Literal(_) | Expr::InlineRust(_) => {}
    }
}

