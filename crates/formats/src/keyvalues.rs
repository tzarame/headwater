//! KeyValues text: `gameinfo.txt`, materials, screens, sounds and the words for the user.
//! Rules: `docs/formats/game-content.md`, section 1, and `docs/formats/materials.md`, section 1.

const MAX_DEPTH: usize = 64;

/// The names that conditions have, and whether they are true on this machine. Windows and consoles
/// are told apart by `$WIN32`, so it is true on every PC.
const CONDITIONS: [(&str, bool); 7] = [
    ("$WIN32", true),
    ("$X360", false),
    ("$WINDOWS", cfg!(windows)),
    ("$LINUX", cfg!(target_os = "linux")),
    ("$OSX", cfg!(target_os = "macos")),
    ("$POSIX", cfg!(unix)),
    // A small screen.
    ("$DECK", false),
];

#[derive(Debug)]
pub struct Document {
    pub pairs: Vec<Pair>,
    /// Files that it names by `#base`. What they hold belongs behind `pairs`: `Game::load_pairs` of
    /// `headwater_files` puts it there.
    pub bases: Vec<String>,
    pub warnings: Vec<String>,
}

/// Pairs keep the order of the file, and names may repeat.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub key: String,
    pub value: Value,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Block(Vec<Pair>),
}

/// The first block with this name.
pub fn find_block<'a>(pairs: &'a [Pair], key: &str) -> Option<&'a [Pair]> {
    pairs.iter().find_map(|pair| match &pair.value {
        Value::Block(block) if pair.key.eq_ignore_ascii_case(key) => Some(block.as_slice()),
        _ => None,
    })
}

/// The first text with this name.
pub fn find_text<'a>(pairs: &'a [Pair], key: &str) -> Option<&'a str> {
    pairs.iter().find_map(|pair| match &pair.value {
        Value::Text(text) if pair.key.eq_ignore_ascii_case(key) => Some(text.as_str()),
        _ => None,
    })
}

impl Pair {
    /// For [`write`].
    pub fn text(key: &str, value: impl ToString) -> Self {
        let value = Value::Text(value.to_string());
        let (key, line) = (key.to_owned(), 0);
        Self { key, value, line }
    }

    /// The pairs in a block. A text has none.
    pub fn inside(&self) -> &[Self] {
        match &self.value {
            Value::Block(pairs) => pairs,
            Value::Text(_) => &[],
        }
    }

    /// The same for a block.
    pub fn block(key: &str, pairs: Vec<Self>) -> Self {
        let value = Value::Block(pairs);
        let (key, line) = (key.to_owned(), 0);
        Self { key, value, line }
    }
}

/// The text that [`parse`] reads as these pairs. It has no way to hold a quote inside of a text:
/// that becomes an apostrophe.
pub fn write(pairs: &[Pair]) -> String {
    fn add(pairs: &[Pair], depth: usize, text: &mut String) {
        let indent = "\t".repeat(depth);
        for Pair { key, value, .. } in pairs {
            let key = key.replace('"', "'");
            match value {
                Value::Text(value) => {
                    let value = value.replace('"', "'");
                    text.push_str(&format!("{indent}\"{key}\"\t\"{value}\"\n"));
                }
                Value::Block(pairs) => {
                    text.push_str(&format!("{indent}\"{key}\"\n{indent}{{\n"));
                    add(pairs, depth + 1, text);
                    text.push_str(&format!("{indent}}}\n"));
                }
            }
        }
    }
    let mut text = String::new();
    add(pairs, 0, &mut text);
    text
}

/// Backslashes are ordinary letters: they stand in paths such as `models\name`.
pub fn parse(data: &[u8]) -> Result<Document, String> {
    parse_as(data, Kind::Whole)
}

/// Reads words for the user, where `\n` and the like in a value stand for a sign.
pub fn parse_words(data: &[u8]) -> Result<Document, String> {
    parse_as(data, Kind::Words)
}

/// The same for whoever plays with a gamepad: the entries for a console count in place of those for a PC.
pub fn parse_words_of_pads(data: &[u8]) -> Result<Document, String> {
    parse_as(data, Kind::WordsOfPads)
}

/// Whether an entry with a condition such as `[!$DECK]` counts.
pub fn is_true(condition: &str) -> bool {
    let (name, is_wanted) = name_in(condition);
    match truth(name) {
        Some(is_so) => is_so == is_wanted,
        // Nothing is known by such a name, unless it is no name at all.
        None => !is_wanted && is_name(name),
    }
}

