use super::{CASES, MARKER, VerifyResult, ensure};
use std::{collections::BTreeMap, fs, path::Path};

type Traces = BTreeMap<String, Vec<String>>;

pub(super) fn trace_line(line: &str) -> bool {
    let Some((kind, _)) = line.strip_prefix("Canvas ").and_then(|line| line.split_once(':')) else { return false; };
    matches!(kind, "focus" | "click" | "cancel" | "drag-begin" | "drop-enter" | "drop-exit" | "drop" | "drag-end" | "drag-cancel" | "drag-abort" | "drag-step" | "drag-source" | "drop-zone" | "text")
}

pub(super) fn drag_event(line: &str) -> bool {
    let Some((kind, _)) = line.strip_prefix("Canvas ").and_then(|line| line.split_once(':')) else { return false; };
    matches!(kind, "drag-begin" | "drop-enter" | "drop-exit" | "drop" | "drag-end" | "drag-cancel" | "drag-abort")
}

pub(super) fn write_traces(out: &Path, raw: &str) -> Result<Traces, Box<dyn std::error::Error>> {
    let mut traces = Traces::new();
    let mut current = None;
    for line in raw.lines() {
        if let Some(name) = line.strip_prefix(MARKER) {
            ensure(!name.is_empty() && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'), format!("invalid replay ID {name:?}"))?;
            ensure(traces.insert(name.to_owned(), Vec::new()).is_none(), format!("duplicate replay ID {name}"))?;
            current = Some(name);
        } else if let Some(name) = current && trace_line(line) {
            traces.get_mut(name).unwrap().push(line.to_owned());
        }
    }
    for (name, trace) in &traces {
        let log = trace.join("\n") + "\n";
        fs::write(out.join(format!("{name}.log")), log)?;
    }
    Ok(traces)
}

pub(super) fn verify_traces(traces: &Traces, minimal: bool, dd01_only: bool) -> VerifyResult {
    let get = |name: &str| traces.get(name).ok_or_else(|| format!("missing trace {name}"));
    if minimal {
        let trace = get("minimum")?;
        return verify("minimum", trace);
    }
    let cases = if dd01_only { &CASES[..1] } else { &CASES };
    for &case in cases {
        let wide = get(&format!("{case}-720p"))?;
        let small = get(&format!("{case}-540p"))?;
        verify(case, wide)?;
        verify(case, small)?;
        equal(&format!("{case} Editor 720p vs 540p"), wide, small)?;
    }
    if dd01_only { return Ok(()); }
    equal("DD-06 RON vs binary", get("dd01-720p")?, get("dd06-bin")?)?;
    verify("dd07-second-play", get("dd07-second-play")?)?;
    for version in ["v18", "v19"] {
        let legacy = get(&format!("legacy-{version}"))?;
        ensure(!legacy.is_empty() && !legacy.iter().any(|line| drag_event(line) || line.starts_with("Canvas drag-step:") || line.starts_with("Canvas drag-source:") || line.starts_with("Canvas drop-zone:")),
            format!("DD-06 {version} did not replay or added drag/drop trace lines"))?;
        equal(&format!("DD-06 {version} original vs migrated"), legacy, get(&format!("legacy-{version}-migrated"))?)?;
    }
    Ok(())
}

fn equal(label: &str, lhs: &[String], rhs: &[String]) -> VerifyResult {
    let limit = lhs.len().max(rhs.len());
    if let Some(index) = (0..limit).find(|&i| lhs.get(i) != rhs.get(i)) {
        return Err(format!("{label}: first difference on line {} ({} vs {} lines)\nleft: {:?}\nright: {:?}", index + 1, lhs.len(), rhs.len(), lhs.get(index), rhs.get(index)).into());
    }
    Ok(())
}

fn verify(case: &str, trace: &[String]) -> VerifyResult {
    let log = Case { name: case, trace };
    let last = match case {
        "minimum" => {
            log.ordered(&["click: button=\"Source_Potion\" count=1", "cancel: reason=DragCapture", "drag-begin:", "drop-enter: target=\"DropZone_Equip\"", "drop: target=\"DropZone_Equip\"", "outcome=Committed target=\"DropZone_Equip\""])?;
            log.state(3, &["capture=Idle", "begins=0", "ghost_visible=false"])?;
            log.state(5, &["capture=DragCapture", "ghost_visible=true"])?;
            6
        }
        "dd01" => {
            // Event count is the receiver's committed drop count. The source
            // begin counter is checked in the step snapshots.
            log.exact_events(&["click: button=\"Source_Potion\" count=1", "cancel: reason=DragCapture", "drag-begin: source=\"Source_Potion\" channel=\"item\" tag=\"hp_potion\" qty=3 count=0",
                "drop-enter: target=\"DropZone_Bag\" source=\"Source_Potion\" channel=\"item\" count=0", "drop-exit: target=\"DropZone_Bag\" source=\"Source_Potion\" count=0",
                "drop-enter: target=\"DropZone_Equip\" source=\"Source_Potion\" channel=\"item\" count=0", "drop: target=\"DropZone_Equip\" source=\"Source_Potion\" channel=\"item\" tag=\"hp_potion\" qty=3 count=1",
                "drag-end: source=\"Source_Potion\" outcome=Committed target=\"DropZone_Equip\" count=1"])?;
            log.state(3, &["begins=0", "ghost_visible=false"])?;
            log.state(5, &["capture=DragCapture", "begins=1", "drops=0", "ghost_visible=true"])?;
            log.state(7, &["hover_target=\"DropZone_Equip\"", "drops=0", "ghost_visible=true"])?;
            log.state(8, &["begins=1", "drops=1", "ends=1", "cancels=0"])?;
            log.counts(8, "drag-source", "Source_Potion", "begins=1 drags=3 ends=1 cancels=0")?;
            log.zone(8, "DropZone_Bag", [1, 1, 1, 0])?;
            log.zone(8, "DropZone_Equip", [1, 2, 0, 1])?;
            8
        }
        "dd02" => {
            log.ordered(&["outcome=RejectedChannelMismatch", "drop-enter: target=\"DropZone_NestedOuter\"", "drop-exit: target=\"DropZone_NestedOuter\"",
                "drop-enter: target=\"DropZone_NestedInner\"", "drop: target=\"DropZone_NestedInner\"", "outcome=Committed target=\"DropZone_NestedInner\"",
                "outcome=RejectedSelfDrop", "drop-enter: target=\"DropZone_Bag\"", "drop-exit: target=\"DropZone_Bag\"", "outcome=RejectedNoTarget"])?;
            for entity in ["DropZone_QuestOnly", "Slot_SelfCombo", "DropZone_Equip"] { log.zone(16, entity, [0; 4])?; }
            log.counts(16, "drop-zone", "DropZone_NestedOuter", "exits=1 drops=0")?;
            16
        }
        "dd03" => {
            log.ordered(&["outcome=RejectedNoTarget", "drop-enter: target=\"DropZone_Bag\"", "drop-exit: target=\"DropZone_Bag\"",
                "outcome=RejectedNoTarget", "click: button=\"Source_Potion\" count=1"])?;
            log.state(3, &["capture=Idle", "ghost_visible=false"])?;
            log.state(6, &["capture=DragCapture", "hover_target=None", "ghost_visible=true"])?;
            log.state(8, &["capture=Idle", "ghost_visible=false"])?;
            10
        }
        "dd04" => {
            log.ordered(&["drop-enter: target=\"DropZone_Equip\"", "drop-exit: target=\"DropZone_Equip\"", "drop-enter: target=\"DropZone_Bag\"",
                "cancel: reason=ReceiverInvalid", "drop-exit: target=\"DropZone_Bag\"", "drag-cancel: source=\"Source_Potion\"",
                "drag-begin: source=\"Source_TempScroll\"", "drop-enter: target=\"DropZone_Bag\"", "cancel: reason=ReceiverInvalid",
                "drop-exit: target=\"DropZone_Bag\"", "drag-abort: source=\"<despawned>\" reason=ReceiverInvalid"])?;
            log.state(3, &["capture=DragCapture", "hover_target=\"DropZone_Bag\""])?;
            log.counts(3, "drop-zone", "DropZone_Bag", "enters=1 overs=1 exits=0 drops=0")?;
            log.step_events(4, &["cancel: reason=ReceiverInvalid", "drop-exit: target=\"DropZone_Bag\" source=\"Source_Potion\" count=0", "drag-cancel: source=\"Source_Potion\" reason=ReceiverInvalid count=0"])?;
            log.step_events(9, &["cancel: reason=ReceiverInvalid", "drop-exit: target=\"DropZone_Bag\" source=\"<despawned>\" count=0", "drag-abort: source=\"<despawned>\" reason=ReceiverInvalid"])?;
            for step in [4, 5, 9, 10] { log.state(step, &["capture=SuppressedUntilRelease", "active_source=None", "hover_target=None", "ghost_visible=false"])?; }
            for step in [5, 6, 10, 11] { log.step_events(step, &[])?; }
            log.state(6, &["capture=Idle", "ghost_visible=false"])?;
            log.counts(6, "drag-source", "Source_Potion", "begins=1 drags=1 ends=0 cancels=1")?;
            log.zone(11, "DropZone_Bag", [2, 2, 2, 0])?;
            log.zone(11, "DropZone_Equip", [1, 1, 1, 0])?;
            log.none("click:")?;
            log.none("drop:")?;
            log.none("drag-cancel: source=\"Source_TempScroll\"")?;
            11
        }
        "dd05" => {
            log.ordered(&["cancel: reason=ScrollCapture", "cancel: reason=DragCapture", "drag-begin: source=\"Slot_ScrollSword\"", "drop: target=\"DropZone_Equip\"", "outcome=Committed target=\"DropZone_Equip\""])?;
            log.state(2, &["capture=ScrollCapture", "begins=0", "ghost_visible=false"])?;
            log.state(7, &["capture=DragCapture", "ghost_visible=true"])?;
            log.none("click: button=\"Slot_ScrollSword\"")?;
            9
        }
        "dd07-second-play" => {
            log.state(0, &["capture=Idle", "begins=0", "drops=0", "ends=0", "cancels=0", "ghost_visible=false"])?;
            log.ordered(&["click: button=\"Source_Potion\" count=1"])?;
            log.none("drag-begin:")?;
            2
        }
        _ => return Err(format!("unknown replay {case}").into()),
    };
    for step in 0..=last { log.state(step, &[])?; }
    log.state(last, &["capture=Idle", "active_source=None", "hover_target=None", "ghost_visible=false"])
}

struct Case<'a> { name: &'a str, trace: &'a [String] }

impl Case<'_> {
    fn events(&self) -> impl Iterator<Item = &str> {
        self.trace.iter().map(String::as_str).filter(|line| drag_event(line) || line.starts_with("Canvas click:") || line.starts_with("Canvas cancel:"))
    }

    fn exact_events(&self, expected: &[&str]) -> VerifyResult {
        let actual: Vec<_> = self.events().map(|line| line.strip_prefix("Canvas ").unwrap()).collect();
        ensure(actual == expected, format!("{}: expected events {expected:#?}; got {actual:#?}", self.name))
    }

    fn step_events(&self, step: usize, expected: &[&str]) -> VerifyResult {
        let previous = format!("Canvas drag-step: step={} ", step - 1);
        let current = format!("Canvas drag-step: step={step} ");
        let start = self.trace.iter().position(|line| line.starts_with(&previous)).ok_or_else(|| format!("{}: missing {previous}", self.name))?;
        let end = self.trace.iter().position(|line| line.starts_with(&current)).ok_or_else(|| format!("{}: missing {current}", self.name))?;
        ensure(start < end, format!("{}: out-of-order step {step}", self.name))?;
        let name = format!("{} step {step}", self.name);
        Case { name: &name, trace: &self.trace[start + 1..end] }.exact_events(expected)
    }

    fn ordered(&self, expected: &[&str]) -> VerifyResult {
        let mut events = self.events();
        for token in expected {
            ensure(events.any(|line| line.contains(token)), format!("{}: missing or out-of-order event {token}", self.name))?;
        }
        Ok(())
    }

    fn none(&self, token: &str) -> VerifyResult {
        ensure(!self.trace.iter().any(|line| line.starts_with(&format!("Canvas {token}"))), format!("{}: unexpected event {token}", self.name))
    }

    fn state(&self, step: usize, fields: &[&str]) -> VerifyResult {
        let prefix = format!("Canvas drag-step: step={step} ");
        let mut rows = self.trace.iter().filter(|line| line.starts_with(&prefix));
        let row = rows.next().ok_or_else(|| format!("{}: missing {prefix}", self.name))?;
        ensure(rows.next().is_none() && fields.iter().all(|field| row.split_ascii_whitespace().any(|word| word == *field)),
            format!("{}: expected {fields:?} in a single {prefix}row; got {row}", self.name))
    }

    fn counts(&self, step: usize, kind: &str, entity: &str, expected: &str) -> VerifyResult {
        let prefix = format!("Canvas {kind}: step={step} entity={entity:?} ");
        let mut rows = self.trace.iter().filter(|line| line.starts_with(&prefix));
        let row = rows.next().ok_or_else(|| format!("{}: missing {prefix}", self.name))?;
        ensure(rows.next().is_none() && row.ends_with(expected), format!("{}: expected {expected} in a single {prefix}row; got {row}", self.name))
    }

    fn zone(&self, step: usize, entity: &str, [enters, overs, exits, drops]: [u32; 4]) -> VerifyResult {
        self.counts(step, "drop-zone", entity, &format!("enters={enters} overs={overs} exits={exits} drops={drops}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_comparison_preserves_order_and_multiplicity() {
        let one = String::from("Canvas click: button=\"Source_Potion\" count=1");
        let two = String::from("Canvas drag-begin: source=\"Source_Potion\"");
        assert!(equal("same", &[one.clone(), two.clone()], &[one.clone(), two.clone()]).is_ok());
        assert!(equal("reordered", &[one.clone(), two.clone()], &[two, one.clone()]).is_err());
        assert!(equal("duplicate", std::slice::from_ref(&one), &[one.clone(), one.clone()]).is_err());
    }

    #[test]
    fn checkpoint_requires_one_row_and_an_exact_field() {
        let pending = String::from("Canvas drag-step: step=3 capture=ButtonPending begins=10 ghost_visible=false");
        let trace = [pending.clone()];
        let log = Case { name: "checkpoint", trace: &trace };
        assert!(log.state(3, &["begins=10", "ghost_visible=false"]).is_ok());
        assert!(log.state(3, &["begins=1"]).is_err());
        assert!(log.state(2, &[]).is_err());
        let trace = [pending.clone(), pending];
        assert!((Case { name: "duplicate", trace: &trace }).state(3, &[]).is_err());
    }
}
