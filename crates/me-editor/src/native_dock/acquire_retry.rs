use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct AcquireRetry {
    timeouts: u8,
    slow_successes: u8,
    initial_probe_finished: bool,
    applied: Option<Duration>,
    deadline: Option<Instant>,
}

impl AcquireRetry {
    const BACKOFF: Duration = Duration::from_millis(100);
    const NORMAL: Duration = Duration::from_millis(100);
    const RETRY: Duration = Duration::from_millis(8);
    const FAST: Duration = Duration::from_millis(1);

    pub(super) fn timed_out(&self) -> bool { self.timeouts != 0 }

    pub(super) fn active(&self) -> bool { self.timed_out() || self.deadline.is_some() || self.slow_successes != 0 }

    pub(crate) fn can_acquire(&self, now: Instant) -> bool { self.deadline.is_none_or(|deadline| now >= deadline) }

    pub(super) fn initial_probe_pending(&self) -> bool { !self.initial_probe_finished }

    pub(super) fn finish_initial_probe(&mut self) { self.initial_probe_finished = true; }

    pub(super) fn changed_budget(&mut self) -> Option<Duration> {
        let budget = if self.initial_probe_pending() || self.slow_successes == 2 { Self::FAST } else if self.timeouts == 2 { Self::RETRY } else { Self::NORMAL };
        (self.applied.replace(budget) != Some(budget)).then_some(budget)
    }

    pub(super) fn success(&mut self, elapsed: Duration) {
        self.deadline = None;
        self.timeouts = 0;
        // Some Windows drivers return Success only when the supplied wait expires.
        // A fast result under the short budget does not imply a normal wait is safe.
        if !self.initial_probe_pending() && self.slow_successes < 2 {
            self.slow_successes = if elapsed >= Self::NORMAL { self.slow_successes + 1 } else { 0 };
        }
    }

    pub(super) fn timeout(&mut self, now: Instant) {
        self.finish_initial_probe();
        if self.slow_successes == 2 {
            // A single short wait can miss the next FIFO image or submission.
            self.deadline = Some(now + Self::FAST);
            self.timeouts += 1;
            if self.timeouts == 2 {
                self.timeouts = 0;
                self.slow_successes = 0;
            }
            return;
        }
        self.slow_successes = 0;
        self.deadline = Some(now + Self::BACKOFF);
        self.timeouts = (self.timeouts + 1).min(2);
    }

    pub(super) fn reconfigured(&mut self, now: Instant) { self.deadline = Some(now + Self::BACKOFF); }

    pub(super) fn reset(&mut self) -> bool {
        let clear_budget = self.applied.is_some();
        // Keep the completed probe for this surface through hide and reconfiguration.
        *self = Self { initial_probe_finished: self.initial_probe_finished, ..Self::default() };
        clear_budget
    }

    pub(super) fn wake(&mut self, now: Instant) -> (Option<Instant>, bool) {
        if self.can_acquire(now) { (None, self.deadline.take().is_some()) } else { (self.deadline, false) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_timeout_schedules_exactly_one_redraw_at_deadline() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        retry.timeout(now);
        assert!(!retry.can_acquire(now));
        let due = now + AcquireRetry::BACKOFF;
        assert_eq!(retry.wake(now), (Some(due), false));
        assert_eq!(retry.wake(due), (None, true));
        assert_eq!(retry.wake(due), (None, false));
        assert!(retry.can_acquire(due));
    }

    #[test]
    fn active_redraw_can_use_due_surface_without_waiting_for_timer() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        retry.timeout(now);
        let due = now + AcquireRetry::BACKOFF;
        assert!(!retry.can_acquire(due - Duration::from_millis(1)));
        assert!(retry.can_acquire(due));
        retry.timeout(due);
        assert_eq!(retry.wake(due), (Some(due + AcquireRetry::BACKOFF), false));
        retry.reset();
        assert_eq!(retry.wake(due), (None, false));
    }

