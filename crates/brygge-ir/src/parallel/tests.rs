#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{MAX_WORKERS, ordered_map_with, workers};

const WORKER_COUNTS: [usize; 3] = [1, 2, 8];
const WINDOWS: [u64; 3] = [1, 3, 1_000_000];

#[test]
fn workers_returns_one_to_max() {
    let w = workers();
    assert!((1..=MAX_WORKERS).contains(&w), "workers() returned {w}");
}

#[test]
fn order_matches_serial_map_including_items_heavier_than_the_window() {
    let n = 50u64;
    let expected: Vec<u64> = (0..n).map(|i| i * 2).collect();
    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = (0..n).map(|i| Ok::<(u64, u64), String>((i, (i % 5) + 1)));
            let mut got = Vec::new();
            let result = ordered_map_with(
                workers_n,
                items,
                window,
                |i| Ok::<u64, String>(i * 2),
                |r| {
                    got.push(r);
                    Ok(())
                },
            );
            assert_eq!(result, Ok(()), "workers={workers_n} window={window}");
            assert_eq!(got, expected, "workers={workers_n} window={window}");
        }
    }
}

#[test]
fn the_first_failure_wins_whichever_finishes_first() {
    // Positions 3 and 7 both fail; 3 sleeps first, so a worker that happens to start on 7 returns
    // long before the one on 3 — the result must still be position 3's error, and nothing at or
    // after it must be sunk, regardless of which one actually finished first.
    fn f(i: u64) -> Result<u64, String> {
        match i {
            3 => {
                std::thread::sleep(Duration::from_millis(50));
                Err("err-3".to_string())
            }
            7 => Err("err-7".to_string()),
            _ => Ok(i),
        }
    }

    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = (0..10u64).map(|i| Ok::<(u64, u64), String>((i, 1)));
            let mut sunk = Vec::new();
            let result = ordered_map_with(workers_n, items, window, f, |r| {
                sunk.push(r);
                Ok(())
            });
            assert_eq!(
                result,
                Err("err-3".to_string()),
                "workers={workers_n} window={window}"
            );
            assert_eq!(sunk, vec![0, 1, 2], "workers={workers_n} window={window}");
        }
    }
}

/// Yields `Ok((i, 1))` for `i` in `0..5`, then one `Err` at position 5, then panics if pulled again —
/// proving the error from `items` is recorded once and `items` is never pulled past it.
struct FailAtFive {
    i: u64,
    stopped: bool,
}

impl Iterator for FailAtFive {
    type Item = Result<(u64, u64), String>;

    fn next(&mut self) -> Option<Self::Item> {
        assert!(!self.stopped, "items pulled again after its own error");
        let i = self.i;
        self.i += 1;
        if i == 5 {
            self.stopped = true;
            return Some(Err("items-err-5".to_string()));
        }
        Some(Ok((i, 1)))
    }
}

#[test]
fn an_error_from_items_is_held_at_its_own_position() {
    // Sub-case 1: f fails at 2, before items' own error at 5 is ever reached in sink order.
    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = FailAtFive {
                i: 0,
                stopped: false,
            };
            let mut sunk = Vec::new();
            let result = ordered_map_with(
                workers_n,
                items,
                window,
                |i: u64| {
                    if i == 2 {
                        Err("err-2".to_string())
                    } else {
                        Ok(i)
                    }
                },
                |r| {
                    sunk.push(r);
                    Ok(())
                },
            );
            assert_eq!(
                result,
                Err("err-2".to_string()),
                "workers={workers_n} window={window}"
            );
            assert_eq!(sunk, vec![0, 1], "workers={workers_n} window={window}");
        }
    }

    // Sub-case 2: f never fails, so items' own error at 5 is returned after 0..=4 are sunk.
    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = FailAtFive {
                i: 0,
                stopped: false,
            };
            let mut sunk = Vec::new();
            let result = ordered_map_with(
                workers_n,
                items,
                window,
                |i: u64| Ok::<u64, String>(i),
                |r| {
                    sunk.push(r);
                    Ok(())
                },
            );
            assert_eq!(
                result,
                Err("items-err-5".to_string()),
                "workers={workers_n} window={window}"
            );
            assert_eq!(
                sunk,
                vec![0, 1, 2, 3, 4],
                "workers={workers_n} window={window}"
            );
        }
    }
}

