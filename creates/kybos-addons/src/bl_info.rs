//! Metadata of legacy add-ons: the `bl_info` dictionary in their Python source.
//!
//! Blender does not import an add-on to list it. It reads the source up to the first line that starts with `bl_info`, keeps the lines from there to the next blank line and evaluates the assigned value with `ast.literal_eval`. [`read_bl_info`] follows the same rule with a parser for the literals `literal_eval` accepts, apart from complex numbers and named Unicode escapes.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

/// Nesting limit of the literal parser, so a hostile file cannot exhaust the stack.
const MAX_DEPTH: usize = 64;

/// Fields of `bl_info` that Kybos shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BlInfo {
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
}

/// Reads `bl_info` from an add-on's source file; `Ok(None)` when Blender would find none.
///
/// # Errors
///
/// Returns the I/O error if the file cannot be opened or read.
pub(crate) fn read_bl_info(path: &Path) -> io::Result<Option<BlInfo>> {
    let mut reader = BufReader::new(File::open(path)?);
    Ok(bl_info_block(&mut reader)?
        .as_deref()
        .and_then(parse_bl_info))
}

/// Collects the lines from the first one starting with `bl_info` up to the next blank line.
///
/// Like Blender, gives up at the first line that is not valid UTF-8.
fn bl_info_block(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut block: Option<String> = None;
    let mut first = true;
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let Ok(mut line) = std::str::from_utf8(&buf) else {
            return Ok(None);
        };
        if first {
            line = line.strip_prefix('\u{feff}').unwrap_or(line);
            first = false;
        }
        match &mut block {
            None if line.starts_with("bl_info") => block = Some(line.to_owned()),
            None => {}
            Some(_) if line.trim_end().is_empty() => break,
            Some(text) => text.push_str(line),
        }
    }
    Ok(block)
}

/// Evaluates a `bl_info = {...}` block and picks the fields Kybos shows.
fn parse_bl_info(block: &str) -> Option<BlInfo> {
    let Value::Dict(entries) = parse_assignment(block)? else {
        return None;
    };
    // Python keeps the last value of a repeated key.
    let get = |key: &str| {
        entries
            .iter()
            .rev()
            .find(|(k, _)| matches!(k, Value::Str(s) if s == key))
            .map(|(_, v)| v)
    };
    Some(BlInfo {
        name: get("name").and_then(Value::text),
        version: get("version").and_then(Value::version),
        author: get("author").and_then(Value::text),
        description: get("description").and_then(Value::text),
        category: get("category").and_then(Value::text),
    })
}

/// A Python literal.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    None,
    /// A tuple, list or set, in source order.
    Seq(Vec<Value>),
    /// A dictionary with its entries in source order.
    Dict(Vec<(Value, Value)>),
}

impl Value {
    /// A string, or strings in a sequence joined with commas; `None` for anything else or blank text.
    fn text(&self) -> Option<String> {
        let text = match self {
            Self::Str(s) => s.trim().to_owned(),
            Self::Seq(items) => items
                .iter()
                .map(|item| match item {
                    Self::Str(s) => Some(s.trim()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?
                .join(", "),
            _ => return None,
        };
        (!text.is_empty()).then_some(text)
    }

    /// A version such as `(1, 2, 3)` or `"1.2"` written as `1.2.3` or `1.2`.
    fn version(&self) -> Option<String> {
        let scalar = |value: &Self| match value {
            Self::Int(n) => Some(n.to_string()),
            Self::Float(f) => Some(f.to_string()),
            Self::Str(s) => Some(s.trim().to_owned()),
            _ => None,
        };
        let text = match self {
            Self::Seq(items) => items
                .iter()
                .map(scalar)
                .collect::<Option<Vec<_>>>()?
                .join("."),
            other => scalar(other)?,
        };
        (!text.is_empty()).then_some(text)
    }
}

/// Parses `bl_info = <literal>` at the start of `text`; the statement must end after the literal.
fn parse_assignment(text: &str) -> Option<Value> {
    let mut parser = Parser {
        src: text,
        pos: 0,
        depth: 0,
    };
    if parser.identifier()? != "bl_info" {
        return None;
    }
    parser.skip_space(false);
    // `bl_info: dict = ...`, `bl_info == ...` and `bl_info[...] = ...` are not plain assignments, which Blender ignores.
    if !parser.eat('=') || parser.peek() == Some('=') {
        return None;
    }
    let value = parser.value(false)?;
    parser.skip_space(false);
    match parser.peek() {
        None | Some('\n' | '\r' | ';' | '#') => Some(value),
        _ => None,
    }
}

/// Recursive descent parser over Python source text.
struct Parser<'a> {
    src: &'a str,
    /// Byte offset of the next character; always on a character boundary.
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        self.src.get(self.pos..).unwrap_or_default()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.pos += expected.len_utf8();
            true
        } else {
            false
        }
    }

