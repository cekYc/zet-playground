//! Hata konumlarini bulma.
//!
//! Zet AST'sinde konum bilgisi yok ve analizorler yalnizca bir hata metni
//! dondurur. Satiri bulmak icin:
//!   1. Fonksiyonun ve gövdesindeki her deyimin (statement) kaynak araligini,
//!      derleyicinin kendi `parse_top_level` / `parse_statement` fonksiyonlarini
//!      kaynak metnin dilimleri uzerinde calistirarak cikariyoruz.
//!   2. Hatayi veren analizoru, fonksiyon govdesinin "ilk k deyimi" (on-sira
//!      dolasimla, ic bloklar dahil) ile tekrar tekrar calistiriyoruz. Ayni hata
//!      metninin ilk ortaya ciktigi k, hatanin bulundugu deyimdir.
//!   3. O deyimin icinde mesajdaki ad (`'x'`, `call f`, `spawn`...) aranir.
//! Boylece mesajin kendisi derleyicinin urettigiyle birebir ayni kalir;
//! yalnizca konum playground tarafindan eklenir.

use serde::Serialize;
use zet_runtime::analysis::determinism::SymbolTable;
use zet_runtime::ast::*;
use zet_runtime::parser;

use crate::driver::Source;
use crate::lex::{self, Region};

#[derive(Serialize, Clone, Debug)]
pub struct Located {
    pub file: String,
    pub from: usize,
    pub to: usize,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    /// "exact": hatali ad/anahtar sozcuk bulundu
    /// "statement": hatali deyim bulundu (satir basi)
    /// "function": yalnizca fonksiyon bulunabildi
    /// "item": CLI'nin gosterdigi yer (ayristirmanin durdugu ust duzey oge)
    /// "estimate": ayristirma hatasi icin tahmini daha derin konum
    pub precision: &'static str,
}

pub fn at(src: &Source, from: usize, to: usize, precision: &'static str) -> Located {
    let to = to.max(from).min(src.text.len());
    let (line, col) = lex::line_col(&src.text, from);
    let (end_line, end_col) = lex::line_col(&src.text, to);
    Located { file: src.path.clone(), from, to, line, col, end_line, end_col, precision }
}

/// nom hatasindaki girdi diliminin, ayristirilan metne gore ofseti.
pub fn nom_error_offset(parsed: &str, error: &nom::Err<nom::error::Error<&str>>) -> Option<usize> {
    let input = match error {
        nom::Err::Error(e) | nom::Err::Failure(e) => e.input,
        nom::Err::Incomplete(_) => return None,
    };
    let offset = (input.as_ptr() as usize).checked_sub(parsed.as_ptr() as usize)?;
    (offset <= parsed.len()).then_some(offset)
}

/// Ust duzey ogeler: (baslangic, bitis, oge). `parse_program` ile ayni sirayla.
pub fn top_items(text: &str) -> Vec<(usize, usize, TopLevel)> {
    let mut items = Vec::new();
    let mut pos = 0;
    loop {
        pos = lex::skip_sp(text, pos);
        if pos >= text.len() {
            break;
        }
        match parser::parse_top_level(&text[pos..]) {
            Ok((rest, item)) => {
                let end = text.len() - rest.len();
                if end <= pos {
                    break;
                }
                items.push((pos, end, item));
                pos = end;
            }
            Err(_) => break,
        }
    }
    items
}

/// Ayristirma durdugunda: CLI yalnizca "kalan kaynak"i verir (= basarisiz ust
/// duzey ogenin basi). Bir fonksiyonsa govdesindeki ilk ayristirilamayan deyimi
/// bulmaya calisiriz.
pub fn early_stop_location(src: &Source, offset: usize) -> Located {
    let text = &src.text;
    let regions = lex::classify(text);
    let item_start = lex::skip_sp(text, offset);
    if let Some(deep) = deep_syntax(text, &regions, item_start) {
        if deep != item_start {
            let end = lex::trim_end(text, &regions, deep, lex::line_end(text, deep));
            return at(src, deep, end.max(deep + 1), "estimate");
        }
    }
    let end = lex::trim_end(text, &regions, item_start, lex::line_end(text, item_start));
    at(src, item_start, end.max(item_start + 1), "item")
}

