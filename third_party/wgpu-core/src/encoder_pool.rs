#[cfg(vulkan)]
use core::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub calls: u32,
    pub hits: u32,
    pub empty: u32,
    pub larger_available: u32,
    pub smaller_available: u32,
    /// Capacity actually acquired on the latest call.
    pub chosen_free: u32,
    /// Capacity at the LIFO end on the latest call.
    pub lifo_free: u32,
}

#[cfg(vulkan)]
#[derive(Clone, Copy)]
struct Scope {
    large: bool,
    enabled: bool,
    sample: Sample,
}

#[cfg(vulkan)]
std::thread_local! {
    static SCOPE: Cell<Option<Scope>> = const { Cell::new(None) };
}

#[cfg(vulkan)]
struct RestoreScope<'a> {
    current: &'a Cell<Option<Scope>>,
    previous: Option<Scope>,
}

#[cfg(vulkan)]
impl Drop for RestoreScope<'_> {
    fn drop(&mut self) {
        self.current.set(self.previous);
    }
}

/// Observe a synchronous Vulkan encoder acquisition on this thread.
/// When enabled, choose a pool using the requested size preference.
pub fn capture<T>(large: bool, enabled: bool, f: impl FnOnce() -> T) -> (T, Sample) {
    #[cfg(vulkan)]
    {
        SCOPE.with(|current| {
            let previous = current.replace(Some(Scope { large, enabled, sample: Sample::default() }));
            let _restore = RestoreScope { current, previous };
            let result = f();
            (result, current.get().unwrap().sample)
        })
    }

    #[cfg(not(vulkan))]
    {
        let _ = (large, enabled);
        (f(), Sample::default())
    }
}

#[cfg(vulkan)]
pub(crate) fn select<T>(pools: &[T], is_vulkan: impl FnOnce() -> bool, mut free_count: impl FnMut(&T) -> usize) -> Option<usize> {
    const SEARCH_LIMIT: usize = 16;

    SCOPE.with(|current| {
        let mut scope = current.get()?;
        if !is_vulkan() {
            return None;
        }

        let sample = &mut scope.sample;
        sample.calls = sample.calls.saturating_add(1);
        let Some(lifo) = pools.len().checked_sub(1) else {
            sample.empty = sample.empty.saturating_add(1);
            sample.lifo_free = 0;
            sample.chosen_free = 0;
            current.set(Some(scope));
            return None;
        };

        let lifo_free = free_count(&pools[lifo]);
        let mut chosen = lifo;
        let mut chosen_free = lifo_free;
        let mut larger_available = false;
        let mut smaller_available = false;
        for index in (pools.len().saturating_sub(SEARCH_LIMIT)..lifo).rev() {
            let free = free_count(&pools[index]);
            larger_available |= free > lifo_free;
            smaller_available |= free > 0 && free < lifo_free;
            if (scope.large && free > chosen_free) || (!scope.large && free > 0 && (chosen_free == 0 || free < chosen_free)) {
                chosen = index;
                chosen_free = free;
            }
        }

        let changed = scope.enabled && chosen != lifo;
        sample.hits = sample.hits.saturating_add(u32::from(changed));
        sample.larger_available = sample.larger_available.saturating_add(u32::from(larger_available));
        sample.smaller_available = sample.smaller_available.saturating_add(u32::from(smaller_available));
        sample.lifo_free = u32::try_from(lifo_free).unwrap_or(u32::MAX);
        sample.chosen_free = if changed { u32::try_from(chosen_free).unwrap_or(u32::MAX) } else { sample.lifo_free };
        current.set(Some(scope));
        changed.then_some(chosen)
    })
}

#[cfg(all(test, vulkan))]
mod tests {
    use super::{capture, select};

    fn acquire(pools: &[usize]) -> Option<usize> {
        select(pools, || true, |free| *free)
    }

    #[test]
    fn large_prefers_recent_ties_and_limits_search() {
        let mut pools = [3; 17];
        pools[0] = 50;
        pools[1] = 9;
        pools[15] = 9;
        pools[16] = 2;
        let (index, sample) = capture(true, true, || acquire(&pools));
        assert_eq!(index, Some(15));
        assert_eq!((sample.calls, sample.hits, sample.larger_available, sample.smaller_available), (1, 1, 1, 0));
        assert_eq!((sample.lifo_free, sample.chosen_free), (2, 9));
    }

    #[test]
    fn small_prefers_positive_capacity() {
        let (index, sample) = capture(false, true, || acquire(&[0, 2, 2, 6, 8]));
        assert_eq!(index, Some(2));
        assert_eq!((sample.hits, sample.smaller_available, sample.chosen_free), (1, 1, 2));

        let (index, sample) = capture(false, true, || acquire(&[8, 2, 0]));
        assert_eq!(index, Some(1));
        assert_eq!((sample.larger_available, sample.smaller_available, sample.chosen_free), (1, 0, 2));

        let (index, sample) = capture(false, true, || acquire(&[0, 0]));
        assert_eq!(index, None);
        assert_eq!((sample.calls, sample.hits, sample.empty), (1, 0, 0));
    }

    #[test]
    fn observation_uses_lifo_capacity() {
        let (index, sample) = capture(true, false, || acquire(&[1, 9, 5]));
        assert_eq!(index, None);
        assert_eq!((sample.hits, sample.larger_available, sample.smaller_available), (0, 1, 1));
        assert_eq!((sample.lifo_free, sample.chosen_free), (5, 5));
    }

    #[test]
    fn empty_and_unscoped_acquisitions() {
        assert_eq!(select::<usize>(&[1, 2], || panic!(), |_| panic!()), None);

        let (index, sample) = capture(false, true, || select::<usize>(&[], || false, |_| panic!()));
        assert_eq!(index, None);
        assert_eq!((sample.calls, sample.empty), (0, 0));

        let (index, sample) = capture(false, true, || acquire(&[]));
        assert_eq!(index, None);
        assert_eq!((sample.calls, sample.hits, sample.empty, sample.lifo_free, sample.chosen_free), (1, 0, 1, 0, 0));
    }

    #[test]
    fn nested_capture_and_unwind_restore_outer_scope() {
        let ((), outer) = capture(true, true, || {
            assert_eq!(acquire(&[8, 2, 4]), Some(0));
            let (index, inner) = capture(false, true, || acquire(&[8, 2, 4]));
            assert_eq!(index, Some(1));
            assert_eq!((inner.calls, inner.chosen_free), (1, 2));

            let unwind = std::panic::catch_unwind(|| capture(false, true, || {
                let _ = acquire(&[8, 2, 4]);
                panic!();
            }));
            assert!(unwind.is_err());
            assert_eq!(acquire(&[8, 2, 4]), Some(0));
        });
        assert_eq!((outer.calls, outer.hits, outer.chosen_free), (2, 2, 8));
        assert_eq!(acquire(&[8, 2, 4]), None);
    }
}
