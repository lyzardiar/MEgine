//! Match the frame allowance to work done on the VM thread. Never charge
//! another thread's activity to the VM, or grant unbounded scheduling credit.
use super::CALL_BUDGET;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) enum Budget {
    Elapsed(Duration),
    LargeBundleUpdate,
}

impl From<Duration> for Budget {
    fn from(duration: Duration) -> Self {
        Self::Elapsed(duration)
    }
}

impl Budget {
    pub(super) fn limit(self) -> Duration {
        match self {
            Self::Elapsed(limit) => limit,
            Self::LargeBundleUpdate => CALL_BUDGET,
        }
    }

    pub(super) fn start(self) -> Deadline {
        let wall = Instant::now() + self.limit();
        let cpu = match self {
            Self::Elapsed(_) => None,
            Self::LargeBundleUpdate => thread_cpu().and_then(|t| t.checked_add(CALL_BUDGET)),
        };
        Deadline { wall, cpu }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Deadline {
    wall: Instant,
    cpu: Option<Duration>,
}

impl Deadline {
    pub(super) fn expired(self) -> bool {
        self.expired_at(Instant::now(), thread_cpu)
    }

    fn expired_at(self, now: Instant, read_cpu: impl FnOnce() -> Option<Duration>) -> bool {
        if now < self.wall {
            return false;
        }
        // A slow or unavailable clock must never turn off the watchdog. Only
        // query kernel accounting on the cold path after crossing the limit.
        let Some(end) = self.cpu else { return true };
        now.duration_since(self.wall) >= CALL_BUDGET || read_cpu().is_none_or(|cpu| cpu >= end)
    }

    pub(super) fn finish(self, path: &str) -> bool {
        let now = Instant::now();
        let expired = self.expired_at(now, thread_cpu);
        if now >= self.wall
            && let Some(end) = self.cpu
        {
            let elapsed = CALL_BUDGET + now.duration_since(self.wall);
            let used = thread_cpu().and_then(|cpu| cpu.checked_sub(end.checked_sub(CALL_BUDGET)?));
            tracing::debug!(
                target: "me_script::watchdog",
                path, ?elapsed, cpu_time = ?used, expired, "Generated update crossed its wall-clock budget"
            );
        }
        expired
    }

    pub(super) fn pause_cpu(self) -> Option<Duration> {
        self.cpu.and_then(|_| thread_cpu())
    }

    pub(super) fn resume(self, elapsed: Duration, before: Option<Duration>) -> Self {
        let cpu = self
            .cpu
            .and_then(|end| end.checked_add(thread_cpu()?.checked_sub(before?)?));
        Self {
            wall: self.wall + elapsed,
            cpu,
        }
    }
}

#[cfg(not(windows))]
fn thread_cpu() -> Option<Duration> {
    None
}

#[cfg(windows)]
fn thread_cpu() -> Option<Duration> {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentThread, GetThreadTimes},
    };
    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }
    let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the pseudo handle is valid on the calling thread, is not
    // retained, and all four outputs are distinct initialized FILETIMEs.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    let total = ticks(kernel).checked_add(ticks(user))?;
    total.checked_mul(100).map(Duration::from_nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unspent_cpu_can_bridge_a_short_scheduling_gap() {
        let wall = Instant::now();
        let end = Duration::from_secs(42);
        let deadline = Deadline {
            wall,
            cpu: Some(end),
        };
        assert!(!deadline.expired_at(wall - Duration::from_millis(1), || unreachable!()));
        let late = wall + Duration::from_millis(15);
        assert!(!deadline.expired_at(late, || Some(end - Duration::from_millis(3))));
        assert!(deadline.expired_at(late, || Some(end)));
        assert!(deadline.expired_at(late, || None));
        assert!(deadline.expired_at(wall + CALL_BUDGET, || unreachable!()));
        assert!(Deadline { wall, cpu: None }.expired_at(wall, || unreachable!()));
    }

    #[test]
    fn ordinary_callbacks_never_opt_into_scheduling_credit() {
        let deadline = Budget::from(CALL_BUDGET).start();
        assert!(deadline.cpu.is_none());
        let resumed = deadline.resume(Duration::from_secs(1), None);
        assert!(!resumed.expired_at(deadline.wall, || unreachable!()));
        assert!(resumed.expired_at(deadline.wall + Duration::from_secs(1), || unreachable!()));
    }

    #[test]
    #[cfg(windows)]
    fn windows_accounts_for_the_current_thread() {
        let deadline = Budget::LargeBundleUpdate.start();
        assert!(deadline.cpu.is_some());
        let before = deadline.pause_cpu().expect("current thread CPU clock");
        let resumed = deadline.resume(Duration::from_secs(1), Some(before));
        assert!(resumed.cpu >= deadline.cpu);
        assert!(deadline.resume(Duration::ZERO, None).cpu.is_none());
    }
}
