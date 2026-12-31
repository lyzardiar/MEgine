use me_base::rect_layout::CanvasViewport;

#[derive(Clone, Copy)]
pub(super) struct WebCanvasView {
    pub viewport: CanvasViewport,
    #[cfg(feature = "ui")]
    pub safe_fractions: [f64; 4],
}

#[cfg(feature = "ui")]
impl WebCanvasView {
    pub fn canvas_view(self, scene: &me_render::ExtractedScene, limit: u32) -> me_ui_bridge::CanvasView {
        use me_ui_bridge::{CanvasView, SafeAreaInsets, ScreenOrientation};
        let [width, height] = self.viewport.target_size;
        let [left, top, right, bottom] = std::array::from_fn(|edge| {
            let size = if edge % 2 == 0 { width } else { height };
            (self.safe_fractions[edge] * f64::from(size)) as f32
        });
        CanvasView::from_extracted(crate::pointer_input::WEB_VIEW, self.viewport, scene, limit)
            .with_safe_area(SafeAreaInsets { left, top, right, bottom }, ScreenOrientation::from_size(self.viewport.target_size))
    }
}

#[cfg(feature = "ui")]
mod browser {
    use crate::safe_area_intersection::overlapping_insets;
    use std::{cell::Cell, rc::Rc};
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{DomRect, HtmlElement, ResizeObserver, Window};

    #[derive(Clone, Copy, Default)]
    struct SafeBounds {
        size: [f64; 2],
        edges: [f64; 4],
    }

    pub(in crate::runner) struct SafeAreaProbe {
        root: HtmlElement,
        observer: ResizeObserver,
        _on_resize: Closure<dyn FnMut()>,
        bounds: Rc<Cell<SafeBounds>>,
    }

    impl SafeAreaProbe {
        pub fn install(window: &Window) -> Option<Self> {
            let document = window.document()?;
            let create = || document.create_element("div").ok()?.dyn_into::<HtmlElement>().ok();
            let root = create()?;
            root.style().set_css_text("position:fixed;inset:0;visibility:hidden;pointer-events:none;overflow:hidden;");
            let mut gauges = Vec::with_capacity(4);
            for edge in ["left", "top", "right", "bottom"] {
                let gauge = create()?;
                gauge.style().set_css_text(&format!("position:absolute;height:1px;width:env(safe-area-inset-{edge},0px);"));
                root.append_child(&gauge).ok()?;
                gauges.push(gauge);
            }
            let bounds = Rc::new(Cell::new(SafeBounds::default()));
            let measure = {
                let (root, gauges, bounds) = (root.clone(), gauges.clone(), Rc::clone(&bounds));
                move || {
                    let rect = root.get_bounding_client_rect();
                    bounds.set(SafeBounds { size: [rect.width(), rect.height()],
                        edges: std::array::from_fn(|edge| gauges[edge].get_bounding_client_rect().width()) });
                }
            };
            let on_resize = Closure::<dyn FnMut()>::new(measure.clone());
            let observer = ResizeObserver::new(on_resize.as_ref().unchecked_ref()).ok()?;
            document.document_element()?.append_child(&root).ok()?;
            measure();
            observer.observe(&root);
            // Rotations may swap equal-sized opposing edges without resizing the viewport.
            for gauge in &gauges { observer.observe(gauge); }
            Some(Self { root, observer, _on_resize: on_resize, bounds })
        }

        pub fn fractions(&self, rect: &DomRect) -> [f64; 4] {
            let SafeBounds { size, edges } = self.bounds.get();
            overlapping_insets(size, edges, [rect.x(), rect.y(), rect.width(), rect.height()])
        }
    }

    impl Drop for SafeAreaProbe {
        fn drop(&mut self) {
            self.observer.disconnect();
            self.root.remove();
        }
    }
}

#[cfg(feature = "ui")]
pub(super) use browser::SafeAreaProbe;