const COMPOUND: &[&str] = &["if", "while", "for", "scope", "validate", "match"];

fn deep_syntax(text: &str, regions: &[Region], start: usize) -> Option<usize> {
    let open = lex::find_open_brace(text, regions, start, text.len())?;
    lex::find_word(text, regions, start, open, "fn")?;
    match scan_block(text, regions, open) {
        Scan::Fail(pos) => Some(pos),
        Scan::Closed(_) => None,
    }
}

enum Scan {
    /// Ayristirilamayan ilk yer.
    Fail(usize),
    /// Blok sorunsuz; kapanan `}` konumu.
    Closed(usize),
}

fn starts_with_word(text: &str, regions: &[Region], pos: usize, word: &str) -> bool {
    lex::find_word(text, regions, pos, pos + word.len(), word) == Some(pos)
}

/// `open` konumundaki `{` ile baslayan blogu deyim deyim ayristirir.
fn scan_block(text: &str, regions: &[Region], open: usize) -> Scan {
    let mut pos = open + 1;
    loop {
        pos = lex::skip_sp(text, pos);
        if pos >= text.len() {
            return Scan::Fail(text.len());
        }
        if text.as_bytes()[pos] == b'}' {
            return Scan::Closed(pos);
        }
        match parser::parse_statement(&text[pos..]) {
            Ok((rest, _)) => {
                let end = text.len() - rest.len();
                if end <= pos {
                    return Scan::Fail(pos);
                }
                pos = end;
            }
            Err(_) => {
                let keyword = COMPOUND.iter().find(|kw| starts_with_word(text, regions, pos, kw));
                let deeper = keyword.and_then(|kw| scan_compound(text, regions, pos, kw));
                return Scan::Fail(deeper.unwrap_or(pos));
            }
        }
    }
}

/// Ayristirilamayan bilesik deyimin (if/while/for/scope/validate/match) icinde
/// daha kesin bir hata yeri arar. Bulamazsa None (deyimin basi kullanilir).
fn scan_compound(text: &str, regions: &[Region], pos: usize, keyword: &str) -> Option<usize> {
    let byte = |p: usize| text.as_bytes().get(p).copied();
    let open = lex::find_open_brace(text, regions, pos, lex::line_end(text, pos))?;
    match keyword {
        "validate" => {
            // validate x { success: { ... } }
            let mut p = lex::skip_sp(text, open + 1);
            if !starts_with_word(text, regions, p, "success") {
                return Some(p);
            }
            p = lex::skip_sp(text, p + "success".len());
            if byte(p) != Some(b':') {
                return Some(p);
            }
            p = lex::skip_sp(text, p + 1);
            if byte(p) != Some(b'{') {
                return Some(p);
            }
            match scan_block(text, regions, p) {
                Scan::Fail(deeper) => Some(deeper),
                Scan::Closed(close) => {
                    let after = lex::skip_sp(text, close + 1);
                    (byte(after) != Some(b'}')).then_some(after)
                }
            }
        }
        "if" => match scan_block(text, regions, open) {
            Scan::Fail(deeper) => Some(deeper),
            Scan::Closed(close) => {
                let after = lex::skip_sp(text, close + 1);
                if !starts_with_word(text, regions, after, "else") {
                    return None;
                }
                let next = lex::skip_sp(text, after + 4);
                if byte(next) == Some(b'{') {
                    match scan_block(text, regions, next) {
                        Scan::Fail(deeper) => Some(deeper),
                        Scan::Closed(_) => None,
                    }
                } else if starts_with_word(text, regions, next, "if") {
                    scan_compound(text, regions, next, "if").or(Some(next))
                } else {
                    Some(next)
                }
            }
        },
        "match" => {
            let mut p = open + 1;
            loop {
                p = lex::skip_sp(text, p);
                if p >= text.len() || byte(p) == Some(b'}') {
                    return None;
                }
                let arm_open = lex::find_open_brace(text, regions, p, lex::line_end(text, p))?;
                match scan_block(text, regions, arm_open) {
                    Scan::Fail(deeper) => return Some(deeper),
                    Scan::Closed(close) => p = close + 1,
                }
            }
        }
        _ => match scan_block(text, regions, open) {
            Scan::Fail(deeper) => Some(deeper),
            Scan::Closed(_) => None,
        },
    }
}

