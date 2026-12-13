use super::*;
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::{UiRect, ViewportSlotRect};

fn material(root: &Path, name: &str, rgb: &str) -> Source {
    let path = root.join("assets").join(format!("{name}.mat.ron"));
    std::fs::write(
        &path,
        format!("(base_color:({rgb},1.0),metallic:0.0,roughness:0.5,shading_model:0)"),
    )
    .unwrap();
    Source { path, crop: None }
}

#[test]
fn inspector_detail_replaces_the_previous_source_and_reuses_the_current_one() {
    let project = crate::project_panel::tests::stage();
    let red = material(project.path(), "red", "0.9,0.01,0.01");
    let green = material(project.path(), "green", "0.01,0.9,0.01");
    let mut cache = cache::Cache::default();
    cache.set_project_root(project.path());
    for source in [&red, &green, &red] {
        cache.begin(1, 64);
        assert!(cache.request_detail(source, true));
        assert_eq!(cache.raster_bytes(), 64 * 64 * 4);
        assert!(cache.cached(source));
        assert!(!cache.cached(if source == &red { &green } else { &red }));
    }
    assert_eq!(cache.decoded_versions(), 3);
    cache.begin(1, 64);
    cache.request_detail(&red, true);
    assert_eq!(cache.decoded_versions(), 3);
    cache.clear();
    assert_eq!(cache.pixel_bytes(), 0);
}

const SIZE: [u32; 2] = [576, 512];

fn pixels(renderer: &Renderer, gpu: &GpuDevice, output: &OffscreenCaptureTarget) -> Vec<u8> {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Inspector detail probe"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &output.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    renderer.draw(&mut encoder, &output.view, Layer::Base);
    renderer.draw(&mut encoder, &output.view, Layer::Floating);
    gpu.queue.submit([encoder.finish()]);
    output.readback_rgba8(gpu).unwrap()
}

fn rgb(data: &[u8], x: u32, y: u32) -> [u8; 3] {
    let offset = (y * SIZE[0] + x) as usize * 4;
    data[offset..offset + 3].try_into().unwrap()
}

#[test]
#[ignore = "requires an offscreen GPU and native-style async thumbnail requests"]
fn project_dense_inspector_detail_gpu_fragments_switch_and_release() {
    let project = crate::project_panel::tests::stage();
    let red = material(project.path(), "red", "0.9,0.01,0.01");
    let green = material(project.path(), "green", "0.01,0.9,0.01");
    let gpu = GpuDevice::new_headless(GpuDeviceConfig {
        enable_validation: true,
        ..Default::default()
    })
    .unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let native = gpu
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Native-style async Inspector"),
            size: wgpu::Extent3d {
                width: SIZE[0],
                height: SIZE[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: output.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let mut renderer = Renderer::default();
    renderer.set_project_root(project.path());
    let mut paint = PaintOutput::default();
    // Repeating one source isolates atlas sizing and texture reuse from file I/O.
    for index in 0..1025 {
        let view_id = FIRST + index;
        renderer.paths.insert(view_id, red.clone());
        paint.viewports.push(ViewportSlotRect {
            view_id,
            rect: UiRect {
                x: 0.0,
                y: 0.0,
                width: 48.0,
                height: 48.0,
            },
        });
    }
    let grid = paint.viewports.len();
    renderer.paths.insert(INSPECTOR_PREVIEW, red.clone());
    paint.viewports.push(ViewportSlotRect {
        view_id: INSPECTOR_PREVIEW,
        rect: UiRect {
            x: 64.0,
            y: 0.0,
            width: 512.0,
            height: 512.0,
        },
    });
    paint.floating_viewports.push(INSPECTOR_PREVIEW);
    renderer.occluders[1].push(UiRect {
        x: 288.0,
        y: 224.0,
        width: 64.0,
        height: 64.0,
    });
    renderer.prepare(&gpu, output.format, &paint, &output.view, SIZE);
    let atlas = renderer.atlas.as_ref().unwrap();
    assert_eq!(atlas.layout.edge, 40);
    assert_eq!((atlas.draw_count(), atlas.last_uploads), (grid, 1));
    let detail = renderer.detail.atlas.as_ref().unwrap();
    assert_eq!(detail.layout.edge, DETAIL_EDGE);
    assert_eq!((detail.draw_count(), detail.last_uploads), (4, 1));
    let bytes = renderer.detail.cache.raster_bytes();
    let accounted = renderer.detail.cache.pixel_bytes();
    assert_eq!(bytes, 512 * 512 * 4);
    assert!(accounted >= bytes);
    let image = pixels(&renderer, &gpu, &output);
    assert_eq!(rgb(&image, 320, 256), [0; 3], "covered center");
    // Transparent pixels show the two six-pixel checks of the Inspector background.
    // The occluded center above, by contrast, receives no fragment at all.
    for (x, expected) in [(65, 81), (71, 53)] {
        let corner = rgb(&image, x, 1);
        assert!(corner.iter().all(|&v| v.abs_diff(expected) <= 2), "{x}: {corner:?}");
    }
    for (x, y) in [(180, 256), (440, 256), (320, 144), (320, 368)] {
        let [r, g, _] = rgb(&image, x, y);
        assert!(r > g, "{x},{y}: {r},{g}");
    }
    renderer.prepare(&gpu, output.format, &paint, &native, SIZE);
    assert_eq!(renderer.detail.atlas.as_ref().unwrap().last_uploads, 0);
    assert_eq!(renderer.atlas.as_ref().unwrap().last_uploads, 0);

    renderer.paths.insert(INSPECTOR_PREVIEW, green.clone());
    let start = Instant::now();
    renderer.prepare(&gpu, output.format, &paint, &native, SIZE);
    let first = start.elapsed();
    assert_eq!(renderer.detail.atlas.as_ref().unwrap().draw_count(), 0);
    assert_eq!(
        rgb(&pixels(&renderer, &gpu, &output), 180, 256),
        [0; 3],
        "previous selection leaked"
    );
    let mut frames = 1;
    loop {
        renderer.prepare(&gpu, output.format, &paint, &native, SIZE);
        gpu.queue.submit([]);
        frames += 1;
        if renderer.detail.atlas.as_ref().unwrap().draw_count() == 4 {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "no new Inspector raster"
        );
        std::thread::sleep(Duration::from_millis(4));
    }
    let elapsed = start.elapsed();
    let changed = pixels(&renderer, &gpu, &output);
    let [r, g, _] = rgb(&changed, 180, 256);
    assert!(g > r);
    assert_eq!(rgb(&changed, 24, 24), rgb(&image, 24, 24));
    assert_eq!(renderer.detail.cache.raster_bytes(), bytes);
    assert_eq!(renderer.detail.atlas.as_ref().unwrap().last_uploads, 1);
    assert_eq!(renderer.atlas.as_ref().unwrap().last_uploads, 0);
    renderer.prepare(&gpu, output.format, &PaintOutput::default(), &native, SIZE);
    assert!(renderer.detail.atlas.is_none());
    assert_eq!(renderer.detail.cache.pixel_bytes(), 0);
    eprintln!(
        "detail: slots={grid} grid_edge=40 selected_edge=512 bytes={bytes} with_dependencies={accounted} fragments=4 uploads=1 hot_uploads=0 switch_submit={first:?} switch_ready={elapsed:?} frames={frames} hidden_bytes=0"
    );
}
