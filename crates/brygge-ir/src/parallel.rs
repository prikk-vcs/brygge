//! brygge's one parallel pattern (RFC 025 D-2): a bounded window of items, worked on by up to
//! [`workers()`] scoped threads, with every result handed back in item order on the calling thread.
//! Output never depends on the number of threads or on which thread finished first; the failure
//! returned is always the first in item order; every thread is joined before a call returns; a
//! worker's panic is re-raised on the calling thread with its own payload. `std` only.

use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

/// The most workers [`ordered_map`]/[`ordered_map_with`] ever spawn for one call, whatever
/// [`std::thread::available_parallelism`] reports (review 099 R-6's own cap, reused here).
pub const MAX_WORKERS: usize = 8;

/// How many workers to use today: [`std::thread::available_parallelism`], capped at [`MAX_WORKERS`];
/// `1` if the platform cannot say.
#[must_use]
pub fn workers() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().min(MAX_WORKERS))
        .unwrap_or(1)
}

/// One worker's outcome for one item, kept at its own position until it is sunk.
enum Outcome<R, E> {
    Ok(R),
    Err(E),
    /// `f`'s panic payload, caught on the worker and re-raised on the calling thread when sunk.
    Panic(Box<dyn std::any::Any + Send>),
}

/// A gathered window: each item's position (for ordering) alongside the item itself.
type Window<T> = Vec<(u64, T)>;

/// Pulls `(item, weight)` pairs from `items` on the calling thread only, with one slot of lookahead so
/// an item that does not fit the window being gathered is held for the next one, and remembers at most
/// one error from `items` itself, at its own position after every item already pulled.
struct Puller<I, T, E> {
    items: I,
    pending: Option<Result<(T, u64), E>>,
    next_position: u64,
    stopped: bool,
    error: Option<(u64, E)>,
}

impl<T, E, I: Iterator<Item = Result<(T, u64), E>>> Puller<I, T, E> {
    fn new(items: I) -> Self {
        Self {
            items,
            pending: None,
            next_position: 0,
            stopped: false,
            error: None,
        }
    }

    fn pull(&mut self) -> Option<Result<(T, u64), E>> {
        self.pending.take().or_else(|| self.items.next())
    }

    /// Gathers the next window: the first item pulled is always taken, whatever its weight — if that
    /// alone already exceeds `window`, the window is that one item alone. Otherwise items join the
    /// window while the running total stays at or under `window`; the first one that would not fit is
    /// handed back to the next call, unpulled in every way that matters (position, ordering).
    fn gather_window(&mut self, window: u64) -> Window<T> {
        let mut batch = Window::new();
        let mut total: u64 = 0;
        if self.stopped {
            return batch;
        }
        loop {
            match self.pull() {
                None => {
                    self.stopped = true;
                    break;
                }
                Some(Err(e)) => {
                    let pos = self.next_position;
                    self.next_position += 1;
                    self.error = Some((pos, e));
                    self.stopped = true;
                    break;
                }
                Some(Ok((item, weight))) => {
                    if batch.is_empty() {
                        let pos = self.next_position;
                        self.next_position += 1;
                        total = weight;
                        batch.push((pos, item));
                        if total > window {
                            break;
                        }
                    } else if total.saturating_add(weight) <= window {
                        let pos = self.next_position;
                        self.next_position += 1;
                        total += weight;
                        batch.push((pos, item));
                    } else {
                        self.pending = Some(Ok((item, weight)));
                        break;
                    }
                }
            }
        }
        batch
    }
}

/// [`ordered_map_with`] with [`workers()`] workers — the call every production site makes.
///
/// # Errors
/// The first error in item order, from `items`, `f` or `sink` — see [`ordered_map_with`].
pub fn ordered_map<T, R, E, I, F, S>(items: I, window: u64, f: F, sink: S) -> Result<(), E>
where
    I: Iterator<Item = Result<(T, u64), E>>,
    T: Send,
    R: Send,
    E: Send,
    F: Fn(T) -> Result<R, E> + Sync,
    S: FnMut(R) -> Result<(), E>,
{
    ordered_map_with(workers(), items, window, f, sink)
}

