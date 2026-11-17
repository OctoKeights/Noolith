//! The converter's one way of spreading work over cores. The port of
//! `Converter/NoolithData/include/NoolithData/Parallel.h`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Returns the threads to use for `requested` (0 for one per core), never fewer
/// than 1.
pub fn thread_count(requested: usize) -> usize {
    let count = if requested != 0 {
        requested
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    };
    count.max(1)
}

/// Runs `f(i)` for i in `0..count` on up to `threads` threads (0 for one per
/// core), the calling thread among them. The first error `f` gives stops the
/// remaining work, and is returned here once every thread has finished.
pub fn parallel_for<F>(count: usize, threads: usize, f: F) -> Result<(), String>
where
    F: Fn(usize) -> Result<(), String> + Sync,
{
    if count == 0 {
        return Ok(());
    }
    let workers = thread_count(threads).min(count);
    let next = AtomicUsize::new(0);
    let error: Mutex<Option<String>> = Mutex::new(None);
    let worker = || loop {
        let i = next.fetch_add(1, Ordering::SeqCst);
        if i >= count {
            break;
        }
        if let Err(failure) = f(i) {
            error
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get_or_insert(failure);
            next.store(count, Ordering::SeqCst); // hand out no more work
            break;
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..workers {
            // Out of threads: the ones started and this one share the work.
            let _ = std::thread::Builder::new().spawn_scoped(scope, worker);
        }
        worker();
    });
    match error
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
    {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_once_and_the_first_error() {
        let done: Vec<AtomicUsize> = (0..1000).map(|_| AtomicUsize::new(0)).collect();
        parallel_for(done.len(), 4, |i| {
            done[i].fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .unwrap();
        assert!(done.iter().all(|count| count.load(Ordering::SeqCst) == 1));

        // A worker's failure reaches the caller.
        let ran = AtomicUsize::new(0);
        let result = parallel_for(1000, 4, |i| {
            ran.fetch_add(1, Ordering::SeqCst);
            if i == 10 {
                Err("worker failure".to_string())
            } else {
                Ok(())
            }
        });
        assert!(result == Err("worker failure".to_string()) && ran.load(Ordering::SeqCst) > 0);
        assert!(
            parallel_for(0, 0, |_| Err("never".to_string())).is_ok()
                && thread_count(0) >= 1
                && thread_count(3) == 3
        );
    }
}
