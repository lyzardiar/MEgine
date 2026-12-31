//! Web Audio biquads in the same order as native Mixer inserts.
use me_project::audio_mixer::MixerProcessingDef;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shape { HighPass, BandPass, Peak(f32) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Filter {
    pub shape: Shape,
    pub hz: f32,
    pub q: f32,
}

pub(crate) fn filters(settings: MixerProcessingDef, sample_rate: f32) -> impl Iterator<Item = Filter> {
    let limit = sample_rate * 0.45;
    // Web Audio uses dB for high-pass Q and linear Q for band-pass and peaking.
    let high = settings.high_pass.filter(|f| !f.bypass).map(|f| Filter { shape: Shape::HighPass, hz: f.frequency_hz.min(limit), q: 20.0 * f.q.log10() });
    let band = settings.band_pass.filter(|f| !f.bypass).map(|f| Filter { shape: Shape::BandPass, hz: f.frequency_hz.min(limit), q: f.q });
    let peaks = settings.eq.filter(|eq| !eq.bypass).into_iter().flat_map(|eq| eq.bands).filter(|b| b.gain_db != 0.0)
        .map(move |b| Filter { shape: Shape::Peak(b.gain_db), hz: b.frequency_hz.min(limit), q: b.q });
    high.into_iter().chain(band).chain(peaks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_project::audio_mixer::{MixerEqDef, MixerFilterDef};

    #[test]
    fn web_filters_match_mixer_order_q_units_and_sample_rate_limit() {
        let mut eq = MixerEqDef::default();
        eq.bands[0].gain_db = 3.0;
        eq.bands[2].gain_db = -6.0;
        let spec = MixerFilterDef { frequency_hz: 10_000.0, q: 0.5, bypass: false };
        let settings = MixerProcessingDef { high_pass: Some(spec), band_pass: Some(spec), eq: Some(eq), ..Default::default() };
        let chain: Vec<_> = filters(settings, 16_000.0).collect();
        assert_eq!(chain.len(), 4);
        assert_eq!(chain[0].shape, Shape::HighPass);
        assert_eq!(chain[0].hz, 7_200.0);
        assert!((chain[0].q + 6.0206).abs() < 1e-4);
        assert_eq!(chain[1], Filter { shape: Shape::BandPass, hz: 7_200.0, q: 0.5 });
        assert_eq!(chain[2], Filter { shape: Shape::Peak(3.0), hz: 120.0, q: 1.0 });
        assert_eq!(chain[3], Filter { shape: Shape::Peak(-6.0), hz: 7_200.0, q: 1.0 });
    }

    #[test]
    fn web_filters_skip_bypassed_and_flat_inserts() {
        let bypass = Some(MixerFilterDef { bypass: true, ..Default::default() });
        let mut eq = MixerEqDef::default();
        let settings = MixerProcessingDef { high_pass: bypass, band_pass: bypass, eq: Some(eq), ..Default::default() };
        assert_eq!(filters(settings, 48_000.0).count(), 0);
        eq.bands[0].gain_db = 4.0;
        eq.bypass = true;
        assert_eq!(filters(MixerProcessingDef { eq: Some(eq), ..settings }, 48_000.0).count(), 0);
    }
}
