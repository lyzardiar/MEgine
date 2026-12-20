//! Sample sparse attachment offsets relative to immutable setup coordinates.
use super::{Target, charge, index, positions, scalar, visit};
use crate::external_projects::cocos::preview::native_spine::curves::Curve;
use serde_json::Value;

pub(in super::super) struct Track(Vec<Attachment>);

struct Attachment {
    owner: usize,
    slot: String,
    name: String,
    // Each entry identifies a writable x or y in the original vertex stream.
    setup: Vec<(usize, f64)>,
    keys: Vec<Key>,
}

struct Key {
    time: f32,
    curve: Curve,
    offset: usize,
    deltas: Vec<f64>,
}

impl Key {
    fn delta(&self, coordinate: usize) -> f64 {
        coordinate
            .checked_sub(self.offset)
            .and_then(|i| self.deltas.get(i))
            .copied()
            .unwrap_or(0.)
    }
}

impl Attachment {
    fn parse(
        target: Target<'_>,
        frames: &Value,
        bones: usize,
        remaining: &mut usize,
    ) -> Result<Self, String> {
        let vertices = target.geometry["vertices"]
            .as_array()
            .ok_or("Missing Spine deform geometry")?;
        charge(remaining, vertices.len())?;
        let setup = positions(target.geometry, vertices, bones)?
            .into_iter()
            .map(|i| Ok((i, scalar(&vertices[i])?)))
            .collect::<Result<Vec<_>, String>>()?;
        let frames = frames
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or("Invalid Spine deform keys")?;
        charge(remaining, frames.len())?;
        let mut keys = Vec::with_capacity(frames.len());
        let mut previous = 0.;
        for frame in frames {
            let time = frame.get("time").map(scalar).transpose()?.unwrap_or(0.);
            if !frame.is_object() || time < previous {
                return Err("Unordered or invalid Spine deform key".into());
            }
            previous = time;
            let (offset, deltas) = if let Some(raw) = frame.get("vertices") {
                let values = raw.as_array().ok_or("Invalid Spine deform deltas")?;
                charge(remaining, values.len())?;
                let offset = frame.get("offset").map(index).transpose()?.unwrap_or(0);
                if !setup
                    .len()
                    .checked_sub(offset)
                    .is_some_and(|n| values.len() <= n)
                {
                    return Err("Spine deform outside vertex coordinates".into());
                }
                let deltas = values.iter().map(scalar).collect::<Result<Vec<_>, _>>()?;
                (offset, deltas)
            } else {
                (0, Vec::new())
            };
            keys.push(Key {
                time: time as f32,
                curve: Curve::parse(frame)?,
                offset,
                deltas,
            });
        }
        Ok(Self {
            owner: target.owner,
            slot: target.slot.to_owned(),
            name: target.name.to_owned(),
            setup,
            keys,
        })
    }

    fn apply(&self, data: &mut Value, t: f32) -> Result<(), String> {
        let vertices = data["skins"][self.owner]["attachments"][&self.slot][&self.name]["vertices"]
            .as_array_mut()
            .ok_or("Missing Spine deform geometry")?;
        let after = self.keys.partition_point(|key| key.time <= t);
        let left = after.checked_sub(1).map(|i| &self.keys[i]);
        let right = self.keys.get(after);
        let factor = match (left, right) {
            (Some(a), Some(b)) => f64::from(a.curve.percent((t - a.time) / (b.time - a.time))),
            _ => 0.,
        };
        for (coordinate, &(index, setup)) in self.setup.iter().enumerate() {
            let start = left.map_or(0., |key| key.delta(coordinate));
            let end = right.map_or(start, |key| key.delta(coordinate));
            let value = setup + start + (end - start) * factor;
            if !(value as f32).is_finite() {
                return Err("Spine deformed coordinate exceeds numeric limits".into());
            }
            vertices[index] = value.into();
        }
        Ok(())
    }
}

impl Track {
    pub(in super::super) fn extract(
        data: &mut Value,
        skin: &str,
        animation: &str,
    ) -> Result<Self, String> {
        let mut tracks = Vec::new();
        visit(data, skin, animation, |target, frames, bones, remaining| {
            tracks.push(Attachment::parse(target, frames, bones, remaining)?);
            Ok(())
        })?;
        data["animations"][animation]
            .as_object_mut()
            .unwrap()
            .remove("deform");
        Ok(Self(tracks))
    }

    pub(in super::super) fn end(&self) -> f32 {
        self.0
            .iter()
            .filter_map(|a| a.keys.last())
            .map(|k| k.time)
            .fold(0., f32::max)
    }

    pub(in super::super) fn apply(&self, data: &mut Value, time: f32) -> Result<(), String> {
        if !time.is_finite() {
            return Err("Invalid Spine deform sample time".into());
        }
        for track in &self.0 {
            track.apply(data, time)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn skeleton(frames: Value) -> Value {
        json!({"bones":[{"name":"root"}],
            "skins":[{"name":"default","attachments":{"mouth":{"open":{
                "type":"mesh","uvs":[0,0,1,1],"vertices":[1,0,10,20,1,1,0,30,40,1]
            }}}}],
            "animations":{"Cast":{"deform":{"default":{"mouth":{"open":frames}}}}}})
    }

    #[test]
    fn weighted_seeks_interpolate_sparse_offsets_without_accumulation() {
        let mut data = skeleton(json!([
            {"time":0.5,"vertices":[8],"curve":"stepped"},
            {"time":1,"offset":1,"vertices":[-4]},
            {"time":2,"offset":2,"vertices":[6]},
            {"time":3}
        ]));
        let track = Track::extract(&mut data, "default", "Cast").unwrap();
        assert_eq!(track.end(), 3.);
        assert!(data["animations"]["Cast"].get("deform").is_none());
        for (t, [x, y, x2]) in [
            (1.5, [10., 18., 33.]),
            (0.75, [18., 20., 30.]),
            (0., [10., 20., 30.]),
            (2.5, [10., 20., 33.]),
            (1., [10., 16., 30.]),
            (4., [10., 20., 30.]),
            (1.5, [10., 18., 33.]),
        ] {
            track.apply(&mut data, t).unwrap();
            assert_eq!(
                data["skins"][0]["attachments"]["mouth"]["open"]["vertices"],
                json!([1, 0, x, y, 1, 1, 0, x2, 40.0, 1])
            );
        }
    }

    #[test]
    fn bezier_and_duplicate_times_select_the_outgoing_key() {
        let mut data = skeleton(
            json!([{"vertices":[99]}, {"curve":0.333333,"c2":0,"c3":0.666667,"c4":0},
            {"time":1,"vertices":[8]}]),
        );
        let track = Track::extract(&mut data, "default", "Cast").unwrap();
        track.apply(&mut data, 0.5).unwrap();
        let x = data["skins"][0]["attachments"]["mouth"]["open"]["vertices"][2]
            .as_f64()
            .unwrap();
        assert!((x - 11.).abs() < 0.0001);
    }

    #[test]
    fn malformed_later_keys_and_excess_work_fail_before_extraction() {
        for frames in [
            json!([{},{"time":1,"offset":4,"vertices":[2]}]),
            json!([{},{"time":1,"curve":"invalid"}]),
            json!([{},{"time":1},{"time":0.5}]),
            Value::Array(vec![json!({}); super::super::MAX_WORK]),
        ] {
            let mut data = skeleton(frames);
            assert!(Track::extract(&mut data, "default", "Cast").is_err());
            assert!(data["animations"]["Cast"].get("deform").is_some());
        }
    }
}
