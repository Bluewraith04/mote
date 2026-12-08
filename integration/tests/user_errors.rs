//! End-to-end tests for user-defined errors: `trait Error`, `From`, `?`, `dyn Error`, `ContextError`, and `main` formatting.

use std::process::Command;

use mote::executable::link;
use mote::{run_main, Ended, Options, Pipeline, Target};
use mote_codegen::compile;
use mote_ir::EntryKind;
use mote_packages::testing::Scratch;

fn run_jit(source: &str) -> (Option<String>, String) {
    let scratch = Scratch::new();
    let dir = scratch.package("app", "app", &[], &[("main.mote", source)]);
    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let compiled = compile(&pipeline.module, &mut pipeline.program, &pipeline.interner, EntryKind::Main)
        .unwrap_or_else(|e| panic!("{e}"));
    let ran = compiled.run();
    assert!(ran.fault.is_none(), "fault: {:?}", ran.fault);
    (ran.err, ran.output)
}

#[test]
fn user_errors_dyn_error_dispatch_and_source() {
    let source = r#"
enum ParseErr {
    Empty
    BadChar(String)

    pub fn to_string(self) -> String {
        return match self {
            Empty => "empty input"
            BadChar(ch) => "bad char: ${ch}"
        }
    }
}

class IoFail {
    code: Int
    cause: dyn Error
}
extend IoFail {
    pub fn to_string(self) -> String { return "io(${self.code})" }
    pub fn source(self) -> (dyn Error)? { return self.cause }
}

fn step_parse() -> Result<Int, ParseErr> {
    return Err(ParseErr.BadChar("!"))
}

fn step_io() -> Result<Int, dyn Error> {
    let v = step_parse()?
    return Ok(v)
}

fn wrap_io() -> Result<Int, dyn Error> {
    return match step_io() {
        Ok(v) => Ok(v)
        Err(e) => Err(IoFail { code: 5, cause: e })
    }
}

fn main() {
    match wrap_io() {
        Ok(_) => println("ok")
        Err(e) => {
            println(e.to_string())
            if let Some(src) = e.source() {
                println(src.to_string())
                println("${src.source() == null}")
            }
        }
    }
}
"#;
    let (err, out) = run_jit(source);
    assert!(err.is_none(), "err: {err:?}");
    assert_eq!(out, "io(5)\nbad char: !\ntrue\n");
}

#[test]
fn user_errors_propagate_with_from() {
    let source = r#"
struct LexErr { line: Int }
extend LexErr {
    pub fn to_string(self) -> String { return "lex:${self.line}" }
}

struct TypeErr { msg: String }
extend TypeErr {
    pub fn to_string(self) -> String { return "type:${self.msg}" }
}

enum AppErr {
    Lex(Int)
    Type(String)

    pub fn from(e: LexErr) -> AppErr { return AppErr.Lex(e.line) }
    pub fn from(e: TypeErr) -> AppErr { return AppErr.Type(e.msg) }
    pub fn to_string(self) -> String {
        return match self {
            Lex(line) => "app-lex:${line}"
            Type(msg) => "app-type:${msg}"
        }
    }
}

fn lex(fail: Bool) -> Result<Int, LexErr> {
    if fail { return Err(LexErr { line: 12 }) }
    return Ok(1)
}

fn check_ty(fail: Bool) -> Result<Int, TypeErr> {
    if fail { return Err(TypeErr { msg: "mismatch" }) }
    return Ok(2)
}

fn compile_it(a: Bool, b: Bool) -> Result<Int, AppErr> {
    let x = lex(a)?
    let y = check_ty(b)?
    return Ok(x + y)
}

fn main() {
    match compile_it(true, false) {
        Ok(v) => println("ok:${v}")
        Err(e) => println(e.to_string())
    }
    match compile_it(false, true) {
        Ok(v) => println("ok:${v}")
        Err(e) => println(e.to_string())
    }
    match compile_it(false, false) {
        Ok(v) => println("ok:${v}")
        Err(e) => println(e.to_string())
    }
}
"#;
    let (err, out) = run_jit(source);
    assert!(err.is_none(), "err: {err:?}");
    assert_eq!(out, "app-lex:12\napp-type:mismatch\nok:3\n");
}

