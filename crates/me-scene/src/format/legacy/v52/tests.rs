use super::*;
use crate::format::binary::decode_scene_bin;
use me_base::AssetGuid;
use me_audio::AudioBus;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupId, MixerGroupRef};

fn decode_v52(value: rkyv::util::AlignedVec) -> SceneAsset {
    let mut bytes = b"MSCENE52".to_vec();
    bytes.extend_from_slice(&value);
    decode_scene_bin(&bytes).unwrap()
}

#[test]
fn audio_scene_reads_particle_baseline_mscene52() {
    let old_source = SerializedAudioSource { bus: AudioBus::Music, volume: 0.375, ..Default::default() };
    let particles = SerializedParticleSystem3D { max_particles: 47, ..Default::default() };
    let scene = ParticleSceneV52 {
        schema_version: 52, name: "Particle baseline".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![
            EntityV52 { stable_id: 3, name: "Emitter".into(), particle_system_3d: Some(particles.clone()), audio_source: Some(old_source.clone().into()), ..Default::default() },
            EntityV52 { stable_id: 4, name: "Child".into(), parent_id: Some(3), ..Default::default() },
        ],
    };
    let decoded = decode_v52(rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap());
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(decoded.name, scene.name);
    assert_eq!(decoded.audio_startup_snapshot, None);
    assert_eq!(decoded.entities[0].audio_source.as_ref(), Some(&old_source));
    assert_eq!(decoded.entities[0].particle_system_3d.as_ref(), Some(&particles));
    assert_eq!((decoded.entities[1].stable_id, decoded.entities[1].parent_id), (4, Some(3)));
}

#[test]
fn audio_scene_reads_mixer_candidate_mscene52() {
    let orphan = MixerGroupRef { id: MixerGroupId(AssetGuid::from_bytes([0xa5; 16])), name_hint: "Deleted".into() };
    let snapshot = MixerSnapshotId(AssetGuid::from_bytes([0x53; 16]));
    let source = SerializedAudioSource { output_group: Some(orphan.clone()), ..Default::default() };
    let particles = SerializedParticleSystem3D { max_particles: 67, ..Default::default() };
    for startup in [None, Some(snapshot)] {
        let mut authored = SceneAsset {
            schema_version: 52, name: "Mixer candidate".into(), physics_2d: Default::default(), physics_3d: Default::default(),
            audio_startup_snapshot: startup,
            entities: vec![EntityV52 {
                stable_id: 12, name: "Orphan source".into(), audio_source: Some(source.clone()), particle_system_3d: Some(particles.clone()), ..Default::default()
            }.into()],
        };
        // The current rkyv types match the 4562b39 writer; only the version and magic changed.
        let candidate_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&authored).unwrap();
        let decoded = decode_v52(candidate_bytes);
        authored.schema_version = SCENE_SCHEMA_VERSION;
        assert_eq!(decoded, authored);
        assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(decoded.audio_startup_snapshot, startup);
        assert_eq!(decoded.entities[0].particle_system_3d.as_ref(), Some(&particles));
        let reopened = decoded.entities[0].audio_source.as_ref().unwrap();
        assert_eq!(reopened, &source);
        assert_eq!(AudioMixerAsset::builtin_default().resolve_group(reopened.output_group.as_ref().unwrap()), MixerGroupId::MASTER);
    }
}

#[test]
fn audio_scene_reads_mscene52_from_baseline_cli_package() {
    let bytes = include_bytes!("../../fixtures/particles_3d_legacy_v52.bin");
    assert_eq!(&bytes[..8], b"MSCENE52");
    let scene = decode_scene_bin(bytes).unwrap();
    assert_eq!((scene.schema_version, scene.name.as_str(), scene.audio_startup_snapshot), (SCENE_SCHEMA_VERSION, "FixedStep", None));
    for (id, looping) in [(1010, false), (1020, true)] {
        let row = scene.entities.iter().find(|row| row.stable_id == id).unwrap();
        assert!(row.audio_source.is_none());
        let emitter = row.particle_system_3d.as_ref().unwrap();
        assert_eq!((emitter.max_particles, emitter.looping), (2, looping));
    }
}
