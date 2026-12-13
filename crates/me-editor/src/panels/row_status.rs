use super::*;

pub(super) fn strip(tree: &mut UiTree, id: &str, gap: f32) -> UiNodeId {
    tree.spawn(format!("{id}::statuses"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, height: Some(ROW_H), gap, align_items: Some(Align::Center),
        clip_children: true, hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
    })
}

fn caption(tree: &UiTree, node: UiNodeId) -> Option<&str> {
    let node = tree.get(node)?;
    if let WidgetKind::Label { text, .. } = &node.kind { return Some(text); }
    node.children.iter().find_map(|&child| caption(tree, child))
        .or_else(|| node.name.ends_with("::sg_badge").then_some("Sorting Group"))
}

/// Reserve space for the entity name, then spend the remaining width on whole badges and indentation.
pub(super) fn fit(tree: &mut UiTree, row: UiNodeId, strip: UiNodeId, indent: Option<UiNodeId>, width: f32, id: &str) {
    let badges = tree.get(strip).unwrap().children.clone();
    if badges.is_empty() { return; }
    let r = tree.get(row).unwrap();
    let gap = r.style.gap;
    let pad = r.style.pad.unwrap_or_default();
    let chrome: f32 = r.children.iter().filter(|&&node| Some(node) != indent)
        .filter_map(|&node| tree.get(node)?.style.width).sum();
    // One new gap for the strip; a second for the overflow count only if needed.
    let budget = (width - pad[0] - pad[2] - 2.0 * r.style.border_width - chrome
        - gap * r.children.len() as f32 - 32.0).max(0.0);
    let mut widths = Vec::with_capacity(badges.len());
    for &badge in &badges {
        let node = tree.get_mut(badge).unwrap();
        node.style.flex_shrink = 0.0;
        widths.push(node.style.width.unwrap_or_default());
    }
    let full = widths.iter().sum::<f32>() + gap * (badges.len() - 1) as f32;

    let mut used = full;
    if full > budget {
        let counter_width = kit::measure(&format!("+{}", badges.len()), 10.0, FontKind::Mono).ceil() + 4.0;
        let mut shown = 0;
        let mut strip_width = 0.0;
        for width in widths {
            let next = strip_width + if shown == 0 { width } else { gap + width };
            if next + gap + counter_width > budget { break; }
            strip_width = next;
            shown += 1;
        }
        used = strip_width + if shown > 0 { gap } else { 0.0 } + counter_width;
        let count = kit::text(tree, format!("{id}::more"), &format!("+{}", badges.len() - shown), 10.0, pk::MUTED, FontKind::Mono, Some(counter_width));
        let labels = badges[shown..].iter().filter_map(|&n| caption(tree, n)).collect::<Vec<_>>().join(", ");
        tree.get_mut(count).unwrap().accessible_label = Some(labels);
        tree.get_mut(strip).unwrap().style.width = Some(strip_width);
        if shown > 0 {
            tree.truncate_children(strip, shown);
            tree.add_child(row, strip);
        }
        tree.add_child(row, count);
    } else {
        tree.get_mut(strip).unwrap().style.width = Some(full);
        tree.add_child(row, strip);
    }
    if let Some(indent) = indent {
        let node = tree.get_mut(indent).unwrap();
        let original = node.style.width.unwrap_or_default();
        let available = (budget - used).max(0.0);
        if original > available {
            node.style.width = Some(available);
            node.style.clip_children = true;
        }
    }
}
