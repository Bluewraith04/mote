//! Shared package-build and parallel execution helpers for integration tests.

use mote::{Options, Pipeline, Target};
use mote_packages::testing::Scratch;

/// The package `docs` with the source as its `src/main.mote`, built for the target.
pub fn build(source: &str, target: Target) -> Result<Pipeline, Vec<String>> {
    build_with(source, target, false)
}

/// Like `build`, with the optimizer on or off.
pub fn build_with(source: &str, target: Target, optimize: bool) -> Result<Pipeline, Vec<String>> {
    let scratch = Scratch::new();
    let dir = scratch.package("docs", "docs", &[], &[("main.mote", source)]);
    Pipeline::build(&dir, target, &Options { optimize, ..Options::default() }).map_err(|failure| failure.messages.iter().map(|message| headline(message)).collect())
}

/// The first line of a printed message, without the `error: ` before it.
fn headline(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default();
    line.strip_prefix("error: ").unwrap_or(line).to_string()
}

/// `work` on each item, spread over the cores, in the order of the items.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(2, |count| count.get());
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let work = &work;
        let handles: Vec<_> = (0..threads).map(|lane| scope.spawn(move || (lane..items.len()).step_by(threads).map(|at| (at, work(at, &items[at]))).collect::<Vec<_>>())).collect();
        handles.into_iter().flat_map(|handle| handle.join().expect("a worker finished")).collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}