    /// Skips spaces and backslash line continuations; inside brackets also newlines and comments.
    fn skip_space(&mut self, nested: bool) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\x0c') => self.pos += 1,
                Some('\r' | '\n') if nested => self.pos += 1,
                Some('#') if nested => {
                    let line_end = self.rest().find(['\n', '\r']).unwrap_or(self.rest().len());
                    self.pos += line_end;
                }
                Some('\\') if matches!(self.peek_second(), Some('\n' | '\r')) => {
                    // The line break after the backslash is `\r\n`, `\r` or `\n`.
                    self.pos += 1;
                    self.eat('\r');
                    self.eat('\n');
                }
                _ => break,
            }
        }
    }

    fn identifier(&mut self) -> Option<&str> {
        let start = self.pos;
        let len = self
            .rest()
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(self.rest().len());
        if len == 0 || self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return None;
        }
        self.pos += len;
        self.src.get(start..self.pos)
    }

    fn value(&mut self, nested: bool) -> Option<Value> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        self.skip_space(nested);
        let value = match self.peek()? {
            '{' => self.dict_or_set(),
            '[' => self.sequence(']'),
            '(' => self.parenthesized(),
            '"' | '\'' => self.strings(nested),
            '-' | '+' => self.signed(nested),
            c if c.is_ascii_digit() || c == '.' => self.number(),
            _ if self.string_prefix().is_some() => self.strings(nested),
            _ => match self.identifier()? {
                "True" => Some(Value::Bool(true)),
                "False" => Some(Value::Bool(false)),
                "None" => Some(Value::None),
                _ => None,
            },
        };
        self.depth -= 1;
        value
    }

    /// Items up to `close`, separated by commas with an optional trailing comma.
    fn items(&mut self, close: char, mut items: Vec<Value>) -> Option<Vec<Value>> {
        loop {
            self.skip_space(true);
            if self.eat(close) {
                return Some(items);
            }
            items.push(self.value(true)?);
            self.skip_space(true);
            if !self.eat(',') {
                self.skip_space(true);
                return self.eat(close).then_some(items);
            }
        }
    }

    fn sequence(&mut self, close: char) -> Option<Value> {
        self.bump();
        self.items(close, Vec::new()).map(Value::Seq)
    }

    /// `()` and `(a, ...)` are tuples; `(a)` is just `a`.
    fn parenthesized(&mut self) -> Option<Value> {
        self.bump();
        self.skip_space(true);
        if self.eat(')') {
            return Some(Value::Seq(Vec::new()));
        }
        let first = self.value(true)?;
        self.skip_space(true);
        if self.eat(')') {
            return Some(first);
        }
        if !self.eat(',') {
            return None;
        }
        self.items(')', vec![first]).map(Value::Seq)
    }

    fn dict_or_set(&mut self) -> Option<Value> {
        self.bump();
        self.skip_space(true);
        if self.eat('}') {
            return Some(Value::Dict(Vec::new()));
        }
        let first = self.value(true)?;
        self.skip_space(true);
        if !self.eat(':') {
            return if self.eat(',') {
                self.items('}', vec![first]).map(Value::Seq)
            } else {
                self.eat('}').then(|| Value::Seq(vec![first]))
            };
        }
        let mut entries = vec![(first, self.value(true)?)];
        loop {
            self.skip_space(true);
            if self.eat('}') {
                return Some(Value::Dict(entries));
            }
            if !self.eat(',') {
                return None;
            }
            self.skip_space(true);
            if self.eat('}') {
                return Some(Value::Dict(entries));
            }
            let key = self.value(true)?;
            self.skip_space(true);
            if !self.eat(':') {
                return None;
            }
            entries.push((key, self.value(true)?));
        }
    }

    fn signed(&mut self, nested: bool) -> Option<Value> {
        let negative = self.bump()? == '-';
        self.skip_space(nested);
        match (self.number()?, negative) {
            (Value::Int(n), true) => n.checked_neg().map(Value::Int),
            (Value::Float(f), true) => Some(Value::Float(-f)),
            (value, _) => Some(value),
        }
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.pos;
        let hex = self.rest().starts_with("0x") || self.rest().starts_with("0X");
        let mut previous = '\0';
        while let Some(c) = self.peek() {
            let exponent_sign = !hex && matches!(c, '+' | '-') && matches!(previous, 'e' | 'E');
            if !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || exponent_sign) {
                break;
            }
            previous = c;
            self.pos += 1;
        }
        let text: String = self
            .src
            .get(start..self.pos)?
            .chars()
            .filter(|&c| c != '_')
            .collect();
        let lower = text.to_ascii_lowercase();
        let radix = [("0x", 16), ("0o", 8), ("0b", 2)]
            .into_iter()
            .find_map(|(prefix, radix)| lower.strip_prefix(prefix).map(|digits| (digits, radix)));
        if let Some((digits, radix)) = radix {
            return i64::from_str_radix(digits, radix).ok().map(Value::Int);
        }
        if lower.contains(['.', 'e']) {
            return lower.parse().ok().map(Value::Float);
        }
        // Python 3 rejects leading zeros in decimal integers other than zero itself.
        if lower.len() > 1 && lower.starts_with('0') && lower.bytes().any(|b| b != b'0') {
            return None;
        }
        lower.parse().ok().map(Value::Int)
    }

    /// Length of a string prefix such as `r`, `u` or `rb` before a quote, and whether it makes the string raw.
    ///
    /// Formatted strings are not literals, so `f` prefixes yield `None` like any other identifier.
    fn string_prefix(&self) -> Option<(usize, bool)> {
        let rest = self.rest();
        let quote = rest.find(['"', '\''])?;
        let prefix = rest.get(..quote)?.to_ascii_lowercase();
        match prefix.as_str() {
            "" | "u" | "b" => Some((quote, false)),
            "r" | "br" | "rb" => Some((quote, true)),
            _ => None,
        }
    }

    /// A string literal followed by any adjacent literals, which Python concatenates.
    fn strings(&mut self, nested: bool) -> Option<Value> {
        let mut text = self.string()?;
        loop {
            self.skip_space(nested);
            if !matches!(self.peek(), Some('"' | '\'')) && self.string_prefix().is_none() {
                break;
            }
            text.push_str(&self.string()?);
        }
        Some(Value::Str(text))
    }

    fn string(&mut self) -> Option<String> {
        let (prefix, raw) = self.string_prefix()?;
        self.pos += prefix;
        let quote = self.bump()?;
        let triple_quote: String = [quote, quote].iter().collect();
        let triple = self.rest().starts_with(&triple_quote);
        if triple {
            self.pos += 2;
        }
        let mut text = String::new();
        loop {
            match self.bump()? {
                c if c == quote => {
                    if !triple {
                        return Some(text);
                    }
                    if self.rest().starts_with(&triple_quote) {
                        self.pos += 2;
                        return Some(text);
                    }
                    text.push(c);
                }
                '\\' if raw => {
                    // A raw string keeps the backslash, which still stops the next character from closing the string.
                    text.push('\\');
                    text.push(self.bump()?);
                }
                '\\' => self.escape(&mut text)?,
                '\r' | '\n' if !triple => return None,
                '\r' => {
                    self.eat('\n');
                    text.push('\n');
                }
                c => text.push(c),
            }
        }
    }

    fn escape(&mut self, text: &mut String) -> Option<()> {
        let c = self.bump()?;
        match c {
            '\n' => {}
            '\r' => {
                self.eat('\n');
            }
            '\\' | '\'' | '"' => text.push(c),
            'a' => text.push('\x07'),
            'b' => text.push('\x08'),
            'f' => text.push('\x0c'),
            'n' => text.push('\n'),
            'r' => text.push('\r'),
            't' => text.push('\t'),
            'v' => text.push('\x0b'),
            'x' => text.push(self.hex_char(2)?),
            'u' => text.push(self.hex_char(4)?),
            'U' => text.push(self.hex_char(8)?),
            '0'..='7' => {
                let mut value = c.to_digit(8)?;
                for _ in 0..2 {
                    match self.peek().and_then(|d| d.to_digit(8)) {
                        Some(digit) => {
                            value = value * 8 + digit;
                            self.pos += 1;
                        }
                        None => break,
                    }
                }
                text.push(char::from_u32(value)?);
            }
            // Named escapes need the Unicode name table, so `\N{...}` stays as written.
            other => {
                text.push('\\');
                text.push(other);
            }
        }
        Some(())
    }

    fn hex_char(&mut self, digits: usize) -> Option<char> {
        let hex = self.rest().get(..digits)?;
        let value = u32::from_str_radix(hex, 16).ok()?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.pos += digits;
        char::from_u32(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(source: &str) -> Option<BlInfo> {
        bl_info_block(&mut source.as_bytes())
            .unwrap()
            .as_deref()
            .and_then(parse_bl_info)
    }

    #[test]
    fn reads_a_typical_bl_info() {
        let source = r#"# SPDX-License-Identifier: GPL-2.0-or-later

bl_info = {
    "name": "Node Wrangler",
    "author": "Bartek Skorupa, Greg Zaal, Sebastian Koenig",
    "version": (3, 54),
    "blender": (4, 2, 0),
    "location": "Node Editor Toolbar or Shift-W",
    "description": "Various tools to enhance and speed up node-based workflow",
    "warning": "",
    "doc_url": "{BLENDER_MANUAL_URL}/addons/node/node_wrangler.html",
    "category": "Node",
}

import bpy
"#;
        assert_eq!(
            info(source),
            Some(BlInfo {
                name: Some("Node Wrangler".into()),
                version: Some("3.54".into()),
                author: Some("Bartek Skorupa, Greg Zaal, Sebastian Koenig".into()),
                description: Some(
                    "Various tools to enhance and speed up node-based workflow".into()
                ),
                category: Some("Node".into()),
            })
        );
    }

    #[test]
    fn handles_python_literal_syntax() {
        let source = "bl_info = {  # metadata\r\n    'name': ('Long ' \"name\"),\r\n    u'author': r'C:\\x', 'version': (1, 0x2, 0o3,),\r\n    'description': '''multi\r\nline''', \"category\": 'Esc\\u00e9 \\x41\\101\\n',\r\n    'blender': (2, 80, 0), 'flag': True, 'none': None, 'neg': -1.5e3, 'set': {1, 2},\r\n}\r\n";
        let parsed = info(source).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("Long name"));
        assert_eq!(parsed.author.as_deref(), Some("C:\\x"));
        assert_eq!(parsed.version.as_deref(), Some("1.2.3"));
        assert_eq!(parsed.description.as_deref(), Some("multi\nline"));
        assert_eq!(parsed.category.as_deref(), Some("Escé AA"));
    }

    #[test]
    fn a_blank_line_ends_the_block_like_in_blender() {
        let source = "bl_info = {\n    'name': 'Split',\n\n    'version': (1, 0),\n}\n";
        assert_eq!(info(source), None);
    }

    #[test]
    fn statements_after_the_dictionary_are_ignored() {
        let source = "bl_info = {'name': 'Tool', 'version': '2.1'}\nimport bpy\n";
        let parsed = info(source).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("Tool"));
        assert_eq!(parsed.version.as_deref(), Some("2.1"));
    }

    #[test]
    fn only_plain_literal_assignments_count() {
        for source in [
            "import bpy\n",
            "bl_info: dict = {'name': 'Annotated'}\n",
            "bl_info == {'name': 'Compared'}\n",
            "bl_info = dict(name='Call')\n",
            "bl_info = info = {'name': 'Chained'}\n",
            "bl_info_extra = {'name': 'Other'}\n",
            "bl_info = {'name': f'Formatted'}\n",
            "bl_info = {'name': 'Unterminated}\n",
            "  bl_info = {'name': 'Indented'}\n",
            "bl_info = ['not', 'a', 'dict']\n",
        ] {
            assert_eq!(info(source), None, "{source}");
        }
    }

    #[test]
    fn the_first_bl_info_line_wins_and_non_utf8_input_stops() {
        let source = "\u{feff}x = 1\nbl_info = {'name': 'First'}\n\nbl_info = {'name': 'Second'}\n";
        assert_eq!(info(source).unwrap().name.as_deref(), Some("First"));
        let mut bytes = b"x = '\xff'\nbl_info = {'name': 'Late'}\n".as_slice();
        assert_eq!(bl_info_block(&mut bytes).unwrap(), None);
    }

    #[test]
    fn deep_nesting_is_rejected() {
        let source = format!("bl_info = {}{}\n", "(".repeat(200), ")".repeat(200));
        assert_eq!(parse_assignment(&source), None);
    }

    #[test]
    fn numbers_follow_python_rules() {
        let number = |text: &str| {
            let mut parser = Parser {
                src: text,
                pos: 0,
                depth: 0,
            };
            parser.value(false)
        };
        assert_eq!(number("1_000"), Some(Value::Int(1000)));
        assert_eq!(number("-7"), Some(Value::Int(-7)));
        assert_eq!(number("0b101"), Some(Value::Int(5)));
        assert_eq!(number("2.5"), Some(Value::Float(2.5)));
        assert_eq!(number("1e-3"), Some(Value::Float(0.001)));
        assert_eq!(number("007"), None);
        assert_eq!(number("0"), Some(Value::Int(0)));
    }

    #[test]
    fn versions_and_texts_accept_common_shapes() {
        assert_eq!(
            Value::Seq(vec![Value::Int(1), Value::Int(2), Value::Int(3)]).version(),
            Some("1.2.3".into())
        );
        assert_eq!(Value::Str(" 0.9 ".into()).version(), Some("0.9".into()));
        assert_eq!(Value::Int(4).version(), Some("4".into()));
        assert_eq!(Value::Dict(Vec::new()).version(), None);
        assert_eq!(
            Value::Seq(vec![Value::Str("A".into()), Value::Str("B".into())]).text(),
            Some("A, B".into())
        );
        assert_eq!(Value::Str("  ".into()).text(), None);
        assert_eq!(Value::Int(1).text(), None);
    }
}
