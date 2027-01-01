//! Lockless single-thread frame-driven coroutine executor (~120 lines, zero `tokio` bloat).
//!
//! Polls native Rust `Future<Output = ()>` state machines deterministically once per tick
//! for gameplay timelines, wave spawners, cutscenes, and async loading flows.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

thread_local! {
    static CURRENT_DT: Cell<f32> = const { Cell::new(0.0) };
}

/// Suspend the current frame coroutine for `frames` engine ticks.
pub async fn yield_frames(frames: u32) {
    struct YieldFrames(u32);
    impl Future for YieldFrames {
        type Output = ();
        fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
            if self.0 == 0 {
                Poll::Ready(())
            } else {
                self.0 -= 1;
                Poll::Pending
            }
        }
    }
    YieldFrames(frames).await;
}

/// Suspend the current frame coroutine for `seconds` of simulation time.
pub async fn wait_seconds(seconds: f32) {
    struct WaitSeconds(f32);
    impl Future for WaitSeconds {
        type Output = ();
        fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
            let dt = CURRENT_DT.with(Cell::get);
            self.0 -= dt;
            if !(self.0 > 0.0) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }
    }
    WaitSeconds(seconds).await;
}

#[derive(Default)]
pub struct FrameTaskPool {
    tasks: Vec<Pin<Box<dyn Future<Output = ()>>>>,
}

impl FrameTaskPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn(&mut self, fut: impl Future<Output = ()> + 'static) {
        self.tasks.push(Box::pin(fut));
    }

    #[inline]
    pub fn active_count(&self) -> usize {
        self.tasks.len()
    }

    /// Advance every live frame coroutine deterministically by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        if self.tasks.is_empty() {
            return;
        }
        struct DtGuard(f32);
        impl Drop for DtGuard {
            fn drop(&mut self) {
                CURRENT_DT.with(|c| c.set(self.0));
            }
        }
        let dt = if dt.is_finite() && dt >= 0.0 { dt } else { 0.0 };
        let prev_dt = CURRENT_DT.with(|c| c.replace(dt));
        let _guard = DtGuard(prev_dt);
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut i = 0;
        while i < self.tasks.len() {
            match self.tasks[i].as_mut().poll(&mut cx) {
                Poll::Ready(()) => {
                    drop(self.tasks.swap_remove(i));
                }
                Poll::Pending => {
                    i += 1;
                }
            }
        }
    }
}

fn noop_waker() -> Waker {
    unsafe fn clone(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    unsafe fn noop(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    // SAFETY: Vtable functions are no-ops and never dereference the null data pointer.
    unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn frame_task_pool_steps_deterministically() {
        let mut pool = FrameTaskPool::new();
        let stage = Rc::new(Cell::new(0u32));
        let s = Rc::clone(&stage);
        pool.spawn(async move {
            s.set(1);
            yield_frames(2).await;
            s.set(2);
            wait_seconds(0.5).await;
            s.set(3);
        });

        pool.tick(0.1);
        assert_eq!(stage.get(), 1);
        pool.tick(0.1);
        assert_eq!(stage.get(), 1);
        pool.tick(0.1);
        assert_eq!(stage.get(), 2);
        pool.tick(0.3);
        assert_eq!(stage.get(), 2);
        pool.tick(0.25);
        assert_eq!(stage.get(), 3);
        assert_eq!(pool.active_count(), 0);
    }
}
