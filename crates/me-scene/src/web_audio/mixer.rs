//! Browser mixer state shared by the script host and the AudioContext.

use bevy_ecs::prelude::Resource;
use me_base::AssetGuid;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupId, MixerSnapshotDef, MixerSnapshotId};
use me_script::ScriptAudioCurve;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebGainRamp {
    from: f32,
    to: f32,
    start: f64,
    end: f64,
    curve: ScriptAudioCurve,
}

impl WebGainRamp {
    fn new(from: f32, to: f32, start: f64, seconds: f64, curve: ScriptAudioCurve) -> Self {
        Self { from, to, start, end: start + seconds, curve }
    }

    pub fn end(self) -> f64 { self.end }

    pub fn linear(self) -> bool { self.curve == ScriptAudioCurve::Linear || self.from == self.to }

    pub fn value(self, now: f64) -> f32 {
        if now >= self.end { return self.to; }
        if now <= self.start { return self.from; }
        let t = ((now - self.start) / (self.end - self.start)) as f32;
        match self.curve {
            ScriptAudioCurve::Linear => self.from + (self.to - self.from) * t,
            ScriptAudioCurve::SmoothStep => self.from + (self.to - self.from) * (t * t * (3.0 - 2.0 * t)),
            ScriptAudioCurve::EqualPower if (self.to - self.from).abs() <= 1e-7 => self.to,
            ScriptAudioCurve::EqualPower => {
                let (sin, cos) = (std::f32::consts::FRAC_PI_2 * t).sin_cos();
                ((cos * self.from).powi(2) + (sin * self.to).powi(2)).sqrt()
            }
        }
    }
}

struct Change {
    volume: Option<(f32, f64)>,
    mute: Option<(bool, f64)>,
    snapshot: bool,
    curve: ScriptAudioCurve,
}

impl Change {
    fn group() -> Self { Self { volume: None, mute: None, snapshot: false, curve: ScriptAudioCurve::Linear } }

    fn duration(&self) -> f64 { self.volume.map_or(0.0, |(_, seconds)| seconds).max(self.mute.map_or(0.0, |(_, seconds)| seconds)) }
}

struct Group {
    volume: WebGainRamp,
    gain: WebGainRamp,
    muted: bool,
    gate_closed: bool,
    snapshot: bool,
    pending: Option<Change>,
}

impl Group {
    fn new(volume: f32, muted: bool) -> Self {
        let gain = if muted { 0.0 } else { volume };
        let fixed = |value| WebGainRamp::new(value, value, 0.0, 0.0, ScriptAudioCurve::Linear);
        Self { volume: fixed(volume), gain: fixed(gain), muted, gate_closed: muted, snapshot: false, pending: None }
    }

    fn muted(&self, now: f64) -> bool { self.muted && (self.gate_closed || now >= self.gain.end()) }

    fn state(&self, now: f64) -> (f32, bool) {
        let (volume, muted) = (self.volume.value(now), self.muted(now));
        let Some(change) = self.pending.as_ref().filter(|change| change.duration() == 0.0) else { return (volume, muted); };
        (change.volume.map_or(volume, |(value, _)| value), change.mute.map_or(muted, |(value, _)| value))
    }

    fn transitioning(&self, now: f64) -> bool {
        self.pending.as_ref().map_or(self.snapshot && now < self.gain.end(), |change| change.snapshot && change.duration() > 0.0)
    }

    fn command(&mut self, seconds: f64) -> &mut Change {
        let change = self.pending.get_or_insert_with(Change::group);
        if change.snapshot {
            if let Some((_, duration)) = change.volume.as_mut() { *duration = seconds; }
            if let Some((_, duration)) = change.mute.as_mut() { *duration = seconds; }
            change.snapshot = false;
            change.curve = ScriptAudioCurve::Linear;
        }
        change
    }

    fn flush(&mut self, now: f64) {
        let Some(change) = self.pending.take() else { return; };
        let current_volume = self.volume.value(now);
        let current_muted = self.muted(now);
        let (volume, volume_seconds) = change.volume.unwrap_or((current_volume, 0.0));
        let muted = change.mute.map_or(current_muted, |(next, _)| next);
        self.volume = WebGainRamp::new(current_volume, volume, now, volume_seconds, change.curve);
        self.gain = WebGainRamp::new(self.gain.value(now), if muted { 0.0 } else { volume }, now, change.duration(), change.curve);
        self.muted = muted;
        self.gate_closed = muted && current_muted;
        self.snapshot = change.snapshot;
    }
}

/// Mixer model for one Web Player session. Time advances on the audio clock.
#[derive(Resource)]
pub struct WebMixer {
    asset: AudioMixerAsset,
    groups: BTreeMap<MixerGroupId, Group>,
    snapshot: usize,
    now: f64,
}

