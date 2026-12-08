//! End-to-end JIT, GC torture, and AOT tests for `dyn Trait`.

use std::process::Command;

use mote::executable::link;
use mote::{Options, Pipeline, Target};
use mote_codegen::compile;
use mote_ir::EntryKind;
use mote_packages::testing::Scratch;
use mote_runtime::HeapConfig;

fn run_jit(source: &str, heap: HeapConfig) -> String {
    let scratch = Scratch::new();
    let dir = scratch.package("app", "app", &[], &[("main.mote", source)]);
    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let compiled = compile(&pipeline.module, &mut pipeline.program, &pipeline.interner, EntryKind::Main)
        .unwrap_or_else(|e| panic!("{e}"))
        .with_heap(heap);
    let ran = compiled.run();
    assert!(ran.fault.is_none(), "fault: {:?}", ran.fault);
    assert!(ran.err.is_none(), "err: {:?}", ran.err);
    ran.output
}

#[test]
fn dyn_trait_heterogeneous_list_dispatch() {
    let source = r#"
trait Describable {
    fn describe(self) -> String
}

struct Small { x: Int }
extend Small {
    pub fn describe(self) -> String { return "small:${self.x}" }
}

struct Big {
    a: Int
    b: Int
    c: Int
}
extend Big {
    pub fn describe(self) -> String { return "big:${self.a + self.b + self.c}" }
}

class Holder { label: String }
extend Holder {
    pub fn describe(self) -> String { return "class:${self.label}" }
}

extend Int {
    pub fn describe(self) -> String { return "int:${self}" }
}

extend String {
    pub fn describe(self) -> String { return "str:${self}" }
}

fn main() {
    let items: List<dyn Describable> = [
        42,
        Small { x: 7 },
        Big { a: 1, b: 2, c: 3 },
        Holder { label: "ok" },
        "hi",
    ]
    for item in items {
        println(item.describe())
    }
}
"#;
    let out = run_jit(source, HeapConfig::default());
    assert_eq!(out, "int:42\nsmall:7\nbig:6\nclass:ok\nstr:hi\n");
}

#[test]
fn dyn_trait_var_self_mutation_struct_and_class() {
    let source = r#"
trait Counter {
    fn inc(var self, by: Int) -> Int
    fn get(self) -> Int
}

struct ValCounter { var n: Int }
extend ValCounter {
    pub fn inc(var self, by: Int) -> Int {
        self.n += by
        return self.n
    }
    pub fn get(self) -> Int { return self.n }
}

class RefCounter { var n: Int }
extend RefCounter {
    pub fn inc(var self, by: Int) -> Int {
        self.n += by
        return self.n
    }
    pub fn get(self) -> Int { return self.n }
}

fn bump_twice(var c: dyn Counter) {
    println("${c.inc(3)}")
    println("${c.inc(4)}")
    println("${c.get()}")
}

fn main() {
    var v: dyn Counter = ValCounter { n: 10 }
    var r: dyn Counter = RefCounter { n: 100 }
    bump_twice(v)
    bump_twice(r)
}
"#;
    let out = run_jit(source, HeapConfig::default());
    assert_eq!(out, "13\n17\n17\n103\n107\n107\n");
}

#[test]
fn dyn_trait_is_downcast() {
    let source = r#"
trait Tag {
    fn tag(self) -> String
}

struct Alpha { v: Int }
extend Alpha {
    pub fn tag(self) -> String { return "alpha" }
}

struct Beta {
    x: Int
    y: Int
}
extend Beta {
    pub fn tag(self) -> String { return "beta" }
}

fn inspect(t: dyn Tag) {
    if t is Alpha {
        println("A:${t.v}")
    } else if t is Beta {
        println("B:${t.x + t.y}")
    } else {
        println("other:${t.tag()}")
    }
}

fn main() {
    inspect(Alpha { v: 9 })
    inspect(Beta { x: 4, y: 5 })
}
"#;
    let out = run_jit(source, HeapConfig::default());
    assert_eq!(out, "A:9\nB:9\n");
}

#[test]
fn dyn_trait_send_across_channel() {
    let source = r#"
import Channel from std.sync

trait Job {
    fn run(self) -> String
}

struct Msg { text: String }
extend Msg {
    pub fn run(self) -> String { return "job:${self.text}" }
}

fn main() {
    let (tx, rx) = Channel<dyn (Job + Send)>(4)
    let task = spawn {
        let j = rx.recv()!
        println(j.run())
    }
    tx.send(Msg { text: "done" })
    task.await()
}
"#;
    let out = run_jit(source, HeapConfig::default());
    assert_eq!(out, "job:done\n");
}

#[test]
fn dyn_trait_gc_torture() {
    let source = r#"
trait Item {
    fn label(var self) -> String
}

struct Boxed {
    name: String
    var count: Int
}
extend Boxed {
    pub fn label(var self) -> String {
        self.count += 1
        return "${self.name}:${self.count}"
    }
}

class Obj {
    name: String
    var count: Int
}
extend Obj {
    pub fn label(var self) -> String {
        self.count += 1
        return "${self.name}:${self.count}"
    }
}

fn main() {
    var list: List<dyn Item> = []
    for i in 0..30 {
        if i % 2 == 0 {
            list.push(Boxed { name: "b", count: i })
        } else {
            list.push(Obj { name: "o", count: i })
        }
    }
    var last = ""
    for i in 0..list.len() {
        last = list[i].label()
    }
    println(last)
}
"#;
    let heap = HeapConfig { torture: true, verify: true, ..HeapConfig::default() };
    let out = run_jit(source, heap);
    assert_eq!(out, "o:30\n");
}

#[test]
fn dyn_trait_aot_executable() {
    let source = r#"
trait Greeter {
    fn greet(self, who: String) -> String
}

struct Formal { title: String }
extend Formal {
    pub fn greet(self, who: String) -> String { return "${self.title} ${who}" }
}

fn main() {
    let g: dyn Greeter = Formal { title: "Dr." }
    println(g.greet("Mote"))
}
"#;
    let scratch = Scratch::new();
    let dir = scratch.package("app", "app", &[], &[("main.mote", source)]);
    let mut pipeline = Pipeline::build(&dir, Target::Run, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let exe = scratch.dir.join("dyn-aot-exe");
    link(&mut pipeline, &exe).unwrap_or_else(|e| panic!("{e}"));
    let ran = Command::new(&exe).output().expect("run aot executable");
    assert!(ran.status.success(), "stderr: {}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Dr. Mote\n");
}
