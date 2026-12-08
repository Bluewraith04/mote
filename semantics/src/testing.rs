use std::collections::HashMap;

use mote_base::{DiagnosticSink, Interner, SourceMap};
use mote_syntax::{lex, parse, Import, ItemKind};

use crate::resolve::{ImportTarget, Input, ModuleInput};

/// Sources parsed into a resolver input.
pub(crate) struct Parsed {
    pub input: Input,
    pub interner: Interner,
    pub sink: DiagnosticSink,
    pub map: SourceMap,
}

/// Parses sources given as (dotted path, text); the path `prelude` is the prelude and `std…` paths are std.
pub(crate) fn parse_sources(sources: &[(&str, &str)]) -> Parsed {
    let mut map = SourceMap::new();
    let mut interner = Interner::new();
    let mut sink = DiagnosticSink::new();
    let mut parsed = Vec::new();
    let mut starts = Vec::new();
    for (path, text) in sources {
        let id = map.add_file(*path, *text);
        starts.push(map.file(id).start);
        let lexed = lex(map.file(id), &mut interner, &mut sink);
        parsed.push(parse(map.file(id), &lexed, &mut interner, &mut sink));
    }
    let mut modules = Vec::new();
    for (self_idx, (((path, text), ast), source_start)) in sources.iter().zip(parsed).zip(starts).enumerate() {
        let mut imports = HashMap::new();
        for &item_id in &ast.root {
            match &ast[item_id].kind {
                ItemKind::Import(Import::Module { path, .. }) => {
                    let dotted: Vec<&str> = path.segments.iter().map(|segment| interner.resolve(segment.name)).collect();
                    let full_name = dotted.join(".");
                    let module = sources.iter().position(|(other, _)| *other == full_name);
                    let mut parent = None;
                    for k in (1..dotted.len()).rev() {
                        let prefix_name = dotted[..k].join(".");
                        if let Some(p) = sources.iter().position(|(other, _)| *other == prefix_name) {
                            if module.is_some() && p == self_idx {
                                continue;
                            }
                            parent = Some((p, k));
                            break;
                        }
                    }
                    if module.is_some() || parent.is_some() {
                        imports.insert(item_id, ImportTarget { module, parent });
                    }
                }
                ItemKind::Import(Import::Names { from, .. } | Import::Glob { from }) => {
                    let dotted: Vec<&str> = from.segments.iter().map(|segment| interner.resolve(segment.name)).collect();
                    if let Some(index) = sources.iter().position(|(other, _)| *other == dotted.join(".")) {
                        imports.insert(item_id, ImportTarget::module(index));
                    }
                }
                _ => continue,
            }
        }
        let is_std = *path == "std" || path.starts_with("std.");
        let path = path.split('.').map(|part| interner.intern(part)).collect();
        modules.push(ModuleInput { path, ast, is_std, imports, source: text.to_string(), source_start });
    }
    let prelude = sources.iter().position(|(path, _)| *path == "prelude");
    Parsed { input: Input { modules, prelude }, interner, sink, map }
}

#[cfg(test)]
pub(crate) fn path_text(interner: &Interner, path: &[mote_base::Symbol]) -> String {
    path.iter().map(|&part| interner.resolve(part)).collect::<Vec<_>>().join(".")
}