/// The name in a condition, and whether it has to be true.
fn name_in(condition: &str) -> (&str, bool) {
    let name = condition.trim_matches(['[', ']']);
    name.strip_prefix('!')
        .map_or((name, true), |name| (name, false))
}

fn truth(name: &str) -> Option<bool> {
    let mut known = CONDITIONS.iter();
    known
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|(_, is_so)| *is_so)
}

fn is_name(name: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    name.strip_prefix('$')
        .is_some_and(|name| name.chars().all(is_letter))
}

/// Reads a material: up to the end of its first block. Text after it is only reported.
pub fn parse_material(data: &[u8]) -> Result<Document, String> {
    parse_as(data, Kind::Material)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Whole,
    Material,
    Words,
    /// Words for whoever plays with a gamepad: those of consoles count, and not those of the PC.
    WordsOfPads,
}

/// A block that is still open.
struct Open {
    key: String,
    line: usize,
    /// The pairs before it.
    outer: Vec<Pair>,
    /// Its condition is true, or it has none.
    counts: bool,
}

fn parse_as(data: &[u8], kind: Kind) -> Result<Document, String> {
    let mut warnings = Vec::new();
    let decoded;
    let data = if let Some(data) = data.strip_prefix(b"\xff\xfe") {
        let units = data.as_chunks::<2>().0.iter();
        let units: Vec<_> = units.map(|unit| u16::from_le_bytes(*unit)).collect();
        decoded = String::from_utf16_lossy(&units);
        decoded.as_bytes()
    } else {
        data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)
    };
    if std::str::from_utf8(data).is_err() {
        warnings.push("text is not UTF-8, unreadable characters are replaced".to_owned());
    }
    let mut tokens = Tokens {
        rest: data,
        line: 1,
        warnings,
        kind,
    };

    let mut open: Vec<Open> = Vec::new();
    let mut pairs: Vec<Pair> = Vec::new();
    let mut bases = Vec::new();
    loop {
        tokens.skip();
        let line = tokens.line;
        if tokens.condition().is_some() {
            let warning = format!("line {line}: a condition before a name is ignored");
            tokens.warnings.push(warning);
        }
        let Some((token, line)) = tokens.next(false)? else {
            break;
        };
        let key = match token {
            Token::Word(key) => key,
            Token::Open => return Err(format!("line {line}: `{{` without a name before it")),
            Token::Close => {
                let Some(block) = open.pop() else {
                    return Err(format!("line {line}: extra `}}`"));
                };
                let value = Value::Block(std::mem::replace(&mut pairs, block.outer));
                let (key, line) = (block.key, block.line);
                if block.counts {
                    pairs.push(Pair { key, value, line });
                }
                if kind == Kind::Material && open.is_empty() {
                    tokens.expect_end()?;
                    break;
                }
                continue;
            }
        };
        let counts = tokens.condition().unwrap_or(true);
        match tokens.next(true)? {
            Some((Token::Word(text), _)) => {
                if !tokens.condition().unwrap_or(true) || !counts {
                    continue;
                }
                let is = |name: &str| key.eq_ignore_ascii_case(name);
                if is("#base") && open.is_empty() {
                    bases.push(text);
                } else if is("#base") || is("#include") {
                    let warning = format!("line {line}: {key} is not supported and ignored");
                    tokens.warnings.push(warning);
                } else {
                    let value = Value::Text(text);
                    pairs.push(Pair { key, value, line });
                }
            }
            Some((Token::Open, _)) if open.len() == MAX_DEPTH => {
                return Err(format!(
                    "line {line}: blocks are nested deeper than {MAX_DEPTH}"
                ));
            }
            Some((Token::Open, _)) => {
                let outer = std::mem::take(&mut pairs);
                open.push(Open {
                    key,
                    line,
                    outer,
                    counts,
                });
            }
            Some((Token::Close, _)) | None => {
                return Err(format!("line {line}: name without a value"));
            }
        }
    }
    if let Some(Open { line, .. }) = open.last() {
        return Err(format!("line {line}: block is not closed"));
    }
    Ok(Document {
        pairs,
        bases,
        warnings: tokens.warnings,
    })
}

enum Token {
    Word(String),
    Open,
    Close,
}

struct Tokens<'a> {
    rest: &'a [u8],
    line: usize,
    warnings: Vec<String>,
    kind: Kind,
}

