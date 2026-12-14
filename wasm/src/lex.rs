//! Konum bulmak icin kucuk bir tarayici (lexer) yardimcilari.
//!
//! Zet AST'sinde satir/sutun bilgisi yok. Konumlari, derleyicinin kendi
//! parser fonksiyonlarini kaynak metnin dilimleri uzerinde calistirarak
//! buluyoruz; bu dosya yalnizca bosluk/yorum atlama, string/char atlama ve
//! sozcuk arama gibi yardimcilari icerir. Kurallar `src/parser.rs` ile ayni:
//! - yorum: `//` satir sonuna kadar (blok yorum yok)
//! - string: `"..."`, kacislar `\"`, `\\`, `\n`, `\t`; `${...}` icerigi ilk `}`
//!   karakterine kadar ifade olarak okunur (parser'daki `rest.find('}')` gibi)
//! - char: `'x'`, `'\n'`, `'\''` ...

/// parser.rs icindeki `sp` ile ayni: bosluklari ve `//` yorumlarini atlar.
pub fn skip_sp(text: &str, mut pos: usize) -> usize {
    let bytes = text.as_bytes();
    loop {
        let start = pos;
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n') {
            pos += 1;
        }
        if bytes[pos..].starts_with(b"//") {
            while pos < bytes.len() && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
                pos += 1;
            }
        }
        if pos == start {
            return pos;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    /// Kod (string/yorum disi) ya da `${...}` icindeki ifade.
    Code,
    /// String ya da char literal icerigi.
    Literal,
    /// `//` yorumu.
    Comment,
}

/// Metni bolgelere ayirir: her bayt icin Code/Literal/Comment.
pub fn classify(text: &str) -> Vec<Region> {
    let bytes = text.as_bytes();
    let mut out = vec![Region::Code; bytes.len()];
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                out[i] = Region::Comment;
                i += 1;
            }
            continue;
        }
        match bytes[i] {
            b'"' => {
                out[i] = Region::Literal;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'"' {
                        out[i] = Region::Literal;
                        i += 1;
                        break;
                    }
                    if bytes[i..].starts_with(b"${") {
                        out[i] = Region::Literal;
                        out[i + 1] = Region::Literal;
                        i += 2;
                        // ifade: ilk `}` karakterine kadar (parser ile ayni)
                        while i < bytes.len() && bytes[i] != b'}' {
                            out[i] = Region::Code;
                            i += 1;
                        }
                        if i < bytes.len() {
                            out[i] = Region::Literal;
                            i += 1;
                        }
                        continue;
                    }
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        out[i] = Region::Literal;
                        out[i + 1] = Region::Literal;
                        i += 2;
                        continue;
                    }
                    out[i] = Region::Literal;
                    i += 1;
                }
            }
            b'\'' => {
                // char literal: 'x' | '\x'  (cok baytli UTF-8 karakter de olabilir)
                let rest = &text[i + 1..];
                let body_len = if rest.starts_with('\\') {
                    rest.chars().take(2).map(char::len_utf8).sum::<usize>()
                } else {
                    rest.chars().next().map(char::len_utf8).unwrap_or(0)
                };
                let close = i + 1 + body_len;
                if close < bytes.len() && bytes[close] == b'\'' {
                    for slot in out.iter_mut().take(close + 1).skip(i) {
                        *slot = Region::Literal;
                    }
                    i = close + 1;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    out
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// `[from, to)` araliginda, kod bolgesindeki ilk `{` karakterini bulur.
pub fn find_open_brace(text: &str, regions: &[Region], from: usize, to: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let to = to.min(bytes.len());
    let mut i = from;
    while i < to {
        if bytes[i] == b'{' && regions[i] == Region::Code {
            // `call X.y() { timeout: N }` bir blok degil, cagrinin ayari: atlanir.
            match infra_config_end(text, regions, i, to) {
                Some(end) => i = end,
                None => return Some(i),
            }
        }
        i += 1;
    }
    None
}

/// `open` konumundaki `{` bir `{ timeout: N }` ayariysa kapanan `}`'in konumu.
fn infra_config_end(text: &str, regions: &[Region], open: usize, to: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut p = skip_sp(text, open + 1);
    if !bytes[p.min(bytes.len())..].starts_with(b"timeout") {
        return None;
    }
    p = skip_sp(text, p + "timeout".len());
    if bytes.get(p) != Some(&b':') {
        return None;
    }
    (p..to).find(|&k| bytes[k] == b'}' && regions[k] == Region::Code)
}

/// `[from, to)` araliginda `word` sozcugunu (tam sozcuk olarak) kod bolgesinde arar.
pub fn find_word(text: &str, regions: &[Region], from: usize, to: usize, word: &str) -> Option<usize> {
    if word.is_empty() {
        return None;
    }
    let bytes = text.as_bytes();
    let to = to.min(bytes.len());
    let mut i = from;
    while i + word.len() <= to {
        if regions[i] == Region::Code && bytes[i..].starts_with(word.as_bytes()) {
            let before_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            let after = i + word.len();
            let after_ok = after >= bytes.len() || !is_ident_byte(bytes[after]) || !is_ident_byte(*word.as_bytes().last().unwrap());
            if before_ok && after_ok {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Bayt ofsetini (satir, sutun) cifine cevirir. Satir 1 tabanli; sutun
/// UTF-16 birimi cinsinden (CodeMirror/JS ile uyumlu), 0 tabanli.
pub fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map(|p| p + 1).unwrap_or(0);
    let col = text[line_start..offset].encode_utf16().count();
    (line, col)
}

/// `offset`'in bulundugu satirin sonu ('\r' ve '\n' haric).
pub fn line_end(text: &str, offset: usize) -> usize {
    let rest = &text[offset.min(text.len())..];
    offset + rest.find(['\n', '\r']).unwrap_or(rest.len())
}

/// `[from, to)` araligindaki sondaki bosluk ve yorumlari kirpar.
pub fn trim_end(text: &str, regions: &[Region], from: usize, mut to: usize) -> usize {
    let bytes = text.as_bytes();
    while to > from {
        let b = bytes[to - 1];
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') || regions[to - 1] == Region::Comment {
            to -= 1;
        } else {
            break;
        }
    }
    to
}