/// `import a.b` satirinin konumu.
pub fn import_location(src: &Source, path: &[String]) -> Option<Located> {
    top_items(&src.text).into_iter().find_map(|(start, end, item)| match item {
        TopLevel::Import(p) if p == path => {
            let regions = lex::classify(&src.text);
            Some(at(src, start, lex::trim_end(&src.text, &regions, start, end), "exact"))
        }
        _ => None,
    })
}

// ─── Deyim agaci ────────────────────────────────────────────────

struct SNode {
    start: usize,
    end: usize,
    /// Bilesik deyimlerde ilk `{` (baslik bolgesinin sonu); yaprakta `end`.
    header_end: usize,
    blocks: Vec<Vec<SNode>>,
}

/// AST'deki ic bloklar, on-sira dolasimdaki siralariyla.
fn ast_blocks(stmt: &Statement) -> Vec<&Block> {
    match stmt {
        Statement::If { then_block, else_block, .. } => {
            let mut blocks = vec![then_block];
            if let Some(b) = else_block {
                blocks.push(b);
            }
            blocks
        }
        Statement::While { body, .. } | Statement::For { body, .. } | Statement::ScopeBlock { body, .. } => vec![body],
        Statement::ValidateBlock { on_fail, success_scope, .. } => vec![on_fail.as_ref(), success_scope.as_ref()],
        Statement::Match { arms, .. } => arms.iter().map(|a| &a.body).collect(),
        _ => vec![],
    }
}

fn build_block(text: &str, regions: &[Region], open: usize) -> Option<(Vec<SNode>, usize)> {
    let mut pos = open + 1;
    let mut nodes = Vec::new();
    loop {
        pos = lex::skip_sp(text, pos);
        if pos >= text.len() {
            return None;
        }
        if text.as_bytes()[pos] == b'}' {
            return Some((nodes, pos));
        }
        let (rest, stmt) = parser::parse_statement(&text[pos..]).ok()?;
        let end = text.len() - rest.len();
        if end <= pos {
            return None;
        }
        nodes.push(build_node(text, regions, pos, end, &stmt)?);
        pos = end;
    }
}

fn build_node(text: &str, regions: &[Region], start: usize, end: usize, stmt: &Statement) -> Option<SNode> {
    let leaf = || SNode { start, end, header_end: end, blocks: vec![] };
    Some(match stmt {
        Statement::If { else_block, .. } => {
            let open = lex::find_open_brace(text, regions, start, end)?;
            let (then_nodes, close) = build_block(text, regions, open)?;
            let mut blocks = vec![then_nodes];
            if else_block.is_some() {
                let p = lex::skip_sp(text, close + 1);
                if !text[p..].starts_with("else") {
                    return None;
                }
                let p = lex::skip_sp(text, p + 4);
                if text.as_bytes().get(p) == Some(&b'{') {
                    blocks.push(build_block(text, regions, p)?.0);
                } else {
                    let (rest, inner) = parser::parse_statement(&text[p..]).ok()?;
                    let inner_end = text.len() - rest.len();
                    blocks.push(vec![build_node(text, regions, p, inner_end, &inner)?]);
                }
            }
            SNode { start, end, header_end: open, blocks }
        }
        Statement::While { .. } | Statement::For { .. } | Statement::ScopeBlock { .. } => {
            let open = lex::find_open_brace(text, regions, start, end)?;
            let (body, _) = build_block(text, regions, open)?;
            SNode { start, end, header_end: open, blocks: vec![body] }
        }
        Statement::ValidateBlock { .. } => {
            // validate x { success: { ... } }   (parser'da on_fail her zaman bos)
            let outer = lex::find_open_brace(text, regions, start, end)?;
            let inner = lex::find_open_brace(text, regions, outer + 1, end)?;
            let (body, _) = build_block(text, regions, inner)?;
            SNode { start, end, header_end: outer, blocks: vec![vec![], body] }
        }
        Statement::Match { arms, .. } => {
            let container = lex::find_open_brace(text, regions, start, end)?;
            let mut p = container + 1;
            let mut blocks = Vec::new();
            for _ in arms {
                let open = lex::find_open_brace(text, regions, p, end)?;
                let (nodes, close) = build_block(text, regions, open)?;
                blocks.push(nodes);
                p = close + 1;
            }
            SNode { start, end, header_end: container, blocks }
        }
        _ => leaf(),
    })
}

