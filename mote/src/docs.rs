//! `mote docs`: serves the built documentation site over HTTP on localhost.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::cli::{Outcome, Parsed};

const DEFAULT_PORT: u16 = 3000;

/// The most bytes of a request head the server reads.
const HEAD_LIMIT: usize = 16 * 1024;

/// Serves the docs site until the process is stopped.
pub fn serve_docs(parsed: &Parsed, cwd: &Path) -> Outcome {
    let port = match parsed.flag("port") {
        Some(text) => match text.parse::<u16>() {
            Ok(port) => port,
            Err(_) => return Outcome::failed("error: `--port` must be a port number (0-65535)\n"),
        },
        None => DEFAULT_PORT,
    };
    let root = match site_dir(parsed.flag("dir"), cwd, parsed.home.as_deref()) {
        Ok(dir) => dir,
        Err(message) => return Outcome::failed(format!("error: {message}\n")),
    };
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(error) => return Outcome::failed(format!("error: cannot listen on 127.0.0.1:{port}: {error}\n")),
    };
    let bound = listener.local_addr().map(|addr| addr.port()).unwrap_or(port);
    println!("Serving {} at http://127.0.0.1:{bound}/ (Ctrl+C to stop)", mote_packages::shown(&root));
    let _ = std::io::stdout().flush();
    for stream in listener.incoming().flatten() {
        let root = root.clone();
        std::thread::spawn(move || answer(stream, &root));
    }
    Outcome::ok("")
}

/// The site to serve: `--dir`, else `MOTE_DOCS`, else `<home>/docs`; it must hold `index.html`.
fn site_dir(flag: Option<&str>, cwd: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    let dir = if let Some(dir) = flag {
        cwd.join(dir)
    } else if let Some(dir) = std::env::var_os("MOTE_DOCS").filter(|value| !value.is_empty()) {
        PathBuf::from(dir)
    } else {
        let home = home
            .map(Path::to_path_buf)
            .or_else(mote_packages::default_home)
            .ok_or_else(|| "no mote home: set MOTE_HOME or HOME, or pass `--dir <dir>`".to_string())?;
        home.join("docs")
    };
    if dir.join("index.html").is_file() {
        Ok(dir)
    } else {
        Err(format!("no documentation site in {}; run install.sh / install.ps1 or pass `--dir <dir>`", mote_packages::shown(&dir)))
    }
}

/// Reads one request from the stream and writes the response.
fn answer(mut stream: TcpStream, root: &Path) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut head = Vec::new();
    let mut buffer = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < HEAD_LIMIT {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => head.extend_from_slice(&buffer[..n]),
        }
    }
    let _ = stream.write_all(&respond(&head, root));
}

/// The full HTTP response to a request head.
fn respond(head: &[u8], root: &Path) -> Vec<u8> {
    let text = String::from_utf8_lossy(head);
    let mut parts = text.lines().next().unwrap_or("").split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let with_body = match method {
        "GET" => true,
        "HEAD" => false,
        _ => return response("405 Method Not Allowed", "text/plain; charset=utf-8", b"method not allowed\n".to_vec(), true),
    };
    let Some(file) = resolve(root, target) else {
        return not_found(root, with_body);
    };
    match std::fs::read(&file) {
        Ok(body) => response("200 OK", content_type(&file), body, with_body),
        Err(_) => not_found(root, with_body),
    }
}

/// The file a request target names under the root; `None` when it escapes the root or is missing.
fn resolve(root: &Path, target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next()?;
    let decoded = percent_decode(path)?;
    let mut file = root.to_path_buf();
    for segment in decoded.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            _ if segment.contains(['\\', ':', '\0']) => return None,
            _ => file.push(segment),
        }
    }
    if file.is_dir() {
        file.push("index.html");
    } else if !file.exists() && file.extension().is_none() {
        file.set_extension("html");
    }
    file.is_file().then_some(file)
}

