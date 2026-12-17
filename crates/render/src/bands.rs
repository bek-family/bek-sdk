//! A whole screen's pixels worked out on more than one of the processor's
//! cores: its rows cut in bands, each core taking the next one left, so
//! that a slow core holds up none of the quick. The threads are kept from
//! one to the next, as starting them costs more than some of the work, and
//! wait without using the processor.

use std::sync::{LazyLock, Mutex, OnceLock};
use std::thread;

use rayon::{ThreadPool, ThreadPoolBuilder};

/// Fewer bytes than this are worked out where they are: waking another core
/// costs more.
const WORTH: usize = 1 << 18;
/// The most threads, and how many bands each takes on the whole.
const MOST: usize = 4;
const EACH: usize = 4;

/// What each of the threads does before its first work, if anything.
static FIRST: OnceLock<fn()> = OnceLock::new();

/// `first` done by each thread that helps draw, as it starts: for a system
/// that puts them before its other threads. Said before the first frame, as
/// they start with it; said again, it is not heard.
pub fn on_drawing_thread(first: fn()) {
    // Heard once.
    let _ = FIRST.set(first);
}

/// The threads beside the one that asks; none where they cannot be started,
/// or there is one core.
static OTHERS: LazyLock<Option<ThreadPool>> = LazyLock::new(|| {
    let others = thread::available_parallelism().map_or(1, usize::from).min(MOST) - 1;
    let named = |index| format!("drawing-{index}");
    let first = |_| FIRST.get().copied().unwrap_or(|| ())();
    let built =
        ThreadPoolBuilder::new().num_threads(others).thread_name(named).start_handler(first);
    (others > 0).then(|| built.build().ok()).flatten()
});

/// `work` done on every row of `data`, `stride` of it each, in bands of
/// whole rows: it is given the first row's number, and the rows.
pub fn each<T: Send>(data: &mut [T], stride: usize, work: impl Fn(usize, &mut [T]) + Sync) {
    let others = OTHERS.as_ref().filter(|_| size_of_val(data) >= WORTH && stride > 0);
    let Some(others) = others else {
        return work(0, data);
    };
    let threads = others.current_num_threads() + 1;
    let rows = data.len().div_ceil(stride).div_ceil(threads * EACH).max(1);
    let bands = Mutex::new(data.chunks_mut(rows * stride).enumerate());
    let run = || {
        loop {
            // Taken alone: the lock is not held while a band is worked out.
            let Some((index, band)) = bands.lock().ok().and_then(|mut bands| bands.next()) else {
                return;
            };
            work(index * rows, band);
        }
    };
    others.in_place_scope(|scope| {
        for _ in 1..threads {
            scope.spawn(|_| run());
        }
        run();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_worked_out_once_and_knows_its_number() {
        for rows in [1, 7, 4099] {
            let mut data = vec![0u8; rows * 1024];
            each(&mut data, 1024, |first, band| {
                for (index, row) in band.chunks_mut(1024).enumerate() {
                    for value in row.iter_mut() {
                        *value += ((first + index) % 251) as u8 + 1;
                    }
                }
            });
            let right = |(index, row): (usize, &[u8])| {
                row.iter().all(|value| *value == (index % 251) as u8 + 1)
            };
            assert!(data.chunks(1024).enumerate().all(right), "{rows} rows");
        }
    }
}
