use serde_json::Value;

pub(super) struct Track {
    setup: Vec<usize>,
    keys: Vec<(f32, Vec<usize>)>,
}

impl Track {
    pub(super) fn parse(raw: Option<&Value>, names: &[String]) -> Result<Self, String> {
        let setup = (0..names.len()).collect::<Vec<_>>();
        let mut track = Self {
            setup,
            keys: Vec::new(),
        };
        let Some(raw) = raw else { return Ok(track) };
        let keys = raw.as_array().ok_or("Invalid Spine draw order timeline")?;
        if keys.len().saturating_mul(names.len().max(1)) > 131072 {
            return Err("Spine draw order timeline exceeds sampling limits".into());
        }
        if names.iter().collect::<std::collections::HashSet<_>>().len() != names.len() {
            return Err("Ambiguous Spine slot names".into());
        }
        let mut previous = 0.;
        for key in keys {
            previous = super::time(key, previous)?;
            let permutation = match key.get("offsets") {
                None | Some(Value::Null) => track.setup.clone(),
                Some(offsets) => Self::permutation(names, offsets)?,
            };
            track.keys.push((previous, permutation));
        }
        Ok(track)
    }

    fn permutation(names: &[String], offsets: &Value) -> Result<Vec<usize>, String> {
        let mut destinations = vec![None; names.len()];
        let mut moved = vec![false; names.len()];
        let mut previous = None;
        for entry in offsets.as_array().ok_or("Invalid Spine draw offsets")? {
            let slot = entry["slot"].as_str().ok_or("Missing Spine draw slot")?;
            let src = names
                .iter()
                .position(|n| n == slot)
                .ok_or("Unknown Spine draw slot")?;
            if previous.is_some_and(|i| src <= i) {
                return Err("Unordered or repeated Spine draw slot".into());
            }
            previous = Some(src);
            let offset = entry["offset"]
                .as_i64()
                .ok_or("Invalid Spine draw offset")?;
            let dest = (src as i64)
                .checked_add(offset)
                .and_then(|d| usize::try_from(d).ok())
                .and_then(|d| destinations.get_mut(d))
                .ok_or("Spine draw offset outside slots")?;
            if dest.replace(src).is_some() {
                return Err("Duplicate Spine draw destination".into());
            }
            moved[src] = true;
        }
        let mut remaining = (0..names.len()).filter(|&src| !moved[src]);
        destinations
            .into_iter()
            .map(|dest| {
                dest.or_else(|| remaining.next())
                    .ok_or_else(|| "Incomplete Spine draw order".to_owned())
            })
            .collect()
    }

    pub(super) fn end(&self) -> f32 {
        self.keys.last().map_or(0., |k| k.0)
    }

    pub(super) fn at(&self, t: f32) -> &[usize] {
        let i = self.keys.partition_point(|k| k.0 <= t);
        i.checked_sub(1).map_or(&self.setup, |i| &self.keys[i].1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names() -> Vec<String> {
        ["a", "b", "c", "d", "e"].map(String::from).to_vec()
    }

    #[test]
    fn offsets_refer_to_setup_and_seeking_restores_order() {
        let keys = json!([
            {"time":1,"offsets":[{"slot":"a","offset":3},{"slot":"d","offset":-2}]},
            {"time":2,"offsets":[{"slot":"b","offset":3}]},
            {"time":3}
        ]);
        let track = Track::parse(Some(&keys), &names()).unwrap();
        assert_eq!(track.end(), 3.);
        for (t, expected) in [
            (3., [0, 1, 2, 3, 4]),
            (1., [1, 3, 2, 0, 4]),
            (2., [0, 2, 3, 4, 1]),
            (0., [0, 1, 2, 3, 4]),
        ] {
            assert_eq!(track.at(t), expected);
        }
        let keys = json!([{}, {"offsets":[{"slot":"b","offset":3}]},{"time":1,"offsets":[]}]);
        let track = Track::parse(Some(&keys), &names()).unwrap();
        assert_eq!(track.at(0.), [0, 2, 3, 4, 1]);
        assert_eq!(track.at(1.), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn malformed_orders_fail_before_sampling() {
        for offsets in [
            json!([{"slot":"a","offset":-1}]),
            json!([{"slot":"e","offset":1}]),
            json!([{"slot":"x","offset":0}]),
            json!([{"slot":"a","offset":0.5}]),
            json!([{"slot":"a","offset":0},{"slot":"a","offset":1}]),
            json!([{"slot":"a","offset":1},{"slot":"b","offset":0}]),
            json!([{"slot":"c","offset":0},{"slot":"a","offset":0}]),
        ] {
            assert!(Track::parse(Some(&json!([{"offsets":offsets}])), &names()).is_err());
        }
        for keys in [
            json!([{"time":1},{}]),
            json!([{"time":-1}]),
            json!([{"time":"1"}]),
        ] {
            assert!(Track::parse(Some(&keys), &names()).is_err());
        }
    }
}