/// Decodes `%XX` escapes; `None` when an escape is broken or the result is not UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A 404 response, with the site's own `404.html` when it has one.
fn not_found(root: &Path, with_body: bool) -> Vec<u8> {
    let body = std::fs::read(root.join("404.html")).unwrap_or_else(|_| b"<h1>404 Not Found</h1>\n".to_vec());
    response("404 Not Found", "text/html; charset=utf-8", body, with_body)
}

fn response(status: &str, kind: &str, body: Vec<u8>, with_body: bool) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    if with_body {
        out.extend_from_slice(&body);
    }
    out
}

/// The `Content-Type` for a file's extension.
fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" | "mote" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use mote_packages::testing::Scratch;

    use super::*;

    fn site() -> Scratch {
        let scratch = Scratch::new();
        scratch.write("site/index.html", "<h1>home</h1>");
        scratch.write("site/basics/intro.html", "<h1>intro</h1>");
        scratch.write("site/basics/index.html", "<h1>basics</h1>");
        scratch.write("site/css/book.css", "body{}");
        scratch.write("site/404.html", "<h1>lost</h1>");
        scratch.write("secret.txt", "secret");
        scratch
    }

    fn get(root: &Path, target: &str) -> String {
        String::from_utf8(respond(format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes(), root)).unwrap()
    }

    #[test]
    fn docs_serve_files_directories_and_extensionless_pages() {
        let scratch = site();
        let root = scratch.path("site");
        assert!(get(&root, "/").starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/html"));
        assert!(get(&root, "/").ends_with("<h1>home</h1>"));
        assert!(get(&root, "/basics/").ends_with("<h1>basics</h1>"));
        assert!(get(&root, "/basics/intro").ends_with("<h1>intro</h1>"));
        assert!(get(&root, "/basics/intro.html?x=1#top").ends_with("<h1>intro</h1>"));
        assert!(get(&root, "/css/book.css").contains("Content-Type: text/css"));
    }

    #[test]
    fn docs_refuse_paths_outside_the_site() {
        let scratch = site();
        let root = scratch.path("site");
        for target in ["/../secret.txt", "/%2e%2e/secret.txt", "/basics/..%2f..%2fsecret.txt", "/..\\secret.txt", "/%zz"] {
            let reply = get(&root, target);
            assert!(reply.starts_with("HTTP/1.1 404"), "{target}: {reply}");
            assert!(reply.ends_with("<h1>lost</h1>"), "{target}");
        }
    }

    #[test]
    fn docs_head_has_no_body_and_other_methods_are_refused() {
        let scratch = site();
        let root = scratch.path("site");
        let head = String::from_utf8(respond(b"HEAD / HTTP/1.1\r\n\r\n", &root)).unwrap();
        assert!(head.starts_with("HTTP/1.1 200 OK") && head.contains("Content-Length: 13") && head.ends_with("\r\n\r\n"), "{head}");
        let post = String::from_utf8(respond(b"POST / HTTP/1.1\r\n\r\n", &root)).unwrap();
        assert!(post.starts_with("HTTP/1.1 405"), "{post}");
    }

    #[test]
    fn docs_site_dir_uses_dir_flag_or_home_docs() {
        let scratch = Scratch::new();
        let home = scratch.path("mote_home");
        let missing = site_dir(None, &scratch.dir, Some(&home)).unwrap_err();
        assert!(missing.contains("no documentation site in"), "{missing}");
        scratch.write("mote_home/docs/index.html", "<h1>docs</h1>");
        scratch.write("custom/index.html", "<h1>custom</h1>");
        if std::env::var_os("MOTE_DOCS").is_none() {
            assert_eq!(site_dir(None, &scratch.dir, Some(&home)).unwrap(), home.join("docs"));
        }
        assert_eq!(site_dir(Some("custom"), &scratch.dir, Some(&home)).unwrap(), scratch.path("custom"));
    }
}
