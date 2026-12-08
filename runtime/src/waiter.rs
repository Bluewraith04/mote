//! Unified wait/wake abstraction across scheduler vthreads and kernel-parked OS threads.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use mote_scheduler::TaskHandle;

use crate::state::Runtime;

static NEXT_WAITER_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_waiter_id() -> u64 {
    NEXT_WAITER_ID.fetch_add(1, Ordering::Relaxed)
}

struct ParkState {
    woken: bool,
    parked: bool,
}

/// Kernel-level park primitive for an OS thread blocked in the runtime.
pub(crate) struct ThreadPark {
    state: Mutex<ParkState>,
    cv: Condvar,
    runtime: Option<Weak<Runtime>>,
}

impl ThreadPark {
    pub(crate) fn new(runtime: Option<Weak<Runtime>>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(ParkState { woken: false, parked: false }),
            cv: Condvar::new(),
            runtime,
        })
    }

    pub(crate) fn begin_park(&self) -> bool {
        let mut state = self.state.lock().expect("the thread park");
        if state.woken {
            return false;
        }
        state.parked = true;
        true
    }

    pub(crate) fn wake(&self) {
        let was_parked = {
            let mut state = self.state.lock().expect("the thread park");
            state.woken = true;
            let was_parked = std::mem::replace(&mut state.parked, false);
            self.cv.notify_all();
            was_parked
        };
        if was_parked && let Some(rt) = self.runtime.as_ref().and_then(Weak::upgrade) {
            rt.os_mutator_enter();
        }
    }

    pub(crate) fn wait(&self) {
        let mut state = self.state.lock().expect("the thread park");
        while !state.woken {
            state = self.cv.wait(state).expect("the thread park");
        }
    }

    pub(crate) fn wait_timeout(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("the thread park");
        while !state.woken {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let (guard, result) = self.cv.wait_timeout(state, remaining).expect("the thread park");
            state = guard;
            if result.timed_out() && !state.woken {
                return false;
            }
        }
        true
    }
}

/// A blocked mutator waiting on a channel, lock, task, thread, or port.
#[derive(Clone)]
pub(crate) enum Waiter {
    Task { id: u64, task: TaskHandle },
    Thread { id: u64, park: Arc<ThreadPark> },
}

impl Waiter {
    pub(crate) fn wake(&self) {
        match self {
            Waiter::Task { task, .. } => task.unpark(),
            Waiter::Thread { park, .. } => park.wake(),
        }
    }

    pub(crate) fn wake_all(waiters: Vec<Waiter>) {
        for waiter in waiters {
            waiter.wake();
        }
    }

    pub(crate) fn matches_id(&self, target: u64) -> bool {
        match self {
            Waiter::Task { id, .. } | Waiter::Thread { id, .. } => *id == target,
        }
    }
}
