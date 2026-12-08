//! LSP queries (diagnostics, hover, goto-definition, symbols, completions, references, signature help).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use mote_base::{Diagnostic, Severity, Span, Symbol};
use mote_semantics::{
    BuiltinTy, DefId, DefKind, FloatTy, GenericParam, IntTy, LocalKind, ModuleId, Payload,
    Receiver, RefTarget, Resolved, TyHead, TyId, TyKind,
};
use mote_syntax::{ItemKind, KEYWORDS, Member, PatternKind, RecordKind, StmtKind};

use crate::Analyzer;
use crate::json::JsonBuf;
use crate::session::{CheckedState, normalize_path};

impl Analyzer {
    /// Returns LSP `Diagnostic[]` JSON for a single file.
    pub fn diagnostics_json(&mut self, path: &Path) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "[]".to_string();
        };
        let diags: Vec<&Diagnostic> = state
            .sink
            .iter()
            .filter(|d| {
                span_to_file_range(state, d.span)
                    .is_some_and(|(file_path, ..)| file_path == norm)
            })
            .collect();
        let mut buf = JsonBuf::new();
        encode_diagnostics(&mut buf, state, &diags);
        buf.into_string()
    }

    /// Returns LSP `[{ "uri": ..., "diagnostics": [...] }]` JSON for all workspace files.
    pub fn all_diagnostics_json(&mut self) -> String {
        let Some(state) = self.ensure_checked(None) else {
            return "[]".to_string();
        };
        let mut ordered: Vec<PathBuf> = Vec::new();
        let mut by_file: HashMap<PathBuf, Vec<&Diagnostic>> = HashMap::new();
        for p in &state.workspace_paths {
            if !by_file.contains_key(p) {
                ordered.push(p.clone());
                by_file.insert(p.clone(), Vec::new());
            }
        }
        for d in state.sink.iter() {
            if let Some((file_path, ..)) = span_to_file_range(state, d.span) {
                if !by_file.contains_key(&file_path) {
                    ordered.push(file_path.clone());
                    by_file.insert(file_path.clone(), Vec::new());
                }
                if let Some(list) = by_file.get_mut(&file_path) {
                    list.push(d);
                }
            }
        }
        let mut buf = JsonBuf::new();
        buf.array(|arr| {
            for p in &ordered {
                let diags = &by_file[p];
                arr.object(|obj| {
                    obj.str("uri", &path_to_file_uri(p));
                    obj.field("diagnostics", |b| encode_diagnostics(b, state, diags));
                });
            }
        });
        buf.into_string()
    }

    /// Returns LSP `Hover` JSON (`null` when absent) for 0-based UTF-16 `(line, col)`.
    pub fn hover_json(&mut self, path: &Path, line: u32, col: u32) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "null".to_string();
        };
        let Some((mod_id, offset)) = offset_at(state, &norm, line, col) else {
            return "null".to_string();
        };
        let Some((span, target)) = target_at(state, mod_id, offset) else {
            return "null".to_string();
        };
        let Some(md) = format_hover_markdown(state, target) else {
            return "null".to_string();
        };
        let Some((_, sl, sc, el, ec)) = span_to_file_range(state, span) else {
            return "null".to_string();
        };
        let mut buf = JsonBuf::new();
        buf.object(|obj| {
            obj.field("contents", |b| {
                b.object(|c| {
                    c.str("kind", "markdown");
                    c.str("value", &md);
                });
            });
            obj.field("range", |b| encode_range(b, sl, sc, el, ec));
        });
        buf.into_string()
    }

    /// Returns LSP `Location` JSON (`null` when absent) for 0-based UTF-16 `(line, col)`.
    pub fn definition_json(&mut self, path: &Path, line: u32, col: u32) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "null".to_string();
        };
        let Some((mod_id, offset)) = offset_at(state, &norm, line, col) else {
            return "null".to_string();
        };
        let Some((_, target)) = target_at(state, mod_id, offset) else {
            return "null".to_string();
        };
        let Some(decl_span) = definition_span(state, target) else {
            return "null".to_string();
        };
        let Some((file_path, sl, sc, el, ec)) = span_to_file_range(state, decl_span) else {
            return "null".to_string();
        };
        let mut buf = JsonBuf::new();
        encode_location(&mut buf, &file_path, sl, sc, el, ec);
        buf.into_string()
    }

    /// Returns LSP `DocumentSymbol[]` JSON for `path`.
    pub fn document_symbols_json(&mut self, path: &Path) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "[]".to_string();
        };
        let Some(&mod_id) = state.path_to_module.get(&norm) else {
            return "[]".to_string();
        };
        let syms = collect_document_symbols(state, mod_id);
        let module = &state.program.modules[mod_id];
        let mut buf = JsonBuf::new();
        buf.array(|arr| {
            for sym in &syms {
                arr.object(|obj| encode_document_symbol(obj, module, sym));
            }
        });
        buf.into_string()
    }

    /// Returns LSP `CompletionItem[]` JSON at 0-based UTF-16 `(line, col)`.
    pub fn completions_json(&mut self, path: &Path, line: u32, col: u32) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "[]".to_string();
        };
        let Some((mod_id, offset)) = offset_at(state, &norm, line, col) else {
            return "[]".to_string();
        };
        let items = collect_completions(state, mod_id, offset);
        let mut buf = JsonBuf::new();
        buf.array(|arr| {
            for item in &items {
                arr.object(|obj| {
                    obj.str("label", &item.label);
                    obj.u32("kind", item.kind);
                    obj.opt_str("detail", item.detail.as_deref());
                    if let Some(ref doc) = item.doc {
                        obj.field("documentation", |b| {
                            b.object(|d| {
                                d.str("kind", "markdown");
                                d.str("value", doc);
                            });
                        });
                    }
                });
            }
        });
        buf.into_string()
    }

    /// Returns LSP `Location[]` references JSON at 0-based UTF-16 `(line, col)`.
    pub fn references_json(
        &mut self,
        path: &Path,
        line: u32,
        col: u32,
        include_decl: bool,
    ) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "[]".to_string();
        };
        let Some((mod_id, offset)) = offset_at(state, &norm, line, col) else {
            return "[]".to_string();
        };
        let Some((_, target)) = target_at(state, mod_id, offset) else {
            return "[]".to_string();
        };
        let decl_span = definition_span(state, target);
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        let mut spans: Vec<Span> = Vec::new();

        if include_decl && let Some(sp) = decl_span && seen.insert((sp.start, sp.end)) {
            spans.push(sp);
        }
        if let Some(ref ide) = state.program.ide {
            for &(sp, ref_target) in &ide.refs {
                if ref_target != target {
                    continue;
                }
                if !include_decl && decl_span == Some(sp) {
                    continue;
                }
                if seen.insert((sp.start, sp.end)) {
                    spans.push(sp);
                }
            }
        }
        let mut buf = JsonBuf::new();
        buf.array(|arr| {
            for sp in spans {
                if let Some((file_path, sl, sc, el, ec)) = span_to_file_range(state, sp) {
                    arr.item(|b| encode_location(b, &file_path, sl, sc, el, ec));
                }
            }
        });
        buf.into_string()
    }

    /// Returns LSP `SignatureHelp` JSON (`null` when absent) at 0-based UTF-16 `(line, col)`.
    pub fn signature_help_json(&mut self, path: &Path, line: u32, col: u32) -> String {
        let norm = normalize_path(path);
        let Some(state) = self.ensure_checked(Some(&norm)) else {
            return "null".to_string();
        };
        let Some((mod_id, offset)) = offset_at(state, &norm, line, col) else {
            return "null".to_string();
        };
        let Some(sig) = compute_signature_help(state, mod_id, offset) else {
            return "null".to_string();
        };
        let mut buf = JsonBuf::new();
        buf.object(|obj| {
            obj.field("signatures", |b| {
                b.array(|arr| {
                    arr.object(|s| {
                        s.str("label", &sig.label);
                        if let Some(ref doc) = sig.doc {
                            s.field("documentation", |db| {
                                db.object(|d| {
                                    d.str("kind", "markdown");
                                    d.str("value", doc);
                                });
                            });
                        }
                        s.field("parameters", |pb| {
                            pb.array(|parr| {
                                for param_label in &sig.params {
                                    parr.object(|po| {
                                        po.str("label", param_label);
                                    });
                                }
                            });
                        });
                    });
                });
            });
            obj.u32("activeSignature", 0);
            obj.u32("activeParameter", sig.active_param);
        });
        buf.into_string()
    }
}

