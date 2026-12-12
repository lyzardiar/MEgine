//! Optional A/B probe. Uses real text shaping and no GPU or project assets.

use super::*;
use std::time::{Duration, Instant};

fn editor(engine: &mut TextEngine, text: &str) -> Arc<CachedLayout> {
    engine.shape_cached(text, 12.0, FontKind::Sans, 190.0, 20.0, LayoutMode::Widget)
}

fn canvas(engine: &mut TextEngine, text: &str) -> Arc<CachedLayout> {
    let mode = LayoutMode::Canvas { line_height_bits: 18.0_f32.to_bits(), wrap: false, edit: false };
    engine.shape_cached(text, 14.0, FontKind::Sans, 0.0, 0.0, mode)
}

#[test]
#[ignore = "CPU-only before/after scroll probe"]
fn text_layout_cache_scroll_pressure_probe() {
    const ROWS: usize = 24;
    const PAGES: usize = 220;
    let mut engine = TextEngine::new();
    let mut title = editor(&mut engine, "Project");
    let canvas_title = canvas(&mut engine, "场景标题");
    // Warm both domains to reproduce the mixed-domain threshold before the first timed page.
    for row in 0..MAX_LAYOUT_CACHE_ENTRIES / 2 {
        editor(&mut engine, &format!("Warm asset {row:05}"));
        canvas(&mut engine, &format!("World label {row:05}"));
    }
    let mut timings = Vec::with_capacity(PAGES);
    let mut hot_hits = 0;
    let mut overlap_hits = 0;
    let mut overlap: Option<(String, Arc<CachedLayout>)> = None;
    let mut oldest = None;
    let mut peak = engine.layout_cache.len();
    for page in 0..PAGES {
        let start = Instant::now();
        let current = editor(&mut engine, "Project");
        hot_hits += usize::from(Arc::ptr_eq(&title, &current));
        title = current;
        if let Some((name, old)) = &overlap {
            overlap_hits += usize::from(Arc::ptr_eq(old, &editor(&mut engine, name)));
        }
        for row in 0..ROWS {
            let name = format!("Scene Asset {page:04}-{row:02}");
            let shaped = editor(&mut engine, &name);
            if page == 0 && row == 0 { oldest = Some((name.clone(), Arc::clone(&shaped))); }
            if row == ROWS - 1 { overlap = Some((name, shaped)); }
        }
        timings.push(start.elapsed());
        peak = peak.max(engine.layout_cache.len());
    }
    let kept = |engine: &mut TextEngine, row: Option<(String, Arc<CachedLayout>)>| {
        row.is_some_and(|(name, expected)| Arc::ptr_eq(&expected, &editor(engine, &name)))
    };
    let recent_page_hit = kept(&mut engine, overlap);
    let oldest_page_hit = kept(&mut engine, oldest);
    let canvas_title_hit = Arc::ptr_eq(&canvas_title, &canvas(&mut engine, "场景标题"));
    timings.sort_unstable();
    let ms = |duration: Duration| duration.as_secs_f64() * 1000.0;
    eprintln!("text cache scroll pressure: pages={PAGES} rows_per_page={ROWS} hot_title_hits={hot_hits}/{PAGES} \
        overlap_hits={overlap_hits}/{} recent_page_hit={recent_page_hit} oldest_page_hit={oldest_page_hit} \
        canvas_title_hit={canvas_title_hit} cache_peak={peak} page_p50_ms={:.4} page_p95_ms={:.4} page_max_ms={:.4}",
        PAGES - 1, ms(timings[PAGES / 2]), ms(timings[(PAGES * 95).div_ceil(100) - 1]), ms(*timings.last().unwrap()));
}
