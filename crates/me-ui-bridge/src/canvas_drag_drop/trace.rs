use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CanvasDragCounters {
    pub begins: u32, pub drags: u32, pub ends: u32, pub cancels: u32,
    pub enters: u32, pub overs: u32, pub exits: u32, pub drops: u32, pub commits: u32,
}

impl CanvasDragDropSession {
    pub fn counters(&self, entity: Entity) -> CanvasDragCounters { self.counts.get(&entity).copied().unwrap_or_default() }
    pub fn take_trace(&mut self) -> Vec<String> { self.trace.drain(..).map(|(_, line)| line).collect() }

    pub fn trace_after(&self, sequence: &mut u64) -> impl Iterator<Item = &str> {
        let previous = if *sequence > self.trace_sequence { 0 } else { *sequence };
        *sequence = self.trace_sequence;
        self.trace.iter().filter(move |(sequence, _)| *sequence > previous).map(|(_, line)| line.as_str())
    }

    pub(super) fn push_trace(&mut self, line: String) {
        self.trace_sequence += 1;
        if self.trace.len() == 4096 { self.trace.pop_front(); }
        self.trace.push_back((self.trace_sequence, line));
    }

    pub(super) fn count_event(&mut self, event: &CanvasDragEvent) {
        let zone = event.drop_zone.unwrap_or(event.source).entity;
        let counter = match event.phase {
            CanvasDragPhase::BeginDrag => &mut self.counts.entry(event.source.entity).or_default().begins,
            CanvasDragPhase::Drag => &mut self.counts.entry(event.source.entity).or_default().drags,
            CanvasDragPhase::EndDrag => &mut self.counts.entry(event.source.entity).or_default().ends,
            CanvasDragPhase::DragCancel => &mut self.counts.entry(event.source.entity).or_default().cancels,
            CanvasDragPhase::DropEnter => &mut self.counts.entry(zone).or_default().enters,
            CanvasDragPhase::DropOver => &mut self.counts.entry(zone).or_default().overs,
            CanvasDragPhase::DropExit => &mut self.counts.entry(zone).or_default().exits,
            CanvasDragPhase::Drop => &mut self.counts.entry(zone).or_default().drops,
        };
        *counter = counter.saturating_add(1);
    }

    pub(super) fn record(&mut self, world: &World, event: &CanvasDragEvent) {
        let source = entity_name(world, event.source.entity);
        let target = event.drop_zone.map(|target| format!("{:?}", entity_name(world, target.entity))).unwrap_or_else(|| "None".into());
        let count = event.drop_count;
        let channel = &event.channel;
        let tag = &event.payload_tag;
        let qty = event.payload_quantity;
        let line = match event.phase {
            CanvasDragPhase::BeginDrag => format!("Canvas drag-begin: source={source:?} channel={channel:?} tag={tag:?} qty={qty} count={count}"),
            CanvasDragPhase::DropEnter => format!("Canvas drop-enter: target={target} source={source:?} channel={channel:?} count={count}"),
            CanvasDragPhase::DropExit => format!("Canvas drop-exit: target={target} source={source:?} count={count}"),
            CanvasDragPhase::Drop => format!("Canvas drop: target={target} source={source:?} channel={channel:?} tag={tag:?} qty={qty} count={count}"),
            CanvasDragPhase::EndDrag => format!("Canvas drag-end: source={source:?} outcome={:?} target={target} count={count}", event.outcome.unwrap()),
            CanvasDragPhase::DragCancel => format!("Canvas drag-cancel: source={source:?} reason={:?} count={count}", event.cancel_reason.unwrap()),
            _ => return,
        };
        self.push_trace(line);
    }

    pub fn step(&self, frame: &CanvasFrame, world: &World, step: usize, status: CanvasDragStatus) -> Vec<String> {
        type Components<'a> = (Entity, Option<&'a UiDragSource>, Option<&'a UiDropZone>, Option<&'a me_ecs::SceneRecordId>);
        let mut query = world.try_query_filtered::<Components, bevy_ecs::query::Or<(bevy_ecs::query::With<UiDragSource>, bevy_ecs::query::With<UiDropZone>)>>();
        let mut entities: Vec<_> = query.as_mut().into_iter().flat_map(|query| query.iter(world)).collect();
        if entities.is_empty() && self.states.is_empty() && self.deferred.is_empty() && self.counts.is_empty() { return Vec::new(); }
        me_base::sort::sort_by_key(&mut entities, |(entity, _, _, id)| (id.map(|id| id.0), frame.node(*entity).map(|node| node.root_index), *entity));
        let total = |read: fn(&CanvasDragCounters) -> u32| self.counts.values().map(read).fold(0u32, u32::saturating_add);
        let name = |entity: Option<Entity>| entity.map(|entity| format!("{:?}", entity_name(world, entity))).unwrap_or_else(|| "None".into());
        let mut lines = vec![format!("Canvas drag-step: step={step} capture={:?} active_source={} hover_target={} ghost_visible={} begins={} drops={} ends={} cancels={}",
            status.capture, name(status.active_source), name(status.hover_target), status.ghost_visible,
            total(|c| c.begins), total(|c| c.commits), total(|c| c.ends), total(|c| c.cancels))];
        for (entity, source, zone, _) in entities {
            let c = self.counters(entity);
            let name = entity_name(world, entity);
            if let Some(source) = source {
                lines.push(format!("Canvas drag-source: step={step} entity={name:?} enabled={} begins={} drags={} ends={} cancels={}", source.enabled && live_active(world, entity), c.begins, c.drags, c.ends, c.cancels));
            }
            if let Some(zone) = zone {
                lines.push(format!("Canvas drop-zone: step={step} entity={name:?} enabled={} hovered={} enters={} overs={} exits={} drops={}", zone.enabled && live_active(world, entity),
                    status.hover_target == Some(entity), c.enters, c.overs, c.exits, c.drops));
            }
        }
        lines
    }
}
