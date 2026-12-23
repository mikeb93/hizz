//! Threads that share the work of an analysis.

use std::sync::LazyLock;

use rayon::{ThreadPool, ThreadPoolBuilder};

/// More threads hardly make an analysis faster, but need more memory.
const MAX_THREADS: usize = 8;

/// Runs `work` on the threads of the analysis. Parallel iterators inside of it use them, too.
pub fn install<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    static POOL: LazyLock<Option<ThreadPool>> = LazyLock::new(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        ThreadPoolBuilder::new()
            .num_threads(cores.min(MAX_THREADS))
            .thread_name(|index| format!("analysis {index}"))
            .build()
            .ok()
    });
    match &*POOL {
        Some(pool) => pool.install(work),
        None => work(),
    }
}
