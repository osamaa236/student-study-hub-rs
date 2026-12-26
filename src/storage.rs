//! Persistence to a JSON file, implemented entirely by hand.
//!
//! This module contains a small but complete JSON implementation:
//!
//! * a serializer ([`Json::to_string_pretty`]) with correct string
//!   escaping, and
//! * a recursive-descent parser ([`parse_json`]) supporting objects,
//!   arrays, strings (including `\uXXXX` escapes and surrogate pairs),
//!   numbers, booleans and `null`.
//!
//! On top of that, [`store_to_json`] / [`store_from_json`] map the
//! application's [`Store`] model to and from JSON, and [`load_store`] /
//! [`save_store`] handle the file itself. Saving is atomic-ish: data is
//! written to a temporary sibling file first and then renamed over the
//! target, so a crash mid-write cannot corrupt the previous file.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::models::{Exam, Flashcard, GradeEntry, Store, StudySession, Subject, Topic};

/// A parsed JSON value. Object keys keep insertion order via `Vec`.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Looks up `key` in an object value.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value as `&str`, when it is a JSON string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }

    /// The value as `f64`, when it is a JSON number.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The value as `i64`, when it is a JSON number.
    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|n| n as i64)
    }

    /// The value as `u64`, when it is a non-negative JSON number.
    pub fn as_u64(&self) -> Option<u64> {
        self.as_f64().and_then(|n| {
            if n >= 0.0 {
                Some(n as u64)
            } else {
                None
            }
        })
    }

    /// The value as `bool`, when it is a JSON boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The value as a slice, when it is a JSON array.
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Serialises with two-space indentation, ending with a newline.
    pub fn to_string_pretty(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0);
        out.push('\n');
        out
    }

    fn write_pretty(&self, out: &mut String, indent: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Number(n) => out.push_str(&format_number(*n)),
            Json::String(s) => out.push_str(&escape_json_string(s)),
            Json::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    push_indent(out, indent + 1);
                    item.write_pretty(out, indent + 1);
                    if i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push(']');
            }
            Json::Object(pairs) => {
                if pairs.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (i, (key, value)) in pairs.iter().enumerate() {
                    push_indent(out, indent + 1);
                    out.push_str(&escape_json_string(key));
                    out.push_str(": ");
                    value.write_pretty(out, indent + 1);
                    if i + 1 < pairs.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push('}');
            }
        }
    }
}

fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