#[test]
fn user_errors_is_downcast() {
    let source = r#"
struct NotFound { path: String }
extend NotFound {
    pub fn to_string(self) -> String { return "not found: ${self.path}" }
}

fn open_it(ok: Bool) -> Result<Int, dyn Error> {
    if ok { return Ok(1) }
    return Err(NotFound { path: "/etc/nope" })
}

fn main() {
    match open_it(false) {
        Ok(_) => println("ok")
        Err(e) => {
            if e is NotFound {
                println("missing:${e.path}")
            } else {
                println("other:${e.to_string()}")
            }
        }
    }
}
"#;
    let (err, out) = run_jit(source);
    assert!(err.is_none(), "err: {err:?}");
    assert_eq!(out, "missing:/etc/nope\n");
}

#[test]
fn user_errors_context_chain() {
    let source = r#"
import with_context from std.error

fn low() -> Result<Int, StdError> {
    return Err(StdError.new(ErrorKind.NotFound, "no such file"))
}

fn mid() -> Result<Int, dyn Error> {
    return with_context(low(), "reading config")
}

fn top() -> Result<Int, dyn Error> {
    return match mid() {
        Ok(v) => Ok(v)
        Err(e) => Err(ContextError.new("starting server", e))
    }
}

fn main() {
    match top() {
        Ok(_) => println("ok")
        Err(e) => {
            println(e.to_string())
            var cur: (dyn Error)? = e
            while let Some(node) = cur {
                println("node:${node.to_string()}")
                cur = node.source()
            }
        }
    }
}
"#;
    let (err, out) = run_jit(source);
    assert!(err.is_none(), "err: {err:?}");
    assert_eq!(
        out,
        "starting server: reading config: no such file\nnode:starting server: reading config: no such file\nnode:reading config: no such file\nnode:no such file\n"
    );
}

#[test]
fn user_errors_main_result_formatting_jit_and_aot() {
    let dyn_source = r#"
struct ConfigErr { key: String }
extend ConfigErr {
    pub fn to_string(self) -> String { return "bad config key: ${self.key}" }
}

fn load() -> Result<Null, ConfigErr> {
    return Err(ConfigErr { key: "port" })
}

fn main() -> Result<Null, dyn Error> {
    load()?
    return Ok(null)
}
"#;
    let scratch1 = Scratch::new();
    let dir1 = scratch1.package("app", "app", &[], &[("main.mote", dyn_source)]);
    let mut p1 = Pipeline::build(&dir1, Target::Run, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let r1 = run_main(&mut p1).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r1.ended, Ended::Err("bad config key: port".to_string()));

    let concrete_source = r#"
struct CustomErr { code: Int }
extend CustomErr {
    pub fn to_string(self) -> String { return "custom error #${self.code}" }
}

fn main() -> Result<Null, CustomErr> {
    return Err(CustomErr { code: 42 })
}
"#;
    let scratch2 = Scratch::new();
    let dir2 = scratch2.package("app", "app", &[], &[("main.mote", concrete_source)]);
    let mut p2 = Pipeline::build(&dir2, Target::Run, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let r2 = run_main(&mut p2).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r2.ended, Ended::Err("custom error #42".to_string()));

    let scratch = Scratch::new();
    let dir = scratch.package("app", "app", &[], &[("main.mote", dyn_source)]);
    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let exe = scratch.dir.join("err-aot-exe");
    link(&mut pipeline, &exe).unwrap_or_else(|e| panic!("{e}"));
    let ran = Command::new(&exe).output().expect("run aot executable");
    assert!(!ran.status.success());
    assert!(String::from_utf8_lossy(&ran.stderr).contains("bad config key: port"), "stderr: {}", String::from_utf8_lossy(&ran.stderr));
}
