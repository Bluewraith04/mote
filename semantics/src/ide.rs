use mote_base::{Id, Span};

use crate::defs::{DefId, ModuleId};
use crate::tree::Local;

/// What a source span resolved to during semantic analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefTarget {
    Def(DefId),
    Local { body_def: DefId, local: Id<Local> },
    Field { owner: DefId, index: u32 },
    Variant { owner: DefId, index: u32 },
    Module(ModuleId),
}

/// Optional resolution side-table populated when IDE mode is enabled.
#[derive(Default, Debug, Clone)]
pub struct IdeIndex {
    pub refs: Vec<(Span, RefTarget)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check;
    use crate::harness::std_sources;
    use crate::resolve::resolve_with_ide;
    use crate::testing::parse_sources;

    fn analyze_with_std(extra: &[(&str, &str)]) -> (crate::Program, mote_base::Interner, mote_base::DiagnosticSink) {
        let std = std_sources();
        let mut owned: Vec<(&str, &str)> = std.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        owned.extend_from_slice(extra);
        let mut parsed = parse_sources(&owned);
        let mut program = resolve_with_ide(parsed.input, &mut parsed.interner, &mut parsed.sink);
        check(&mut program, &mut parsed.interner, &mut parsed.sink);
        (program, parsed.interner, parsed.sink)
    }

    #[test]
    fn ide_index_records_defs_locals_fields_variants_and_modules() {
        let lib = "pub struct Point {\n  pub x: Int\n  pub y: Int\n}\npub fn origin() -> Point { return Point { x: 0, y: 0 } }";
        let main = "import geom\nimport geom.Point\nenum Color {\n  Rgb(Int, Int, Int)\n  Empty\n}\nfn sum(p: Point, c: Color) -> Int {\n  let x = p.x\n  match c {\n    Color.Rgb(r, g, b) => return x + r + g + b,\n    Color.Empty => return x,\n  }\n}\nfn main() {\n  let o = geom.origin()\n  let _ = sum(o, Color.Empty)\n}\ntest \"smoke\" {\n  let v = 1\n  let _ = v\n}";
        let (program, interner, sink) = analyze_with_std(&[("geom", lib), ("main", main)]);
        assert!(!sink.has_errors(), "unexpected diagnostics: {:?}", sink.iter().collect::<Vec<_>>());
        let geom_mod = program.modules.iter().find(|(_, m)| m.path.last().is_some_and(|&s| interner.resolve(s) == "geom")).unwrap().0;
        let point_def = program.defs.iter().find(|(_, d)| interner.resolve(d.name) == "Point").unwrap().0;
        let refs = &program.ide.as_ref().expect("ide index enabled").refs;
        assert!(refs.iter().any(|(_, t)| *t == RefTarget::Module(geom_mod)));
        assert!(refs.iter().any(|(_, t)| *t == RefTarget::Def(point_def)));
        assert!(refs.iter().any(|(_, t)| matches!(t, RefTarget::Field { index: 0, .. })));
        assert!(refs.iter().any(|(_, t)| matches!(t, RefTarget::Field { index: 0, .. })));
        assert!(refs.iter().any(|(_, t)| matches!(t, RefTarget::Variant { index: 0, .. })));
        assert!(refs.iter().any(|(_, t)| matches!(t, RefTarget::Variant { index: 1, .. })));
        assert!(refs.iter().any(|(_, t)| matches!(t, RefTarget::Local { .. })));
        let sum_ref = refs.iter().any(|(_, t)| match t {
            RefTarget::Def(def) => interner.resolve(program.defs[*def].name) == "sum",
            _ => false,
        });
        assert!(sum_ref, "expected reference to `sum`");
    }

    #[test]
    fn ide_analysis_never_panics_on_incomplete_syntax() {
        for broken in [
            "fn main() {\n  let x = 1\n  x.\n}",
            "import std.\nfn main() {}",
            "struct S { a: Int, }\nfn f(s: S) { let _ = s. }",
        ] {
            let (program, _, sink) = analyze_with_std(&[("main", broken)]);
            assert!(program.ide.is_some());
            assert!(sink.has_errors());
        }
    }
}