/// brygge's one parallel pattern (RFC 025 D-2) — see the module doc for the contract. Tests use this
/// directly to compare 1 and N workers; nothing else should call it with an explicit worker count,
/// since [`ordered_map`] already picks the right one.
///
/// `workers` is clamped to the range `1..=`[`MAX_WORKERS`].
///
/// # Errors
/// The first error in item order, from `items`, `f` or `sink`: nothing at or after that position is
/// sunk, and no window after it is started. A worker's panic (inside `f`) is re-raised on the calling
/// thread, with its original payload, once the sink reaches its position — unless an earlier error
/// pre-empts it.
///
/// # Panics
/// Re-raises a worker's panic from `f`, on the calling thread, once the sink reaches that item's
/// position (see above). Also panics if a worker thread itself panics outside the `f` call it is given
/// (an internal error in this function, never caused by a caller's `f`).
///
/// **Allocation (review 270):** a caller allocates each item's large buffers on the calling thread, when it
/// gathers the item and states its weight, and `f` fills them without growing them. A large buffer allocated
/// inside a worker is freed later into that worker's own allocator arena, which can keep it reserved, so the
/// process's peak would exceed the windows' own bytes.
pub fn ordered_map_with<T, R, E, I, F, S>(
    workers: usize,
    items: I,
    window: u64,
    f: F,
    mut sink: S,
) -> Result<(), E>
where
    I: Iterator<Item = Result<(T, u64), E>>,
    T: Send,
    R: Send,
    E: Send,
    F: Fn(T) -> Result<R, E> + Sync,
    S: FnMut(R) -> Result<(), E>,
{
    let workers = workers.clamp(1, MAX_WORKERS);
    let mut puller = Puller::new(items);

    if workers == 1 {
        loop {
            let batch = puller.gather_window(window);
            if batch.is_empty() {
                break;
            }
            for (_, item) in batch {
                let r = f(item)?;
                sink(r)?;
            }
        }
        return match puller.error {
            Some((_, e)) => Err(e),
            None => Ok(()),
        };
    }

    let mut current = puller.gather_window(window);
    let mut pending_sink: Option<Vec<(u64, Outcome<R, E>)>> = None;

    loop {
        if current.is_empty() {
            if let Some(prev) = pending_sink.take() {
                sink_window(prev, &mut sink)?;
            }
            return match puller.error {
                Some((_, e)) => Err(e),
                None => Ok(()),
            };
        }

        let worker_count = workers.min(current.len());
        let queue = Mutex::new(current.into_iter());
        let (collected, next, sink_result) = std::thread::scope(|s| {
            let handles: Vec<_> = (0..worker_count)
                .map(|_| {
                    s.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            // Never held across `f`: nothing under this lock can itself panic, so
                            // it is never left poisoned.
                            #[allow(clippy::expect_used)]
                            let pulled = queue.lock().expect("this window's own queue lock").next();
                            let Some((pos, item)) = pulled else {
                                break;
                            };
                            let outcome = match panic::catch_unwind(AssertUnwindSafe(|| f(item))) {
                                Ok(Ok(r)) => Outcome::Ok(r),
                                Ok(Err(e)) => Outcome::Err(e),
                                Err(payload) => Outcome::Panic(payload),
                            };
                            local.push((pos, outcome));
                        }
                        local
                    })
                })
                .collect();

            // Overlap this window's workers with the next window's gather, then the previous
            // window's sink, in that order (RFC 025 D-2's pipeline): at most three windows' worth
            // of state exist at once — this one running, the next one gathered, the one before
            // sunk.
            let next = puller.gather_window(window);
            let sink_result = match pending_sink.take() {
                Some(prev) => sink_window(prev, &mut sink),
                None => Ok(()),
            };

            let mut collected: Vec<(u64, Outcome<R, E>)> = Vec::new();
            for handle in handles {
                // Every panic from `f` is already caught above and turned into `Outcome::Panic`, so a
                // worker only unwinds for a reason this function's own code caused, never a caller's.
                #[allow(clippy::expect_used)]
                let local = handle
                    .join()
                    .expect("a worker thread panicked outside its own f call");
                collected.extend(local);
            }
            collected.sort_unstable_by_key(|(pos, _)| *pos);
            (collected, next, sink_result)
        });

        sink_result?;
        pending_sink = Some(collected);
        current = next;
    }
}

/// Sinks one already-ordered window's outcomes, in position order, stopping at the first `Err` or
/// panic (point 5/6 of the module contract).
fn sink_window<R, E>(
    window: Vec<(u64, Outcome<R, E>)>,
    sink: &mut impl FnMut(R) -> Result<(), E>,
) -> Result<(), E> {
    for (_, outcome) in window {
        match outcome {
            Outcome::Ok(r) => sink(r)?,
            Outcome::Err(e) => return Err(e),
            Outcome::Panic(payload) => std::panic::resume_unwind(payload),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
