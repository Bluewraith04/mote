//! End-to-end tests for Step 6: `@repr(C)` structs across the C ABI.

use std::process::Command;

use mote::executable::link;
use mote::{run_main, Options, Pipeline, Target};
use mote_packages::testing::Scratch;
use mote_packages::{host_triple, library_file};

const RUST_LIB: &str = r#"
#[repr(C)]
pub struct Packet {
    pub tag: u8,
    pub count: i32,
    pub weight: f64,
    pub flags: [u8; 4],
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mutate_packet(p: *mut Packet) -> f64 {
    let pkt = unsafe { &mut *p };
    let old = (pkt.tag as f64) + (pkt.count as f64) + pkt.weight + (pkt.flags[2] as f64);
    pkt.tag = 42;
    pkt.count += 100;
    pkt.weight *= 2.0;
    pkt.flags[1] = 99;
    old
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn read_packet_ptr(p: *const Packet, opt: *const Packet) -> i32 {
    let a = unsafe { (*p).count };
    let b = if opt.is_null() { 0 } else { unsafe { (*opt).count } };
    a + b
}

#[unsafe(no_mangle)]
pub extern "C" fn apply_cb(a: i32, b: i32, cb: extern "C" fn(i32, i32) -> i32) -> i32 {
    cb(a, b)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sort_i32(ptr: *mut i32, len: i64, cmp: extern "C" fn(*const i32, *const i32) -> i32) {
    let slice = unsafe { std::slice::from_raw_parts_mut(ptr, len as usize) };
    for i in 0..slice.len() {
        for j in (i + 1)..slice.len() {
            if cmp(&slice[i], &slice[j]) > 0 {
                slice.swap(i, j);
            }
        }
    }
}

#[repr(C)]
pub struct Inner {
    pub a: i32,
    pub w: f64,
}

#[repr(C)]
pub struct Outer {
    pub id: u8,
    pub inner: Inner,
    pub tail: [i16; 2],
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bump_outer(p: *mut Outer) -> f64 {
    let o = unsafe { &mut *p };
    let old = o.id as f64 + o.inner.a as f64 + o.inner.w + o.tail[1] as f64;
    o.id += 1;
    o.inner.a += 10;
    o.inner.w *= 3.0;
    o.tail[1] = -7;
    old
}

#[unsafe(no_mangle)]
pub extern "C" fn apply_cb_foreign(a: i32, b: i32, cb: extern "C" fn(i32, i32) -> i32) -> i32 {
    std::thread::spawn(move || cb(a, b)).join().unwrap()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn visit_packet(p: *mut Packet, cb: extern "C" fn(*mut Packet) -> i32) -> i32 {
    cb(p)
}
"#;

const MOTE_SRC: &str = r#"
import std.mem.Buffer

@repr(C)
struct Packet {
    tag: UInt8
    count: Int32
    weight: Float
    flags: [UInt8; 4]
}

extern "cdemo" {
    fn mutate_packet(var p: Packet) -> Float
    @blocking
    fn mutate_packet_blocking(var p: Packet) -> Float
    fn read_packet_ptr(p: Pointer<Packet>, opt: Pointer<Packet>?) -> Int32
}

fn main() {
    var p = Packet { tag: 7 as UInt8, count: 15 as Int32, weight: 2.5, flags: [1 as UInt8, 2 as UInt8, 3 as UInt8, 4 as UInt8] }
    let old = mutate_packet(p)
    println("old=${old} tag=${p.tag} count=${p.count} weight=${p.weight} f1=${p.flags[1]}")

    with buf = Buffer<Packet>.uninit(1) {
        let ptr = buf.as_ptr()
        ptr.store(p, 0)
        let s1 = read_packet_ptr(ptr, null)
        let s2 = read_packet_ptr(ptr, ptr)
        println("ptr=${s1},${s2}")
    }
}
"#;

fn compile_cdylib(scratch: &Scratch, dir: &std::path::Path) {
    let rs = scratch.dir.join("cdemo.rs");
    std::fs::write(&rs, RUST_LIB).expect("write cdemo.rs");
    let lib_dir = dir.join("lib").join(host_triple());
    std::fs::create_dir_all(&lib_dir).expect("create lib dir");
    let out = lib_dir.join(library_file("cdemo"));
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("cdylib")
        .arg("-O")
        .arg(&rs)
        .arg("-o")
        .arg(&out)
        .status()
        .expect("run rustc");
    assert!(status.success(), "rustc failed to build cdemo");
}

#[test]
fn repr_c_struct_passes_by_var_ref_and_pointer_in_jit_and_aot() {
    let scratch = Scratch::new();
    let mote_src = MOTE_SRC.replace("fn mutate_packet_blocking(var p: Packet) -> Float\n", "");
    let dir = scratch.package("direct_ffi", "direct_ffi", &[], &[("main.mote", mote_src.as_str())]);
    compile_cdylib(&scratch, &dir);

    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let ran = run_main(&mut pipeline).expect("run jit");
    assert_eq!(ran.failure(), None);
    assert_eq!(ran.output, "old=27.5 tag=42 count=115 weight=5.0 f1=99\nptr=115,230\n");

    let exe = scratch.dir.join(format!("direct_ffi_exe{}", std::env::consts::EXE_SUFFIX));
    link(&mut pipeline, &exe).expect("link aot");
    let out = Command::new(&exe).output().expect("run aot");
    assert!(out.status.success(), "aot failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "old=27.5 tag=42 count=115 weight=5.0 f1=99\nptr=115,230\n");
}

#[test]
fn repr_c_struct_works_with_blocking_extern() {
    let scratch = Scratch::new();
    let src = r#"
@repr(C)
struct Packet {
    tag: UInt8
    count: Int32
    weight: Float
    flags: [UInt8; 4]
}

extern "cdemo" {
    @blocking
    fn mutate_packet(var p: Packet) -> Float
}

fn main() {
    var p = Packet { tag: 3 as UInt8, count: 10 as Int32, weight: 1.5, flags: [0 as UInt8, 0 as UInt8, 2 as UInt8, 0 as UInt8] }
    let old = mutate_packet(p)
    println("old=${old} tag=${p.tag} count=${p.count} weight=${p.weight} f1=${p.flags[1]}")
}
"#;
    let dir = scratch.package("direct_ffi_blk", "direct_ffi_blk", &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);

    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let ran = run_main(&mut pipeline).expect("run jit");
    assert_eq!(ran.failure(), None);
    assert_eq!(ran.output, "old=16.5 tag=42 count=110 weight=3.0 f1=99\n");
}

#[test]
fn extern_c_fn_callbacks_work_in_jit_and_aot() {
    let scratch = Scratch::new();
    let src = r#"
import std.mem.Buffer

@repr(C)
struct Packet {
    var tag: UInt8
    var count: Int32
    weight: Float
    flags: [UInt8; 4]
}

extern "cdemo" {
    fn apply_cb(a: Int32, b: Int32, cb: extern "C" fn(Int32, Int32) -> Int32) -> Int32
    fn sort_i32(ptr: Pointer<Int32>, len: Int, cmp: extern "C" fn(Pointer<Int32>, Pointer<Int32>) -> Int32)
    fn visit_packet(var p: Packet, cb: extern "C" fn(var Packet) -> Int32) -> Int32
}

fn sub_cb(a: Int32, b: Int32) -> Int32 {
    return a - b
}

fn main() {
    let r1 = apply_cb(3i32, 4i32, |x, y| x * 10i32 + y)
    let r2 = apply_cb(10i32, 3i32, sub_cb)
    let direct: extern "C" fn(Int32, Int32) -> Int32 = |x, y| x + y
    let r3 = direct(5i32, 6i32)

    with buf = Buffer<Int32>.uninit(4) {
        let ptr = buf.as_ptr()
        ptr.store(4i32, 0)
        ptr.store(1i32, 1)
        ptr.store(3i32, 2)
        ptr.store(2i32, 3)
        sort_i32(ptr, 4, |a, b| a.load(0) - b.load(0))
        println("${r1},${r2},${r3};${ptr.load(0)},${ptr.load(1)},${ptr.load(2)},${ptr.load(3)}")
    }

    var p = Packet { tag: 1 as UInt8, count: 20i32, weight: 1.0, flags: [0 as UInt8, 0 as UInt8, 0 as UInt8, 0 as UInt8] }
    let v = visit_packet(p, |var pkt| {
        pkt.count = pkt.count + 5i32
        pkt.tag = 9 as UInt8
        return pkt.count
    })
    println("v=${v} tag=${p.tag} count=${p.count}")
}
"#;
    let dir = scratch.package("direct_ffi_cb", "direct_ffi_cb", &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);

    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let ran = run_main(&mut pipeline).expect("run jit");
    assert_eq!(ran.failure(), None);
    assert_eq!(ran.output, "34,7,11;1,2,3,4\nv=25 tag=9 count=25\n");

    let exe = scratch.dir.join(format!("direct_ffi_cb_exe{}", std::env::consts::EXE_SUFFIX));
    link(&mut pipeline, &exe).expect("link aot");
    let out = Command::new(&exe).output().expect("run aot");
    assert!(out.status.success(), "aot failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "34,7,11;1,2,3,4\nv=25 tag=9 count=25\n");
}

#[test]
fn fault_inside_extern_c_fn_callback_stops_the_program_in_aot() {
    let scratch = Scratch::new();
    let src = r#"
extern "cdemo" {
    fn apply_cb(a: Int32, b: Int32, cb: extern "C" fn(Int32, Int32) -> Int32) -> Int32
}

fn main() {
    println("before")
    let r = apply_cb(5i32, 0i32, |x, y| [1i32, 2i32][(x + y) as Int])
    println("after ${r}")
}
"#;
    let dir = scratch.package("direct_ffi_fault", "direct_ffi_fault", &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);

    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let exe = scratch.dir.join(format!("direct_ffi_fault_exe{}", std::env::consts::EXE_SUFFIX));
    link(&mut pipeline, &exe).expect("link aot");
    let out = Command::new(&exe).output().expect("run aot");
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("out of range"), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Builds the package, runs it in the JIT and as an AOT executable, and returns both outputs.
fn run_both(name: &str, src: &str) -> (String, std::process::Output) {
    let scratch = Scratch::new();
    let dir = scratch.package(name, name, &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);
    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let ran = run_main(&mut pipeline).expect("run jit");
    assert_eq!(ran.failure(), None);
    let exe = scratch.dir.join(format!("{name}_exe{}", std::env::consts::EXE_SUFFIX));
    link(&mut pipeline, &exe).expect("link aot");
    (ran.output, Command::new(&exe).output().expect("run aot"))
}

#[test]
fn nested_repr_c_structs_cross_by_var_ref_in_jit_and_aot() {
    let src = r#"
@repr(C)
struct Inner {
    a: Int32
    w: Float
}

@repr(C)
struct Outer {
    id: UInt8
    inner: Inner
    tail: [Int16; 2]
}

extern "cdemo" {
    fn bump_outer(var p: Outer) -> Float
}

fn main() {
    var o = Outer { id: 2 as UInt8, inner: Inner { a: 5i32, w: 1.5 }, tail: [1 as Int16, 3 as Int16] }
    let old = bump_outer(o)
    println("old=${old} id=${o.id} a=${o.inner.a} w=${o.inner.w} t=${o.tail[0]},${o.tail[1]}")
}
"#;
    let expected = "old=11.5 id=3 a=15 w=4.5 t=1,-7\n";
    let (jit, aot) = run_both("direct_ffi_nested", src);
    assert_eq!(jit, expected);
    assert!(aot.status.success(), "aot failed: {}", String::from_utf8_lossy(&aot.stderr));
    assert_eq!(String::from_utf8_lossy(&aot.stdout), expected);
}

#[test]
fn extern_c_fn_callbacks_work_from_a_std_thread() {
    let src = r#"
import std.thread.{ start }

extern "cdemo" {
    fn apply_cb(a: Int32, b: Int32, cb: extern "C" fn(Int32, Int32) -> Int32) -> Int32
}

fn main() {
    let t = start(|| apply_cb(3i32, 4i32, |x, y| x * 10i32 + y))
    let r = t.join()
    println("thread=${r.unwrap()} main=${apply_cb(1i32, 2i32, |x, y| x + y)}")
}
"#;
    let expected = "thread=34 main=3\n";
    let (jit, aot) = run_both("direct_ffi_thread", src);
    assert_eq!(jit, expected);
    assert!(aot.status.success(), "aot failed: {}", String::from_utf8_lossy(&aot.stderr));
    assert_eq!(String::from_utf8_lossy(&aot.stdout), expected);
}

#[test]
fn extern_c_fn_callbacks_are_refused_in_a_blocking_extern() {
    let src = r#"
extern "cdemo" {
    @blocking
    fn apply_cb(a: Int32, b: Int32, cb: extern "C" fn(Int32, Int32) -> Int32) -> Int32
}

fn main() {
    println("blocking=${apply_cb(6i32, 7i32, |x, y| x * y)}")
}
"#;
    let scratch = Scratch::new();
    let dir = scratch.package("direct_ffi_blocking_cb", "direct_ffi_blocking_cb", &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);
    let error = Pipeline::build(&dir, Target::Run, &Options::default()).err().expect("a callback in a blocking extern is refused");
    assert!(format!("{error:?}").contains("cannot cross a `@blocking` extern"), "{error:?}");
}

#[test]
fn extern_c_fn_callback_from_a_foreign_thread_aborts_in_aot() {
    let src = r#"
extern "cdemo" {
    fn apply_cb_foreign(a: Int32, b: Int32, cb: extern "C" fn(Int32, Int32) -> Int32) -> Int32
}

fn main() {
    println("before")
    let r = apply_cb_foreign(1i32, 2i32, |x, y| x + y)
    println("after ${r}")
}
"#;
    let scratch = Scratch::new();
    let dir = scratch.package("direct_ffi_foreign", "direct_ffi_foreign", &[], &[("main.mote", src)]);
    compile_cdylib(&scratch, &dir);
    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
    let exe = scratch.dir.join(format!("direct_ffi_foreign_exe{}", std::env::consts::EXE_SUFFIX));
    link(&mut pipeline, &exe).expect("link aot");
    let out = Command::new(&exe).output().expect("run aot");
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "before\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("non-Mote thread"), "{}", String::from_utf8_lossy(&out.stderr));
}

/// The test binary runs itself on the same test with this variable set, so a program that exits the process runs in a child.
const CHILD: &str = "MOTE_DIRECT_FFI_CHILD";

#[test]
fn fault_inside_extern_c_fn_callback_stops_the_program_in_the_jit() {
    if std::env::var_os(CHILD).is_some() {
        let src = r#"
extern "cdemo" {
    fn apply_cb(a: Int32, b: Int32, cb: extern "C" fn(Int32, Int32) -> Int32) -> Int32
}

fn main() {
    println("before")
    let r = apply_cb(5i32, 0i32, |x, y| [1i32, 2i32][(x + y) as Int])
    println("after ${r}")
}
"#;
        let scratch = Scratch::new();
        let dir = scratch.package("direct_ffi_jit_fault", "direct_ffi_jit_fault", &[], &[("main.mote", src)]);
        compile_cdylib(&scratch, &dir);
        let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).expect("build pipeline");
        let ran = run_main(&mut pipeline).expect("run jit");
        print!("{}", ran.output);
        if let Some(failure) = ran.failure() {
            eprintln!("{failure:?}");
            std::process::exit(1);
        }
        return;
    }
    let exe = std::env::current_exe().expect("test binary");
    let out = Command::new(exe).args(["--exact", "fault_inside_extern_c_fn_callback_stops_the_program_in_the_jit", "--nocapture"]).env(CHILD, "1").output().expect("run child");
    assert!(!out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("before") && !stdout.contains("after"), "{stdout}");
    assert!(stderr.contains("out of range"), "{stderr}");
}