fn aligned(block: &Block, nodes: &[SNode]) -> bool {
    block.statements.len() == nodes.len()
        && block.statements.iter().zip(nodes).all(|(stmt, node)| {
            let blocks = ast_blocks(stmt);
            blocks.len() == node.blocks.len()
                && blocks.iter().zip(&node.blocks).all(|(b, n)| aligned(b, n))
        })
}

fn flatten<'a>(block: &'a Block, nodes: &'a [SNode], out: &mut Vec<(&'a Statement, &'a SNode)>) {
    for (stmt, node) in block.statements.iter().zip(nodes) {
        out.push((stmt, node));
        for (b, n) in ast_blocks(stmt).into_iter().zip(&node.blocks) {
            flatten(b, n, out);
        }
    }
}

fn count(block: &Block) -> usize {
    block
        .statements
        .iter()
        .map(|s| 1 + ast_blocks(s).iter().map(|b| count(b)).sum::<usize>())
        .sum()
}

/// On-sira dolasimda ilk `budget` deyimi iceren govde kopyasi.
fn take_block(block: &Block, budget: &mut usize) -> Block {
    let mut statements = Vec::new();
    for stmt in &block.statements {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        statements.push(take_stmt(stmt, budget));
    }
    Block { statements }
}

fn take_stmt(stmt: &Statement, budget: &mut usize) -> Statement {
    match stmt {
        Statement::If { condition, then_block, else_block } => {
            let then_block = take_block(then_block, budget);
            let else_block = else_block.as_ref().map(|b| take_block(b, budget));
            Statement::If { condition: condition.clone(), then_block, else_block }
        }
        Statement::While { condition, body } => {
            Statement::While { condition: condition.clone(), body: take_block(body, budget) }
        }
        Statement::For { var, start, end, step, body } => Statement::For {
            var: var.clone(),
            start: start.clone(),
            end: end.clone(),
            step: step.clone(),
            body: take_block(body, budget),
        },
        Statement::ScopeBlock { name, body } => {
            Statement::ScopeBlock { name: name.clone(), body: take_block(body, budget) }
        }
        Statement::ValidateBlock { target, schema, on_fail, success_scope } => {
            let on_fail = Box::new(take_block(on_fail, budget));
            let success_scope = Box::new(take_block(success_scope, budget));
            Statement::ValidateBlock { target: target.clone(), schema: schema.clone(), on_fail, success_scope }
        }
        Statement::Match { expr, arms } => Statement::Match {
            expr: expr.clone(),
            arms: arms
                .iter()
                .map(|arm| MatchArm { pattern: arm.pattern.clone(), body: take_block(&arm.body, budget) })
                .collect(),
        },
        other => other.clone(),
    }
}

/// Mesajdaki ilk '...' arasindaki ad.
fn quoted_name(message: &str) -> Option<&str> {
    let start = message.find('\'')? + 1;
    let len = message[start..].find('\'')?;
    Some(&message[start..start + len])
}

