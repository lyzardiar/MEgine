use super::*;
use me_platform::MemoryMount;
use std::sync::Arc;

const PACK: &str = "assets/animation-clip-events";

fn fixture_vfs(pack: &str) -> (Vfs, Vec<String>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mount = Arc::new(MemoryMount::new());
    let mut paths = Vec::new();
    for directory in ["Animations", "Textures", "scenes"] {
        for entry in std::fs::read_dir(root.join(pack).join(directory)).unwrap() {
            let entry = entry.unwrap();
            let path = format!("{pack}/{directory}/{}", entry.file_name().to_str().unwrap());
            let raw = std::fs::read(entry.path()).unwrap();
            let bytes = if path.ends_with(".mscene.ron") { crate::format::fixture_ron_bytes_as_current(&raw) } else { raw };
            mount.insert(&path, bytes).unwrap();
            paths.push(path);
        }
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    (vfs, paths)
}

#[test]
fn animation_vfs_loads_timeline_and_reachable_animator_frames() {
    let (mut vfs, paths) = fixture_vfs(PACK);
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

#[test]
fn override_layer_vfs_preserves_base_when_the_extension_has_an_invalid_type() {
    let (mut vfs, paths) = fixture_vfs(PACK);
    let mut world = World::new();
    crate::restore_scene_from_vfs(&mut world, &vfs, &format!("{PACK}/scenes/AnimatorSwitch.mscene.ron")).unwrap();
    let driver = world.query::<&AnimationPlayer2D>().single(&world).unwrap().driver.clone();
    let AnimationDriver2D::Animator(reference) = driver else { panic!("fixture must use Animator") };
    let original = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    let base = original.controller(&reference).unwrap();
    let source = ron::to_string(base).unwrap();
    let broken = format!("{}, override_layer_2d: Some((weight: false, default_state: \"\", states: [], transitions: [])))", source.strip_suffix(')').unwrap());
    let mount = Arc::new(MemoryMount::new());
    mount.insert(&reference.path, broken.into_bytes()).unwrap();
    vfs.mount(1, mount);

    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    let recovered = assets.controller(&reference).unwrap();
    assert_eq!(ron::to_string(recovered).unwrap(), source);
    assert!(reachable_clips(recovered).iter().all(|clip| assets.clip(clip).is_ok()));
    let error = assets.validate_packaged_motions().unwrap_err();
    assert!(error.contains("override_layer_2d") && error.contains("Expected float"), "{error}");
}

#[test]
fn ssm_vfs_reaches_default_and_zero_weight_child_but_excludes_isolated_group() {
    use me_anim::controller::{AnimatorParam, AnimatorParamValue, BlendTree1D, BlendTreeChild1D, GraphScope2D};
    let pack = "assets/animator-sub-state-machine-2d";
    let (mut vfs, mut paths) = fixture_vfs(pack);
    let mut world = World::new();
    let scene = format!("{pack}/scenes/SubStateMachine.mscene.ron");
    crate::restore_scene_from_vfs(&mut world, &vfs, &scene).unwrap();
    let driver = world.query::<&AnimationPlayer2D>().single(&world).unwrap().driver.clone();
    let AnimationDriver2D::Animator(reference) = driver else { panic!("fixture must use Animator") };
    let initial = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    let mut controller = initial.controller(&reference).unwrap().clone();
    let mut zero = controller.states[0].motion_2d.clone().unwrap();
    zero.guid = AssetGuid::from_hash(b"ssm-vfs-zero");
    zero.path = format!("{pack}/Animations/Zero.anim2d.ron");
    let mut isolated = zero.clone();
    isolated.guid = AssetGuid::from_hash(b"ssm-vfs-isolated");
    isolated.path = format!("{pack}/Animations/Isolated.anim2d.ron");
    let mount = Arc::new(MemoryMount::new());
    let template = initial.clip(controller.states[0].motion_2d.as_ref().unwrap()).unwrap().to_ron().unwrap();
    for clip in [&zero, &isolated] {
        let guid = ron::to_string(&clip.guid).unwrap();
        let meta = format!("{}.meta", clip.path);
        mount.insert(&meta, format!("(schema_version: 2, guid: {guid}, importer: Animation2DClip)").into_bytes()).unwrap();
        mount.insert(&clip.path, template.as_bytes().to_vec()).unwrap();
        paths.extend([clip.path.clone(), meta]);
    }
    controller.parameters.push(AnimatorParam { name: "X".into(), value: AnimatorParamValue::Float(0.0) });
    let child = controller.states[1].motion_2d.clone().unwrap();
    controller.states[1].blend_tree_1d = Some(BlendTree1D { parameter: "X".into(), children: vec![
        BlendTreeChild1D { threshold: 0.0, clip: child }, BlendTreeChild1D { threshold: 1.0, clip: zero.clone() },
    ] });
    let group = controller.add_graph_group_2d("Isolated".into(), [0.0; 2], 1).unwrap();
    let mut state = controller.states[0].clone();
    state.name = "Isolated".into();
    state.motion_2d = Some(isolated.clone());
    controller.add_graph_leaf_2d(state, GraphScope2D::Group(group)).unwrap();
    mount.insert(&reference.path, ron::to_string(&controller).unwrap().into_bytes()).unwrap();
    vfs.mount(1, mount);
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    assert!(assets.validate_packaged_motions().is_ok());
    assert!(assets.clip(&zero).is_ok());
    assert!(assets.clip(&isolated).is_err());
    assert_eq!(assets.sprite_references().iter().map(|sprite| sprite.slice_id).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);

    crate::restore_scene_from_vfs(&mut world, &vfs, &format!("{pack}/scenes/InvalidLinks.mscene.ron")).unwrap();
    let assets = AnimationAssets2D::load_from_vfs(&mut world, &vfs, &paths).unwrap();
    let error = assets.validate_packaged_motions().unwrap_err();
    assert!(error.contains("edges[2].target") && error.contains("[ID 10]"), "{error}");
}
