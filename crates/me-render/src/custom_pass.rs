//! Extensible custom render pass injection registry for `SceneRenderer`.

use me_gpu::{GpuDevice, wgpu};
use std::sync::{Arc, Mutex};

/// Stage inside the URP render graph where a custom pass executes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RenderPassInjectionPoint {
    BeforeOpaque,
    AfterOpaque,
    BeforeTransparent,
    AfterTransparent,
    BeforePostProcess,
    AfterPostProcess,
}

/// Runtime GPU handles provided to an injected custom render pass.
pub struct CustomRenderPassContext<'a> {
    pub gpu: &'a GpuDevice,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub color_view: &'a wgpu::TextureView,
    pub depth_view: Option<&'a wgpu::TextureView>,
    pub size: [u32; 2],
    pub globals_buffer: &'a wgpu::Buffer,
    pub surface_time: f32,
}

/// User-defined pass scheduled into `SceneRenderer`'s render graph.
pub trait CustomRenderPass: Send + Sync {
    fn name(&self) -> &str;
    fn injection_point(&self) -> RenderPassInjectionPoint;
    fn priority(&self) -> i32 { 0 }
    fn is_enabled(&self) -> bool { true }
    fn execute(&self, ctx: &mut CustomRenderPassContext<'_>);
}

struct RegisteredPass {
    order: u64,
    pass: Arc<dyn CustomRenderPass>,
}

/// Thread-safe ordered registry of injected custom render passes.
#[derive(Default)]
pub struct CustomRenderPassRegistry {
    inner: Mutex<(u64, Vec<RegisteredPass>)>,
}

impl CustomRenderPassRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a pass, replacing any existing pass with the same name.
    pub fn register(&self, pass: Arc<dyn CustomRenderPass>) {
        let mut guard = self.inner.lock().expect("custom pass registry lock");
        let name = pass.name();
        guard.1.retain(|entry| entry.pass.name() != name);
        let order = guard.0;
        guard.0 = guard.0.wrapping_add(1);
        guard.1.push(RegisteredPass { order, pass });
        guard.1.sort_by_key(|entry| (entry.pass.injection_point(), entry.pass.priority(), entry.order));
    }

    /// Removes a pass by name. Returns `true` if a matching pass was removed.
    pub fn unregister(&self, name: &str) -> bool {
        let mut guard = self.inner.lock().expect("custom pass registry lock");
        let before = guard.1.len();
        guard.1.retain(|entry| entry.pass.name() != name);
        guard.1.len() != before
    }

    pub fn clear(&self) {
        let mut guard = self.inner.lock().expect("custom pass registry lock");
        guard.1.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.inner.lock().expect("custom pass registry lock").1.is_empty()
    }

    pub fn names(&self) -> Vec<(RenderPassInjectionPoint, i32, String)> {
        let guard = self.inner.lock().expect("custom pass registry lock");
        guard.1
            .iter()
            .map(|entry| (entry.pass.injection_point(), entry.pass.priority(), entry.pass.name().to_owned()))
            .collect()
    }

    pub(crate) fn snapshot_for(&self, point: RenderPassInjectionPoint) -> Vec<Arc<dyn CustomRenderPass>> {
        let guard = self.inner.lock().expect("custom pass registry lock");
        guard.1
            .iter()
            .filter(|entry| entry.pass.injection_point() == point && entry.pass.is_enabled())
            .map(|entry| Arc::clone(&entry.pass))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyPass {
        name: &'static str,
        point: RenderPassInjectionPoint,
        priority: i32,
        enabled: bool,
    }

    impl CustomRenderPass for DummyPass {
        fn name(&self) -> &str { self.name }
        fn injection_point(&self) -> RenderPassInjectionPoint { self.point }
        fn priority(&self) -> i32 { self.priority }
        fn is_enabled(&self) -> bool { self.enabled }
        fn execute(&self, _ctx: &mut CustomRenderPassContext<'_>) {}
    }

    #[test]
    fn registry_orders_dedups_filters_and_unregisters() {
        let reg = CustomRenderPassRegistry::new();
        reg.register(Arc::new(DummyPass { name: "b", point: RenderPassInjectionPoint::AfterOpaque, priority: 10, enabled: true }));
        reg.register(Arc::new(DummyPass { name: "a", point: RenderPassInjectionPoint::AfterOpaque, priority: 0, enabled: true }));
        reg.register(Arc::new(DummyPass { name: "disabled", point: RenderPassInjectionPoint::AfterOpaque, priority: -5, enabled: false }));
        reg.register(Arc::new(DummyPass { name: "pre", point: RenderPassInjectionPoint::BeforeOpaque, priority: 0, enabled: true }));
        // Re-registering "b" replaces it cleanly.
        reg.register(Arc::new(DummyPass { name: "b", point: RenderPassInjectionPoint::AfterOpaque, priority: -1, enabled: true }));

        let names = reg.names();
        assert_eq!(names.len(), 4);
        assert_eq!(names[0].2, "pre");
        assert_eq!(names[1].2, "disabled");
        assert_eq!(names[2].2, "b");
        assert_eq!(names[3].2, "a");

        let snap = reg.snapshot_for(RenderPassInjectionPoint::AfterOpaque);
        assert_eq!(snap.iter().map(|p| p.name()).collect::<Vec<_>>(), vec!["b", "a"]);

        assert!(reg.unregister("b"));
        assert!(!reg.unregister("missing"));
        assert_eq!(reg.names().len(), 3);
        reg.clear();
        assert!(reg.names().is_empty());
    }
}
