//! MEngine v2 Layer-3 Dogfooded UI Kernel (`me-ui`) — PHYSICALLY ZERO ECS DEPENDENCY.
//!
//! Unifies in-game UI and the pure-Rust native editor (`me-editor`) on top of `me-gpu`:
//! - Incremental Flexbox/Grid layout via `taffy`
//! - Multi-script text via cosmic-text or the browser's Canvas 2D context
//! - Analytical SDF rounded-rect / border / shadow rendering + `etagere` glyph atlas
//! - Single-window & multi-window floating `DockWorkspace`
//! - O(1) 100k-row `VirtualList` & `TreeView`
//! - OS Accessibility & AI UI automation tree via `accesskit`

pub mod auto_layout;
pub mod canvas_clip;
#[cfg(feature = "font")]
pub mod canvas_font;
#[cfg(not(feature = "font"))]
#[path = "canvas_font_stub.rs"]
pub mod canvas_font;
pub use me_base::canvas_group_math;
pub use me_base::drag_drop;
pub use me_base::rect_layout;
pub mod safe_area;
pub use me_base::slider_math;
pub use me_base::virtual_list_identity;
pub use me_base::virtual_list_math;
pub mod image_mask;
pub mod dock;
mod dock_presets;
pub mod focus_nav;
pub mod icons;
pub mod paint;
pub mod pointer;
pub mod scroll_math;
#[cfg(any(feature = "font", all(feature = "browser-font", target_arch = "wasm32")))]
pub mod text;
#[cfg(not(any(feature = "font", all(feature = "browser-font", target_arch = "wasm32"))))]
#[path = "text_stub.rs"]
pub mod text;
pub mod rich_text;
pub mod text_links;
#[cfg(feature = "font")]
mod font_loader;
pub mod text_edit;
pub mod tree;
pub mod widgets;
#[cfg(feature = "font")]
mod font_fallback;

pub use canvas_font::{CanvasFontCatalog, CanvasFontFace, CanvasFontFaceKey, CanvasFontQuery, MissingGlyphDiagnostic};
pub use canvas_group_math::{CanvasGroupSpec, EffectiveCanvasGroup, normalize_group_alpha, resolve_effective_group};
pub use dock::{DockDropZone, DockNode, DockTab, DockWorkspace, FloatingDockWindow, MAX_INSPECTOR_TABS, SplitAxis, is_inspector_tab_id};
pub use paint::{PaintOutput, UiPainter, ViewportSlotRect};
pub use pointer::SelectableVisualState;
pub use rich_text::{MAX_LINK_ID_BYTES, ParsedLinkSpan, ParsedRichText, RichTextDiagnostic, RichTextDiagnosticCode, RichTextRun, RichTextStyle, escape_rich_text, parse_rich_text, rich_text_wrappers};
pub use rich_text::{InlineSpriteBinding, MAX_INLINE_SPRITE_ALT_BYTES, MAX_INLINE_SPRITE_BINDINGS, MAX_INLINE_SPRITE_KEY_BYTES, MAX_INLINE_SPRITES, ParsedInlineSprite, parse_inline_sprites, parse_rich_text_with_sprites};
pub use text::{CachedLayout, CanvasTextLayout, CanvasTextStyle, FontKind, RichTextGlyph, SdfGlyphQuad, ShapedTextMetrics, TextAlign, TextAlignV, TextEngine, TextRun};
#[cfg(feature = "font")]
pub use text::{CANONICAL_EM_HEIGHT, SDF_PADDING, SDF_PX_RANGE, SdfGlyphBitmap, generate_mtsdf_glyph};
pub use text::{CanvasInlineSprite, CanvasRichTextItem};
pub use text::{CanvasVisibleAtom, CanvasVisibleAtomKind, CanvasVisibleLine, CanvasVisibleOverflow, CanvasVisibleText};
pub use text_edit::{CharSpan, TextEditLayout, TextEditLine};
pub use text_links::{LinkHitSegment, hit_link, link_hit_segments};
pub use tree::{Align, FlexDir, SnapshotNode, UiNode, UiNodeId, UiRect, UiStyle, UiSubtreeSnapshot, UiTree, WidgetKind};
pub use virtual_list_identity::VirtualRowKey;
pub use virtual_list_math::{VirtualListMetrics, VirtualListPadding};
pub use widgets::{Theme, UiEvent, UiInputRouter, VirtualListState};

pub mod dropdown_layout;
