//! IDE semantic analysis and LSP query backend for Mote.

pub mod ffi;
pub mod json;
pub mod queries;
pub mod session;

pub use queries::{file_uri_to_path, path_to_file_uri};
pub use session::Analyzer;

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::ffi::*;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "mote-analyzer-test-{}-{}-{}",
                label,
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self { path: dir }
        }

        fn write(&self, rel: &str, text: &str) -> PathBuf {
            let p = self.path.join(rel);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&p, text).unwrap();
            p
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn analyzer_with_std() -> Analyzer {
        let mut a = Analyzer::new();
        a.set_mote_std(Some(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../mote_std"
        ))));
        a
    }

    #[test]
    fn diagnostics_hover_def_refs_symbols_sig_and_completions() {
        let tmp = TempDir::new("proj");
        tmp.write(
            "mote.toml",
            "[package]\nname = \"sample\"\nversion = \"0.1.0\"\n",
        );
        let util = tmp.write(
            "src/util.mote",
            "/// Adds two ints.\npub fn add(a: Int, b: Int) -> Int {\n    return a + b\n}\n\n/// A point.\npub struct Point {\n    pub x: Int\n    pub y: Int\n\n    pub fn sum(self) -> Int {\n        return self.x + self.y\n    }\n}\n",
        );
        let main = tmp.write(
            "src/main.mote",
            "import { Point, add } from .util\n\nfn main() {\n    let p = Point { x: 1, y: 2 }\n    let v = add(p.x, p.sum())\n    println(v)\n}\n",
        );

        let mut a = analyzer_with_std();
        a.set_root(Some(&tmp.path));

        // Clean diagnostics initially.
        assert_eq!(a.diagnostics_json(&main), "[]");

        // All diagnostics lists both workspace files cleanly.
        let all = a.all_diagnostics_json();
        assert!(all.contains("main.mote"));
        assert!(all.contains("util.mote"));

        // Hover over `add` on line 4 (`let v = add(...)`).
        let hover = a.hover_json(&main, 4, 13);
        assert!(hover.contains("pub fn add(a: Int, b: Int) -> Int"), "got {hover}");
        assert!(hover.contains("Adds two ints."), "got {hover}");

        // Hover over `Point` declaration in `util.mote`.
        let decl_hover = a.hover_json(&util, 6, 12);
        assert!(decl_hover.contains("pub struct Point"), "got {decl_hover}");
        assert!(decl_hover.contains("A point."), "got {decl_hover}");

        // Go-to-definition from `add` in `main.mote` jumps to `util.mote` line 1.
        let def = a.definition_json(&main, 4, 13);
        assert!(def.contains("util.mote"), "got {def}");
        assert!(def.contains("\"line\":1"), "got {def}");

        // References for `add` with vs without declaration.
        let refs_with = a.references_json(&main, 4, 13, true);
        let refs_without = a.references_json(&main, 4, 13, false);
        assert!(refs_with.contains("util.mote"), "got {refs_with}");
        assert!(refs_with.contains("main.mote"), "got {refs_with}");
        assert!(!refs_without.contains("\"line\":1"), "got {refs_without}");

        // Document symbols on `util.mote` shows nested `Point` -> `x`, `y`, `sum`.
        let syms = a.document_symbols_json(&util);
        assert!(syms.contains("\"name\":\"add\""), "got {syms}");
        assert!(syms.contains("\"name\":\"Point\""), "got {syms}");
        assert!(syms.contains("\"name\":\"sum\""), "got {syms}");

        // Signature help at second argument of `add(p.x, |p.sum())`.
        let sig = a.signature_help_json(&main, 4, 21);
        assert!(sig.contains("pub fn add(a: Int, b: Int) -> Int"), "got {sig}");
        assert!(sig.contains("\"activeParameter\":1"), "got {sig}");

        // Unsaved overlay introduces a type error, then clearing fixes it.
        a.update_file(
            &main,
            "import { Point, add } from .util\nfn main() {\n    let x: Int = \"bad\"\n}\n"
                .to_string(),
        );
        let err_diags = a.diagnostics_json(&main);
        assert!(err_diags.contains("\"severity\":1"), "got {err_diags}");

        // Broken buffer dot completion on `String` and `Point`.
        a.update_file(
            &main,
            "import { Point } from .util\nfn main() {\n    let s = \"hello\"\n    s.\n}\n"
                .to_string(),
        );
        let str_comp = a.completions_json(&main, 3, 6);
        assert!(str_comp.contains("\"label\":\"len\""), "got {str_comp}");

        a.update_file(
            &main,
            "import { Point } from .util\nfn main() {\n    let p = Point { x: 1, y: 2 }\n    p.\n}\n"
                .to_string(),
        );
        let pt_comp = a.completions_json(&main, 3, 6);
        assert!(pt_comp.contains("\"label\":\"x\""), "got {pt_comp}");
        assert!(pt_comp.contains("\"label\":\"sum\""), "got {pt_comp}");

        // Import completion `import std.`.
        a.update_file(&main, "import std.\nfn main() {}\n".to_string());
        let imp_comp = a.completions_json(&main, 0, 11);
        assert!(imp_comp.contains("\"label\":\"collections\""), "got {imp_comp}");

        // Closing overlay reverts to clean on-disk source.
        a.close_file(&main);
        assert_eq!(a.diagnostics_json(&main), "[]");
    }

    #[test]
    fn path_first_single_item_imports_and_lsp_queries_work() {
        let tmp = TempDir::new("path_first");
        tmp.write(
            "mote.toml",
            "[package]\nname = \"sample\"\nversion = \"0.1.0\"\n",
        );
        tmp.write(
            "src/util.mote",
            "/// Adds two ints.\npub fn add(a: Int, b: Int) -> Int {\n    return a + b\n}\n\n/// A point.\npub struct Point {\n    pub x: Int\n    pub y: Int\n}\n",
        );
        let main = tmp.write(
            "src/main.mote",
            "import args.Args\nimport args.parse\nimport .util.Point\nimport .util.add as plus\n\nfn main() {\n    let p = Point { x: 1, y: 2 }\n    let _ = plus(p.x, p.y)\n}\n",
        );

        let mut a = analyzer_with_std();
        a.set_root(Some(&tmp.path));
        assert_eq!(a.diagnostics_json(&main), "[]");

        // Hover over `args` and `Args` in `import args.Args`.
        let mod_hover = a.hover_json(&main, 0, 8);
        assert!(mod_hover.contains("module args"), "got {mod_hover}");
        let trait_hover = a.hover_json(&main, 0, 14);
        assert!(trait_hover.contains("trait Args"), "got {trait_hover}");

        // Hover over `parse` in `import args.parse` resolves exported function over submodule.
        let parse_hover = a.hover_json(&main, 1, 13);
        assert!(parse_hover.contains("pub fn parse<T>"), "got {parse_hover}");

        // Go-to-definition on `Args` jumps to `args/src/record.mote`.
        let args_def = a.definition_json(&main, 0, 14);
        assert!(args_def.contains("record.mote"), "got {args_def}");

        // Alias `plus` and original `add` in `import .util.add as plus` both resolve and appear in references.
        let add_hover = a.hover_json(&main, 3, 14);
        assert!(add_hover.contains("pub fn add(a: Int, b: Int) -> Int"), "got {add_hover}");
        let plus_def = a.definition_json(&main, 3, 21);
        assert!(plus_def.contains("util.mote"), "got {plus_def}");
        let refs = a.references_json(&main, 7, 13, false);
        assert!(refs.contains("\"line\":3"), "got {refs}");

        // Import completions: top-level package, core exports, relative module exports, braces, and pub import.
        a.update_file(&main, "import ar\nfn main() {}\n".to_string());
        let top_comp = a.completions_json(&main, 0, 9);
        assert!(top_comp.contains("\"label\":\"args\""), "got {top_comp}");

        a.update_file(&main, "import args.\nfn main() {}\n".to_string());
        let args_comp = a.completions_json(&main, 0, 12);
        assert!(args_comp.contains("\"label\":\"Args\""), "got {args_comp}");
        assert!(args_comp.contains("\"label\":\"parse\""), "got {args_comp}");

        a.update_file(&main, "import .util.\nfn main() {}\n".to_string());
        let rel_comp = a.completions_json(&main, 0, 13);
        assert!(rel_comp.contains("\"label\":\"Point\""), "got {rel_comp}");
        assert!(rel_comp.contains("\"label\":\"add\""), "got {rel_comp}");

        a.update_file(&main, "import .util.{ P\nfn main() {}\n".to_string());
        let brace_comp = a.completions_json(&main, 0, 16);
        assert!(brace_comp.contains("\"label\":\"Point\""), "got {brace_comp}");

        a.update_file(&main, "pub import std.task.s\nfn main() {}\n".to_string());
        let pub_comp = a.completions_json(&main, 0, 21);
        assert!(pub_comp.contains("\"label\":\"sleep\""), "got {pub_comp}");
    }

    #[test]
    fn standalone_hyphenated_file_works_without_manifest() {
        let tmp = TempDir::new("standalone");
        let script = tmp.write(
            "my-scratch-script.mote",
            "fn greet(name: String) -> String {\n    return \"hi \" + name\n}\nfn main() {\n    println(greet(\"mote\"))\n}\n",
        );
        let mut a = analyzer_with_std();
        a.update_file(&script, std::fs::read_to_string(&script).unwrap());
        assert_eq!(a.diagnostics_json(&script), "[]");
        let hover = a.hover_json(&script, 4, 14);
        assert!(hover.contains("fn greet(name: String) -> String"), "got {hover}");
    }

    #[test]
    fn c_ffi_roundtrip_works_safely() {
        let handle = mote_analyzer_new();
        assert_ne!(handle, 0);

        let path = b"/tmp/mote-ffi-smoke/my-file.mote";
        let src = b"fn main() {\n    let x = 42\n}\n";
        let rc = unsafe {
            mote_analyzer_update_file(
                handle,
                path.as_ptr(),
                path.len() as i64,
                src.as_ptr(),
                src.len() as i64,
            )
        };
        assert_eq!(rc, 0);

        let buf = unsafe { mote_analyzer_document_symbols(handle, path.as_ptr(), path.len() as i64) };
        assert_ne!(buf, 0);
        let len = unsafe { mote_analyzer_buf_read(buf, std::ptr::null_mut(), 0) };
        let mut out = vec![0u8; len as usize];
        let read_len = unsafe { mote_analyzer_buf_read(buf, out.as_mut_ptr(), len) };
        assert_eq!(read_len, len);
        let json = String::from_utf8(out).unwrap();
        assert!(json.contains("\"name\":\"main\""), "got {json}");

        unsafe {
            mote_analyzer_buf_free(buf);
            mote_analyzer_free(handle);
        }
    }
}
