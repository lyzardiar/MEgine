//! MEngine v2 Layer-3 Dogfooded UI Kernel (`me-ui`) — PHYSICALLY ZERO ECS DEPENDENCY.
//!
//! Unifies in-game UI and the pure-Rust native editor (`me-editor`) on top of `me-gpu`:
//! - Incremental Flexbox/Grid layout via `taffy`
//! - Multi-script CJK/Latin/Emoji shaping + Windows IME via `cosmic-text`
//! - Analytical SDF rounded-rect / border / shadow rendering + `etagere` glyph atlas
//! - Single-window & multi-window floating `DockWorkspace`
//! - O(1) 100k-row `VirtualList` & `TreeView`
//! - OS Accessibility & AI UI automation tree via `accesskit`

pub mod auto_layout;
pub mod canvas_clip;
pub mod canvas_font;
pub mod canvas_group_math;
pub mod image_mask;
pub mod dock;
pub mod drag_drop;
mod dock_presets;
pub mod focus_nav;
pub mod icons;
pub mod paint;
pub mod rect_layout;
pub mod pointer;
pub mod scroll_math;
pub mod slider_math;
pub mod text;
pub mod rich_text;
pub mod text_links;
mod font_loader;
pub mod text_edit;
pub mod tree;
pub mod virtual_list_identity;
pub mod virtual_list_math;
pub mod widgets;
mod font_fallback;

pub use canvas_font::{CanvasFontCatalog, CanvasFontFace, CanvasFontFaceKey, CanvasFontQuery, MissingGlyphDiagnostic};
pub use canvas_group_math::{CanvasGroupSpec, EffectiveCanvasGroup, normalize_group_alpha, resolve_effective_group};
pub use dock::{DockDropZone, DockNode, DockTab, DockWorkspace, FloatingDockWindow, SplitAxis};
pub use paint::{PaintOutput, UiPainter, ViewportSlotRect};
pub use pointer::SelectableVisualState;
pub use rich_text::{MAX_LINK_ID_BYTES, ParsedLinkSpan, ParsedRichText, RichTextDiagnostic, RichTextDiagnosticCode, RichTextRun, RichTextStyle, escape_rich_text, parse_rich_text, rich_text_wrappers};
pub use rich_text::{InlineSpriteBinding, MAX_INLINE_SPRITE_ALT_BYTES, MAX_INLINE_SPRITE_BINDINGS, MAX_INLINE_SPRITE_KEY_BYTES, MAX_INLINE_SPRITES, ParsedInlineSprite, parse_inline_sprites, parse_rich_text_with_sprites};
pub use text::{CachedLayout, CanvasTextLayout, CanvasTextStyle, FontKind, RichTextGlyph, ShapedTextMetrics, TextAlign, TextAlignV, TextEngine, TextRun};
pub use text::{CanvasInlineSprite, CanvasRichTextItem};
pub use text::{CanvasVisibleAtom, CanvasVisibleAtomKind, CanvasVisibleLine, CanvasVisibleOverflow, CanvasVisibleText};
pub use text_edit::{CharSpan, TextEditLayout, TextEditLine};
pub use text_links::{LinkHitSegment, hit_link, link_hit_segments};
pub use tree::{Align, FlexDir, UiNode, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
pub use virtual_list_identity::VirtualRowKey;
pub use virtual_list_math::{VirtualListMetrics, VirtualListPadding};
pub use widgets::{Theme, UiEvent, UiInputRouter, VirtualListState};

pub mod dropdown_layout;
