use crate::ScriptMixerEffect as Effect;
use me_project::audio_mixer::{MixerCompressorDef, MixerEchoDef, MixerInsert, MixerLowPassDef, MixerReverbDef};
use rquickjs::{Ctx, Object, Value, object::Property};

pub(super) fn kind(key: Option<&str>) -> Option<MixerInsert> {
    match key? {
        "lowPass" => Some(MixerInsert::LowPass),
        "reverb" => Some(MixerInsert::Reverb),
        "compressor" => Some(MixerInsert::Compressor),
        "echo" => Some(MixerInsert::Echo),
        _ => None,
    }
}

pub(super) fn value<'js>(ctx: &Ctx<'js>, effect: Effect) -> rquickjs::Result<Value<'js>> {
    let object = Object::new(ctx.clone())?;
    let bypass = match effect {
        Effect::LowPass(params) => {
            object.prop("cutoffHz", Property::from(params.cutoff_hz).enumerable())?;
            params.bypass
        }
        Effect::Reverb(params) => {
            object.prop("wet", Property::from(params.wet).enumerable())?;
            object.prop("decaySeconds", Property::from(params.decay_seconds).enumerable())?;
            params.bypass
        }
        Effect::Compressor(params) => {
            object.prop("thresholdDb", Property::from(params.threshold_db).enumerable())?;
            object.prop("ratio", Property::from(params.ratio).enumerable())?;
            object.prop("attackMs", Property::from(params.attack_ms).enumerable())?;
            object.prop("releaseMs", Property::from(params.release_ms).enumerable())?;
            params.bypass
        }
        Effect::Echo(params) => {
            object.prop("delayMs", Property::from(params.delay_ms).enumerable())?;
            object.prop("feedback", Property::from(params.feedback).enumerable())?;
            object.prop("wet", Property::from(params.wet).enumerable())?;
            params.bypass
        }
    };
    object.prop("bypass", Property::from(bypass).enumerable())?;
    Ok(object.into_value())
}

pub(super) fn apply_patch(mut effect: Effect, patch: &Object<'_>) -> rquickjs::Result<Option<Effect>> {
    let mut changed_fields = false;
    for pair in patch.props::<String, Value>() {
        let (field, value) = pair?;
        if set_field(&mut effect, &field, &value).is_none() { return Ok(None); }
        changed_fields = true;
    }
    Ok(changed_fields.then_some(effect))
}

fn set_field(effect: &mut Effect, field: &str, value: &Value<'_>) -> Option<()> {
    if field == "bypass" {
        let bypass = match effect {
            Effect::LowPass(params) => &mut params.bypass,
            Effect::Reverb(params) => &mut params.bypass,
            Effect::Compressor(params) => &mut params.bypass,
            Effect::Echo(params) => &mut params.bypass,
        };
        *bypass = value.as_bool()?;
        return Some(());
    }
    let (parameter, (min, max)) = match (effect, field) {
        (Effect::LowPass(params), "cutoffHz") => (&mut params.cutoff_hz, MixerLowPassDef::CUTOFF_HZ),
        (Effect::Reverb(params), "wet") => (&mut params.wet, MixerReverbDef::WET),
        (Effect::Reverb(params), "decaySeconds") => (&mut params.decay_seconds, MixerReverbDef::DECAY_SECONDS),
        (Effect::Compressor(params), "thresholdDb") => (&mut params.threshold_db, MixerCompressorDef::THRESHOLD_DB),
        (Effect::Compressor(params), "ratio") => (&mut params.ratio, MixerCompressorDef::RATIO),
        (Effect::Compressor(params), "attackMs") => (&mut params.attack_ms, MixerCompressorDef::ATTACK_MS),
        (Effect::Compressor(params), "releaseMs") => (&mut params.release_ms, MixerCompressorDef::RELEASE_MS),
        (Effect::Echo(params), "delayMs") => (&mut params.delay_ms, MixerEchoDef::DELAY_MS),
        (Effect::Echo(params), "feedback") => (&mut params.feedback, MixerEchoDef::FEEDBACK),
        (Effect::Echo(params), "wet") => (&mut params.wet, MixerEchoDef::WET),
        _ => return None,
    };
    *parameter = value.as_number().filter(|value| (min..=max).contains(value))? as f32;
    Some(())
}
