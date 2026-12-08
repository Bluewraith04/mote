//! Explicit OS threads (`std.thread`): guarded stacks, fault propagation, and unified joining.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use mote_abi::{TaskContext, TypeId, TASK_DONE, TASK_FAULTED, TASK_PENDING};
use mote_heap::Object;

use crate::channels::Failure;
use crate::collect::Top;
use crate::report::FaultReport;
use crate::state::Runtime;
use crate::tasks::TaskBody;
use crate::waiter::Waiter;

const STATE: u32 = 8;
const NUMBER: u32 = 16;
const PAGE_SIZE: usize = 4096;

static NEXT_OS_TID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static OS_TID: u64 = NEXT_OS_TID.fetch_add(1, Ordering::Relaxed);
}

fn current_os_tid() -> u64 {
    OS_TID.with(|id| *id)
}

#[derive(Default)]
struct ThreadRec {
    state: u64,
    handle: usize,
    closure: usize,
    joined: bool,
    dead: bool,
    waiters: Vec<Waiter>,
    fault: Option<FaultReport>,
    os_handle: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub(crate) struct Threads {
    recs: Vec<ThreadRec>,
    free: Vec<usize>,
}

impl Threads {
    pub(crate) fn roots(&self) -> Vec<usize> {
        self.recs
            .iter()
            .filter(|rec| rec.state == TASK_PENDING)
            .flat_map(|rec| [rec.handle, rec.closure])
            .filter(|&address| address != 0)
            .collect()
    }

    fn start(&mut self, handle: usize, closure: usize) -> usize {
        let fresh = ThreadRec { state: TASK_PENDING, handle, closure, ..ThreadRec::default() };
        match self.free.pop() {
            Some(id) => {
                self.recs[id] = fresh;
                id
            }
            None => {
                self.recs.push(fresh);
                self.recs.len() - 1
            }
        }
    }

    fn release(&mut self, id: usize) {
        let rec = &mut self.recs[id];
        let unjoined_fault = rec.state == TASK_FAULTED && !rec.joined;
        if !rec.dead || rec.state == TASK_PENDING || rec.os_handle.is_some() || unjoined_fault {
            return;
        }
        *rec = ThreadRec { state: TASK_DONE, ..ThreadRec::default() };
        self.free.push(id);
    }
}

impl Runtime {
    fn thread_number(handle: Object) -> usize {
        handle.word(NUMBER) as usize
    }

    /// Records the calling OS thread as the program's main thread.
    pub(crate) fn mark_main_thread(&self) {
        self.main_thread_id.store(current_os_tid(), Ordering::SeqCst);
    }

    /// Unique identifier for the calling OS thread.
    pub fn thread_current_id() -> u64 {
        current_os_tid()
    }

    /// Whether the calling OS thread is the process's main thread.
    pub fn thread_is_main(&self) -> bool {
        let main = self.main_thread_id.load(Ordering::SeqCst);
        main != 0 && current_os_tid() == main
    }

    /// Hardware thread count available to the process, clamped to at least 1.
    pub fn thread_available_parallelism() -> i64 {
        std::thread::available_parallelism().map_or(1, |n| n.get() as i64)
    }

    /// Yields the calling OS thread to the OS scheduler.
    pub fn thread_yield() {
        std::thread::yield_now();
    }