// ─── Locator ───────────────────────────────────────────────────

struct FnSpan {
    qualified: String,
    file: usize,
    start: usize,
    end: usize,
    body_open: Option<usize>,
}

pub struct Locator<'a> {
    sources: &'a [Source],
    regions: Vec<Vec<Region>>,
    functions: Vec<FnSpan>,
}

impl<'a> Locator<'a> {
    pub fn new(sources: &'a [Source]) -> Self {
        let mut regions = Vec::new();
        let mut functions = Vec::new();
        for (file, src) in sources.iter().enumerate() {
            let r = lex::classify(&src.text);
            for (start, end, item) in top_items(&src.text) {
                if let TopLevel::Function(f) = item {
                    let mut path = src.prefix.clone();
                    path.push(f.name.clone());
                    functions.push(FnSpan {
                        qualified: path.join("::"),
                        file,
                        start,
                        end,
                        body_open: lex::find_open_brace(&src.text, &r, start, end),
                    });
                }
            }
            regions.push(r);
        }
        Locator { sources, regions, functions }
    }

    fn find(&self, qualified: &str) -> Option<&FnSpan> {
        self.functions.iter().find(|f| f.qualified == qualified)
    }

    /// `fn ad` kismindaki ad.
    pub fn function_header(&self, qualified: &str) -> Option<Located> {
        let span = self.find(qualified)?;
        let src = &self.sources[span.file];
        let regions = &self.regions[span.file];
        let simple = qualified.rsplit("::").next().unwrap_or(qualified);
        let fn_kw = lex::find_word(&src.text, regions, span.start, span.end, "fn")?;
        let name = lex::find_word(&src.text, regions, fn_kw + 2, span.end, simple)?;
        Some(at(src, name, name + simple.len(), "function"))
    }

    /// Yorumlayici icin: fonksiyonun her deyiminin adresi -> kaynak konumu
    /// (deyimin ilk satiri). `func`, yorumlayicinin calistirdigi AST dugumudur.
    pub fn statement_locations(&self, qualified: &str, func: &FunctionDef) -> Vec<(usize, Located)> {
        let Some(span) = self.find(qualified) else { return vec![] };
        let src = &self.sources[span.file];
        let regions = &self.regions[span.file];
        let text = &src.text;
        let Some(open) = span.body_open else { return vec![] };
        let Some((nodes, _)) = build_block(text, regions, open) else { return vec![] };
        if !aligned(&func.body, &nodes) {
            return vec![];
        }
        let mut flat = Vec::new();
        flatten(&func.body, &nodes, &mut flat);
        flat.into_iter()
            .map(|(stmt, node)| {
                let end = lex::line_end(text, node.start).min(node.header_end.min(node.end));
                let end = lex::trim_end(text, regions, node.start, end).max(node.start + 1);
                (stmt as *const Statement as usize, at(src, node.start, end, "statement"))
            })
            .collect()
    }

    /// Analiz hatasinin konumu. `check`, hatayi veren analizorun kendisidir.
    pub fn analysis_error(
        &self,
        function: &FunctionDef,
        error: &str,
        kind: &str,
        symbols: &SymbolTable,
        check: &dyn Fn(&FunctionDef) -> Result<(), String>,
    ) -> Option<Located> {
        let header = self.function_header(&function.name);
        let Some(span) = self.find(&function.name) else { return header };
        let src = &self.sources[span.file];
        let regions = &self.regions[span.file];
        let text = &src.text;
        let Some(open) = span.body_open else { return header };
        let Some((nodes, _)) = build_block(text, regions, open) else { return header };
        if !aligned(&function.body, &nodes) {
            return header;
        }
        let mut flat = Vec::new();
        flatten(&function.body, &nodes, &mut flat);
        let total = count(&function.body);

        let mut culprit = None;
        for k in 1..=total {
            let mut budget = k;
            let body = take_block(&function.body, &mut budget);
            let truncated = FunctionDef { body, ..function.clone() };
            if let Err(e) = check(&truncated) {
                if e == error {
                    culprit = Some(k - 1);
                    break;
                }
            }
        }
        let Some(index) = culprit else { return header };
        let (stmt, node) = flat[index];
        let region_end = lex::trim_end(text, regions, node.start, node.header_end.min(node.end));
        let (from, to, precision) = match refine(text, regions, stmt, node.start, region_end, error, kind, symbols) {
            Some((from, to)) => (from, to, "exact"),
            None => {
                let line_end = lex::line_end(text, node.start).min(region_end);
                let line_end = lex::trim_end(text, regions, node.start, line_end);
                (node.start, line_end.max(node.start + 1), "statement")
            }
        };
        Some(at(src, from, to, precision))
    }
}

