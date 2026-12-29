use me_audio::{AudioBus, MixerGroupId, MixerSnapshotId};
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef};
use std::collections::BTreeMap;
use wasm_bindgen::JsValue;
use web_sys::{AudioContext, AudioNode, BiquadFilterType, GainNode};

pub(super) struct Mixer {
    groups: BTreeMap<MixerGroupId, GainNode>,
    nodes: Vec<AudioNode>,
}

impl Mixer {
    pub(super) fn new(context: &AudioContext, asset: &AudioMixerAsset, initial_snapshot: Option<MixerSnapshotId>) -> Result<Self, JsValue> {
        let mut mixer = Self { groups: BTreeMap::new(), nodes: Vec::new() };
        let order = asset.topological_order().map_err(|error| JsValue::from_str(&error.to_string()))?;
        let snapshot = asset.snapshots.iter().find(|snapshot| Some(snapshot.id) == initial_snapshot)
            .or_else(|| asset.snapshots.iter().find(|snapshot| snapshot.id == asset.default_snapshot));
        for id in order {
            let group = asset.groups.iter().find(|group| group.id == id).expect("validated mixer group");
            let input = context.create_gain()?;
            let gain = context.create_gain()?;
            let state = snapshot.and_then(|snapshot| snapshot.overrides.get(&id));
            let volume = state.map_or(group.volume, |state| state.volume);
            let muted = state.and_then(|state| state.muted).unwrap_or(group.muted);
            gain.gain().set_value(if muted { 0.0 } else { volume });
            mixer.insert_effects(context, group, input.clone().into(), &gain)?;
            if let Some(parent) = group.output { gain.connect_with_audio_node(&mixer.groups[&parent])?; }
            else { gain.connect_with_audio_node(&context.destination())?; }
            mixer.nodes.push(gain.into());
            mixer.groups.insert(id, input);
        }
        Ok(mixer)
    }

    pub(super) fn input(&self, bus: AudioBus, explicit: Option<MixerGroupId>) -> &GainNode {
        let id = explicit.unwrap_or(match bus {
            AudioBus::Master => MixerGroupId::MASTER, AudioBus::Music => MixerGroupId::MUSIC,
            AudioBus::Sfx => MixerGroupId::SFX, AudioBus::Ui => MixerGroupId::UI,
        });
        self.groups.get(&id).unwrap_or(&self.groups[&MixerGroupId::MASTER])
    }

    fn insert_effects(&mut self, context: &AudioContext, group: &MixerGroupDef, mut current: AudioNode, output: &GainNode) -> Result<(), JsValue> {
        if let Some(settings) = group.low_pass.filter(|settings| !settings.bypass) {
            let filter = context.create_biquad_filter()?;
            filter.set_type(BiquadFilterType::Lowpass);
            filter.frequency().set_value(settings.cutoff_hz);
            filter.q().set_value(0.0);
            current.connect_with_audio_node(&filter)?;
            self.nodes.push(std::mem::replace(&mut current, filter.into()));
        }
        if let Some(settings) = group.reverb.filter(|settings| !settings.bypass && settings.wet > 0.0) {
            let convolver = context.create_convolver()?;
            let sample_rate = context.sample_rate();
            let len = (sample_rate * settings.decay_seconds).ceil().max(1.0) as u32;
            let impulse = context.create_buffer(2, len, sample_rate)?;
            let mut seed = 123_456_789u32;
            let mut samples = vec![0.0; len as usize];
            for channel in 0..2 {
                for (index, sample) in samples.iter_mut().enumerate() {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let time = index as f32 / len as f32;
                    *sample = (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * (1.0 - time).powi(3);
                }
                impulse.copy_to_channel(&samples, channel)?;
            }
            convolver.set_buffer(Some(&impulse));
            let sum = self.mix_effect(context, &current, convolver.as_ref(), settings.wet)?;
            self.nodes.extend([current, convolver.into()]);
            current = sum;
        }
        if let Some(settings) = group.echo.filter(|settings| !settings.bypass && settings.wet > 0.0) {
            let delay = context.create_delay_with_max_delay_time(2.0)?;
            delay.delay_time().set_value(settings.delay_ms / 1000.0);
            let feedback = context.create_gain()?;
            feedback.gain().set_value(settings.feedback);
            delay.connect_with_audio_node(&feedback)?;
            feedback.connect_with_audio_node(&delay)?;
            let sum = self.mix_effect(context, &current, delay.as_ref(), settings.wet)?;
            self.nodes.extend([current, delay.into(), feedback.into()]);
            current = sum;
        }
        if let Some(settings) = group.compressor.filter(|settings| !settings.bypass) {
            let compressor = context.create_dynamics_compressor()?;
            compressor.threshold().set_value(settings.threshold_db);
            compressor.ratio().set_value(settings.ratio);
            compressor.attack().set_value(settings.attack_ms / 1000.0);
            compressor.release().set_value(settings.release_ms / 1000.0);
            compressor.knee().set_value(0.0);
            current.connect_with_audio_node(&compressor)?;
            self.nodes.push(std::mem::replace(&mut current, compressor.into()));
        }
        current.connect_with_audio_node(output)?;
        self.nodes.push(current);
        Ok(())
    }

    fn mix_effect(&mut self, context: &AudioContext, input: &AudioNode, effect: &AudioNode, wet_value: f32) -> Result<AudioNode, JsValue> {
        let sum = context.create_gain()?;
        let dry = context.create_gain()?;
        let wet = context.create_gain()?;
        dry.gain().set_value(1.0 - wet_value);
        wet.gain().set_value(wet_value);
        input.connect_with_audio_node(effect)?;
        input.connect_with_audio_node(&dry)?;
        effect.connect_with_audio_node(&wet)?;
        dry.connect_with_audio_node(&sum)?;
        wet.connect_with_audio_node(&sum)?;
        self.nodes.extend([dry.into(), wet.into()]);
        Ok(sum.into())
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        for node in self.nodes.drain(..) { let _ = node.disconnect(); }
    }
}