    /// Spawns a new OS thread with its own guarded mapped stack and `TaskContext`.
    pub fn thread_spawn(
        &self,
        context: &mut TaskContext,
        ty: TypeId,
        body: TaskBody,
        closure: usize,
        name: Option<String>,
        stack_size: i64,
    ) -> Result<Object, Failure> {
        let stack_bytes = if stack_size > 0 {
            let min_bytes = 2 * mote_scheduler::RED_ZONE;
            let requested = (stack_size as usize).max(min_bytes);
            (requested + PAGE_SIZE - 1) & !(PAGE_SIZE - 1)
        } else {
            mote_scheduler::TASK_STACK_BYTES
        };

        let handle = self.alloc(context, ty, 0)?;
        let mutator_id = self.alloc_mutator_id();
        let id = {
            let mut threads = self.threads.lock().expect("the threads");
            let id = threads.start(handle.address(), closure);
            handle.set_word(NUMBER, id as u64);
            id
        };
        self.own_captured(mutator_id, closure);

        // SAFETY: `Runtime` is always allocated inside an `Arc` via `Runtime::new`.
        let rt = unsafe {
            Arc::increment_strong_count(self as *const Self);
            Arc::from_raw(self as *const Self)
        };
        let handle_addr = handle.address();
        let mut builder = std::thread::Builder::new();
        if let Some(name) = name {
            builder = builder.name(name);
        }
        self.os_mutator_enter();
        let spawned = builder.spawn(move || {
            if mote_scheduler::run_single(stack_bytes, || {
                let mut ctx = TaskContext {
                    stack_limit: mote_scheduler::direct_stack_limit().unwrap_or(0) as u64,
                    ..TaskContext::default()
                };
                rt.attach(&mut ctx);
                rt.thread_enter(&mut ctx, mutator_id, id);
                body(&raw mut ctx, closure, handle_addr);
                rt.finish_thread(&raw mut ctx, mutator_id, id, TASK_DONE, None);
            })
            .is_err()
            {
                rt.os_mutator_leave();
            }
        });

        match spawned {
            Ok(join_handle) => {
                self.threads.lock().expect("the threads").recs[id].os_handle = Some(join_handle);
                Ok(handle)
            }
            Err(_) => {
                self.os_mutator_leave();
                self.close_ends(mutator_id);
                let mut threads = self.threads.lock().expect("the threads");
                threads.recs[id].state = TASK_FAULTED;
                threads.recs[id].handle = 0;
                threads.recs[id].closure = 0;
                threads.recs[id].joined = true;
                threads.recs[id].dead = true;
                threads.release(id);
                Err(Failure::Raised("failed to spawn OS thread"))
            }
        }
    }

    /// Ends the calling OS thread with `state` and optional fault, then exits its mapped stack.
    pub(crate) fn end_thread(&self, context: *mut TaskContext, id: usize, state: u64, fault: Option<FaultReport>) -> ! {
        let mutator_id = self.mutator_id(context);
        self.finish_thread(context, mutator_id, id, state, fault);
        mote_scheduler::exit()
    }

    pub(crate) fn finish_thread(&self, context: *mut TaskContext, mutator_id: u64, id: usize, state: u64, fault: Option<FaultReport>) {
        self.close_ends(mutator_id);
        let woken = {
            let mut threads = self.threads.lock().expect("the threads");
            let rec = &mut threads.recs[id];
            rec.state = state;
            rec.fault = fault;
            if let Some(handle) = Object::from_address(rec.handle) {
                handle.set_word(STATE, state);
            }
            rec.handle = 0;
            rec.closure = 0;
            std::mem::take(&mut rec.waiters)
        };
        self.thread_exit(context);
        Waiter::wake_all(woken);
        self.wake_locks();
    }

    /// Waits for the OS thread to finish and returns its ending state (`TASK_DONE` or `TASK_FAULTED`).
    pub fn thread_join(&self, context: &mut TaskContext, top: Top, handle: Object) -> u64 {
        let id = Self::thread_number(handle);
        let (state, os_handle) = loop {
            let (park, waiter_id) = {
                let mut threads = self.threads.lock().expect("the threads");
                let rec = &mut threads.recs[id];
                rec.joined = true;
                if rec.state != TASK_PENDING {
                    break (rec.state, rec.os_handle.take());
                }
                let (waiter, park, waiter_id) = self.prepare_wait(context);
                rec.waiters.push(waiter);
                (park, waiter_id)
            };
            let wake = self.park_waiter(context, top, park, "a thread");
            if wake == mote_scheduler::Wake::Cancelled {
                self.threads.lock().expect("the threads").recs[id].waiters.retain(|w| !w.matches_id(waiter_id));
                self.end_task(context, mote_abi::TASK_CANCELLED, None);
            }
        };
        if let Some(os_handle) = os_handle {
            self.blocked(context, top, || {
                let _ = os_handle.join();
            });
        }
        state
    }

