use super::*;
use me_platform::MemoryMount;
use std::sync::Arc;

const PACK: &str = "assets/animation-clip-events";

fn fixture_vfs() -> (Vfs, Vec<String>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mount = Arc::new(MemoryMount::new());
    let mut paths = Vec::new();
    for directory in ["Animations", "Textures", "scenes"] {
        for entry in std::fs::read_dir(root.join(PACK).join(directory)).unwrap() {
            let entry = entry.unwrap();
            let path = format!("{PACK}/{directory}/{}", entry.file_name().to_str().unwrap());
            mount.insert(&path, std::fs::read(entry.path()).unwrap()).unwrap();
            paths.push(path);
        }
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    (vfs, paths)
}

#[test]
fn animation_vfs_loads_timeline_and_reachable_animator_frames() {
    let (mut vfs, paths) = fixture_vfs();
    let mut world = World::new();
    crate::restore_scene_from_vfs(&mut world, &vfs, &format!("{PACK}/scenes/ForwardOnce.mscene.ron")).unwrap();
    let driver = world.query::<&AnimationPlayer2D>().single(&world).unwrap().driver.clone();
    let AnimationDriver2D::Timeline(reference) = driver else { panic!("fixture must use Timeline") };
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    assert_eq!(assets.clip(&reference).unwrap().events.len(), 5);
    assert_eq!(assets.sprite_references().iter().map(|frame| frame.slice_id).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(assets.sprite_references().iter().all(|frame| vfs.exists(&frame.path)));

    // Add a future frame track in memory for the Animator dependency test.
    let attack_path = format!("{PACK}/Animations/CombatAttack.anim2d.ron");
    let (mut attack_clip, _) = AnimationClip2D::from_ron(&String::from_utf8(vfs.read_bytes(&attack_path).unwrap()).unwrap()).unwrap();
    let timeline_clip = assets.clip(&reference).unwrap();
    attack_clip.duration_ticks = timeline_clip.duration_ticks;
    attack_clip.tracks.push(timeline_clip.tracks.iter().find(|track| track.kind.sprite_frames().next().is_some()).unwrap().clone());
    let override_mount = Arc::new(MemoryMount::new());
    override_mount.insert(&attack_path, attack_clip.to_ron().unwrap().into_bytes()).unwrap();
    vfs.mount(1, override_mount);

    crate::restore_scene_from_vfs(&mut world, &vfs, &format!("{PACK}/scenes/AnimatorSwitch.mscene.ron")).unwrap();
    let driver = world.query::<&AnimationPlayer2D>().single(&world).unwrap().driver.clone();
    let AnimationDriver2D::Animator(reference) = driver else { panic!("fixture must use Animator") };
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    let controller = assets.controller(&reference).unwrap();
    let clips = reachable_clips(controller);
    assert_eq!(controller.default_state, "Idle");
    assert_eq!(clips.len(), 2);
    let expected: BTreeSet<_> = clips.iter().flat_map(|reference| assets.clip(reference).unwrap().sprite_frames().map(sprite_reference_2d)).collect();
    assert!(!expected.is_empty());
    assert_eq!(assets.sprite_references(), &expected);
    for clip in &clips { assert!(!assets.clip(clip).unwrap().events.is_empty()); }

    let mut paths = paths;
    paths.retain(|path| !path.ends_with("/CombatAttack.anim2d.ron"));
    let incomplete = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    assert!(incomplete.controller(&reference).is_ok());
    let attack = clips.iter().find(|clip| clip.path.ends_with("/CombatAttack.anim2d.ron")).unwrap();
    assert!(incomplete.clip(attack).unwrap_err().contains("missing 2D motion asset"));
    assert!(incomplete.clip(clips.iter().find(|clip| *clip != attack).unwrap()).is_ok());
}