/// Formats a JSON number: integers without a decimal point, other
/// values with Rust's shortest round-trip representation.
fn format_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Escapes a string as a JSON string literal (including the quotes).
/// Non-ASCII text such as Arabic is kept as UTF-8, which is valid JSON
/// and keeps the data file human-readable.
pub fn escape_json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _source: &'a str,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Parser<'a> {
        Parser {
            chars: source.chars().collect(),
            pos: 0,
            _source: source,
        }
    }

    fn error(&self, message: &str) -> String {
        format!(
            "خطأ في ملف البيانات عند الحرف {} / JSON error at character {}: {message}",
            self.pos, self.pos
        )
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek();
        if ch.is_some() {
            self.pos += 1;
        }
        ch
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        self.skip_whitespace();
        if self.bump() == Some(expected) {
            Ok(())
        } else {
            Err(self.error(&format!("expected '{expected}'")))
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_whitespace();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => Ok(Json::String(self.parse_string()?)),
            Some('t') => self.parse_literal("true", Json::Bool(true)),
            Some('f') => self.parse_literal("false", Json::Bool(false)),
            Some('n') => self.parse_literal("null", Json::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.parse_number(),
            Some(c) => Err(self.error(&format!("unexpected character '{c}'"))),
            None => Err(self.error("unexpected end of input")),
        }
    }

    fn parse_literal(&mut self, literal: &str, value: Json) -> Result<Json, String> {
        for expected in literal.chars() {
            if self.bump() != Some(expected) {
                return Err(self.error(&format!("expected '{literal}'")));
            }
        }
        Ok(value)
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.expect('{')?;
        let mut pairs = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(Json::Object(pairs));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.expect(':')?;
            let value = self.parse_value()?;
            pairs.push((key, value));
            self.skip_whitespace();
            match self.bump() {
                Some(',') => continue,
                Some('}') => break,
                _ => return Err(self.error("expected ',' or '}' in object")),
            }
        }
        Ok(Json::Object(pairs))
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(']') {
            self.bump();
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_whitespace();
            match self.bump() {
                Some(',') => continue,
                Some(']') => break,
                _ => return Err(self.error("expected ',' or ']' in array")),
            }
        }
        Ok(Json::Array(items))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.bump() != Some('"') {
            return Err(self.error("expected string"));
        }
        let mut out = String::new();
        loop {
            let ch = self
                .bump()
                .ok_or_else(|| self.error("unterminated string"))?;
            match ch {
                '"' => break,
                '\\' => {
                    let esc = self
                        .bump()
                        .ok_or_else(|| self.error("unterminated escape"))?;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{08}'),
                        'f' => out.push('\u{0C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => out.push(self.parse_unicode_escape()?),
                        other => {
                            return Err(self.error(&format!("invalid escape '\\{other}'")));
                        }
                    }
                }
                c if (c as u32) < 0x20 => {
                    return Err(self.error("unescaped control character in string"));
                }
                c => out.push(c),
            }
        }
        Ok(out)
    }

    fn parse_hex4(&mut self) -> Result<u32, String> {
        let mut value: u32 = 0;
        for _ in 0..4 {
            let ch = self
                .bump()
                .ok_or_else(|| self.error("truncated \\u escape"))?;
            let digit = ch
                .to_digit(16)
                .ok_or_else(|| self.error("invalid hex digit in \\u escape"))?;
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.parse_hex4()?;
        if (0xD800..0xDC00).contains(&first) {
            // High surrogate: a low surrogate must follow as \uXXXX.
            if self.bump() != Some('\\') || self.bump() != Some('u') {
                return Err(self.error("high surrogate not followed by low surrogate"));
            }
            let second = self.parse_hex4()?;
            if !(0xDC00..0xE000).contains(&second) {
                return Err(self.error("invalid low surrogate"));
            }
            let code = 0x1_0000 + ((first - 0xD800) << 10) + (second - 0xDC00);
            char::from_u32(code).ok_or_else(|| self.error("invalid unicode code point"))
        } else {
            char::from_u32(first).ok_or_else(|| self.error("invalid unicode code point"))
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.bump();
        }
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.bump();
        }
        if self.peek() == Some('.') {
            self.bump();
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.bump();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.bump();
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        text.parse::<f64>()
            .map(Json::Number)
            .map_err(|_| self.error(&format!("invalid number '{text}'")))
    }
}

/// Parses a complete JSON document. Trailing non-whitespace is an error.
pub fn parse_json(text: &str) -> Result<Json, String> {
    let mut parser = Parser::new(text);
    let value = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.pos != parser.chars.len() {
        return Err(parser.error("trailing characters after JSON value"));
    }
    Ok(value)
}

// ---------------------------------------------------------------------
// Store <-> JSON mapping
// ---------------------------------------------------------------------

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Object(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn num(value: f64) -> Json {
    Json::Number(value)
}

fn text(value: &str) -> Json {
    Json::String(value.to_string())
}

/// Converts the whole store to a JSON value (schema version 1).
pub fn store_to_json(store: &Store) -> Json {
    let subjects = store
        .subjects
        .iter()
        .map(|subject| {
            let topics = subject
                .topics
                .iter()
                .map(|topic| {
                    obj(vec![
                        ("id", num(topic.id as f64)),
                        ("title", text(&topic.title)),
                        ("done", Json::Bool(topic.done)),
                    ])
                })
                .collect();
            obj(vec![
                ("id", num(subject.id as f64)),
                ("name", text(&subject.name)),
                ("topics", Json::Array(topics)),
            ])
        })
        .collect();

    let cards = store
        .cards
        .iter()
        .map(|card| {
            obj(vec![
                ("id", num(card.id as f64)),
                ("subject", text(&card.subject)),
                ("front", text(&card.front)),
                ("back", text(&card.back)),
                ("repetitions", num(card.repetitions as f64)),
                ("ease_factor", num(card.ease_factor)),
                ("interval_days", num(card.interval_days as f64)),
                ("due_day", num(card.due_day as f64)),
                (
                    "last_reviewed_day",
                    match card.last_reviewed_day {
                        Some(day) => num(day as f64),
                        None => Json::Null,
                    },
                ),
            ])
        })
        .collect();

    let sessions = store
        .sessions
        .iter()
        .map(|session| {
            obj(vec![
                ("id", num(session.id as f64)),
                ("subject", text(&session.subject)),
                ("minutes", num(session.minutes as f64)),
                ("day", num(session.day as f64)),
                ("note", text(&session.note)),
            ])
        })
        .collect();

    let exams = store
        .exams
        .iter()
        .map(|exam| {
            obj(vec![
                ("id", num(exam.id as f64)),
                ("subject", text(&exam.subject)),
                ("title", text(&exam.title)),
                ("day", num(exam.day as f64)),
            ])
        })
        .collect();

    let grades = store
        .grades
        .iter()
        .map(|grade| {
            obj(vec![
                ("id", num(grade.id as f64)),
                ("course", text(&grade.course)),
                ("credit_hours", num(grade.credit_hours)),
                ("grade_points", num(grade.grade_points)),
                ("letter", text(&grade.letter)),
            ])
        })
        .collect();

    obj(vec![
        ("version", num(1.0)),
        ("next_id", num(store.next_id as f64)),
        ("subjects", Json::Array(subjects)),
        ("cards", Json::Array(cards)),
        ("sessions", Json::Array(sessions)),
        ("exams", Json::Array(exams)),
        ("grades", Json::Array(grades)),
    ])
}

fn required<'a>(value: &'a Json, key: &str) -> Result<&'a Json, String> {
    value
        .get(key)
        .ok_or_else(|| format!("ملف البيانات ناقص الحقل / data file missing field: {key}"))
}

