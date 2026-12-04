//! The process around a command: the runtime it runs on and its timing.

use std::{future::Future, process::ExitCode};

/// Run `command` on a two-worker runtime and report its timing once the
/// runtime is gone.
///
/// Dropping the runtime waits for blocking tasks still running, so the
/// drop is inside the total and has a span of its own; reporting before
/// it would leave the process running past its own report.
pub(crate) fn run(command: impl Future<Output = ExitCode>) -> ExitCode {
    smix_timing::start();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("failed building the tokio runtime");
    let code = runtime.block_on(command);
    {
        let _s = smix_timing::span("runtime shutdown");
        drop(runtime);
    }
    smix_timing::report();
    code
}
