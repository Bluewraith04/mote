//! End-to-end tests for Phase 2 of Step 6: `@repr(C)` structs passed and returned by value.

use std::process::Command;

use mote::executable::link;
use mote::{run_main, Options, Pipeline, Target};
use mote_packages::testing::Scratch;
use mote_packages::{host_triple, library_file};

const RUST_LIB: &str = r#"
#[repr(C)] #[derive(Clone, Copy)] pub struct Vec2 { pub x: f32, pub y: f32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Color { pub r: u8, pub g: u8, pub b: u8, pub a: u8 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Pair { pub n: i64, pub w: f64 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Triple { pub a: i32, pub b: i32, pub c: i32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Big { pub a: i64, pub b: i64, pub c: i64 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Tiny { pub v: u8 }

#[unsafe(no_mangle)]
pub extern "C" fn add_vec2(a: Vec2, b: Vec2) -> Vec2 { Vec2 { x: a.x + b.x, y: a.y + b.y } }

#[unsafe(no_mangle)]
pub extern "C" fn invert(c: Color) -> Color { Color { r: 255 - c.r, g: 255 - c.g, b: 255 - c.b, a: c.a } }

#[unsafe(no_mangle)]
pub extern "C" fn scale_pair(p: Pair, k: i64) -> Pair { Pair { n: p.n * k, w: p.w + 0.5 } }

#[unsafe(no_mangle)]
pub extern "C" fn grow(r: Rect, d: f32) -> Rect { Rect { x: r.x - d, y: r.y - d, w: r.w + 2.0 * d, h: r.h + 2.0 * d } }

#[unsafe(no_mangle)]
pub extern "C" fn bump(t: Triple) -> Triple { Triple { a: t.a + 1, b: t.b + 2, c: t.c + 3 } }

#[unsafe(no_mangle)]
pub extern "C" fn big_scale(b: Big, k: i64, tail: i64) -> Big { Big { a: b.a * k, b: b.b * k, c: b.c * k + tail } }

#[unsafe(no_mangle)]
pub extern "C" fn tiny_next(t: Tiny) -> Tiny { Tiny { v: t.v + 1 } }

#[unsafe(no_mangle)]
pub extern "C" fn rect_area(r: Rect) -> f32 { r.w * r.h }
"#;

const MOTE_SRC: &str = r#"
@repr(C)
struct Vec2 {
    x: Float32
    y: Float32
}
@repr(C)
struct Color {
    r: UInt8
    g: UInt8
    b: UInt8
    a: UInt8
}
@repr(C)
struct Pair {
    n: Int
    w: Float
}
@repr(C)
struct Rect {
    x: Float32
    y: Float32
    w: Float32
    h: Float32
}
@repr(C)
struct Triple {
    a: Int32
    b: Int32
    c: Int32
}
@repr(C)
struct Big {
    a: Int
    b: Int
    c: Int
}
@repr(C)
struct Tiny {
    v: UInt8
}

extern "svdemo" {
    fn add_vec2(a: Vec2, b: Vec2) -> Vec2
    fn invert(c: Color) -> Color
    fn scale_pair(p: Pair, k: Int) -> Pair
    fn grow(r: Rect, d: Float32) -> Rect
    fn bump(t: Triple) -> Triple
    fn big_scale(b: Big, k: Int, tail: Int) -> Big
    fn tiny_next(t: Tiny) -> Tiny
    fn rect_area(r: Rect) -> Float32
}

fn main() {
    let v = add_vec2(Vec2 { x: 1.5, y: 2.0 }, Vec2 { x: 0.25, y: 4.0 })
    println("vec2=${v.x},${v.y}")
    let c = invert(Color { r: 10 as UInt8, g: 20 as UInt8, b: 30 as UInt8, a: 40 as UInt8 })
    println("color=${c.r},${c.g},${c.b},${c.a}")
    let p = scale_pair(Pair { n: 7, w: 1.25 }, 6)
    println("pair=${p.n},${p.w}")
    let r = grow(Rect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 }, 0.5)
    println("rect=${r.x},${r.y},${r.w},${r.h} area=${rect_area(r)}")
    let t = bump(Triple { a: 1 as Int32, b: 2 as Int32, c: 3 as Int32 })
    println("triple=${t.a},${t.b},${t.c}")
    let b = big_scale(Big { a: 1, b: 2, c: 3 }, 10, 5)
    println("big=${b.a},${b.b},${b.c}")
    let n = tiny_next(Tiny { v: 41 as UInt8 })
    println("tiny=${n.v}")
}
"#;

const EXPECTED: &str = "vec2=1.75,6.0\ncolor=245,235,225,40\npair=42,1.75\nrect=0.5,1.5,4.0,5.0 area=20.0\ntriple=2,4,6\nbig=10,20,35\ntiny=42\n";

fn compile_cdylib(scratch: &Scratch, dir: &std::path::Path) {
    let rs = scratch.dir.join("svdemo.rs");
    std::fs::write(&rs, RUST_LIB).expect("write svdemo.rs");
    let lib_dir = dir.join("lib").join(host_triple());
    std::fs::create_dir_all(&lib_dir).expect("create lib dir");
    let out = lib_dir.join(library_file("svdemo"));
    let status = Command::new("rustc").args(["--edition", "2024", "--crate-type", "cdylib", "-O"]).arg(&rs).arg("-o").arg(&out).status().expect("run rustc");
    assert!(status.success(), "rustc failed to build svdemo");
}

#[test]
fn repr_c_struct_passes_and_returns_by_value_in_jit_and_aot() {
    let scratch = Scratch::new();
    let dir = scratch.package("struct_by_value", "struct_by_value", &[], &[("main.mote", MOTE_SRC)]);
    compile_cdylib(&scratch, &dir);

    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let ran = run_main(&mut pipeline).expect("run jit");
    assert_eq!(ran.failure(), None);
    assert_eq!(ran.output, EXPECTED);

    let exe = scratch.dir.join(format!("struct_by_value_exe{}", std::env::consts::EXE_SUFFIX));
    link(&mut pipeline, &exe).expect("link aot");
    let out = Command::new(&exe).output().expect("run aot");
    assert!(out.status.success(), "aot failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), EXPECTED);
}

#[test]
fn repr_c_struct_by_value_is_refused_in_blocking_externs() {
    let scratch = Scratch::new();
    let src = r#"
@repr(C)
struct Vec2 {
    x: Float32
    y: Float32
}

extern "svdemo" {
    @blocking
    fn add_vec2(a: Vec2, b: Vec2) -> Vec2
}

fn main() {
    let v = add_vec2(Vec2 { x: 1.0, y: 2.0 }, Vec2 { x: 3.0, y: 4.0 })
    println("${v.x}")
}
"#;
    let dir = scratch.package("struct_by_value_blk", "struct_by_value_blk", &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);
    let error = Pipeline::build(&dir, Target::Run, &Options::default()).err().expect("a blocking extern with a struct by value is refused");
    assert!(format!("{error:?}").contains("@blocking"), "{error:?}");
}