    #[test]
    fn short_budget_changes_once_and_success_restarts_full_attempts() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        retry.finish_initial_probe();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
        retry.timeout(now);
        assert_eq!(retry.changed_budget(), None);
        retry.timeout(now + AcquireRetry::BACKOFF);
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::RETRY));
        retry.timeout(now + AcquireRetry::BACKOFF * 2);
        assert_eq!(retry.changed_budget(), None);
        retry.success(Duration::ZERO);
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
        assert!(!retry.active());
        assert!(retry.can_acquire(now));
        assert!(retry.reset());
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
    }

    #[test]
    fn floating_surfaces_keep_independent_cooldowns() {
        let now = Instant::now();
        let later = now + Duration::from_millis(20);
        let mut primary = AcquireRetry::default();
        let mut floating = AcquireRetry::default();
        primary.timeout(now);
        assert!(floating.can_acquire(now));
        floating.timeout(later);
        let due = now + AcquireRetry::BACKOFF;
        assert_eq!(primary.wake(due), (None, true));
        assert_eq!(floating.wake(due), (Some(later + AcquireRetry::BACKOFF), false));
        assert!(!floating.can_acquire(due));
    }

    #[test]
    fn reconfigured_surface_schedules_one_wake_without_counting_a_timeout() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        retry.timeout(now);
        retry.reset();
        retry.reconfigured(now);
        assert!(retry.active());
        assert!(!retry.timed_out());
        let due = now + AcquireRetry::BACKOFF;
        assert_eq!(retry.wake(now), (Some(due), false));
        assert_eq!(retry.wake(due), (None, true));
        assert!(!retry.active());
        assert_eq!(retry.wake(due), (None, false));
    }

    #[test]
    fn cancelling_drops_pending_wake_and_timeout_history() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        assert!(!retry.reset());
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::FAST));
        retry.timeout(now);
        assert!(retry.reset());
        assert!(!retry.reset());
        assert_eq!(retry.wake(now + AcquireRetry::BACKOFF), (None, false));
        retry.timeout(now + AcquireRetry::BACKOFF);
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
    }

    #[test]
    fn first_probe_keeps_short_budget_across_successes_without_slow_history() {
        let mut retry = AcquireRetry::default();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::FAST));
        for ms in [0, 1, 110, 112, 0] {
            retry.success(Duration::from_millis(ms));
            assert!(retry.initial_probe_pending());
            assert_eq!(retry.changed_budget(), None);
            assert!(!retry.active());
        }

        retry.finish_initial_probe();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
        retry.success(AcquireRetry::NORMAL);
        assert_eq!(retry.changed_budget(), None);
        retry.success(AcquireRetry::NORMAL);
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::FAST));
        assert!(!retry.initial_probe_pending());
    }

    #[test]
    fn initial_miss_switches_budget_without_counting_a_timeout_or_wake() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::FAST));
        retry.finish_initial_probe();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
        assert!(!retry.timed_out());
        assert_eq!(retry.wake(now), (None, false));

        retry.timeout(now);
        assert!(retry.timed_out());
        assert_eq!(retry.changed_budget(), None);
        assert_eq!(retry.wake(now), (Some(now + AcquireRetry::BACKOFF), false));
        retry.timeout(now + AcquireRetry::BACKOFF);
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::RETRY));
    }

    #[test]
    fn cancellation_keeps_completed_probe_on_same_surface_only() {
        let now = Instant::now();
        let mut retry = AcquireRetry::default();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::FAST));
        retry.finish_initial_probe();
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));
        retry.timeout(now);
        assert!(retry.reset());
        assert!(!retry.initial_probe_pending());
        assert_eq!(retry.wake(now + AcquireRetry::BACKOFF), (None, false));

        retry.reconfigured(now);
        assert_eq!(retry.wake(now + AcquireRetry::BACKOFF), (None, true));
        assert_eq!(retry.changed_budget(), Some(AcquireRetry::NORMAL));

        let mut replacement = AcquireRetry::default();
        assert!(replacement.initial_probe_pending());
        assert_eq!(replacement.changed_budget(), Some(AcquireRetry::FAST));
    }

    #[test]
    fn slow_success_is_per_window_and_stays_limited_until_real_backpressure() {
        let mut primary = AcquireRetry::default();
        let mut dock = AcquireRetry::default();
        primary.finish_initial_probe();
        assert_eq!(primary.changed_budget(), Some(AcquireRetry::NORMAL));
        for ms in [16, 33, 50, 100, 17, 110] {
            primary.success(Duration::from_millis(ms));
            assert_eq!(primary.changed_budget(), None);
        }
        primary.success(Duration::from_millis(109));
        assert_eq!(primary.changed_budget(), Some(AcquireRetry::FAST));
        assert_eq!(dock.changed_budget(), Some(AcquireRetry::FAST));
        for _ in 0..600 {
            primary.success(Duration::from_micros(100));
            assert_eq!(primary.changed_budget(), None);
        }
        let now = Instant::now();
        primary.timeout(now);
        assert!(!primary.can_acquire(now));
        assert!(dock.can_acquire(now));
        let due = now + AcquireRetry::FAST;
        assert_eq!(primary.wake(due), (None, true));
        assert_eq!(primary.changed_budget(), None);
        primary.success(Duration::from_micros(100));
        primary.timeout(due + AcquireRetry::FAST);
        assert_eq!(primary.changed_budget(), None);
        primary.timeout(due + AcquireRetry::FAST * 2);
        assert_eq!(primary.changed_budget(), Some(AcquireRetry::NORMAL));
        assert!(!primary.timed_out());
        primary.success(AcquireRetry::NORMAL);
        primary.success(AcquireRetry::NORMAL);
        assert_eq!(primary.changed_budget(), Some(AcquireRetry::FAST));
        assert!(primary.reset());
        assert!(!primary.active());
        assert_eq!(primary.changed_budget(), Some(AcquireRetry::NORMAL));
    }
}