/// Converts a filesystem path into a percent-encoded `file://` URI.
pub fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let bytes = raw.as_bytes();
    let is_windows_drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    let mut encoded = String::with_capacity(raw.len() + 8);
    for (idx, &byte) in bytes.iter().enumerate() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~')
            || (byte == b':' && is_windows_drive && idx == 1);
        if keep {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

/// Converts a `file://` URI back to a normalized local path.
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let trimmed = if rest.starts_with('/')
        && rest.as_bytes().get(2) == Some(&b':')
        && rest.as_bytes()[1].is_ascii_alphabetic()
    {
        &rest[1..]
    } else {
        rest
    };
    let decoded = percent_decode(trimmed);
    Some(normalize_path(Path::new(&decoded)))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(10 + b - b'a'),
        b'A'..=b'F' => Some(10 + b - b'A'),
        _ => None,
    }
}

fn offset_from_utf16_in_text(text: &str, target_line: u32, target_col: u32) -> usize {
    let bytes = text.as_bytes();
    let mut line: u32 = 0;
    let mut line_start: usize = 0;
    while line < target_line {
        let Some(nl_rel) = bytes[line_start..].iter().position(|&b| b == b'\n') else {
            return text.len();
        };
        line_start += nl_rel + 1;
        line += 1;
    }
    let mut line_end = bytes[line_start..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |rel| line_start + rel);
    if line_end > line_start && bytes[line_end - 1] == b'\r' {
        line_end -= 1;
    }
    let slice = &text[line_start..line_end];
    let mut units: u32 = 0;
    let mut byte_pos = 0;
    for ch in slice.chars() {
        let w = ch.len_utf16() as u32;
        if units + w > target_col {
            break;
        }
        units += w;
        byte_pos += ch.len_utf8();
        if units == target_col {
            break;
        }
    }
    line_start + byte_pos
}

fn utf16_pos_in_text(text: &str, rel_offset: usize) -> (u32, u32) {
    let mut end = rel_offset.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &text[..end];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map_or(0, |idx| idx + 1);
    let col: u32 = prefix[line_start..].chars().map(|ch| ch.len_utf16() as u32).sum();
    (line, col)
}

fn offset_at(state: &CheckedState, path: &Path, line: u32, col: u32) -> Option<(ModuleId, u32)> {
    let &mod_id = state.path_to_module.get(path)?;
    let module = &state.program.modules[mod_id];
    let rel = offset_from_utf16_in_text(&module.source, line, col);
    Some((mod_id, module.source_start + rel as u32))
}

fn span_to_file_range(state: &CheckedState, span: Span) -> Option<(PathBuf, u32, u32, u32, u32)> {
    if let Some((file_id, sl, sc, el, ec)) = state.map.utf16_range(span) {
        let name = &state.map.file(file_id).name;
        if let Some(disk) = state.name_to_path.get(name) {
            return Some((disk.clone(), sl, sc, el, ec));
        }
    }
    for (mod_id, module) in state.program.modules.iter() {
        let end = module.source_start + module.source.len() as u32;
        if span.start >= module.source_start
            && span.start <= end
            && let Some(disk) = state.module_to_path.get(&mod_id)
        {
            let rel_start = (span.start - module.source_start) as usize;
            let rel_end = span.end.saturating_sub(module.source_start) as usize;
            let (sl, sc) = utf16_pos_in_text(&module.source, rel_start);
            let (el, ec) = utf16_pos_in_text(&module.source, rel_end);
            return Some((disk.clone(), sl, sc, el, ec));
        }
    }
    None
}

fn encode_range(buf: &mut JsonBuf, sl: u32, sc: u32, el: u32, ec: u32) {
    buf.object(|r| {
        r.field("start", |b| {
            b.object(|p| {
                p.u32("line", sl);
                p.u32("character", sc);
            });
        });
        r.field("end", |b| {
            b.object(|p| {
                p.u32("line", el);
                p.u32("character", ec);
            });
        });
    });
}

fn encode_location(buf: &mut JsonBuf, path: &Path, sl: u32, sc: u32, el: u32, ec: u32) {
    buf.object(|obj| {
        obj.str("uri", &path_to_file_uri(path));
        obj.field("range", |b| encode_range(b, sl, sc, el, ec));
    });
}

fn encode_diagnostics(buf: &mut JsonBuf, state: &CheckedState, diags: &[&Diagnostic]) {
    buf.array(|arr| {
        for d in diags {
            let Some((_, sl, sc, el, ec)) = span_to_file_range(state, d.span) else {
                continue;
            };
            arr.object(|obj| {
                obj.field("range", |b| encode_range(b, sl, sc, el, ec));
                let severity = match d.severity {
                    Severity::Error => 1,
                    Severity::Warning => 2,
                };
                obj.u32("severity", severity);
                obj.str("source", "mote");
                if let Some(ref note) = d.note {
                    obj.str("message", &format!("{}\nnote: {note}", d.message));
                } else {
                    obj.str("message", &d.message);
                }
                if !d.labels.is_empty() {
                    obj.field("relatedInformation", |rb| {
                        rb.array(|rarr| {
                            for label in &d.labels {
                                if let Some((lp, lsl, lsc, lel, lec)) =
                                    span_to_file_range(state, label.span)
                                {
                                    rarr.object(|info| {
                                        info.field("location", |lb| {
                                            encode_location(lb, &lp, lsl, lsc, lel, lec);
                                        });
                                        info.str("message", &label.message);
                                    });
                                }
                            }
                        });
                    });
                }
            });
        }
    });
}

fn target_at(state: &CheckedState, mod_id: ModuleId, offset: u32) -> Option<(Span, RefTarget)> {
    let mut best: Option<(Span, RefTarget)> = None;
    let consider = |best: &mut Option<(Span, RefTarget)>, span: Span, target: RefTarget| {
        if span.start <= offset && offset <= span.end {
            let len = span.end.saturating_sub(span.start);
            let replace = match *best {
                None => true,
                Some((prev, _)) => len <= prev.end.saturating_sub(prev.start),
            };
            if replace {
                *best = Some((span, target));
            }
        }
    };

    if let Some(ref ide) = state.program.ide {
        for &(span, target) in &ide.refs {
            consider(&mut best, span, target);
        }
    }

    for (def_id, def) in state.program.defs.iter() {
        if def.module != mod_id {
            continue;
        }
        let decl_span = def_name_span(state, def_id);
        consider(&mut best, decl_span, RefTarget::Def(def_id));
        match &def.kind {
            DefKind::Record(rec) => {
                for (index, field) in rec.fields.iter().enumerate() {
                    if let Some(fspan) = field_name_span(state, def_id, index as u32, field.name) {
                        consider(
                            &mut best,
                            fspan,
                            RefTarget::Field { owner: def_id, index: index as u32 },
                        );
                    }
                }
            }
            DefKind::Enum(en) => {
                for (index, variant) in en.variants.iter().enumerate() {
                    if let Some(vspan) =
                        variant_name_span(state, def_id, index as u32, variant.name)
                    {
                        consider(
                            &mut best,
                            vspan,
                            RefTarget::Variant { owner: def_id, index: index as u32 },
                        );
                    }
                }
            }
            _ => {}
        }
    }

    best
}

