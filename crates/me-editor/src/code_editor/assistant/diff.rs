pub(crate) struct Diff {
    pub(crate) rows: Vec<Row>,
    pub(crate) added: usize,
    pub(crate) removed: usize,
    pub(crate) hunks: Vec<usize>,
}

pub(crate) struct Row {
    pub(crate) old: Option<usize>,
    pub(crate) new: Option<usize>,
    pub(crate) text: String,
}

impl Diff {
    pub(in crate::code_editor) fn hunk_at(&self, row: usize) -> Option<usize> {
        let line = self.rows.get(row)?;
        if line.old.is_some() && line.new.is_some() { return None; }
        self.hunks.partition_point(|&start| start <= row).checked_sub(1)
    }

    pub(super) fn between(before: &str, after: &str, start_line: usize) -> Self {
        let before: Vec<_> = before.lines().collect();
        let after: Vec<_> = after.lines().collect();
        let prefix = before.iter().zip(&after).take_while(|(old, new)| old == new).count();
        let suffix = before[prefix..].iter().rev().zip(after[prefix..].iter().rev()).take_while(|(old, new)| old == new).count();
        let old_end = before.len() - suffix;
        let new_end = after.len() - suffix;
        let middle = matching_lines(&before[prefix..old_end], &after[prefix..new_end]);
        let matches = (0..prefix).map(|i| (i, i))
            .chain(middle.into_iter().map(|(old, new)| (prefix + old, prefix + new)))
            .chain((0..=suffix).map(|i| (old_end + i, new_end + i)));

        let mut diff = Self { rows: Vec::with_capacity(before.len().max(after.len())), added: 0, removed: 0, hunks: Vec::new() };
        let (mut old, mut new) = (0, 0);
        for (old_match, new_match) in matches {
            if old != old_match || new != new_match {
                diff.hunks.push(diff.rows.len());
                diff.removed += old_match - old;
                diff.added += new_match - new;
                diff.rows.extend(before[old..old_match].iter().enumerate().map(|(i, text)| Row { old: Some(start_line + old + i), new: None, text: (*text).into() }));
                diff.rows.extend(after[new..new_match].iter().enumerate().map(|(i, text)| Row { old: None, new: Some(start_line + new + i), text: (*text).into() }));
            }
            if let Some(text) = before.get(old_match) {
                diff.rows.push(Row { old: Some(start_line + old_match), new: Some(start_line + new_match), text: (*text).into() });
            }
            (old, new) = (old_match + 1, new_match + 1);
        }
        diff
    }
}

const MAX_DISTANCE: usize = 256;
const MAX_COMPARED_BYTES: usize = 2 * 1024 * 1024;

struct Step {
    start: usize,
    end: usize,
    previous: usize,
}

// Myers search over the unmatched middle. A budget overrun leaves it as one replacement.
fn matching_lines(before: &[&str], after: &[&str]) -> Vec<(usize, usize)> {
    if before.is_empty() || after.is_empty() || before.len().abs_diff(after.len()) > MAX_DISTANCE { return Vec::new(); }
    let mut trace = vec![vec![Step { start: 0, end: 0, previous: 0 }]];
    let mut compared = 0;
    for distance in 1..=MAX_DISTANCE {
        let previous = &trace[distance - 1];
        let mut frontier = Vec::with_capacity(distance + 1);
        for index in 0..=distance {
            // Index i represents diagonal 2*i - distance. Advance the furthest predecessor.
            let delete = index == distance || (index > 0 && previous[index - 1].end >= previous[index].end);
            let parent = index - usize::from(delete);
            let start = previous[parent].end + usize::from(delete);
            let (mut old, mut new) = (start, start + distance - 2 * index);
            while let Some((&left, &right)) = before.get(old).zip(after.get(new)) {
                compared += 1 + if left.len() == right.len() { left.len() } else { 0 };
                if compared > MAX_COMPARED_BYTES { return Vec::new(); }
                if left != right { break; }
                old += 1;
                new += 1;
            }
            frontier.push(Step { start, end: old, previous: parent });
            if old == before.len() && new == after.len() {
                trace.push(frontier);
                return matched_path(&trace, index);
            }
        }
        trace.push(frontier);
    }
    Vec::new()
}

fn matched_path(trace: &[Vec<Step>], mut index: usize) -> Vec<(usize, usize)> {
    let mut matches = Vec::new();
    for distance in (1..trace.len()).rev() {
        let step = &trace[distance][index];
        matches.extend((step.start..step.end).rev().map(|old| (old, old + distance - 2 * index)));
        index = step.previous;
    }
    matches.reverse();
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_separate_changes_and_keeps_numbering_and_whitespace() {
        let diff = Diff::between("first\r\n\told  \r\nkeep\r\nlast\r\n", "first\n\tnew  \nextra\nkeep\n", 12);
        let rows: Vec<_> = diff.rows.iter().map(|row| (row.old, row.new, row.text.as_str())).collect();
        assert_eq!(rows, [
            (Some(12), Some(12), "first"),
            (Some(13), None, "\told  "),
            (None, Some(13), "\tnew  "),
            (None, Some(14), "extra"),
            (Some(14), Some(15), "keep"),
            (Some(15), None, "last"),
        ]);
        assert_eq!((diff.added, diff.removed), (2, 2));
        assert_eq!(diff.hunks, [1, 5]);
    }

    #[test]
    fn aligns_repeated_lines() {
        let diff = Diff::between("head\nsame\nout\nsame\ntail", "head\nsame\nsame\nin\ntail", 1);
        assert_eq!((diff.added, diff.removed), (1, 1));
        assert_eq!(diff.hunks, [2, 4]);
        let aligned = &diff.rows[3];
        assert_eq!((aligned.old, aligned.new, aligned.text.as_str()), (Some(4), Some(3), "same"));
    }

    #[test]
    fn handles_empty_inputs_and_trailing_newlines() {
        let added = Diff::between("", "two\nlines\n", 1);
        let removed = Diff::between("two\r\nlines\r\n", "", 1);
        let unchanged = Diff::between("same\r\n", "same\n", 1);
        assert_eq!((added.rows.len(), added.added, added.removed), (2, 2, 0));
        assert_eq!((removed.rows.len(), removed.added, removed.removed), (2, 0, 2));
        assert_eq!(added.hunks, [0]);
        assert_eq!(removed.hunks, [0]);
        assert_eq!(unchanged.rows.len(), 1);
        assert!(unchanged.hunks.is_empty());
        assert!(Diff::between("", "", 1).rows.is_empty());
    }

    #[test]
    fn keeps_common_edges_when_search_exceeds_budget() {
        let before = format!("first\n{}last", "old\n".repeat(MAX_DISTANCE));
        let after = format!("first\n{}last", "new\n".repeat(MAX_DISTANCE));
        let diff = Diff::between(&before, &after, 1);
        assert_eq!((diff.added, diff.removed), (MAX_DISTANCE, MAX_DISTANCE));
        assert_eq!(diff.hunks, [1]);
        assert_eq!((diff.rows[0].old, diff.rows[0].new), (Some(1), Some(1)));
        let last = diff.rows.last().unwrap();
        assert_eq!((last.old, last.new), (Some(MAX_DISTANCE + 2), Some(MAX_DISTANCE + 2)));
    }
}
