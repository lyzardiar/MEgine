use super::*;

#[test]
fn shadow_and_capture_pipeline_variants_are_lazy() {
    use std::{future::Future, task::{Context, Poll, Waker}};

    const SURFACE: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
    const CAPTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless device");
    let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let make_pipelines = |format| SharedPipelines::new(&gpu, format, gpu.device.create_sampler(&wgpu::SamplerDescriptor::default()));
    let pipelines = make_pipelines(SURFACE);
    let shadow_count = || pipelines.shadow_pipelines.iter().flatten().filter(|slot| slot.get().is_some()).count();
    let capture_slot = pipelines.resolve_capture_pipeline.as_ref().expect("alternate resolve format");
    assert_eq!(shadow_count(), 0);
    assert!(capture_slot.get().is_none());

    for (index, (two_sided, skinned)) in [(false, true), (true, false), (false, false), (true, true)].into_iter().enumerate() {
        let first = pipelines.shadow_pipeline(&gpu, two_sided, skinned);
        let slot = &pipelines.shadow_pipelines[usize::from(two_sided)][usize::from(skinned)];
        assert!(std::ptr::eq(first, slot.get().unwrap()));
        assert!(std::ptr::eq(first, pipelines.shadow_pipeline(&gpu, two_sided, skinned)));
        assert_eq!(shadow_count(), index + 1);
    }

    let primary = pipelines.resolve_pipeline(&gpu, SURFACE);
    assert!(std::ptr::eq(primary, &pipelines.resolve_pipeline));
    assert!(capture_slot.get().is_none());
    let capture = pipelines.resolve_pipeline(&gpu, CAPTURE);
    assert!(!std::ptr::eq(primary, capture));
    assert!(std::ptr::eq(capture, capture_slot.get().unwrap()));
    assert!(std::ptr::eq(capture, pipelines.resolve_pipeline(&gpu, CAPTURE)));

    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (format, pipeline) in [(SURFACE, primary), (CAPTURE, capture)] {
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("resolve format test"),
            size: wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None,
                resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline.raw);
    }
    gpu.queue.submit([encoder.finish()]);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("resolve attachment validation");
    drop(pipelines);

    let capture_primary = make_pipelines(CAPTURE);
    assert!(capture_primary.resolve_capture_pipeline.is_none());
    assert!(std::ptr::eq(capture_primary.resolve_pipeline(&gpu, CAPTURE), &capture_primary.resolve_pipeline));
    let validation = std::pin::pin!(validation.pop()).poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(validation, Poll::Ready(None)), "{validation:?}");
}
