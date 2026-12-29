//! Keeps the pages answering while the mod library is in use for long.
//!
//! The host closes a service that takes too long to answer, and a large mod keeps the library locked
//! for minutes. Work like that starts between two requests, and a request that finds it running
//! gives up its turn instead of waiting for the lock.
use std::{
    future::Future,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, MutexGuard};

static TURN: Mutex<()> = Mutex::const_new(());
static RUNNING: AtomicUsize = AtomicUsize::new(0);

struct Running;
impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Runs work that may keep the library locked for long.
pub(crate) async fn long<T>(work: impl Future<Output = T>) -> T {
    let turn = TURN.lock().await;
    RUNNING.fetch_add(1, Ordering::SeqCst);
    let _running = Running;
    drop(turn);
    work.await
}

/// The turn of a request, held until it is answered. `None` when long work goes on after `patience`.
pub(crate) fn turn(patience: Duration) -> Option<MutexGuard<'static, ()>> {
    let end = Instant::now() + patience;
    loop {
        let turn = TURN.blocking_lock();
        if RUNNING.load(Ordering::SeqCst) == 0 {
            return Some(turn);
        }
        drop(turn);
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
