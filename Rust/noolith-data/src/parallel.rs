//! The converter's one way of spreading work over cores. The port of
//! `Converter/NoolithData/include/NoolithData/Parallel.h`.

use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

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
pub fn parallel_for<E, F>(count: usize, threads: usize, f: F) -> Result<(), E>
where
    E: Send,
    F: Fn(usize) -> Result<(), E> + Sync,
{
    if count == 0 {
        return Ok(());
    }
    let workers = thread_count(threads).min(count);
    let next = AtomicUsize::new(0);
    let error: Mutex<Option<E>> = Mutex::new(None);
    let worker = || {
        loop {
            let i = next.fetch_add(1, Ordering::SeqCst);
            if i >= count {
                break;
            }
            if let Err(failure) = f(i) {
                error
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_or_insert(failure);
                next.store(count, Ordering::SeqCst); // hand out no more work
                break;
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..workers {
            // Out of threads: the ones started and this one share the work.
            let _ = std::thread::Builder::new().spawn_scoped(scope, worker);
        }
        worker();
    });
    match error.into_inner().unwrap_or_else(PoisonError::into_inner) {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

/// Runs `f(i)` for i in `0..count` as [`parallel_for`] does, for work that
/// can't fail.
pub fn parallel_each<F>(count: usize, threads: usize, f: F)
where
    F: Fn(usize) + Sync,
{
    let done: Result<(), Infallible> = parallel_for(count, threads, |i| {
        f(i);
        Ok(())
    });
    let Ok(()) = done;
}

/// Returns `f(i)` for i in `0..count`, in order, made as [`parallel_for`]
/// runs its work.
pub fn parallel_map<T, F>(count: usize, threads: usize, f: F) -> Vec<T>
where
    T: Send + Sync,
    F: Fn(usize) -> T + Sync,
{
    let made: Vec<OnceLock<T>> = (0..count).map(|_| OnceLock::new()).collect();
    parallel_each(count, threads, |i| {
        let _ = made[i].set(f(i));
    });
    made.into_iter()
        .map(|slot| slot.into_inner().expect("every item is made"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_once_and_the_first_error() {
        let done: Vec<AtomicUsize> = (0..1000).map(|_| AtomicUsize::new(0)).collect();
        parallel_each(done.len(), 4, |i| {
            done[i].fetch_add(1, Ordering::SeqCst);
        });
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
        assert_eq!(
            parallel_map(100, 3, |i| i * 2),
            (0..100).map(|i| i * 2).collect::<Vec<_>>()
        );
        assert!(
            parallel_for(0, 0, |_| Err("never".to_string())).is_ok()
                && thread_count(0) >= 1
                && thread_count(3) == 3
        );
    }
}
