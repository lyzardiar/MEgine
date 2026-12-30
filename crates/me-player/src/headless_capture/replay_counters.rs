use crate::audio_session;
use me_ecs::World;
use me_render::SceneRenderer;
use serde_json::{Value, json};
use std::{fs::File, io::{BufWriter, Write}, path::PathBuf};

pub(super) fn snapshot(world: &World, renderer: Option<&SceneRenderer>) -> Value {
    let scripts = world.get_non_send::<me_script::ScriptHost>().map(|host| {
        let (session_active, instances, running) = host.lifecycle_counts();
        json!({ "session_active": session_active, "instances": instances, "running": running })
    });
    let (audio_mounted, shared) = audio_session::shared_slot_stats(world);
    let audio = world.get_non_send::<me_audio::AudioEngine>().map(|engine| json!({
        "active_voices": engine.active_voice_count(), "max_voices": me_audio::VOICE_LIMIT,
        "active_streams": engine.active_stream_count(), "max_streams": me_audio::STREAM_VOICE_LIMIT,
    }));
    let render = renderer.map(|renderer| {
        let (_, texture_active, texture_reserved) = renderer.render_texture_pool_memory();
        json!({ "mesh_slots": renderer.mesh_slot_count(), "sprite_slots": renderer.sprite_memory_stats().resident_slots,
            "render_texture_active": texture_active, "render_texture_reserved": texture_reserved })
    });
    json!({
        "schema": 1, "world_entities": world.entity_count(), "scripts": scripts,
        "audio_mounted": audio_mounted, "audio_playback": audio,
        "shared_audio": audio_mounted.then(|| {
            let stats = shared.unwrap_or_default();
            json!({ "store_present": shared.is_some(), "slots": stats.slots, "resident_slots": stats.resident_slots, "live_leases": stats.live_leases })
        }),
        "render": render,
    })
}

// A Bevy Resource would spawn an entity and bias the exit count.
pub(super) struct ExitSample {
    pub(super) output: PathBuf,
    pub(super) writer: BufWriter<File>,
}

pub(super) fn finish_exit(world: &mut World) -> Result<(), String> {
    let Some(mut sample) = world.remove_non_send::<ExitSample>() else { return Ok(()); };
    let value = json!({ "kind": "exit", "counters": snapshot(world, None) });
    serde_json::to_writer(&mut sample.writer, &value).map_err(|err| format!("encode replay exit sample: {err}"))?;
    sample.writer.write_all(b"\n").and_then(|()| sample.writer.flush())
        .map_err(|err| format!("write replay exit sample {}: {err}", sample.output.display()))
}