    /// Whether the OS thread has finished executing.
    pub fn thread_is_finished(&self, handle: Object) -> bool {
        self.threads.lock().expect("the threads").recs[Self::thread_number(handle)].state != TASK_PENDING
    }

    /// The fault message for a thread that ended in `TASK_FAULTED`.
    pub fn thread_message(&self, handle: Object) -> String {
        let threads = self.threads.lock().expect("the threads");
        let rec = &threads.recs[Self::thread_number(handle)];
        rec.fault.as_ref().map_or_else(|| "the thread failed".to_string(), |f| f.message.clone())
    }

    /// Marks the `Thread` handle dead so its record can be recycled once finished and joined.
    pub(crate) fn thread_free(&self, handle: Object) {
        let mut threads = self.threads.lock().expect("the threads");
        let id = Self::thread_number(handle);
        if let Some(rec) = threads.recs.get_mut(id) {
            rec.dead = true;
            threads.release(id);
        }
    }

    /// Returns a fault from an OS thread that was never joined before `main` exited.
    pub fn unjoined_thread_fault(&self) -> Option<FaultReport> {
        let threads = self.threads.lock().expect("the threads");
        threads.recs.iter().find(|rec| rec.state == TASK_FAULTED && !rec.joined).and_then(|rec| rec.fault.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mote_abi::{FaultTable, HandleKind, Kind, Scalar, TypeTable};
    use mote_heap::Config as HeapConfig;

    #[test]
    fn threads_sleep_cancel_on_bg_scheduler() {
        for _ in 0..5 {
            static H_ADDR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            extern "C" fn sleeper(context: *mut TaskContext, _: usize, _: usize) {
                let rt = unsafe { Runtime::of(context) };
                rt.sleep_ms(unsafe { &mut *context }, Top { fp: 0, pc: 0 }, 100_000);
            }
            extern "C" fn waiter(context: *mut TaskContext, _: usize, _: usize) {
                let rt = unsafe { Runtime::of(context) };
                let h = Object::from_address(H_ADDR.load(std::sync::atomic::Ordering::SeqCst)).unwrap();
                rt.await_task_timeout(unsafe { &mut *context }, Top { fp: 0, pc: 0 }, h, 100_000);
            }
            let mut table = TypeTable::new();
            let int = table.add("Int", Kind::Scalar(Scalar::I64));
            let task_ty = table.add("Task<Int>", Kind::Handle(HandleKind::Task, vec![int]));
            let rt = Runtime::new(Arc::new(table), FaultTable::new(), HeapConfig::default());
            let mut ctx = TaskContext::default();
            rt.attach(&mut ctx);
            rt.join(&mut ctx);
            let h = rt.spawn(&mut ctx, task_ty, sleeper, 0, None).expect("room");
            H_ADDR.store(h.address(), std::sync::atomic::Ordering::SeqCst);
            let w = rt.spawn(&mut ctx, task_ty, waiter, 0, None).expect("room");
            std::thread::sleep(std::time::Duration::from_millis(2));
            rt.cancel_task(w);
            rt.cancel_task(h);
            assert_eq!(rt.await_task(&mut ctx, Top { fp: 0, pc: 0 }, h), mote_abi::TASK_CANCELLED);
            assert_eq!(rt.await_task(&mut ctx, Top { fp: 0, pc: 0 }, w), mote_abi::TASK_CANCELLED);
            rt.leave(&mut ctx);
            rt.shutdown_background();
        }
    }
}
