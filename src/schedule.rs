//! RFC 9218 Section 10 stream scheduler ([`ScheduleQueue`]).
//!
//! Organizes pending streams into 8 urgency buckets (`0..=7`). Within each urgency
//! bucket, non-incremental streams are served sequentially (FIFO) ahead of incremental
//! streams, while incremental streams can be cycled round-robin for fair bandwidth sharing.

use std::collections::VecDeque;

use crate::priority::Priority;

/// An RFC 9218 Section 10 urgency-bucketed scheduling queue.
///
/// Use [`ScheduleQueue::push`] to enqueue items with a [`Priority`],
/// [`ScheduleQueue::pop_next`] to select the next highest-priority item, and
/// [`ScheduleQueue::requeue_incremental`] to rotate an incremental stream to the back
/// of its urgency bucket after serving a chunk.
#[derive(Debug, Clone)]
pub struct ScheduleQueue<T> {
    buckets: [Bucket<T>; 8],
    len: usize,
}

#[derive(Debug, Clone)]
struct Bucket<T> {
    non_incremental: VecDeque<T>,
    incremental: VecDeque<T>,
}

impl<T> Default for Bucket<T> {
    fn default() -> Self {
        Self {
            non_incremental: VecDeque::new(),
            incremental: VecDeque::new(),
        }
    }
}

impl<T> Default for ScheduleQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ScheduleQueue<T> {
    /// Creates an empty RFC 9218 scheduling queue.
    #[must_use]
    pub fn new() -> Self {
        Self {
            buckets: std::array::from_fn(|_| Bucket::default()),
            len: 0,
        }
    }

    /// Returns `true` if the queue contains no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the total number of queued items across all urgency levels.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Enqueues `item` under the given [`Priority`].
    pub fn push(&mut self, priority: Priority, item: T) {
        let bucket = &mut self.buckets[usize::from(priority.urgency().get())];
        if priority.incremental() {
            bucket.incremental.push_back(item);
        } else {
            bucket.non_incremental.push_back(item);
        }
        self.len += 1;
    }

    /// Removes and returns the next item to serve according to RFC 9218 Section 10:
    /// lowest urgency number first (`0..=7`), with non-incremental streams ahead of
    /// incremental streams at the same urgency.
    pub fn pop_next(&mut self) -> Option<(Priority, T)> {
        for (idx, bucket) in self.buckets.iter_mut().enumerate() {
            if let Some(item) = bucket.non_incremental.pop_front() {
                self.len -= 1;
                let p = Priority::new(crate::Urgency::clamped(idx as u8), false);
                return Some((p, item));
            }
            if let Some(item) = bucket.incremental.pop_front() {
                self.len -= 1;
                let p = Priority::new(crate::Urgency::clamped(idx as u8), true);
                return Some((p, item));
            }
        }
        None
    }

    /// Peeks at the next item that [`ScheduleQueue::pop_next`] would return without removing it.
    #[must_use]
    pub fn peek_next(&self) -> Option<(Priority, &T)> {
        for (idx, bucket) in self.buckets.iter().enumerate() {
            if let Some(item) = bucket.non_incremental.front() {
                let p = Priority::new(crate::Urgency::clamped(idx as u8), false);
                return Some((p, item));
            }
            if let Some(item) = bucket.incremental.front() {
                let p = Priority::new(crate::Urgency::clamped(idx as u8), true);
                return Some((p, item));
            }
        }
        None
    }

    /// Serves one scheduling quantum: pops the next item, passes it to `serve`, and if
    /// `serve` returns `Some(remaining)`, re-enqueues it at the **front** if non-incremental
    /// (sequential to completion) or at the **back** if incremental (round-robin sharing).
    ///
    /// Returns `true` if an item was popped and served, `false` if the queue was empty.
    pub fn step<F>(&mut self, serve: F) -> bool
    where
        F: FnOnce(Priority, T) -> Option<T>,
    {
        let Some((prio, item)) = self.pop_next() else {
            return false;
        };
        if let Some(remaining) = serve(prio, item) {
            let bucket = &mut self.buckets[usize::from(prio.urgency().get())];
            if prio.incremental() {
                bucket.incremental.push_back(remaining);
            } else {
                bucket.non_incremental.push_front(remaining);
            }
            self.len += 1;
        }
        true
    }
}
