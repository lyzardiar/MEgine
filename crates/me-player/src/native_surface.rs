use me_gpu::{GpuDevice, wgpu::{Backend, CurrentSurfaceTexture, Surface, SurfaceConfiguration}};
use std::time::Duration;

// Some Windows Vulkan drivers wait out the supplied timeout even on a successful FIFO acquire.
const PROBE: Duration = Duration::from_millis(1);
const RETRY: Duration = Duration::from_millis(50);

fn set_budget(surface: &Surface<'_>, budget: Duration) -> bool {
    #[cfg(windows)]
    // SAFETY: only inspect the handle and set the pre-acquire budget. Drop the HAL guard before calling wgpu again.
    if let Some(vk) = unsafe { surface.as_hal::<me_gpu::wgpu::hal::api::Vulkan>() } {
        if unsafe { vk.raw_native_handle() }.is_some() {
            vk.set_pre_acquire_timeout(Some(budget));
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = (surface, budget);
    false
}

pub(super) fn configure(gpu: &GpuDevice, surface: &Surface<'_>, config: &SurfaceConfiguration) {
    surface.configure(&gpu.device, config);
    // Reconfiguration creates a new swapchain with the default wait.
    if gpu.caps.backend == Backend::Vulkan { set_budget(surface, PROBE); }
}

pub(super) fn acquire(gpu: &GpuDevice, surface: &Surface<'_>) -> CurrentSurfaceTexture {
    acquire_frame(gpu.caps.backend, || surface.get_current_texture(), |budget| set_budget(surface, budget))
}

fn acquire_frame(backend: Backend, mut get: impl FnMut() -> CurrentSurfaceTexture, mut set: impl FnMut(Duration) -> bool) -> CurrentSurfaceTexture {
    let frame = get();
    if backend != Backend::Vulkan || !matches!(frame, CurrentSurfaceTexture::Timeout) || !set(RETRY) { return frame; }
    // No image was acquired. Allow one longer FIFO wait without advancing the simulation again.
    let retry = get();
    set(PROBE);
    retry
}

#[cfg(test)]
mod tests {
    use super::*;
    use CurrentSurfaceTexture::*;

    #[test]
    fn retries_once_and_restores_probe_even_after_another_timeout() {
        for second in [Timeout, Outdated] {
            let timed_out = matches!(second, Timeout);
            let mut frames = [Timeout, second].into_iter();
            let mut waits = Vec::new();
            let result = acquire_frame(Backend::Vulkan, || frames.next().unwrap(), |budget| { waits.push(budget); true });
            assert_eq!(matches!(result, Timeout), timed_out);
            assert_eq!(waits, [Duration::from_millis(50), Duration::from_millis(1)]);
            assert!(frames.next().is_none());
        }
    }

    #[test]
    fn preserves_other_backends_and_non_timeout_results() {
        for backend in [Backend::Dx12, Backend::Metal, Backend::Gl] {
            assert!(matches!(acquire_frame(backend, || Timeout, |_| panic!("unexpected budget")), Timeout));
        }
        for result in [Lost, Outdated, Occluded, Validation] {
            let kind = std::mem::discriminant(&result);
            let mut first = Some(result);
            let actual = acquire_frame(Backend::Vulkan, || first.take().unwrap(), |_| panic!("unexpected budget"));
            assert_eq!(std::mem::discriminant(&actual), kind);
        }
    }

    #[test]
    fn unavailable_native_swapchain_keeps_the_original_timeout() {
        let mut first = Some(Timeout);
        assert!(matches!(acquire_frame(Backend::Vulkan, || first.take().unwrap(), |_| false), Timeout));
    }
}