impl WebMixer {
    /// The player passes a validated bundle mixer or the built-in default.
    pub fn new(asset: AudioMixerAsset, startup: Option<MixerSnapshotId>) -> Self {
        let snapshot = startup.and_then(|id| asset.snapshots.iter().position(|snapshot| snapshot.id == id))
            .or_else(|| asset.snapshots.iter().position(|snapshot| snapshot.id == asset.default_snapshot)).expect("validated default mixer snapshot");
        let groups = asset.groups.iter().map(|group| {
            let (volume, muted) = snapshot_group(group, &asset.snapshots[snapshot]);
            (group.id, Group::new(volume, muted))
        }).collect();
        Self { asset, groups, snapshot, now: 0.0 }
    }

    pub fn asset(&self) -> &AudioMixerAsset { &self.asset }

    pub fn gain(&self, id: MixerGroupId) -> WebGainRamp { self.groups[&id].gain }

    pub fn group_state(&self, id: MixerGroupId) -> Option<(f32, bool)> { Some(self.groups.get(&id)?.state(self.now)) }

    pub fn active_snapshot(&self) -> (MixerSnapshotId, &str, bool) {
        let snapshot = &self.asset.snapshots[self.snapshot];
        (snapshot.id, &snapshot.name, self.groups.values().any(|group| group.transitioning(self.now)))
    }

    pub fn resolve_group(&self, key: &str) -> Option<(MixerGroupId, &str)> {
        let groups = &self.asset.groups;
        let find = |id| groups.iter().find(|group| group.id == id);
        if let Some(group) = parse_id(key).and_then(|id| find(MixerGroupId(id))) { return Some((group.id, group.name.as_str())); }
        let mut matches = groups.iter().filter(|group| {
            if !key.contains('/') { return group.name.eq_ignore_ascii_case(key); }
            let mut cursor = Some(group.id);
            for part in key.rsplit('/') {
                let Some(parent) = cursor.and_then(find) else { return false; };
                if !parent.name.eq_ignore_ascii_case(part) { return false; }
                cursor = parent.output;
            }
            cursor.is_none() || cursor == Some(MixerGroupId::MASTER)
        });
        let group = matches.next()?;
        matches.next().is_none().then_some((group.id, group.name.as_str()))
    }

    pub fn resolve_snapshot(&self, key: &str) -> Option<MixerSnapshotId> {
        let snapshots = &self.asset.snapshots;
        parse_id(key).and_then(|guid| snapshots.iter().find(|snapshot| snapshot.id.0 == guid))
            .or_else(|| snapshots.iter().find(|snapshot| snapshot.name == key))
            .or_else(|| snapshots.iter().find(|snapshot| snapshot.name.eq_ignore_ascii_case(key))).map(|snapshot| snapshot.id)
    }

    pub fn set_volume(&mut self, id: MixerGroupId, volume: f32, seconds: f64) {
        if !(0.0..=2.0).contains(&volume) { return; }
        if let (Some(group), Some(seconds)) = (self.groups.get_mut(&id), fade_duration(seconds)) {
            group.command(seconds).volume = Some((volume, seconds));
        }
    }

    pub fn set_mute(&mut self, id: MixerGroupId, muted: bool, seconds: f64) {
        if let (Some(group), Some(seconds)) = (self.groups.get_mut(&id), fade_duration(seconds)) {
            group.command(seconds).mute = Some((muted, seconds));
        }
    }

    pub fn transition(&mut self, id: MixerSnapshotId, seconds: f64, curve: ScriptAudioCurve) {
        let Some(seconds) = fade_duration(seconds) else { return; };
        let Some(index) = self.asset.snapshots.iter().position(|snapshot| snapshot.id == id) else { return; };
        self.snapshot = index;
        for definition in &self.asset.groups {
            let (volume, muted) = snapshot_group(definition, &self.asset.snapshots[index]);
            self.groups.get_mut(&definition.id).expect("validated mixer group").pending = Some(Change {
                volume: Some((volume, seconds)), mute: Some((muted, seconds)), snapshot: true, curve,
            });
        }
    }

    pub fn flush(&mut self, now: f64) {
        self.now = self.now.max(now);
        for group in self.groups.values_mut() { group.flush(self.now); }
    }
}

fn parse_id(key: &str) -> Option<AssetGuid> {
    matches!(key.len(), 32 | 36).then(|| key.parse().ok()).flatten()
}

fn snapshot_group(group: &MixerGroupDef, snapshot: &MixerSnapshotDef) -> (f32, bool) {
    let state = snapshot.overrides.get(&group.id);
    (state.map_or(group.volume, |entry| entry.volume), state.and_then(|entry| entry.muted).unwrap_or(group.muted))
}

fn fade_duration(seconds: f64) -> Option<f64> { (seconds.is_finite() && seconds >= 0.0).then_some(seconds.min(3600.0)) }

#[cfg(test)]
mod tests;