fn def_name_span(state: &CheckedState, def_id: DefId) -> Span {
    let def = &state.program.defs[def_id];
    let Some(origin) = def.origin else {
        return def.span;
    };
    let ast = &state.program.modules[def.module].ast;
    match &ast[origin.item].kind {
        ItemKind::Function(f) => f.name.span,
        ItemKind::ExternBlock(eb) => eb
            .decls
            .iter()
            .find(|d| d.name.name == def.name)
            .map_or(def.span, |d| d.name.span),
        ItemKind::Record(r) => {
            if def.owner.is_none() && def.name == r.name.name {
                return r.name.span;
            }
            for m in &r.members {
                if let Member::Method(method) = m && method.function.name.name == def.name {
                    return method.function.name.span;
                }
            }
            r.name.span
        }
        ItemKind::Enum(e) => {
            if def.owner.is_none() && def.name == e.name.name {
                return e.name.span;
            }
            for m in &e.methods {
                if m.function.name.name == def.name {
                    return m.function.name.span;
                }
            }
            e.name.span
        }
        ItemKind::Extend(e) => {
            for m in &e.methods {
                if m.function.name.name == def.name {
                    return m.function.name.span;
                }
            }
            def.span
        }
        ItemKind::Trait(t) => {
            if def.owner.is_none() && def.name == t.name.name {
                return t.name.span;
            }
            for m in &t.members {
                if m.name.name == def.name {
                    return m.name.span;
                }
            }
            t.name.span
        }
        ItemKind::TypeAlias(a) => a.name.span,
        ItemKind::Const(c) => c.name.span,
        ItemKind::Stmt(stmt_id) => match &ast[*stmt_id].kind {
            StmtKind::Binding(b) => match &ast.patterns[b.pattern].kind {
                PatternKind::Binding(id) => id.span,
                _ => ast.patterns[b.pattern].span,
            },
            _ => def.span,
        },
        _ => def.span,
    }
}

fn def_doc_text(state: &CheckedState, def_id: DefId) -> String {
    let def = &state.program.defs[def_id];
    let module = &state.program.modules[def.module];
    if def.doc.is_some() {
        return module.doc_text(def.doc);
    }
    let Some(origin) = def.origin else {
        return String::new();
    };
    let item = &module.ast[origin.item];
    let doc_span = match &item.kind {
        ItemKind::ExternBlock(eb) => eb
            .decls
            .iter()
            .find(|d| d.name.name == def.name)
            .and_then(|d| d.doc)
            .or(item.doc),
        ItemKind::Record(r) => {
            if def.owner.is_none() && def.name == r.name.name {
                item.doc
            } else {
                r.members.iter().find_map(|m| match m {
                    Member::Method(method) if method.function.name.name == def.name => method.doc,
                    _ => None,
                })
            }
        }
        ItemKind::Enum(e) => {
            if def.owner.is_none() && def.name == e.name.name {
                item.doc
            } else {
                e.methods
                    .iter()
                    .find(|m| m.function.name.name == def.name)
                    .and_then(|m| m.doc)
            }
        }
        ItemKind::Extend(e) => e
            .methods
            .iter()
            .find(|m| m.function.name.name == def.name)
            .and_then(|m| m.doc),
        ItemKind::Trait(t) => {
            if def.owner.is_none() && def.name == t.name.name {
                item.doc
            } else {
                t.members
                    .iter()
                    .find(|m| m.name.name == def.name)
                    .and_then(|m| m.doc)
            }
        }
        _ => item.doc,
    };
    module.doc_text(doc_span)
}

fn field_ast_info(
    state: &CheckedState,
    owner: DefId,
    index: u32,
    field_name: Symbol,
) -> Option<(Span, Option<Span>)> {
    let def = &state.program.defs[owner];
    let origin = def.origin?;
    let ast = &state.program.modules[def.module].ast;
    let ItemKind::Record(rec) = &ast[origin.item].kind else {
        return None;
    };
    let mut fields = rec.members.iter().filter_map(|m| match m {
        Member::Field(f) => Some(f),
        Member::Method(_) => None,
    });
    let found = fields
        .clone()
        .nth(index as usize)
        .filter(|f| f.name.name == field_name)
        .or_else(|| fields.find(|f| f.name.name == field_name))?;
    Some((found.name.span, found.doc))
}

fn field_name_span(
    state: &CheckedState,
    owner: DefId,
    index: u32,
    field_name: Symbol,
) -> Option<Span> {
    field_ast_info(state, owner, index, field_name).map(|(sp, _)| sp)
}

fn variant_ast_info(
    state: &CheckedState,
    owner: DefId,
    index: u32,
    variant_name: Symbol,
) -> Option<(Span, Option<Span>)> {
    let def = &state.program.defs[owner];
    let origin = def.origin?;
    let ast = &state.program.modules[def.module].ast;
    let ItemKind::Enum(en) = &ast[origin.item].kind else {
        return None;
    };
    let found = en
        .variants
        .get(index as usize)
        .filter(|v| v.name.name == variant_name)
        .or_else(|| en.variants.iter().find(|v| v.name.name == variant_name))?;
    Some((found.name.span, found.doc))
}

fn variant_name_span(
    state: &CheckedState,
    owner: DefId,
    index: u32,
    variant_name: Symbol,
) -> Option<Span> {
    variant_ast_info(state, owner, index, variant_name).map(|(sp, _)| sp)
}

fn definition_span(state: &CheckedState, target: RefTarget) -> Option<Span> {
    match target {
        RefTarget::Def(def) => Some(def_name_span(state, def)),
        RefTarget::Local { body_def, local } => {
            state.program.checked.get(&body_def).map(|b| b.locals[local].span)
        }
        RefTarget::Field { owner, index } => {
            let rec = state.program.defs[owner].record()?;
            let field = rec.fields.get(index as usize)?;
            Some(field_name_span(state, owner, index, field.name).unwrap_or(state.program.defs[owner].span))
        }
        RefTarget::Variant { owner, index } => {
            let en = state.program.defs[owner].enum_def()?;
            let variant = en.variants.get(index as usize)?;
            Some(variant_name_span(state, owner, index, variant.name).unwrap_or(state.program.defs[owner].span))
        }
        RefTarget::Module(mod_id) => {
            let start = state.program.modules[mod_id].source_start;
            Some(Span::new(start, start))
        }
    }
}

fn format_generics(state: &CheckedState, generics: &[GenericParam]) -> String {
    if generics.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = generics
        .iter()
        .map(|g| match g {
            GenericParam::Type { name, .. } => state.interner.resolve(*name).to_string(),
            GenericParam::Const { name, ty } => format!(
                "const {}: {}",
                state.interner.resolve(*name),
                state.program.render(*ty, &state.interner)
            ),
        })
        .collect();
    format!("<{}>", parts.join(", "))
}

fn format_fn_signature(state: &CheckedState, def_id: DefId) -> Option<(String, Vec<String>)> {
    let def = &state.program.defs[def_id];
    let func = def.function()?;
    let mut header = String::new();
    if def.is_pub {
        header.push_str("pub ");
    }
    header.push_str("fn ");
    header.push_str(state.interner.resolve(def.name));
    header.push_str(&format_generics(state, &func.generics));
    header.push('(');

    let mut params = Vec::new();
    let mut param_labels = Vec::new();
    match func.receiver {
        Receiver::None => {}
        Receiver::Read => params.push("self".to_string()),
        Receiver::Write => params.push("var self".to_string()),
    }
    for param in &func.params {
        let mut text = String::new();
        if param.is_var {
            text.push_str("var ");
        }
        if param.variadic {
            text.push_str("...");
        }
        text.push_str(state.interner.resolve(param.name));
        text.push_str(": ");
        text.push_str(&state.program.render(param.ty, &state.interner));
        param_labels.push(text.clone());
        params.push(text);
    }
    header.push_str(&params.join(", "));
    header.push(')');
    if func.ret != TyId::UNIT {
        header.push_str(" -> ");
        header.push_str(&state.program.render(func.ret, &state.interner));
    }
    Some((header, param_labels))
}

