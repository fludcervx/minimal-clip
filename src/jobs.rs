//! UI-owned, bounded save jobs. Results live in a synchronized mailbox;
//! native window messages are only wakeups and never carry result pointers.
//! poll never waits for a running worker. Drop is a final shutdown fallback.

use crate::prelude::*;
use crate::rt::{
    self, Mutex,
    thread::{self, JoinHandle},
};
use alloc::collections::VecDeque;
use alloc::sync::Arc;

pub struct Jobs<T: Send + 'static> {
    next: u64,
    limit: usize,
    running: Vec<Job>,
    results: Arc<Mutex<VecDeque<(u64, T)>>>,
}

struct Job {
    id: u64,
    worker: JoinHandle,
    delivered: bool,
}

impl<T: Send + 'static> Jobs<T> {
    pub fn new(limit: usize) -> Self {
        Self { next: 1, limit, running: Vec::new(), results: Arc::new(Mutex::new(VecDeque::new())) }
    }

    pub fn pending(&self) -> usize {
        self.running.len()
    }
    pub fn has_capacity(&self) -> bool {
        self.pending() < self.limit
    }

    pub fn spawn(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> rt::Result<()> {
        if !self.has_capacity() {
            return Err(rt::error("Two clips are already saving. Wait for one to finish."));
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        let results = self.results.clone();
        let worker = thread::try_spawn("save", move || {
            let result = work();
            results.lock().push_back((id, result));
            // If wake delivery fails, the UI timer still polls the mailbox.
            wake();
        })?;
        self.running.push(Job { id, worker, delivered: false });
        Ok(())
    }

    pub fn poll(&mut self) -> Vec<T> {
        let queued = core::mem::take(&mut *self.results.lock());
        let mut results = Vec::new();
        for (id, value) in queued {
            if let Some(job) = self.running.iter_mut().find(|job| job.id == id && !job.delivered) {
                job.delivered = true;
                results.push(value);
            }
        }
        let mut i = 0;
        while i < self.running.len() {
            if self.running[i].delivered && self.running[i].worker.is_finished() {
                self.running.swap_remove(i).worker.join();
            } else {
                i += 1;
            }
        }
        results
    }
}

impl<T: Send + 'static> Drop for Jobs<T> {
    fn drop(&mut self) {
        // Workers only publish to the mailbox; they never wait for this owner.
        for job in self.running.drain(..) {
            job.worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn bounded_workers_keep_results_when_wakeup_is_lost_or_repeated() {
        let gate = Arc::new(Barrier::new(3));
        let mut jobs = Jobs::new(2);
        for value in [10, 20] {
            let gate = gate.clone();
            jobs.spawn(
                move || {
                    gate.wait();
                    value
                },
                || {},
            )
            .unwrap();
        }
        assert!(!jobs.has_capacity());
        assert!(jobs.spawn(|| panic!("rejected work must not run"), || {}).is_err());
        assert!(jobs.poll().is_empty()); // cannot wait on blocked workers
        jobs.results.lock().push_back((999, 99)); // unknown completion identity
        gate.wait();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut results = Vec::new();
        while jobs.pending() > 0 && Instant::now() < deadline {
            results.extend(jobs.poll());
            std::thread::yield_now();
        }
        results.sort();
        assert_eq!(results, vec![10, 20]);
        assert_eq!(jobs.pending(), 0);
        assert!(jobs.poll().is_empty()); // duplicate wakeup cannot redeliver
    }

    #[test]
    fn dropping_owner_finishes_accepted_work_without_ui_callbacks() {
        let completed = Arc::new(AtomicUsize::new(0));
        {
            let mut jobs = Jobs::new(2);
            for _ in 0..2 {
                let completed = completed.clone();
                jobs.spawn(
                    move || {
                        std::thread::sleep(Duration::from_millis(25));
                        completed.fetch_add(1, Ordering::SeqCst);
                    },
                    || {},
                )
                .unwrap();
            }
        }
        assert_eq!(completed.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn completion_racing_poll_is_not_lost_before_worker_reaping() {
        let mut jobs = Jobs::new(2);
        let mut observed = 0;
        for _ in 0..100 {
            jobs.spawn(|| 1usize, || {}).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while jobs.pending() > 0 && Instant::now() < deadline {
                observed += jobs.poll().into_iter().sum::<usize>();
                std::thread::yield_now();
            }
            assert_eq!(jobs.pending(), 0);
        }
        assert_eq!(observed, 100);
    }
}