#[test]
fn a_sink_error_stops_everything_after_it() {
    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = (0..10u64).map(|i| Ok::<(u64, u64), String>((i, 1)));
            let mut sunk = Vec::new();
            let result = ordered_map_with(
                workers_n,
                items,
                window,
                |i: u64| Ok::<u64, String>(i),
                |r| {
                    if r == 4 {
                        return Err("sink-4".to_string());
                    }
                    sunk.push(r);
                    Ok(())
                },
            );
            assert_eq!(
                result,
                Err("sink-4".to_string()),
                "workers={workers_n} window={window}"
            );
            assert_eq!(
                sunk,
                vec![0, 1, 2, 3],
                "workers={workers_n} window={window}"
            );
        }
    }
}

#[test]
fn a_panic_is_re_raised_with_its_own_payload_unless_an_earlier_error_pre_empts_it() {
    // Sub-case 1: only the panic at 6 — it propagates, with the exact payload, and 0..=5 are sunk.
    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = (0..10u64).map(|i| Ok::<(u64, u64), String>((i, 1)));
            let sunk = Arc::new(Mutex::new(Vec::new()));
            let sunk_in = Arc::clone(&sunk);
            let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                ordered_map_with(
                    workers_n,
                    items,
                    window,
                    |i: u64| -> Result<u64, String> {
                        if i == 6 {
                            panic!("boom-6");
                        }
                        Ok(i)
                    },
                    |r| {
                        sunk_in.lock().unwrap().push(r);
                        Ok(())
                    },
                )
            }));
            let payload = outcome.expect_err("the panic at position 6 must propagate");
            assert_eq!(
                payload.downcast_ref::<&str>(),
                Some(&"boom-6"),
                "workers={workers_n} window={window}"
            );
            assert_eq!(
                *sunk.lock().unwrap(),
                vec![0, 1, 2, 3, 4, 5],
                "workers={workers_n} window={window}"
            );
        }
    }

    // Sub-case 2: a failure at 2 as well — position 2's error wins, and the panic at 6 never
    // surfaces at all.
    for &workers_n in &WORKER_COUNTS {
        for &window in &WINDOWS {
            let items = (0..10u64).map(|i| Ok::<(u64, u64), String>((i, 1)));
            let sunk = Arc::new(Mutex::new(Vec::new()));
            let sunk_in = Arc::clone(&sunk);
            let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                ordered_map_with(
                    workers_n,
                    items,
                    window,
                    |i: u64| -> Result<u64, String> {
                        match i {
                            2 => Err("err-2".to_string()),
                            6 => panic!("boom-6"),
                            _ => Ok(i),
                        }
                    },
                    |r| {
                        sunk_in.lock().unwrap().push(r);
                        Ok(())
                    },
                )
            }));
            let result = outcome.expect("position 2's error must win; no panic should propagate");
            assert_eq!(
                result,
                Err("err-2".to_string()),
                "workers={workers_n} window={window}"
            );
            assert_eq!(
                *sunk.lock().unwrap(),
                vec![0, 1],
                "workers={workers_n} window={window}"
            );
        }
    }
}

#[test]
fn thread_count_never_exceeds_the_clamp() {
    for &workers_n in &[1usize, 2, 8, 100] {
        let current = AtomicUsize::new(0);
        let high = AtomicUsize::new(0);
        let n = 40u64;
        let items = (0..n).map(|i| Ok::<(u64, u64), String>((i, 1)));
        let f = |_: u64| -> Result<u64, String> {
            let now = current.fetch_add(1, Ordering::SeqCst) + 1;
            high.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            current.fetch_sub(1, Ordering::SeqCst);
            Ok(0)
        };
        let result = ordered_map_with(workers_n, items, 1_000_000, f, |_| Ok(()));
        assert_eq!(result, Ok(()));
        let cap = workers_n.clamp(1, MAX_WORKERS);
        assert!(
            high.load(Ordering::SeqCst) <= cap,
            "workers={workers_n}: high-water mark {} exceeds the clamp {cap}",
            high.load(Ordering::SeqCst)
        );
    }
}