fn req_u64(value: &Json, key: &str) -> Result<u64, String> {
    required(value, key)?
        .as_u64()
        .ok_or_else(|| format!("الحقل {key} يجب أن يكون رقماً / field {key} must be a number"))
}

fn req_i64(value: &Json, key: &str) -> Result<i64, String> {
    required(value, key)?
        .as_i64()
        .ok_or_else(|| format!("الحقل {key} يجب أن يكون رقماً / field {key} must be a number"))
}

fn req_f64(value: &Json, key: &str) -> Result<f64, String> {
    required(value, key)?
        .as_f64()
        .ok_or_else(|| format!("الحقل {key} يجب أن يكون رقماً / field {key} must be a number"))
}

fn req_string(value: &Json, key: &str) -> Result<String, String> {
    required(value, key)?
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("الحقل {key} يجب أن يكون نصاً / field {key} must be a string"))
}

fn opt_array<'a>(value: &'a Json, key: &str) -> &'a [Json] {
    value.get(key).and_then(|v| v.as_array()).unwrap_or(&[])
}

/// Rebuilds a [`Store`] from its JSON representation. Missing
/// collections default to empty so older/partial files still load;
/// malformed entries produce a descriptive error.
pub fn store_from_json(value: &Json) -> Result<Store, String> {
    let mut store = Store {
        next_id: value.get("next_id").and_then(|v| v.as_u64()).unwrap_or(1),
        ..Store::default()
    };

    for subject_json in opt_array(value, "subjects") {
        let mut subject = Subject {
            id: req_u64(subject_json, "id")?,
            name: req_string(subject_json, "name")?,
            topics: Vec::new(),
        };
        for topic_json in opt_array(subject_json, "topics") {
            subject.topics.push(Topic {
                id: req_u64(topic_json, "id")?,
                title: req_string(topic_json, "title")?,
                done: topic_json
                    .get("done")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            });
        }
        store.subjects.push(subject);
    }

    for card_json in opt_array(value, "cards") {
        store.cards.push(Flashcard {
            id: req_u64(card_json, "id")?,
            subject: req_string(card_json, "subject")?,
            front: req_string(card_json, "front")?,
            back: req_string(card_json, "back")?,
            repetitions: req_u64(card_json, "repetitions")? as u32,
            ease_factor: req_f64(card_json, "ease_factor")?,
            interval_days: req_u64(card_json, "interval_days")? as u32,
            due_day: req_i64(card_json, "due_day")?,
            last_reviewed_day: match card_json.get("last_reviewed_day") {
                Some(Json::Null) | None => None,
                Some(other) => other.as_i64(),
            },
        });
    }

    for session_json in opt_array(value, "sessions") {
        store.sessions.push(StudySession {
            id: req_u64(session_json, "id")?,
            subject: req_string(session_json, "subject")?,
            minutes: req_u64(session_json, "minutes")? as u32,
            day: req_i64(session_json, "day")?,
            note: session_json
                .get("note")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }

    for exam_json in opt_array(value, "exams") {
        store.exams.push(Exam {
            id: req_u64(exam_json, "id")?,
            subject: req_string(exam_json, "subject")?,
            title: exam_json
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            day: req_i64(exam_json, "day")?,
        });
    }

    for grade_json in opt_array(value, "grades") {
        store.grades.push(GradeEntry {
            id: req_u64(grade_json, "id")?,
            course: req_string(grade_json, "course")?,
            credit_hours: req_f64(grade_json, "credit_hours")?,
            grade_points: req_f64(grade_json, "grade_points")?,
            letter: req_string(grade_json, "letter")?,
        });
    }

    // Never reuse an id, even if the file was hand-edited.
    let max_existing = store
        .subjects
        .iter()
        .flat_map(|s| std::iter::once(s.id).chain(s.topics.iter().map(|t| t.id)))
        .chain(store.cards.iter().map(|c| c.id))
        .chain(store.sessions.iter().map(|s| s.id))
        .chain(store.exams.iter().map(|e| e.id))
        .chain(store.grades.iter().map(|g| g.id))
        .max()
        .unwrap_or(0);
    if store.next_id <= max_existing {
        store.next_id = max_existing + 1;
    }

    Ok(store)
}

// ---------------------------------------------------------------------
// File handling
// ---------------------------------------------------------------------

/// Default data-file path: `$STUDY_HUB_DATA` when set, otherwise
/// `student-study-hub.json` in the current directory.
pub fn default_data_path() -> PathBuf {
    match std::env::var("STUDY_HUB_DATA") {
        Ok(path) if !path.trim().is_empty() => PathBuf::from(path),
        _ => PathBuf::from("student-study-hub.json"),
    }
}

/// Loads the store from `path`. A missing or empty file yields a fresh
/// empty store (first run); a malformed file is an error so the user
/// never silently loses data.
pub fn load_store(path: &Path) -> Result<Store, String> {
    match fs::read_to_string(path) {
        Ok(contents) => {
            if contents.trim().is_empty() {
                return Ok(Store::default());
            }
            let json = parse_json(&contents)?;
            store_from_json(&json)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(err) => Err(format!(
            "تعذّرت قراءة ملف البيانات / cannot read data file {}: {err}",
            path.display()
        )),
    }
}

/// Saves the store to `path` via a temporary sibling file + rename.
pub fn save_store(path: &Path, store: &Store) -> Result<(), String> {
    let contents = store_to_json(store).to_string_pretty();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "تعذّر إنشاء مجلد البيانات / cannot create data directory {}: {err}",
                    parent.display()
                )
            })?;
        }
    }
    let mut temp_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "student-study-hub.json".to_string());
    temp_name.push_str(".tmp");
    let temp_path = path.with_file_name(temp_name);
    fs::write(&temp_path, &contents).map_err(|err| {
        format!(
            "تعذّرت كتابة ملف البيانات / cannot write data file {}: {err}",
            temp_path.display()
        )
    })?;
    fs::rename(&temp_path, path).map_err(|err| {
        format!(
            "تعذّر حفظ ملف البيانات / cannot save data file {}: {err}",
            path.display()
        )
    })?;
    Ok(())
}

