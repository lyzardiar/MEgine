use std::rc::Rc;
use std::cell::RefCell;
use std::sync::Arc;

#[cfg(feature = "png-capture")]
use base64::{Engine as _, engine::general_purpose::STANDARD};
#[cfg(feature = "png-capture")]
use image::{ImageEncoder, codecs::png::PngEncoder};
use js_sys::{Object, Reflect, Uint8Array};
use me_gpu::OffscreenCaptureTarget;
use me_render::FrameTarget;
use wasm_bindgen::JsValue;

use super::{BootFailure, Runner};

pub(super) async fn rgba(runner: Rc<RefCell<Runner>>) -> Result<JsValue, JsValue> {
    let pixels = read(runner).await?;
    let output = Object::new();
    Reflect::set(&output, &"width".into(), &pixels.size[0].into())?;
    Reflect::set(&output, &"height".into(), &pixels.size[1].into())?;
    Reflect::set(&output, &"rgba8".into(), &Uint8Array::from(pixels.bytes.as_slice()))?;
    Ok(output.into())
}

#[cfg(feature = "png-capture")]
pub(super) async fn png(runner: Rc<RefCell<Runner>>) -> Result<JsValue, JsValue> {
    let pixels = read(runner).await?;
    let [width, height] = pixels.size;
    let mut encoded = Vec::new();
    PngEncoder::new(&mut encoded).write_image(&pixels.bytes, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|err| JsValue::from_str(&err.to_string()))?;
    Ok(JsValue::from_str(&STANDARD.encode(encoded)))
}

struct Pixels {
    size: [u32; 2],
    bytes: Vec<u8>,
}

async fn read(runner: Rc<RefCell<Runner>>) -> Result<Pixels, JsValue> {
    let (gpu, target) = {
        let mut runner = runner.try_borrow_mut().map_err(|_| JsValue::from_str("Player is rendering"))?;
        runner.check_device().map_err(BootFailure::into_js)?;
        let gpu = Arc::clone(&runner.browser.gpu);
        let [width, height] = runner.browser.size;
        let target = OffscreenCaptureTarget::try_new(&gpu, width, height)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        runner.frame.draw(FrameTarget { color: &target.view, depth: None, size: [width, height], format: target.format });
        (gpu, target)
    };
    let bytes = target.readback_rgba8_async(&gpu).await.map_err(|error| JsValue::from_str(&error.to_string()))?;
    Ok(Pixels { size: [target.width, target.height], bytes })
}