fn format_hover_markdown(state: &CheckedState, target: RefTarget) -> Option<String> {
    match target {
        RefTarget::Def(def_id) => {
            let def = &state.program.defs[def_id];
            let name = state.interner.resolve(def.name);
            let vis = if def.is_pub { "pub " } else { "" };
            let sig = match &def.kind {
                DefKind::Function(_) => format_fn_signature(state, def_id)?.0,
                DefKind::Record(rec) => {
                    let kw = if rec.is_class { "class" } else { "struct" };
                    format!("{vis}{kw} {name}{}", format_generics(state, &rec.generics))
                }
                DefKind::Enum(en) => {
                    format!("{vis}enum {name}{}", format_generics(state, &en.generics))
                }
                DefKind::Trait(tr) => {
                    format!("{vis}trait {name}{}", format_generics(state, &tr.generics))
                }
                DefKind::Alias(al) => format!(
                    "{vis}type {name}{} = {}",
                    format_generics(state, &al.generics),
                    state.program.render(al.target, &state.interner)
                ),
                DefKind::Global(g) => {
                    let kw = if g.is_var { "var" } else { "let" };
                    format!("{vis}{kw} {name}: {}", state.program.render(g.ty, &state.interner))
                }
                DefKind::Const(c) => {
                    format!("{vis}const {name}: {}", state.program.render(c.ty, &state.interner))
                }
                DefKind::Test => format!("test \"{}\"", name),
            };
            let doc = def_doc_text(state, def_id);
            if doc.is_empty() {
                Some(format!("```mote\n{sig}\n```"))
            } else {
                Some(format!("```mote\n{sig}\n```\n\n{doc}"))
            }
        }
        RefTarget::Local { body_def, local } => {
            let body = state.program.checked.get(&body_def)?;
            let loc = &body.locals[local];
            let name = state.interner.resolve(loc.name);
            let ty = state.program.render(loc.ty, &state.interner);
            let line = match loc.kind {
                LocalKind::Receiver => format!("{name}: {ty}"),
                LocalKind::Param => format!("(parameter) {name}: {ty}"),
                _ => {
                    let kw = if loc.is_var { "var" } else { "let" };
                    format!("{kw} {name}: {ty}")
                }
            };
            Some(format!("```mote\n{line}\n```"))
        }
        RefTarget::Field { owner, index } => {
            let owner_def = &state.program.defs[owner];
            let rec = owner_def.record()?;
            let field = rec.fields.get(index as usize)?;
            let owner_name = state.interner.resolve(owner_def.name);
            let field_name = state.interner.resolve(field.name);
            let vis = if field.is_pub { "pub " } else { "" };
            let mut_kw = if field.is_var { "var " } else { "" };
            let sig = format!(
                "{vis}{mut_kw}{owner_name}.{field_name}: {}",
                state.program.render(field.ty, &state.interner)
            );
            let doc = field_ast_info(state, owner, index, field.name)
                .and_then(|(_, d)| d)
                .map(|d| state.program.modules[owner_def.module].doc_text(Some(d)))
                .unwrap_or_default();
            if doc.is_empty() {
                Some(format!("```mote\n{sig}\n```"))
            } else {
                Some(format!("```mote\n{sig}\n```\n\n{doc}"))
            }
        }
        RefTarget::Variant { owner, index } => {
            let owner_def = &state.program.defs[owner];
            let en = owner_def.enum_def()?;
            let variant = en.variants.get(index as usize)?;
            let owner_name = state.interner.resolve(owner_def.name);
            let variant_name = state.interner.resolve(variant.name);
            let payload = match &variant.payload {
                Payload::Unit => String::new(),
                Payload::Tuple(types) => {
                    let parts: Vec<String> = types
                        .iter()
                        .map(|&t| state.program.render(t, &state.interner))
                        .collect();
                    format!("({})", parts.join(", "))
                }
                Payload::Struct(fields) => {
                    let parts: Vec<String> = fields
                        .iter()
                        .map(|f| {
                            format!(
                                "{}: {}",
                                state.interner.resolve(f.name),
                                state.program.render(f.ty, &state.interner)
                            )
                        })
                        .collect();
                    format!(" {{ {} }}", parts.join(", "))
                }
            };
            let sig = format!("{owner_name}.{variant_name}{payload}");
            let doc = variant_ast_info(state, owner, index, variant.name)
                .and_then(|(_, d)| d)
                .map(|d| state.program.modules[owner_def.module].doc_text(Some(d)))
                .unwrap_or_default();
            if doc.is_empty() {
                Some(format!("```mote\n{sig}\n```"))
            } else {
                Some(format!("```mote\n{sig}\n```\n\n{doc}"))
            }
        }
        RefTarget::Module(mod_id) => {
            let path: Vec<&str> = state.program.modules[mod_id]
                .path
                .iter()
                .map(|&s| state.interner.resolve(s))
                .collect();
            Some(format!("```mote\nmodule {}\n```", path.join(".")))
        }
    }
}

struct DocSymbol {
    name: String,
    kind: u32,
    range: Span,
    selection: Span,
    children: Vec<DocSymbol>,
}

fn clamp_selection(outer: Span, inner: Span) -> Span {
    if inner.start >= outer.start && inner.end <= outer.end && inner.end >= inner.start {
        inner
    } else {
        Span::new(outer.start, outer.start)
    }
}

fn collect_document_symbols(state: &CheckedState, mod_id: ModuleId) -> Vec<DocSymbol> {
    let module = &state.program.modules[mod_id];
    let ast = &module.ast;
    let interner = &state.interner;
    let mut out = Vec::new();
    for &item_id in &ast.root {
        let item = &ast[item_id];
        match &item.kind {
            ItemKind::Function(f) => out.push(DocSymbol {
                name: interner.resolve(f.name.name).to_string(),
                kind: 12,
                range: item.span,
                selection: clamp_selection(item.span, f.name.span),
                children: Vec::new(),
            }),
            ItemKind::Record(rec) => {
                let kind = match rec.kind {
                    RecordKind::Struct => 23,
                    RecordKind::Class => 5,
                };
                let mut children = Vec::new();
                for member in &rec.members {
                    match member {
                        Member::Field(f) => children.push(DocSymbol {
                            name: interner.resolve(f.name.name).to_string(),
                            kind: 8,
                            range: f.span,
                            selection: clamp_selection(f.span, f.name.span),
                            children: Vec::new(),
                        }),
                        Member::Method(m) => children.push(DocSymbol {
                            name: interner.resolve(m.function.name.name).to_string(),
                            kind: 6,
                            range: m.span,
                            selection: clamp_selection(m.span, m.function.name.span),
                            children: Vec::new(),
                        }),
                    }
                }
                out.push(DocSymbol {
                    name: interner.resolve(rec.name.name).to_string(),
                    kind,
                    range: item.span,
                    selection: clamp_selection(item.span, rec.name.span),
                    children,
                });
            }
            ItemKind::Enum(en) => {
                let mut children: Vec<DocSymbol> = en
                    .variants
                    .iter()
                    .map(|v| DocSymbol {
                        name: interner.resolve(v.name.name).to_string(),
                        kind: 22,
                        range: v.span,
                        selection: clamp_selection(v.span, v.name.span),
                        children: Vec::new(),
                    })
                    .collect();
                for m in &en.methods {
                    children.push(DocSymbol {
                        name: interner.resolve(m.function.name.name).to_string(),
                        kind: 6,
                        range: m.span,
                        selection: clamp_selection(m.span, m.function.name.span),
                        children: Vec::new(),
                    });
                }
                out.push(DocSymbol {
                    name: interner.resolve(en.name.name).to_string(),
                    kind: 10,
                    range: item.span,
                    selection: clamp_selection(item.span, en.name.span),
                    children,
                });
            }
            ItemKind::Trait(tr) => {
                let children = tr
                    .members
                    .iter()
                    .map(|m| DocSymbol {
                        name: interner.resolve(m.name.name).to_string(),
                        kind: 6,
                        range: m.span,
                        selection: clamp_selection(m.span, m.name.span),
                        children: Vec::new(),
                    })
                    .collect();
                out.push(DocSymbol {
                    name: interner.resolve(tr.name.name).to_string(),
                    kind: 11,
                    range: item.span,
                    selection: clamp_selection(item.span, tr.name.span),
                    children,
                });
            }
            ItemKind::Extend(ext) => {
                let target_snip = state
                    .map
                    .snippet(ast.types[ext.target].span)
                    .unwrap_or("extend")
                    .to_string();
                let children = ext
                    .methods
                    .iter()
                    .map(|m| DocSymbol {
                        name: interner.resolve(m.function.name.name).to_string(),
                        kind: 6,
                        range: m.span,
                        selection: clamp_selection(m.span, m.function.name.span),
                        children: Vec::new(),
                    })
                    .collect();
                out.push(DocSymbol {
                    name: format!("extend {target_snip}"),
                    kind: 5,
                    range: item.span,
                    selection: clamp_selection(item.span, ast.types[ext.target].span),
                    children,
                });
            }
            ItemKind::Const(c) => out.push(DocSymbol {
                name: interner.resolve(c.name.name).to_string(),
                kind: 14,
                range: item.span,
                selection: clamp_selection(item.span, c.name.span),
                children: Vec::new(),
            }),
            ItemKind::TypeAlias(a) => out.push(DocSymbol {
                name: interner.resolve(a.name.name).to_string(),
                kind: 26,
                range: item.span,
                selection: clamp_selection(item.span, a.name.span),
                children: Vec::new(),
            }),
            ItemKind::Test(t) => out.push(DocSymbol {
                name: format!("test \"{}\"", interner.resolve(t.title)),
                kind: 12,
                range: item.span,
                selection: clamp_selection(item.span, item.span),
                children: Vec::new(),
            }),
            ItemKind::ExternBlock(eb) => {
                let children = eb
                    .decls
                    .iter()
                    .map(|d| DocSymbol {
                        name: interner.resolve(d.name.name).to_string(),
                        kind: 12,
                        range: d.span,
                        selection: clamp_selection(d.span, d.name.span),
                        children: Vec::new(),
                    })
                    .collect();
                out.push(DocSymbol {
                    name: format!("extern \"{}\"", interner.resolve(eb.library)),
                    kind: 3,
                    range: item.span,
                    selection: clamp_selection(item.span, item.span),
                    children,
                });
            }
            ItemKind::Stmt(stmt_id) => {
                if let StmtKind::Binding(b) = &ast[*stmt_id].kind
                    && let PatternKind::Binding(id) = ast.patterns[b.pattern].kind
                {
                    out.push(DocSymbol {
                        name: interner.resolve(id.name).to_string(),
                        kind: 13,
                        range: item.span,
                        selection: clamp_selection(item.span, id.span),
                        children: Vec::new(),
                    });
                }
            }
            ItemKind::Import(_) | ItemKind::Error => {}
        }
    }
    out
}