/// Quick integrity summary used by the `info` command: counts per
/// collection, keyed by English name.
pub fn store_counts(store: &Store) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    counts.insert("subjects", store.subjects.len());
    counts.insert(
        "topics",
        store.subjects.iter().map(|s| s.topics.len()).sum(),
    );
    counts.insert("cards", store.cards.len());
    counts.insert("sessions", store.sessions.len());
    counts.insert("exams", store.exams.len());
    counts.insert("grades", store.grades.len());
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;

    fn sample_store() -> Store {
        let today = Date::parse("2026-12-26").unwrap();
        let mut store = Store::default();
        let subject_id = store.add_subject("SQL \"متقدم\"").unwrap();
        let topic_id = store.alloc_id();
        store.subjects[0].topics.push(Topic {
            id: topic_id,
            title: "JOIN\nأنواعه".to_string(),
            done: true,
        });
        assert_eq!(subject_id, 1);
        let card_id = store.alloc_id();
        let mut card = Flashcard::new(card_id, "SQL", "ما هي SELECT؟", "استعلام \\ بيانات", today);
        card.ease_factor = 2.36;
        card.interval_days = 6;
        card.repetitions = 2;
        card.last_reviewed_day = Some(today.days - 6);
        store.cards.push(card);
        let session_id = store.alloc_id();
        store.sessions.push(StudySession {
            id: session_id,
            subject: "SQL".to_string(),
            minutes: 45,
            day: today.days,
            note: "مراجعة\tعامة".to_string(),
        });
        let exam_id = store.alloc_id();
        store.exams.push(Exam {
            id: exam_id,
            subject: "SQL".to_string(),
            title: "النهائي".to_string(),
            day: today.add_days(10).days,
        });
        let grade_id = store.alloc_id();
        store.grades.push(GradeEntry {
            id: grade_id,
            course: "قواعد البيانات".to_string(),
            credit_hours: 3.0,
            grade_points: 3.7,
            letter: "A-".to_string(),
        });
        store
    }

    #[test]
    fn store_json_round_trip() {
        let store = sample_store();
        let text = store_to_json(&store).to_string_pretty();
        let parsed = parse_json(&text).unwrap();
        let restored = store_from_json(&parsed).unwrap();
        assert_eq!(store, restored);
        // Arabic stays readable UTF-8 in the file, not \u escapes.
        assert!(text.contains("النهائي"));
        assert!(text.contains("\"version\": 1"));
    }

    #[test]
    fn empty_store_round_trip() {
        let store = Store::default();
        let text = store_to_json(&store).to_string_pretty();
        let restored = store_from_json(&parse_json(&text).unwrap()).unwrap();
        assert_eq!(store, restored);
    }

    #[test]
    fn parser_handles_all_value_kinds() {
        let json = parse_json(
            r#"{"a": [1, -2.5, 3e2, true, false, null, "نص"], "b": {"c": []}}"#,
        )
        .unwrap();
        let array = json.get("a").unwrap().as_array().unwrap();
        assert_eq!(array[0].as_f64(), Some(1.0));
        assert_eq!(array[1].as_f64(), Some(-2.5));
        assert_eq!(array[2].as_f64(), Some(300.0));
        assert_eq!(array[3].as_bool(), Some(true));
        assert_eq!(array[4].as_bool(), Some(false));
        assert_eq!(array[5], Json::Null);
        assert_eq!(array[6].as_str(), Some("نص"));
        assert_eq!(
            json.get("b").unwrap().get("c").unwrap().as_array().unwrap().len(),
            0
        );
    }

    #[test]
    fn parser_unicode_escapes_and_surrogates() {
        // U+0633 = س, and 😀 as a surrogate pair.
        let json = parse_json(r#""\u0633\uD83D\uDE00""#).unwrap();
        assert_eq!(json.as_str(), Some("س😀"));
        assert!(parse_json(r#""\uD83D x""#).is_err());
        assert!(parse_json(r#""\uZZZZ""#).is_err());
    }

    #[test]
    fn parser_rejects_garbage() {
        assert!(parse_json("").is_err());
        assert!(parse_json("{").is_err());
        assert!(parse_json("[1,]").is_err());
        assert!(parse_json("{\"a\": }").is_err());
        assert!(parse_json("true false").is_err());
        assert!(parse_json("'single quotes'").is_err());
        assert!(parse_json("nul").is_err());
    }

    #[test]
    fn string_escaping() {
        assert_eq!(escape_json_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(escape_json_string("سلام"), "\"سلام\"");
        assert_eq!(escape_json_string("\u{01}"), "\"\\u0001\"");
    }

    #[test]
    fn next_id_never_reused_after_hand_edit() {
        let json = parse_json(
            r#"{"next_id": 1, "subjects": [{"id": 41, "name": "X", "topics": []}]}"#,
        )
        .unwrap();
        let store = store_from_json(&json).unwrap();
        assert_eq!(store.next_id, 42);
    }

    #[test]
    fn file_save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "study-hub-test-{}",
            std::process::id()
        ));
        let path = dir.join("nested").join("data.json");
        let store = sample_store();
        save_store(&path, &store).unwrap();
        let loaded = load_store(&path).unwrap();
        assert_eq!(store, loaded);
        // Missing file = fresh store, not an error.
        let missing = load_store(&dir.join("does-not-exist.json")).unwrap();
        assert_eq!(missing, Store::default());
        // Malformed file = error, data is not silently discarded.
        let bad = dir.join("bad.json");
        fs::write(&bad, "{oops").unwrap();
        assert!(load_store(&bad).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_summary() {
        let counts = store_counts(&sample_store());
        assert_eq!(counts["subjects"], 1);
        assert_eq!(counts["topics"], 1);
        assert_eq!(counts["cards"], 1);
        assert_eq!(counts["grades"], 1);
    }
}
