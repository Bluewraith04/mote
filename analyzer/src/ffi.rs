//! C ABI entrypoint (`mote_analyzer_*`) consumed by `tools/mote-lsp` via Mote `extern`.
#![allow(clippy::missing_safety_doc)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use crate::Analyzer;

unsafe fn read_str<'a>(ptr: *const u8, len: i64) -> Option<&'a str> {
    if len <= 0 {
        return Some("");
    }
    if ptr.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    std::str::from_utf8(bytes).ok()
}

fn alloc_buf(bytes: String) -> i64 {
    Box::into_raw(Box::new(bytes.into_bytes())) as i64
}

/// Allocates a new analyzer session handle.
#[unsafe(no_mangle)]
pub extern "C" fn mote_analyzer_new() -> i64 {
    catch_unwind(|| Box::into_raw(Box::new(Analyzer::new())) as i64).unwrap_or(0)
}

/// Frees an analyzer session handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_free(handle: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle != 0 {
            drop(unsafe { Box::from_raw(handle as *mut Analyzer) });
        }
        0
    }))
    .unwrap_or(-1)
}

/// Sets the workspace root folder. Returns 0 on success, -1 on invalid input.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_set_root(handle: i64, path: *const u8, len: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 {
            return -1;
        }
        let Some(root) = (unsafe { read_str(path, len) }) else {
            return -1;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        if root.is_empty() {
            analyzer.set_root(None);
        } else {
            analyzer.set_root(Some(Path::new(root)));
        }
        0
    }))
    .unwrap_or(-1)
}

/// Updates or inserts an in-memory buffer overlay for `path`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_update_file(
    handle: i64,
    path: *const u8,
    path_len: i64,
    text: *const u8,
    text_len: i64,
) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 {
            return -1;
        }
        let Some(path) = (unsafe { read_str(path, path_len) }) else {
            return -1;
        };
        let Some(text) = (unsafe { read_str(text, text_len) }) else {
            return -1;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        analyzer.update_file(Path::new(path), text.to_string());
        0
    }))
    .unwrap_or(-1)
}

/// Removes an open buffer overlay for `path`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_close_file(handle: i64, path: *const u8, len: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 {
            return -1;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return -1;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        analyzer.close_file(Path::new(path));
        0
    }))
    .unwrap_or(-1)
}

/// Returns diagnostics JSON buffer handle (`[]` or per-file object list when `path` is empty).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_diagnostics(handle: i64, path: *const u8, len: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        let json = if path.is_empty() {
            analyzer.all_diagnostics_json()
        } else {
            analyzer.diagnostics_json(Path::new(path))
        };
        alloc_buf(json)
    }))
    .unwrap_or(0)
}

/// Returns LSP `Hover` JSON (`null` when absent) as a buffer handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_hover(
    handle: i64,
    path: *const u8,
    len: i64,
    line: i64,
    col: i64,
) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 || line < 0 || col < 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        alloc_buf(analyzer.hover_json(Path::new(path), line as u32, col as u32))
    }))
    .unwrap_or(0)
}

/// Returns LSP `Location` JSON (`null` when absent) as a buffer handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_definition(
    handle: i64,
    path: *const u8,
    len: i64,
    line: i64,
    col: i64,
) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 || line < 0 || col < 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        alloc_buf(analyzer.definition_json(Path::new(path), line as u32, col as u32))
    }))
    .unwrap_or(0)
}

/// Returns LSP `DocumentSymbol[]` JSON as a buffer handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_document_symbols(handle: i64, path: *const u8, len: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        alloc_buf(analyzer.document_symbols_json(Path::new(path)))
    }))
    .unwrap_or(0)
}

/// Returns LSP `CompletionItem[]` JSON as a buffer handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_completions(
    handle: i64,
    path: *const u8,
    len: i64,
    line: i64,
    col: i64,
) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 || line < 0 || col < 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        alloc_buf(analyzer.completions_json(Path::new(path), line as u32, col as u32))
    }))
    .unwrap_or(0)
}

/// Returns LSP `Location[]` references JSON as a buffer handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_references(
    handle: i64,
    path: *const u8,
    len: i64,
    line: i64,
    col: i64,
    include_decl: i64,
) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 || line < 0 || col < 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        alloc_buf(analyzer.references_json(Path::new(path), line as u32, col as u32, include_decl != 0))
    }))
    .unwrap_or(0)
}

/// Returns LSP `SignatureHelp` JSON (`null` when absent) as a buffer handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_signature_help(
    handle: i64,
    path: *const u8,
    len: i64,
    line: i64,
    col: i64,
) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 || line < 0 || col < 0 {
            return 0;
        }
        let Some(path) = (unsafe { read_str(path, len) }) else {
            return 0;
        };
        let analyzer = unsafe { &mut *(handle as *mut Analyzer) };
        alloc_buf(analyzer.signature_help_json(Path::new(path), line as u32, col as u32))
    }))
    .unwrap_or(0)
}

/// Copies a response buffer into `out` up to `capacity` bytes; returns full byte length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_buf_read(buf_handle: i64, out: *mut u8, capacity: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if buf_handle == 0 {
            return 0;
        }
        let bytes = unsafe { &*(buf_handle as *const Vec<u8>) };
        if capacity > 0 && !out.is_null() {
            let count = bytes.len().min(capacity as usize);
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, count) };
        }
        bytes.len() as i64
    }))
    .unwrap_or(0)
}

/// Frees a response buffer allocated by a query function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mote_analyzer_buf_free(buf_handle: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        if buf_handle != 0 {
            drop(unsafe { Box::from_raw(buf_handle as *mut Vec<u8>) });
        }
        0
    }))
    .unwrap_or(-1)
}
