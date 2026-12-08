//! Frame-time statistics for `--exit-after` benchmark runs.

/// Frame durations collected after a warm-up period.
#[derive(Debug, Default)]
pub struct FrameStats {
    frames: Vec<f32>,
}

/// Summary printed at the end of a benchmark run.
#[derive(Debug, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub avg_fps: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
}

impl FrameStats {
    pub fn push(&mut self, dt_secs: f32) {
        self.frames.push(dt_secs);
    }

    #[must_use]
    pub fn summary(&self) -> Option<Summary> {
        if self.frames.is_empty() {
            return None;
        }
        let total: f32 = self.frames.iter().sum();
        let mut sorted = self.frames.clone();
        sorted.sort_by(f32::total_cmp);
        // Nearest-rank 99th percentile.
        let rank = ((sorted.len() as f32 * 0.99).ceil() as usize).clamp(1, sorted.len());
        Some(Summary {
            frames: sorted.len(),
            avg_fps: sorted.len() as f32 / total,
            p99_ms: sorted[rank - 1] * 1000.0,
            max_ms: sorted[sorted.len() - 1] * 1000.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_has_no_summary() {
        assert_eq!(FrameStats::default().summary(), None);
    }

    #[test]
    fn steady_sixty_fps() {
        let mut s = FrameStats::default();
        for _ in 0..600 {
            s.push(1.0 / 60.0);
        }
        let r = s.summary().unwrap();
        assert_eq!(r.frames, 600);
        assert!((r.avg_fps - 60.0).abs() < 0.01);
        assert!((r.p99_ms - 16.667).abs() < 0.01);
    }

    #[test]
    fn p99_sees_the_stutter() {
        let mut s = FrameStats::default();
        for i in 0..1000 {
            s.push(if i % 50 == 0 { 0.1 } else { 0.01 });
        }
        let r = s.summary().unwrap();
        assert!((r.p99_ms - 100.0).abs() < 0.01, "p99 {}", r.p99_ms);
        assert!((r.max_ms - 100.0).abs() < 0.01);
    }
}
