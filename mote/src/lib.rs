//! Runs the compile pipeline from source to running program.

pub mod cli;
pub mod executable;
mod deps;
mod docs;
mod init;
mod lsp;
mod pipeline;
mod run;

pub use cli::{execute, execute_at, execute_live, Outcome};
pub use pipeline::{toolchain, Failure, Options, Pipeline, Target};
pub use run::{run_main, run_main_with, run_tests, run_tests_with, Ended, Finished, MainRun, Settings, TestLine, TestRun, Verdict};