fn encode_document_symbol(
    obj: &mut crate::json::ObjectBuf<'_>,
    module: &mote_semantics::Module,
    sym: &DocSymbol,
) {
    let rel = |sp: Span| {
        let s = sp.start.saturating_sub(module.source_start) as usize;
        let e = sp.end.saturating_sub(module.source_start) as usize;
        let (sl, sc) = utf16_pos_in_text(&module.source, s);
        let (el, ec) = utf16_pos_in_text(&module.source, e);
        (sl, sc, el, ec)
    };
    let (sl, sc, el, ec) = rel(sym.range);
    let (ssl, ssc, sel, sec) = rel(sym.selection);
    obj.str("name", &sym.name);
    obj.u32("kind", sym.kind);
    obj.field("range", |b| encode_range(b, sl, sc, el, ec));
    obj.field("selectionRange", |b| encode_range(b, ssl, ssc, sel, sec));
    if !sym.children.is_empty() {
        obj.field("children", |b| {
            b.array(|arr| {
                for ch in &sym.children {
                    arr.object(|co| encode_document_symbol(co, module, ch));
                }
            });
        });
    }
}

struct CompletionEntry {
    label: String,
    kind: u32,
    detail: Option<String>,
    doc: Option<String>,
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn collect_completions(
    state: &CheckedState,
    mod_id: ModuleId,
    offset: u32,
) -> Vec<CompletionEntry> {
    let module = &state.program.modules[mod_id];
    let rel = (offset.saturating_sub(module.source_start) as usize).min(module.source.len());
    let prefix_src = &module.source[..rel];
    let line_start = prefix_src.rfind('\n').map_or(0, |i| i + 1);
    let line_end = module.source[rel..]
        .find('\n')
        .map_or(module.source.len(), |i| rel + i);
    let line_prefix = &prefix_src[line_start..];
    let line_suffix = &module.source[rel..line_end];
    let trimmed = line_prefix.trim_start();
    let import_head = trimmed
        .strip_prefix("pub")
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map_or(trimmed, str::trim_start);

    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Some(after_import) = import_head.strip_prefix("import")
        && (after_import.is_empty() || after_import.starts_with(char::is_whitespace))
    {
        complete_import(
            state,
            mod_id,
            after_import.trim_start(),
            line_suffix,
            &mut out,
            &mut seen,
        );
        return out;
    }

    let before_ident = line_prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let partial_start = before_ident.len();
    let partial = &line_prefix[partial_start..];

    if let Some(before_dot) = before_ident.strip_suffix("?.").or_else(|| before_ident.strip_suffix('.')) {
        let chain = extract_ident_chain(before_dot);
        if !chain.is_empty() {
            complete_dot(state, mod_id, offset, &chain, partial, &mut out, &mut seen);
        }
        return out;
    }

    // Locals visible in enclosing checked function/test body.
    if let Some((body_def, body)) = enclosing_checked_body(state, mod_id, offset) {
        for (_, local) in body.locals.iter() {
            if local.span.start > offset {
                continue;
            }
            let name = state.interner.resolve(local.name);
            if name.starts_with(partial) && seen.insert(name.to_string()) {
                out.push(CompletionEntry {
                    label: name.to_string(),
                    kind: 6,
                    detail: Some(state.program.render(local.ty, &state.interner)),
                    doc: None,
                });
            }
        }
        // Generic type params in scope on enclosing def, if any.
        let _ = body_def;
    }

    for (&sym, &resolved) in &module.scope {
        let name = state.interner.resolve(sym);
        if !name.starts_with(partial) || !seen.insert(name.to_string()) {
            continue;
        }
        push_resolved_completion(state, name, resolved, &mut out);
    }

    for builtin in BuiltinTy::ALL {
        let name = builtin.name();
        if name.starts_with(partial) && seen.insert(name.to_string()) {
            out.push(CompletionEntry {
                label: name.to_string(),
                kind: 22,
                detail: Some("builtin".to_string()),
                doc: None,
            });
        }
    }
    for name in [
        "Int", "Int8", "Int16", "Int32", "Int64", "UInt8", "UInt16", "UInt32", "UInt64",
        "Float", "Float32", "Float64", "Bool", "String", "Null", "Any",
    ] {
        if name.starts_with(partial) && seen.insert(name.to_string()) {
            out.push(CompletionEntry {
                label: name.to_string(),
                kind: 22,
                detail: Some("type".to_string()),
                doc: None,
            });
        }
    }
    for (kw, _) in KEYWORDS {
        if kw.starts_with(partial) && seen.insert((*kw).to_string()) {
            out.push(CompletionEntry {
                label: (*kw).to_string(),
                kind: 14,
                detail: None,
                doc: None,
            });
        }
    }
    out
}

fn complete_import(
    state: &CheckedState,
    mod_id: ModuleId,
    after_import: &str,
    line_suffix: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    if let Some((_, mod_target)) = find_from_keyword(after_import) {
        complete_import_path(state, mod_id, mod_target.trim_start(), false, out, seen);
        return;
    }

    if let Some(brace_idx) = after_import.find(".{")
        && !after_import[brace_idx + 2..].contains('}')
    {
        let mod_raw = after_import[..brace_idx].trim();
        let inside = &after_import[brace_idx + 2..];
        let tail = inside.rsplit(',').next().unwrap_or(inside).trim_start();
        if tail.chars().all(|c| is_ident_byte(c as u8))
            && let Some(target_mod) = resolve_import_target_mod(state, mod_id, mod_raw)
        {
            emit_module_exports(state, target_mod, tail, out, seen);
        }
        return;
    }

    if let Some((_, suffix_mod)) = find_from_keyword(line_suffix) {
        let mod_raw = suffix_mod
            .trim_start()
            .split(|c: char| c.is_whitespace() || c == '\r')
            .next()
            .unwrap_or("");
        let tail = after_import
            .trim_start_matches('{')
            .rsplit(',')
            .next()
            .unwrap_or("")
            .trim_start();
        if tail.chars().all(|c| is_ident_byte(c as u8))
            && let Some(target_mod) = resolve_import_target_mod(state, mod_id, mod_raw)
        {
            emit_module_exports(state, target_mod, tail, out, seen);
        }
        return;
    }

    if after_import.starts_with('{') || after_import.contains(" as ") || after_import.trim_end().contains(char::is_whitespace) {
        return;
    }

    complete_import_path(state, mod_id, after_import, true, out, seen);
}

fn find_from_keyword(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let mut best = None;
    for (idx, _) in text.match_indices("from") {
        let ok_before = idx == 0 || bytes[idx - 1].is_ascii_whitespace() || bytes[idx - 1] == b'}';
        let after_idx = idx + 4;
        let ok_after = bytes.get(after_idx).is_some_and(|b| b.is_ascii_whitespace());
        if ok_before && ok_after {
            best = Some((&text[..idx], &text[after_idx..]));
        }
    }
    best
}

fn parse_import_segments(raw: &str) -> Option<(bool, usize, Vec<&str>, &str)> {
    let mut s = raw.trim_start();
    let mut is_relative = false;
    let mut ups = 0usize;
    while s.starts_with('.') {
        is_relative = true;
        if s.starts_with("..") {
            ups += 1;
            s = &s[2..];
        } else {
            s = &s[1..];
        }
    }
    while let Some(rest) = s.strip_prefix("super.") {
        is_relative = true;
        ups += 1;
        s = rest;
    }
    let mut parts: Vec<&str> = s.split('.').collect();
    let partial = parts.pop().unwrap_or("");
    if !partial.is_empty() && !partial.chars().all(|c| is_ident_byte(c as u8)) {
        return None;
    }
    if parts
        .iter()
        .any(|p| p.is_empty() || !p.chars().all(|c| is_ident_byte(c as u8)))
    {
        return None;
    }
    Some((is_relative, ups, parts, partial))
}

fn import_base_parts(
    state: &CheckedState,
    cur_mod: ModuleId,
    is_relative: bool,
    ups: usize,
    parts: &[&str],
) -> Option<Vec<String>> {
    if !is_relative {
        return Some(parts.iter().map(|s| (*s).to_string()).collect());
    }
    let cur_path: Vec<&str> = state.program.modules[cur_mod]
        .path
        .iter()
        .map(|&s| state.interner.resolve(s))
        .collect();
    let pkg = *cur_path.first()?;
    let is_test = cur_path.len() >= 2 && cur_path[1] == "tests";
    let (prefix, cur_dir): (Vec<String>, &[&str]) = if is_test {
        let dir_end = cur_path.len().saturating_sub(1);
        (vec![pkg.to_string(), "tests".to_string()], &cur_path[2..dir_end])
    } else {
        let cur_dir = if cur_path.len() == 1 {
            &cur_path[1..]
        } else {
            &cur_path[1..cur_path.len() - 1]
        };
        (vec![pkg.to_string()], cur_dir)
    };
    if ups > cur_dir.len() {
        return None;
    }
    let mut out = prefix;
    for &seg in &cur_dir[..cur_dir.len() - ups] {
        out.push(seg.to_string());
    }
    for &seg in parts {
        out.push(seg.to_string());
    }
    if !is_test && out.len() == 2 && out[0] == pkg && out[1] == "lib" {
        out.pop();
    }
    Some(out)
}

fn resolve_module_by_path(state: &CheckedState, parts: &[String]) -> Option<ModuleId> {
    if parts.is_empty() {
        return None;
    }
    for (id, m) in state.program.modules.iter() {
        if m.path.len() == parts.len()
            && m.path
                .iter()
                .zip(parts.iter())
                .all(|(&sym, p)| state.interner.resolve(sym) == p)
        {
            return Some(id);
        }
    }
    for k in (1..parts.len()).rev() {
        let prefix = &parts[..k];
        if let Some((start_id, _)) = state.program.modules.iter().find(|(_, m)| {
            m.path.len() == prefix.len()
                && m.path
                    .iter()
                    .zip(prefix.iter())
                    .all(|(&sym, p)| state.interner.resolve(sym) == p)
        }) {
            let mut cur = start_id;
            let mut matched_all = true;
            for seg in &parts[k..] {
                let Some(sym) = state.interner.get(seg) else {
                    matched_all = false;
                    break;
                };
                match state.program.modules[cur].exports.get(&sym).copied() {
                    Some(Resolved::Module(next)) => cur = next,
                    _ => {
                        matched_all = false;
                        break;
                    }
                }
            }
            if matched_all {
                return Some(cur);
            }
        }
    }
    None
}

fn resolve_import_target_mod(state: &CheckedState, cur_mod: ModuleId, raw_mod: &str) -> Option<ModuleId> {
    let (is_relative, ups, mut parts, partial) = parse_import_segments(raw_mod)?;
    if partial.is_empty() {
        return None;
    }
    parts.push(partial);
    let base = import_base_parts(state, cur_mod, is_relative, ups, &parts)?;
    resolve_module_by_path(state, &base)
}

fn complete_import_path(
    state: &CheckedState,
    mod_id: ModuleId,
    raw_path: &str,
    include_items: bool,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    let Some((is_relative, ups, parts, partial)) = parse_import_segments(raw_path) else {
        return;
    };
    if !is_relative && parts.is_empty() {
        for pkg in &state.available_packages {
            if pkg.starts_with(partial) && seen.insert(pkg.clone()) {
                out.push(CompletionEntry {
                    label: pkg.clone(),
                    kind: 9,
                    detail: Some(pkg.clone()),
                    doc: None,
                });
            }
        }
        let cur_path = &state.program.modules[mod_id].path;
        let cur_pkg = cur_path.first().map(|&s| state.interner.resolve(s)).unwrap_or("");
        let in_tests = cur_path
            .get(1)
            .is_some_and(|&s| state.interner.resolve(s) == "tests");
        for (_, m) in state.program.modules.iter() {
            if let Some(&first) = m.path.first() {
                let name = state.interner.resolve(first);
                if name == "prelude" || (!in_tests && name == cur_pkg) {
                    continue;
                }
                if name.starts_with(partial) && seen.insert(name.to_string()) {
                    out.push(CompletionEntry {
                        label: name.to_string(),
                        kind: 9,
                        detail: Some(name.to_string()),
                        doc: None,
                    });
                }
            }
        }
        return;
    }
    let Some(base_parts) = import_base_parts(state, mod_id, is_relative, ups, &parts) else {
        return;
    };
    if include_items
        && !parts.is_empty()
        && let Some(target_mod) = resolve_module_by_path(state, &base_parts)
    {
        emit_module_exports(state, target_mod, partial, out, seen);
    }
    emit_child_submodules(state, mod_id, &base_parts, partial, out, seen);
}

fn emit_module_exports(
    state: &CheckedState,
    target_mod: ModuleId,
    partial: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    for (&sym, &resolved) in &state.program.modules[target_mod].exports {
        let name = state.interner.resolve(sym);
        if name.starts_with(partial) && seen.insert(name.to_string()) {
            push_resolved_completion(state, name, resolved, out);
        }
    }
}

fn emit_child_submodules(
    state: &CheckedState,
    cur_mod: ModuleId,
    base_parts: &[String],
    partial: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    let cur_pkg = state.program.modules[cur_mod]
        .path
        .first()
        .map(|&s| state.interner.resolve(s))
        .unwrap_or("");
    let base_is_same_pkg = base_parts.first().map(String::as_str) == Some(cur_pkg);
    let base_in_tests = base_parts.get(1).map(String::as_str) == Some("tests");
    for (_, m) in state.program.modules.iter() {
        let m_parts: Vec<&str> = m
            .path
            .iter()
            .map(|&s| state.interner.resolve(s))
            .collect();
        if m_parts.len() <= base_parts.len() {
            continue;
        }
        if m_parts[..base_parts.len()] != *base_parts {
            continue;
        }
        let next = m_parts[base_parts.len()];
        if next == "tests" && !base_in_tests {
            continue;
        }
        if !base_is_same_pkg
            && m_parts[base_parts.len()..]
                .iter()
                .any(|p| p.starts_with('_'))
        {
            continue;
        }
        if next.starts_with(partial) && seen.insert(next.to_string()) {
            out.push(CompletionEntry {
                label: next.to_string(),
                kind: 9,
                detail: Some(m_parts.join(".")),
                doc: None,
            });
        }
    }
}

fn extract_ident_chain(before_dot: &str) -> Vec<&str> {
    let trimmed = before_dot.trim_end();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let bytes = trimmed.as_bytes();
    let mut start = trimmed.len();
    while start > 0 && (is_ident_byte(bytes[start - 1]) || bytes[start - 1] == b'.') {
        start -= 1;
    }
    let slice = &trimmed[start..];
    if slice.is_empty() {
        return Vec::new();
    }
    slice.split('.').filter(|s| !s.is_empty()).collect()
}

fn enclosing_checked_body(
    state: &CheckedState,
    mod_id: ModuleId,
    offset: u32,
) -> Option<(DefId, &mote_semantics::Body)> {
    let mut best: Option<(DefId, &mote_semantics::Body)> = None;
    for (&def_id, body) in &state.program.checked {
        let def = &state.program.defs[def_id];
        if def.module != mod_id {
            continue;
        }
        if def.span.start <= offset && offset <= def.span.end {
            match best {
                Some((prev_id, _))
                    if state.program.defs[prev_id].span.end.saturating_sub(state.program.defs[prev_id].span.start)
                        <= def.span.end.saturating_sub(def.span.start) => {}
                _ => best = Some((def_id, body)),
            }
        }
    }
    if best.is_some() {
        return best;
    }
    // Recovery when parse error truncates function closing brace span.
    let mut closest: Option<(u32, DefId, &mote_semantics::Body)> = None;
    for (&def_id, body) in &state.program.checked {
        let def = &state.program.defs[def_id];
        if def.module != mod_id || def.span.start > offset {
            continue;
        }
        if closest.is_none_or(|(prev_start, ..)| def.span.start >= prev_start) {
            closest = Some((def.span.start, def_id, body));
        }
    }
    closest.map(|(_, d, b)| (d, b))
}

fn resolve_module_chain(
    state: &CheckedState,
    mod_id: ModuleId,
    chain: &[&str],
) -> Option<Resolved> {
    let first = state.interner.get(chain[0])?;
    let mut cur = *state.program.modules[mod_id].scope.get(&first)?;
    for &part in &chain[1..] {
        let sym = state.interner.get(part)?;
        let Resolved::Module(next) = cur else {
            return None;
        };
        cur = *state.program.modules[next].exports.get(&sym)?;
    }
    Some(cur)
}

fn builtin_type_from_name(name: &str) -> Option<TyId> {
    match name {
        "Int" | "Int64" => Some(TyId::INT64),
        "Int8" => Some(TyId::INT8),
        "Int16" => Some(TyId::INT16),
        "Int32" => Some(TyId::INT32),
        "UInt8" => Some(TyId::UINT8),
        "UInt16" => Some(TyId::UINT16),
        "UInt32" => Some(TyId::UINT32),
        "UInt64" => Some(TyId::UINT64),
        "Float" | "Float64" => Some(TyId::FLOAT64),
        "Float32" => Some(TyId::FLOAT32),
        "Bool" => Some(TyId::BOOL),
        "String" => Some(TyId::STRING),
        "Null" => Some(TyId::UNIT),
        "Any" => Some(TyId::ANY),
        _ => None,
    }
}

fn complete_dot(
    state: &CheckedState,
    mod_id: ModuleId,
    offset: u32,
    chain: &[&str],
    partial: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    let body_ctx = enclosing_checked_body(state, mod_id, offset);
    let head_local = body_ctx.and_then(|(_, body)| {
        let sym = state.interner.get(chain[0])?;
        body.locals
            .iter()
            .filter(|(_, l)| l.name == sym && l.span.start <= offset)
            .last()
            .map(|(_, l)| l.ty)
    });

    if head_local.is_none() {
        if let Some(resolved) = resolve_module_chain(state, mod_id, chain) {
            match resolved {
                Resolved::Module(target_mod) => {
                    for (&sym, &exp) in &state.program.modules[target_mod].exports {
                        let name = state.interner.resolve(sym);
                        if name.starts_with(partial) && seen.insert(name.to_string()) {
                            push_resolved_completion(state, name, exp, out);
                        }
                    }
                    return;
                }
                Resolved::Def(def_id) => {
                    match &state.program.defs[def_id].kind {
                        DefKind::Enum(en) => {
                            for variant in &en.variants {
                                let name = state.interner.resolve(variant.name);
                                if name.starts_with(partial) && seen.insert(name.to_string()) {
                                    out.push(CompletionEntry {
                                        label: name.to_string(),
                                        kind: 20,
                                        detail: None,
                                        doc: None,
                                    });
                                }
                            }
                            emit_methods_for_def(state, def_id, None, false, partial, out, seen);
                            return;
                        }
                        DefKind::Record(_) | DefKind::Trait(_) => {
                            emit_methods_for_def(state, def_id, None, false, partial, out, seen);
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }
        if chain.len() == 1
            && let Some(ty) = builtin_type_from_name(chain[0])
        {
            emit_methods_for_ty(state, mod_id, ty, body_ctx.map(|(d, _)| d), false, partial, out, seen);
            return;
        }
    }

    let mut cur_ty = if let Some(ty) = head_local {
        ty
    } else if let Some(sym) = state.interner.get(chain[0])
        && let Some(&Resolved::Def(def_id)) = state.program.modules[mod_id].scope.get(&sym)
    {
        match &state.program.defs[def_id].kind {
            DefKind::Global(g) => g.ty,
            DefKind::Const(c) => c.ty,
            _ => return,
        }
    } else {
        return;
    };

    for &field_str in &chain[1..] {
        if let TyKind::Optional(inner) = *state.program.types.kind(cur_ty) {
            cur_ty = inner;
        }
        let Some(sym) = state.interner.get(field_str) else {
            return;
        };
        let TyKind::Adt { def, .. } = state.program.types.kind(cur_ty) else {
            return;
        };
        let Some(rec) = state.program.defs[*def].record() else {
            return;
        };
        let Some(field) = rec.fields.iter().find(|f| f.name == sym) else {
            return;
        };
        cur_ty = field.ty;
    }

    if let TyKind::Optional(inner) = *state.program.types.kind(cur_ty) {
        cur_ty = inner;
    }
    if let TyKind::Adt { def, .. } = state.program.types.kind(cur_ty)
        && let Some(rec) = state.program.defs[*def].record()
    {
        let same_mod = state.program.defs[*def].module == mod_id;
        for (index, field) in rec.fields.iter().enumerate() {
            if !same_mod && !field.is_pub {
                continue;
            }
            let name = state.interner.resolve(field.name);
            if name.starts_with(partial) && seen.insert(name.to_string()) {
                let doc = field_ast_info(state, *def, index as u32, field.name)
                    .and_then(|(_, d)| d)
                    .map(|d| state.program.modules[state.program.defs[*def].module].doc_text(Some(d)))
                    .filter(|s| !s.is_empty());
                out.push(CompletionEntry {
                    label: name.to_string(),
                    kind: 5,
                    detail: Some(state.program.render(field.ty, &state.interner)),
                    doc,
                });
            }
        }
    }
    emit_methods_for_ty(
        state,
        mod_id,
        cur_ty,
        body_ctx.map(|(d, _)| d),
        true,
        partial,
        out,
        seen,
    );
}

fn emit_methods_for_def(
    state: &CheckedState,
    def_id: DefId,
    mod_id: Option<ModuleId>,
    want_instance: bool,
    partial: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    let methods: &[DefId] = match &state.program.defs[def_id].kind {
        DefKind::Record(r) => &r.methods,
        DefKind::Enum(e) => &e.methods,
        DefKind::Trait(t) => &t.methods,
        _ => return,
    };
    let same_mod = mod_id.is_none_or(|m| state.program.defs[def_id].module == m);
    for &method_id in methods {
        push_method_completion(state, method_id, same_mod, want_instance, partial, out, seen);
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_methods_for_ty(
    state: &CheckedState,
    mod_id: ModuleId,
    ty: TyId,
    enclosing_def: Option<DefId>,
    want_instance: bool,
    partial: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    if let TyKind::Adt { def, .. } = state.program.types.kind(ty) {
        emit_methods_for_def(state, *def, Some(mod_id), want_instance, partial, out, seen);
    }
    if let TyKind::Param { index, .. } = *state.program.types.kind(ty)
        && let Some(def_id) = enclosing_def
        && let Some(func) = state.program.defs[def_id].function()
        && let Some(GenericParam::Type { bounds, .. }) = func.generics.get(index as usize)
    {
        for bound in bounds {
            emit_methods_for_def(state, bound.def, None, want_instance, partial, out, seen);
        }
    }
    if let Some(target_head) = TyHead::of(&state.program.types, ty) {
        let ext_ids: Vec<_> = state
            .program
            .extends
            .iter()
            .filter(|(_, ext)| TyHead::of(&state.program.types, ext.target) == Some(target_head))
            .map(|(ext_id, _)| ext_id)
            .collect();
        for ext_id in ext_ids {
            let ext = &state.program.extends[ext_id];
            let same_mod = ext.module == mod_id;
            for &method_id in &ext.methods {
                push_method_completion(state, method_id, same_mod, want_instance, partial, out, seen);
            }
        }
    }
    // Check Array / FixedArray / Primitive methods cleanly when TyHead matches.
    let _ = (IntTy::ALL, FloatTy::F64);
}

fn push_method_completion(
    state: &CheckedState,
    method_id: DefId,
    same_mod: bool,
    want_instance: bool,
    partial: &str,
    out: &mut Vec<CompletionEntry>,
    seen: &mut HashSet<String>,
) {
    let def = &state.program.defs[method_id];
    if !same_mod && !def.is_pub {
        return;
    }
    let Some(func) = def.function() else {
        return;
    };
    let is_instance = func.receiver != Receiver::None;
    if is_instance != want_instance {
        return;
    }
    let name = state.interner.resolve(def.name);
    if !name.starts_with(partial) || !seen.insert(name.to_string()) {
        return;
    }
    let detail = format_fn_signature(state, method_id).map(|(s, _)| s);
    let doc = Some(def_doc_text(state, method_id)).filter(|s| !s.is_empty());
    out.push(CompletionEntry {
        label: name.to_string(),
        kind: 2,
        detail,
        doc,
    });
}

fn push_resolved_completion(
    state: &CheckedState,
    name: &str,
    resolved: Resolved,
    out: &mut Vec<CompletionEntry>,
) {
    match resolved {
        Resolved::Module(mod_id) => {
            let path: Vec<&str> = state.program.modules[mod_id]
                .path
                .iter()
                .map(|&s| state.interner.resolve(s))
                .collect();
            out.push(CompletionEntry {
                label: name.to_string(),
                kind: 9,
                detail: Some(path.join(".")),
                doc: None,
            });
        }
        Resolved::Def(def_id) => {
            let def = &state.program.defs[def_id];
            let (kind, detail) = match &def.kind {
                DefKind::Function(_) => (3, format_fn_signature(state, def_id).map(|(s, _)| s)),
                DefKind::Record(r) => (if r.is_class { 7 } else { 22 }, None),
                DefKind::Enum(_) => (13, None),
                DefKind::Trait(_) => (8, None),
                DefKind::Alias(_) => (25, None),
                DefKind::Const(c) => (21, Some(state.program.render(c.ty, &state.interner))),
                DefKind::Global(g) => (6, Some(state.program.render(g.ty, &state.interner))),
                DefKind::Test => (3, None),
            };
            let doc = Some(def_doc_text(state, def_id))
                .filter(|s| !s.is_empty());
            out.push(CompletionEntry {
                label: name.to_string(),
                kind,
                detail,
                doc,
            });
        }
    }
}

struct SigHelp {
    label: String,
    doc: Option<String>,
    params: Vec<String>,
    active_param: u32,
}

fn compute_signature_help(
    state: &CheckedState,
    mod_id: ModuleId,
    offset: u32,
) -> Option<SigHelp> {
    let module = &state.program.modules[mod_id];
    let rel = (offset.saturating_sub(module.source_start) as usize).min(module.source.len());
    let src = module.source.as_bytes();

    let mut paren_depth: i32 = 0;
    let mut bracket_depth: i32 = 0;
    let mut brace_depth: i32 = 0;
    let mut commas: u32 = 0;
    let mut open_paren: Option<usize> = None;

    let mut i = rel;
    while i > 0 {
        i -= 1;
        match src[i] {
            b'"' => {
                while i > 0 {
                    i -= 1;
                    if src[i] == b'"' && (i == 0 || src[i - 1] != b'\\') {
                        break;
                    }
                }
            }
            b')' => paren_depth += 1,
            b']' => bracket_depth += 1,
            b'}' => brace_depth += 1,
            b'(' => {
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 {
                    open_paren = Some(i);
                    break;
                }
                paren_depth -= 1;
            }
            b'[' => bracket_depth = (bracket_depth - 1).max(0),
            b'{' => {
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 {
                    return None;
                }
                brace_depth -= 1;
            }
            b',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => commas += 1,
            _ => {}
        }
    }
    let paren_idx = open_paren?;

    // Skip whitespace & optional trailing `<...>` before `(`.
    let mut before_end = paren_idx;
    while before_end > 0 && src[before_end - 1].is_ascii_whitespace() {
        before_end -= 1;
    }
    if before_end > 0 && src[before_end - 1] == b'>' {
        let mut angle = 1i32;
        before_end -= 1;
        while before_end > 0 && angle > 0 {
            before_end -= 1;
            match src[before_end] {
                b'>' => angle += 1,
                b'<' => angle -= 1,
                _ => {}
            }
        }
    }
    if before_end == 0 {
        return None;
    }

    let callee_offset = module.source_start + before_end.saturating_sub(1) as u32;
    let resolved_def = if let Some((_, RefTarget::Def(d))) = target_at(state, mod_id, callee_offset) {
        Some(d)
    } else {
        resolve_callee_fallback(state, mod_id, offset, &module.source[..before_end])
    }?;

    let target_fn = match &state.program.defs[resolved_def].kind {
        DefKind::Function(_) => resolved_def,
        DefKind::Record(rec) => {
            let new_sym = state.interner.get("new")?;
            *rec.methods
                .iter()
                .find(|&&m| {
                    state.program.defs[m].name == new_sym
                        && state.program.defs[m]
                            .function()
                            .is_some_and(|f| f.receiver == Receiver::None)
                })?
        }
        _ => return None,
    };

    let (label, params) = format_fn_signature(state, target_fn)?;
    let doc = Some(def_doc_text(state, target_fn)).filter(|s| !s.is_empty());
    Some(SigHelp {
        label,
        doc,
        params,
        active_param: commas,
    })
}

fn resolve_callee_fallback(
    state: &CheckedState,
    mod_id: ModuleId,
    offset: u32,
    before_paren: &str,
) -> Option<DefId> {
    let chain = extract_ident_chain(before_paren);
    if chain.is_empty() {
        return None;
    }
    if let Some(Resolved::Def(d)) = resolve_module_chain(state, mod_id, &chain) {
        return Some(d);
    }
    if chain.len() >= 2 {
        let method_name = *chain.last()?;
        let method_sym = state.interner.get(method_name)?;
        let recv_chain = &chain[..chain.len() - 1];
        if let Some(Resolved::Def(owner)) = resolve_module_chain(state, mod_id, recv_chain) {
            return state.program.methods_named(owner, method_sym).into_iter().next();
        }
        if recv_chain.len() == 1 {
            if let Some(ty) = builtin_type_from_name(recv_chain[0])
                && let Some((m, _)) = state.program.resolve_method(ty, method_sym)
            {
                return Some(m);
            }
            if let Some((_, body)) = enclosing_checked_body(state, mod_id, offset)
                && let Some(sym) = state.interner.get(recv_chain[0])
                && let Some((_, local)) = body
                    .locals
                    .iter()
                    .filter(|(_, l)| l.name == sym && l.span.start <= offset)
                    .last()
            {
                let mut ty = local.ty;
                if let TyKind::Optional(inner) = *state.program.types.kind(ty) {
                    ty = inner;
                }
                if let Some((m, _)) = state.program.resolve_method(ty, method_sym) {
                    return Some(m);
                }
            }
        }
    }
    None
}
