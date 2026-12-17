//! A whole screen's pixels worked out on more than one of the processor's
//! cores: its rows cut in bands, each core taking the next one left, so
//! that a slow core holds up none of the quick.

use std::sync::Mutex;
use std::thread;

/// Fewer bytes than this are worked out where they are: a thread's start
/// costs more.
const WORTH: usize = 1 << 20;
/// The most threads, and how many bands each takes on the whole.
const MOST: usize = 4;
const EACH: usize = 4;

/// `work` done on every row of `data`, `stride` bytes each, in bands of
/// whole rows: it is given the first row's number, and the rows.
pub fn each(data: &mut [u8], stride: usize, work: impl Fn(usize, &mut [u8]) + Sync) {
    let threads = thread::available_parallelism().map_or(1, usize::from).min(MOST);
    if data.len() < WORTH || threads == 1 || stride == 0 {
        return work(0, data);
    }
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
    thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(run);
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
