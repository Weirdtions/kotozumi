//! UTC frame positions allow slicing across packet boundaries without floating point drift.
use chrono::{DateTime, Utc};
use std::collections::VecDeque;
pub const RATE: usize = 48000;
fn frame(t: DateTime<Utc>) -> i64 {
    t.timestamp_micros() * 48 / 1000
}

pub struct AudioRingBuffer {
    samples: VecDeque<i16>,
    end: Option<i64>,
    capacity: usize,
    pub channels: u16,
}
impl AudioRingBuffer {
    pub fn new(seconds: u32, channels: u16) -> Self {
        let channels = channels.clamp(1, 2);
        let capacity = seconds.clamp(1, 120) as usize * RATE * channels as usize;
        Self {
            samples: VecDeque::with_capacity(capacity),
            end: None,
            capacity,
            channels,
        }
    }
    pub fn push(&mut self, at: DateTime<Utc>, pcm: &[i16]) {
        let c = self.channels as usize;
        let n = pcm.len() / c;
        if n == 0 {
            return;
        }
        let end = frame(at);
        let mut start = end - n as i64;
        if let Some(last) = self.end {
            let gap = start - last;
            if gap.abs() < RATE as i64 / 10 {
                start = last
            } else if gap < 0 || gap >= (self.capacity / c) as i64 {
                self.samples.clear()
            } else {
                let silent = gap as usize * c;
                self.reserve(silent);
                self.samples.resize(self.samples.len() + silent, 0);
            }
        }
        let count = (n * c).min(self.capacity);
        self.reserve(count);
        self.samples.extend(&pcm[n * c - count..n * c]);
        self.end = Some(start + n as i64);
    }
    fn reserve(&mut self, n: usize) {
        let drop = (self.samples.len() + n).saturating_sub(self.capacity);
        self.samples.drain(..drop);
    }
    pub fn duration_ms(&self) -> usize {
        self.samples.len() / self.channels as usize / 48
    }
    pub fn slice_window(
        &self,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        pre: u32,
        post: u32,
        max: u32,
    ) -> Vec<i16> {
        let Some(last) = self.end else { return vec![] };
        let c = self.channels as usize;
        let first = last - (self.samples.len() / c) as i64;
        let from = frame(start) - pre as i64 * 48;
        let to = (frame(end) + post as i64 * 48)
            .min(from + max as i64 * 48)
            .min(last);
        let from = from.max(first);
        if to <= from || end < start {
            return vec![];
        }
        self.samples
            .range((from - first) as usize * c..(to - first) as usize * c)
            .copied()
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn at(ms: i64) -> DateTime<Utc> {
        DateTime::from_timestamp_millis(ms).unwrap()
    }
    #[test]
    fn wraps_and_clamps() {
        for c in [1, 2] {
            let mut ring = AudioRingBuffer::new(1, c);
            let n = c as usize * 48;
            assert!(ring.slice_window(at(0), at(1), 0, 0, 10).is_empty());
            ring.push(at(1000), &vec![1; 1000 * n]);
            ring.push(at(1400), &vec![2; 400 * n]);
            assert_eq!(ring.duration_ms(), 1000);
            let clip = ring.slice_window(at(900), at(1100), 50, 30, 500);
            assert_eq!(clip, [vec![1; 150 * n], vec![2; 130 * n]].concat());
            assert_eq!(
                ring.slice_window(at(500), at(1300), 0, 50, 200).len(),
                200 * n
            );
            assert!(ring.slice_window(at(0), at(400), 0, 0, 500).is_empty());
            assert!(ring.slice_window(at(1600), at(1800), 0, 0, 1000).is_empty());
        }
    }
}