/// Deyimin icinde hataya yol acan adi/anahtar sozcugu arar.
#[allow(clippy::too_many_arguments)]
fn refine(
    text: &str,
    regions: &[Region],
    stmt: &Statement,
    start: usize,
    end: usize,
    error: &str,
    kind: &str,
    symbols: &SymbolTable,
) -> Option<(usize, usize)> {
    let word = |from: usize, w: &str| lex::find_word(text, regions, from, end, w).map(|p| (p, p + w.len()));
    // `let x = ...` / `const x = ...` icin aramayi `=`'den sonra baslat.
    let after_eq = || {
        (start..end)
            .find(|&i| {
                text.as_bytes()[i] == b'='
                    && regions[i] == Region::Code
                    && text.as_bytes().get(i + 1) != Some(&b'=')
            })
            .map(|i| i + 1)
            .unwrap_or(start)
    };
    let value_start = match stmt {
        Statement::Let(_) | Statement::Const { .. } => after_eq(),
        Statement::Assign { name, .. } | Statement::IndexAssign { name, .. } if kind == "taint" => {
            word(start, name).map(|(_, e)| e).unwrap_or(start)
        }
        _ => start,
    };

    match kind {
        "taint" => {
            let name = quoted_name(error)?;
            if error.contains("zaten temiz") {
                let v = word(start, "validate")?;
                return word(v.1, name);
            }
            word(value_start, name).or_else(|| word(start, name))
        }
        "scope" => {
            if let Some(name) = quoted_name(error) {
                if error.contains("(validate)") {
                    let v = word(start, "validate")?;
                    return word(v.1, name);
                }
                return word(value_start, name).or_else(|| word(start, name));
            }
            for kw in ["spawn", "break", "continue"] {
                if error.starts_with(&format!("`{kw}`")) {
                    return word(start, kw);
                }
            }
            None
        }
        "determinism" => {
            if error.starts_with("`call ") {
                let name = quoted_name(error)?;
                let mut from = start;
                while let Some((c, c_end)) = word(from, "call") {
                    let next = lex::skip_sp(text, c_end);
                    if text[next..].starts_with(name) {
                        return Some((c, next + name.len()));
                    }
                    from = c_end;
                }
                return word(start, name);
            }
            // deterministic fonksiyonda I/O: deyimdeki ilk saf olmayan oge
            let mut candidates: Vec<String> = [
                "call", "spawn", "scope", "__rust__", "Console.read", "HTTP.get", "Util.now",
                "Util.to_int", "input", "inputln",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            for (name, f) in &symbols.functions {
                if matches!(f.purity, Purity::Nondeterministic) {
                    candidates.push(name.clone());
                }
            }
            let (from, mut to) = candidates
                .iter()
                .filter_map(|c| word(start, c))
                .min_by_key(|(p, _)| *p)?;
            if &text[from..to] == "call" {
                // `call Util.now` gibi: cagrilan adi da isaretle
                let next = lex::skip_sp(text, to);
                let len = text[next..]
                    .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == ':'))
                    .unwrap_or(text.len() - next);
                if len > 0 && next + len <= end {
                    to = next + len;
                }
            }
            Some((from, to))
        }
        _ => None,
    }
}
