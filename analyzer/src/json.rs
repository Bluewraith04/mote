//! Zero-dependency JSON encoder for LSP responses and analyzer payloads.

use std::fmt::Write;

/// Minimal UTF-8 JSON string builder supporting escaped strings, arrays, and objects.
#[derive(Default, Clone, Debug)]
pub struct JsonBuf {
    out: String,
}

impl JsonBuf {
    pub fn new() -> Self {
        Self { out: String::new() }
    }

    pub fn into_string(self) -> String {
        self.out
    }

    pub fn raw(&mut self, json: &str) {
        self.out.push_str(json);
    }

    pub fn null(&mut self) {
        self.out.push_str("null");
    }

    pub fn bool(&mut self, value: bool) {
        self.out.push_str(if value { "true" } else { "false" });
    }

    pub fn u32(&mut self, value: u32) {
        let _ = write!(self.out, "{value}");
    }

    pub fn i64(&mut self, value: i64) {
        let _ = write!(self.out, "{value}");
    }

    pub fn str(&mut self, text: &str) {
        self.out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                '\u{08}' => self.out.push_str("\\b"),
                '\u{0C}' => self.out.push_str("\\f"),
                c if (c as u32) < 0x20 => {
                    let _ = write!(self.out, "\\u{:04x}", c as u32);
                }
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }

    pub fn array(&mut self, f: impl FnOnce(&mut ArrayBuf<'_>)) {
        self.out.push('[');
        let mut arr = ArrayBuf { buf: self, first: true };
        f(&mut arr);
        self.out.push(']');
    }

    pub fn object(&mut self, f: impl FnOnce(&mut ObjectBuf<'_>)) {
        self.out.push('{');
        let mut obj = ObjectBuf { buf: self, first: true };
        f(&mut obj);
        self.out.push('}');
    }
}

pub struct ArrayBuf<'a> {
    buf: &'a mut JsonBuf,
    first: bool,
}

impl ArrayBuf<'_> {
    pub fn item(&mut self, f: impl FnOnce(&mut JsonBuf)) {
        if !self.first {
            self.buf.out.push(',');
        }
        self.first = false;
        f(self.buf);
    }

    pub fn object(&mut self, f: impl FnOnce(&mut ObjectBuf<'_>)) {
        self.item(|b| b.object(f));
    }

    pub fn str(&mut self, text: &str) {
        self.item(|b| b.str(text));
    }
}

pub struct ObjectBuf<'a> {
    buf: &'a mut JsonBuf,
    first: bool,
}

impl ObjectBuf<'_> {
    pub fn field(&mut self, key: &str, f: impl FnOnce(&mut JsonBuf)) {
        if !self.first {
            self.buf.out.push(',');
        }
        self.first = false;
        self.buf.str(key);
        self.buf.out.push(':');
        f(self.buf);
    }

    pub fn str(&mut self, key: &str, value: &str) {
        self.field(key, |b| b.str(value));
    }

    pub fn u32(&mut self, key: &str, value: u32) {
        self.field(key, |b| b.u32(value));
    }

    pub fn i64(&mut self, key: &str, value: i64) {
        self.field(key, |b| b.i64(value));
    }

    pub fn bool(&mut self, key: &str, value: bool) {
        self.field(key, |b| b.bool(value));
    }

    pub fn opt_str(&mut self, key: &str, value: Option<&str>) {
        if let Some(v) = value {
            self.str(key, v);
        }
    }
}
