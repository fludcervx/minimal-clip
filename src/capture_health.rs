//! Small native recovery policy, inspired by Glint's capture supervisor.
//! Source updates and encoded output are separate observations. A quiet
//! source is not proof of failure and must never trigger a restart by itself.
use crate::clock::SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Waiting,
    Live,
    Recovering,
    Stopped,
}

pub struct Health {
    pub phase: Phase,
    pub source_frames: u64,
    pub encoded_frames: u64,
    pub dropped_frames: u64,
    first_source: Option<i64>,
    first_encoded: Option<i64>,
    last_source: Option<i64>,
    last_encoded: Option<i64>,
    failures: u32,
    pub retry_at: i64,
}

impl Default for Health {
    fn default() -> Self {
        Self {
            phase: Phase::Starting,
            source_frames: 0,
            encoded_frames: 0,
            dropped_frames: 0,
            first_source: None,
            first_encoded: None,
            last_source: None,
            last_encoded: None,
            failures: 0,
            retry_at: 0,
        }
    }
}

impl Health {
    pub fn begin_attempt(&mut self) {
        let failures = self.failures;
        *self = Self { failures, ..Default::default() };
    }
    pub fn source(&mut self, now: i64) {
        self.first_source.get_or_insert(now);
        self.last_source = Some(now);
        self.source_frames = self.source_frames.saturating_add(1);
    }
    pub fn encoded(&mut self, now: i64) {
        self.first_encoded.get_or_insert(now);
        self.last_encoded = Some(now);
        self.encoded_frames = self.encoded_frames.saturating_add(1);
        self.phase = Phase::Live;
        if now - self.first_encoded.unwrap() >= 10 * SECOND {
            self.failures = 0;
        }
    }
    pub fn encoder_stalled(&self, now: i64) -> bool {
        self.first_source.is_some_and(|first| now - self.last_encoded.unwrap_or(first) > 8 * SECOND)
            && matches!(self.phase, Phase::Starting | Phase::Live)
    }
    pub fn source_quiet(&self, now: i64) -> bool {
        self.phase == Phase::Live && self.last_source.is_some_and(|last| now - last > 3 * SECOND)
    }
    pub fn recover(&mut self, now: i64, source_unavailable: bool) -> u32 {
        let delay = if source_unavailable { 2 } else { (2u32 << self.failures.min(3)).min(10) };
        if !source_unavailable {
            self.failures = self.failures.saturating_add(1);
        }
        self.phase = Phase::Recovering;
        self.retry_at = now + delay as i64 * SECOND;
        delay
    }
    pub fn stop(&mut self) {
        self.phase = Phase::Stopped;
        self.retry_at = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_source_is_not_encoder_failure() {
        let mut h = Health::default();
        assert!(!h.encoder_stalled(100 * SECOND));
        h.source(0);
        h.encoded(0);
        h.encoded(20 * SECOND);
        assert!(h.source_quiet(20 * SECOND));
        assert!(!h.encoder_stalled(20 * SECOND));
        assert!(h.encoder_stalled(29 * SECOND));
        h.stop();
        assert!(!h.encoder_stalled(50 * SECOND));
    }
    #[test]
    fn retries_are_bounded_and_stable_output_resets_failures() {
        let mut h = Health::default();
        for delay in [2, 4, 8, 10, 10] {
            assert_eq!(h.recover(0, false), delay);
            h.begin_attempt();
        }
        h.source(0);
        h.encoded(0);
        h.encoded(11 * SECOND);
        assert_eq!(h.recover(12 * SECOND, false), 2);
        for _ in 0..20 {
            assert_eq!(h.recover(0, true), 2);
        }
        h.stop();
        assert_eq!(h.phase, Phase::Stopped);
        assert_eq!(h.retry_at, 0);
    }
    #[test]
    fn first_source_without_encoded_output_times_out() {
        let mut h = Health::default();
        h.source(SECOND);
        assert!(!h.encoder_stalled(9 * SECOND));
        assert!(h.encoder_stalled(10 * SECOND));
        h.begin_attempt();
        assert_eq!(h.source_frames, 0);
        assert!(!h.encoder_stalled(100 * SECOND));
    }
}