impl Tokens<'_> {
    fn expect_end(&mut self) -> Result<(), String> {
        match self.next(false) {
            Ok(None) => {}
            Ok(Some((Token::Close, line))) => return Err(format!("line {line}: extra `}}`")),
            Ok(Some(_)) | Err(_) => {
                let line = self.line;
                let warning = format!("line {line}: text after the first block is ignored");
                self.warnings.push(warning);
            }
        }
        Ok(())
    }

    /// The next token and the line it starts on. Only values can have escapes.
    fn next(&mut self, is_value: bool) -> Result<Option<(Token, usize)>, String> {
        self.skip();
        let line = self.line;
        let token = match self.rest {
            [] => return Ok(None),
            [b'{', ..] => {
                self.take(1);
                Token::Open
            }
            [b'}', ..] => {
                self.take(1);
                Token::Close
            }
            [b'"', ..] => {
                self.take(1);
                let has_escapes = is_value && matches!(self.kind, Kind::Words | Kind::WordsOfPads);
                let mut is_escaped = false;
                let length = self.length_until(|byte| {
                    let is_end = byte == b'"' && !is_escaped;
                    is_escaped = has_escapes && byte == b'\\' && !is_escaped;
                    is_end
                });
                if length == self.rest.len() {
                    return Err(format!("line {line}: quote is not closed"));
                }
                let word = self.take(length);
                self.take(1);
                Token::Word(if has_escapes { unescaped(&word) } else { word })
            }
            _ => {
                let is_end = |byte: u8| is_space(byte) || matches!(byte, b'{' | b'}' | b'"');
                Token::Word(self.take(self.length_until(is_end)))
            }
        };
        Ok(Some((token, line)))
    }

    /// Goes over spaces and comments.
    fn skip(&mut self) {
        loop {
            match self.rest {
                [byte, ..] if is_space(*byte) => self.take(1),
                [b'/', b'/', ..] => self.take(self.length_until(|byte| byte == b'\n')),
                _ => return,
            };
        }
    }

    /// Whether the conditions that come next are true. `None` if there are none.
    fn condition(&mut self) -> Option<bool> {
        let mut found = None;
        loop {
            self.skip();
            let Some(length) = self.condition_length() else {
                return found;
            };
            let line = self.line;
            let condition = self.take(length);
            let (name, _) = name_in(&condition);
            let problem = if found.is_some() {
                Some("follows another one, so its entry is left out")
            } else if !is_name(name) {
                Some("has more than a name, so its entry is left out")
            } else if truth(name).is_none() {
                Some("is unknown and not true")
            } else {
                None
            };
            if let Some(problem) = problem {
                let warning = format!("condition {condition} {problem}");
                // Once is enough.
                if !self.warnings.iter().any(|known| known.ends_with(&warning)) {
                    self.warnings.push(format!("line {line}: {warning}"));
                }
            }
            let is_swapped = self.kind == Kind::WordsOfPads && ["$WIN32", "$X360"].contains(&name);
            found = Some(found.is_none() && is_true(&condition) != is_swapped);
        }
    }

    fn length_until(&self, is_end: impl FnMut(u8) -> bool) -> usize {
        let end = self.rest.iter().copied().position(is_end);
        end.unwrap_or(self.rest.len())
    }

    /// Recognises `[$WIN32]` and `[!$WIN32]`. Values such as `[1 1 1]` have no `$`.
    fn condition_length(&self) -> Option<usize> {
        let inside = self.rest.strip_prefix(b"[")?;
        if !inside.starts_with(b"$") && !inside.starts_with(b"!$") {
            return None;
        }
        // Stopping at the next `[` keeps the whole parse linear.
        let is_end = |byte: &u8| matches!(byte, b']' | b'[' | b'\n' | b'"' | b'{' | b'}');
        let length = inside.iter().position(is_end)?;
        (inside[length] == b']').then_some(length + 2)
    }

    fn take(&mut self, length: usize) -> String {
        let (taken, rest) = self.rest.split_at(length);
        self.line += taken.iter().filter(|&&byte| byte == b'\n').count();
        self.rest = rest;
        String::from_utf8_lossy(taken).into_owned()
    }
}

fn is_space(byte: u8) -> bool {
    // One file of the game has a zero in it.
    byte.is_ascii_whitespace() || byte == 0
}

fn unescaped(word: &str) -> String {
    let mut text = String::with_capacity(word.len());
    let mut letters = word.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            text.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some(letter @ ('"' | '\\')) => text.push(letter),
            other => {
                text.push('\\');
                text.extend(other);
            }
        }
    }
    text
}
