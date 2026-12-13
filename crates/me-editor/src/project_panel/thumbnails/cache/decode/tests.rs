use super::*;
use crate::project_panel::thumbnails::cache::Part;
use image::Rgba;
use std::{sync::{atomic::AtomicBool, mpsc}, thread};

fn job(path: &str) -> (Arc<AtomicBool>, Job) {
    let ticket = Arc::new(AtomicBool::new(false));
    let job = Job {
        clip: None,
        path: PathBuf::from(path),
        parts: vec![Part {
            crop: Some([0, 0, 1, 1]),
            previous: None,
            pixels: None,
        }],
        disk_root: None,
        disk_work: Default::default(),
        edge: 48,
        revision: 1,
        project_root: None,
        preview_paths: None,
        dependencies: None,
        ticket: Arc::downgrade(&ticket),
    };
    (ticket, job)
}

fn pixels(value: u8) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([value, 0, 0, 255])))
}

#[test]
fn thumbnail_sheet_worker_load_does_not_hold_recent_lock() {
    let recent = &Recent::default();
    let (_slow_ticket, slow) = job("slow.png");
    let (_fast_ticket, fast) = job("fast.png");

    let leased = thread::scope(|scope| {
        let (started, waiting) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let (finished, completion) = mpsc::channel();
        scope.spawn(move || {
            let image = sheet_image(&slow, None, Some(recent), |_| {
                started.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(10)).unwrap();
                Some(pixels(17))
            })
            .unwrap();
            assert_eq!(image.get_pixel(0, 0)[0], 17);
        });
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();

        scope.spawn(move || {
            let image = sheet_image(&fast, None, Some(recent), |_| Some(pixels(31))).unwrap();
            let hot = sheet_image(&fast, None, Some(recent), |_| {
                panic!("cached sheet must be reused")
            })
            .unwrap();
            assert!(Arc::ptr_eq(&image, &hot));
            finished.send(hot).unwrap();
        });
        let result = completion.recv_timeout(Duration::from_secs(5));
        release.send(()).unwrap();
        result.expect("a second image must load before the first is released")
    });
    assert_eq!(
        recent.lock().unwrap().as_ref().unwrap().path,
        Path::new("slow.png")
    );
    assert_eq!(leased.get_pixel(0, 0)[0], 31);
}

#[test]
fn thumbnail_sheet_worker_skips_cancelled_fallback_and_does_not_publish() {
    let recent = Recent::default();
    let (ticket, abandoned) = job("cancelled.png");
    drop(ticket);
    let image = sheet_image(&abandoned, None, Some(&recent), |_| {
        panic!("cancelled fallback must not load")
    });
    assert!(image.is_none());
    let (ticket, in_flight) = job("in-flight.png");
    let image = sheet_image(&in_flight, None, Some(&recent), |_| {
        drop(ticket);
        Some(pixels(30))
    });
    assert!(image.is_none());
    assert!(recent.lock().unwrap().is_none());
}

#[test]
fn thumbnail_jpeg_input_limit_applies_to_full_image_and_slices() {
    use crate::project_panel::{
        tests::stage,
        thumbnails::{Source, cache::Cache},
    };
    use image::{Rgb, RgbImage};
    let temp = stage();
    let path = temp.path().join("Large.jpeg");
    RgbImage::from_pixel(16, 16, Rgb([240, 24, 16]))
        .save(&path)
        .unwrap();
    assert!(read(&path).is_some());
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(MAX_ENCODED_INPUT + 1)
        .unwrap();
    let full = Source {
        path: path.clone(),
        crop: None,
    };
    let slice = Source {
        path,
        crop: Some([0, 0, 4, 4]),
    };
    let mut cache = Cache::default();
    cache.begin(1, 48);
    cache.request_many([&full, &slice].into_iter(), true);
    assert!(cache.visible(&full).unwrap().pixels.is_none());
    assert!(cache.visible(&slice).unwrap().pixels.is_none());
}
