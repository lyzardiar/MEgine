//! Joint binding resolution, validation, and runtime compilation for authored 3D rigs.

use super::rig::{RigBindingDiagnostic3D, RigSnapshot, rig_source};
use super::*;
use crate::rig_3d::{RigConstraint3D, RigEditError3D, RigJointRef3D, RigTwoBoneIk3D, SerializedRig3D};
use me_anim::{
    AnimationLayer3D, AuthoredRigPlayback3D, AvatarMask, BoneConstraint3D, FootChain3D,
    FootGroundingIk3D, ParentConstraint3D, PositionConstraint3D, RotationConstraint3D,
};
use me_base::EulerRot;

pub(super) fn euler_deg_to_quat(deg: [f32; 3]) -> Quat {
    Quat::from_euler(EulerRot::XYZ, deg[0].to_radians(), deg[1].to_radians(), deg[2].to_radians())
}

pub(super) struct RigBindings<'a> {
    pub(super) paths: Vec<Option<RigJointRef3D>>,
    joints: HashMap<RigJointRef3D, Option<usize>>,
    clips: HashMap<String, Option<&'a CookedAnimClip>>,
}

impl<'a> RigBindings<'a> {
    pub(super) fn new(skeleton: &Skeleton, skin: &'a CookedSkin) -> Self {
        let mut paths: Vec<Option<RigJointRef3D>> = Vec::with_capacity(skeleton.joints.len());
        let mut joints = HashMap::new();
        for (index, joint) in skeleton.joints.iter().enumerate() {
            let path = match joint.parent {
                None => Some(RigJointRef3D { path: vec![joint.name.clone()] }),
                Some(parent) => paths.get(parent).and_then(Option::as_ref).map(|parent| {
                    let mut reference = parent.clone();
                    reference.path.push(joint.name.clone());
                    reference
                }),
            };
            if let Some(path) = &path {
                joints.entry(path.clone()).and_modify(|value| *value = None).or_insert(Some(index));
            }
            paths.push(path);
        }
        let mut clips = HashMap::new();
        for clip in &skin.clips {
            clips.entry(preview_clip_key(clip)).and_modify(|value| *value = None).or_insert(Some(clip));
        }
        Self { paths, joints, clips }
    }

    pub(super) fn joint(&self, path: &RigJointRef3D) -> Result<usize, String> {
        let label = || path.path.join("/");
        match self.joints.get(path) {
            Some(Some(index)) => Ok(*index),
            Some(None) => Err(format!("Joint '{}' is ambiguous", label())),
            None => Err(format!("Joint '{}' is missing", label())),
        }
    }

    pub(super) fn clip(&self, key: &str) -> Result<&'a CookedAnimClip, String> {
        match self.clips.get(key) {
            Some(Some(clip)) => Ok(*clip),
            Some(None) => Err(format!("Animation '{key}' is ambiguous")),
            None => Err(format!("Animation '{key}' is missing")),
        }
    }

    pub(super) fn root(&self, skeleton: &Skeleton, reference: &RigJointRef3D) -> Result<usize, String> {
        let index = self.joint(reference)?;
        skeleton.joints[index].parent.is_none().then_some(index).ok_or_else(|| "Root Motion requires a top-level joint".into())
    }

    pub(super) fn chain(&self, skeleton: &Skeleton, ik: &RigTwoBoneIk3D) -> Result<[usize; 3], String> {
        self.chain_refs(skeleton, &ik.root, &ik.mid, &ik.tip, "Two-Bone IK")
    }

    pub(super) fn chain_refs(&self, skeleton: &Skeleton, root: &RigJointRef3D, mid: &RigJointRef3D, tip: &RigJointRef3D, label: &str) -> Result<[usize; 3], String> {
        let [root, mid, tip] = [self.joint(root)?, self.joint(mid)?, self.joint(tip)?];
        (skeleton.joints[mid].parent == Some(root) && skeleton.joints[tip].parent == Some(mid))
            .then_some([root, mid, tip])
            .ok_or_else(|| format!("{label} requires a direct parent-child chain"))
    }
}

fn same_constraint_bones(a: &RigConstraint3D, b: &RigConstraint3D) -> bool {
    match (a, b) {
        (RigConstraint3D::TwoBoneIk(a), RigConstraint3D::TwoBoneIk(b)) => (&a.root, &a.mid, &a.tip) == (&b.root, &b.mid, &b.tip),
        (RigConstraint3D::Aim(a), RigConstraint3D::Aim(b)) => a.joint == b.joint,
        (RigConstraint3D::Parent(a), RigConstraint3D::Parent(b)) => (&a.joint, &a.source_joint) == (&b.joint, &b.source_joint),
        (RigConstraint3D::Rotation(a), RigConstraint3D::Rotation(b)) => (&a.joint, &a.source_joint) == (&b.joint, &b.source_joint),
        (RigConstraint3D::Position(a), RigConstraint3D::Position(b)) => (&a.joint, &a.source_joint) == (&b.joint, &b.source_joint),
        _ => false,
    }
}

pub(crate) fn validate_rig_bindings_for_skin_3d(world: &World, entity: Entity, binding: &SkinnedMesh3D, before: Option<&SerializedRig3D>, next: &SerializedRig3D) -> Result<(), RigEditError3D> {
    let Some((skeleton, skin)) = rig_source(world, entity, binding) else { return Ok(()); };
    let bindings = RigBindings::new(skeleton, skin);
    for (index, layer) in next.layers.iter().enumerate() {
        let previous = before.and_then(|before| before.layers.get(index).filter(|prior| *prior == layer)
            .or_else(|| before.layers.iter().find(|prior| *prior == layer)).or_else(|| before.layers.get(index)));
        if previous.is_none_or(|prior| prior.clip_key != layer.clip_key) {
            bindings.clip(&layer.clip_key).map_err(RigEditError3D::InvalidBinding)?;
        }
        for root in &layer.mask.roots {
            if previous.is_none_or(|prior| !prior.mask.roots.contains(root)) {
                bindings.joint(root).map_err(RigEditError3D::InvalidBinding)?;
            }
        }
    }
    if let Some(root) = &next.root_motion
        && before.and_then(|before| before.root_motion.as_ref()).is_none_or(|prior| prior.joint != root.joint) {
        bindings.root(skeleton, &root.joint).map_err(RigEditError3D::InvalidBinding)?;
    }
    if let Some(ik) = &next.two_bone_ik
        && before.and_then(|before| before.two_bone_ik.as_ref()).is_none_or(|prior| (&prior.root, &prior.mid, &prior.tip) != (&ik.root, &ik.mid, &ik.tip)) {
        bindings.chain(skeleton, ik).map_err(RigEditError3D::InvalidBinding)?;
    }
    for constraint in &next.constraints {
        if before.is_some_and(|old| old.constraints.iter().any(|prior| same_constraint_bones(prior, constraint))) {
            continue;
        }
        match constraint {
            RigConstraint3D::TwoBoneIk(ik) => {
                bindings.chain(skeleton, ik).map_err(RigEditError3D::InvalidBinding)?;
            }
            RigConstraint3D::Aim(aim) => {
                bindings.joint(&aim.joint).map_err(RigEditError3D::InvalidBinding)?;
            }
            RigConstraint3D::Parent(p) => {
                bindings.joint(&p.joint).map_err(RigEditError3D::InvalidBinding)?;
                bindings.joint(&p.source_joint).map_err(RigEditError3D::InvalidBinding)?;
            }
            RigConstraint3D::Rotation(r) => {
                bindings.joint(&r.joint).map_err(RigEditError3D::InvalidBinding)?;
                bindings.joint(&r.source_joint).map_err(RigEditError3D::InvalidBinding)?;
            }
            RigConstraint3D::Position(p) => {
                bindings.joint(&p.joint).map_err(RigEditError3D::InvalidBinding)?;
                bindings.joint(&p.source_joint).map_err(RigEditError3D::InvalidBinding)?;
            }
        }
    }
    if let Some(foot_ik) = &next.foot_ik {
        let old_foot_ik = before.and_then(|old| old.foot_ik.as_ref());
        if old_foot_ik.is_none_or(|prior| prior.pelvis != foot_ik.pelvis) {
            bindings.joint(&foot_ik.pelvis).map_err(RigEditError3D::InvalidBinding)?;
        }
        for foot in &foot_ik.feet {
            if old_foot_ik.is_some_and(|prior| {
                prior.feet.iter().any(|f| (&f.hip, &f.knee, &f.ankle, &f.toe) == (&foot.hip, &foot.knee, &foot.ankle, &foot.toe))
            }) {
                continue;
            }
            bindings.chain_refs(skeleton, &foot.hip, &foot.knee, &foot.ankle, "Foot IK")
                .map_err(RigEditError3D::InvalidBinding)?;
            if let Some(toe) = &foot.toe {
                bindings.joint(toe).map_err(RigEditError3D::InvalidBinding)?;
            }
        }
    }
    Ok(())
}

// Reserve unchanged layers before inheriting a clock from an edited slot. In particular,
// removing layer 0 must not copy its time to a different layer using the same clip.
fn previous_layers(before: &SerializedRig3D, next: &SerializedRig3D) -> Vec<Option<usize>> {
    let mut matched = vec![None; next.layers.len()];
    let mut taken = vec![false; before.layers.len()];
    for (i, layer) in next.layers.iter().enumerate() {
        if before.layers.get(i) == Some(layer) { matched[i] = Some(i); taken[i] = true; }
    }
    for (i, layer) in next.layers.iter().enumerate() {
        if matched[i].is_some() { continue; }
        if let Some((j, _)) = before.layers.iter().enumerate().find(|(j, previous)| !taken[*j] && *previous == layer) {
            matched[i] = Some(j);
            taken[j] = true;
        }
    }
    for (i, old) in matched.iter_mut().enumerate() {
        if old.is_none() && taken.get(i) == Some(&false) && before.layers[i].clip_key == next.layers[i].clip_key { *old = Some(i); }
    }
    matched
}

pub(super) struct CompiledRig3D {
    pub(super) rig: AuthoredRigPlayback3D,
    pub(super) layer_indices: Vec<usize>,
    pub(super) constraint_indices: Vec<usize>,
    pub(super) diagnostics: Vec<RigBindingDiagnostic3D>,
}

pub(super) fn compile_rig(
    skeleton: &Skeleton,
    skin: &CookedSkin,
    authored: &SerializedRig3D,
    looping: bool,
    previous: Option<(&RigSnapshot, &AuthoredRigPlayback3D)>,
    clip_cache: &mut HashMap<String, Arc<AnimationClip>>,
) -> CompiledRig3D {
    let bindings = RigBindings::new(skeleton, skin);
    let mut rig = AuthoredRigPlayback3D::default();
    let mut layer_indices = Vec::new();
    let mut constraint_indices = Vec::new();
    let mut diagnostics = Vec::new();
    let mut report = |field: String, message: String| diagnostics.push(RigBindingDiagnostic3D { field, message });
    let prior_layers = previous.map(|(snapshot, _)| previous_layers(&snapshot.authored, authored));
    if let Some((_, previous)) = previous {
        for layer in &previous.layers.layers {
            if let Some(clip) = layer.bound_clip() { clip_cache.insert(layer.clip.clone(), clip.clone()); }
        }
    }
    for (index, layer) in authored.layers.iter().enumerate() {
        let clip = match bindings.clip(&layer.clip_key) {
            Ok(clip) => clip,
            Err(error) => { report(format!("rig_3d.layers[{index}].clip_key"), error); continue; }
        };
        let roots = match layer.mask.roots.iter().map(|root| bindings.joint(root)).collect::<Result<Vec<_>, _>>() {
            Ok(roots) => roots,
            Err(error) => { report(format!("rig_3d.layers[{index}].mask"), error); continue; }
        };
        let mask = AvatarMask::from_subtrees(skeleton, &roots);
        let mask = if layer.mask.inverted { mask.inverted(skeleton) } else { mask };
        let clip = clip_cache.entry(layer.clip_key.clone()).or_insert_with(|| Arc::new(convert_clip(clip, layer.clip_key.clone(), looping)));
        let mut runtime = AnimationLayer3D::bound(clip.clone(), mask);
        runtime.weight = layer.weight;
        runtime.speed = layer.speed;
        runtime.playing = layer.playing;
        runtime.looping = layer.looping;
        if let Some((snapshot, previous)) = previous
            && let Some(old_slot) = prior_layers.as_ref().and_then(|indices| indices[index])
            && let Ok(old_index) = snapshot.layer_indices.binary_search(&old_slot)
            && let Some(old) = previous.layers.layers.get(old_index).filter(|old| old.clip == runtime.clip) {
            runtime.preserve_playhead(old);
        }
        rig.layers.layers.push(runtime);
        layer_indices.push(index);
    }
    if let Some(root) = &authored.root_motion {
        match bindings.root(skeleton, &root.joint) {
            Ok(joint) if root.enabled => rig.root_motion = Some(RootMotion3D { apply_to_transform: root.apply_to_transform, ..RootMotion3D::new(joint) }),
            Ok(_) => {}
            Err(error) => report("rig_3d.root_motion".into(), error),
        }
    }
    if let Some(ik) = &authored.two_bone_ik {
        match bindings.chain(skeleton, ik) {
            Ok([root, mid, tip]) if ik.enabled => rig.two_bone_ik = Some(TwoBoneIk3D {
                root, mid, tip, target: Vec3::from_array(ik.target), pole: Vec3::from_array(ik.pole), weight: ik.weight,
            }),
            Ok(_) => {}
            Err(error) => report("rig_3d.two_bone_ik".into(), error),
        }
    }
    for (index, constraint) in authored.constraints.iter().enumerate() {
        let field = format!("rig_3d.constraints[{index}]");
        let compiled = match constraint {
            RigConstraint3D::TwoBoneIk(ik) => {
                if !ik.enabled { continue; }
                bindings.chain(skeleton, ik).map(|[root, mid, tip]| {
                    BoneConstraint3D::TwoBoneIk(TwoBoneIk3D {
                        root, mid, tip, target: Vec3::from_array(ik.target), pole: Vec3::from_array(ik.pole), weight: ik.weight,
                    })
                })
            }
            RigConstraint3D::Aim(aim) => {
                if !aim.enabled { continue; }
                let local_axis = match Vec3::from_array(aim.local_axis).try_normalize() {
                    Some(axis) if axis.is_finite() => axis,
                    _ => { report(field, "Aim constraint requires a non-zero local axis".into()); continue; }
                };
                bindings.joint(&aim.joint).map(|joint| {
                    BoneConstraint3D::Aim(AimConstraint3D {
                        joint, local_axis, target: Vec3::from_array(aim.target), weight: aim.weight,
                    })
                })
            }
            RigConstraint3D::Parent(p) => {
                if !p.enabled { continue; }
                bindings.joint(&p.joint).and_then(|joint| bindings.joint(&p.source_joint).map(|source_joint| {
                    BoneConstraint3D::Parent(ParentConstraint3D {
                        joint, source_joint, weight: p.weight,
                        affect_translation: p.affect_translation,
                        affect_rotation: p.affect_rotation,
                        translation_offset: Vec3::from_array(p.translation_offset),
                        rotation_offset: euler_deg_to_quat(p.rotation_offset_deg),
                    })
                }))
            }
            RigConstraint3D::Rotation(r) => {
                if !r.enabled { continue; }
                bindings.joint(&r.joint).and_then(|joint| bindings.joint(&r.source_joint).map(|source_joint| {
                    BoneConstraint3D::Rotation(RotationConstraint3D {
                        joint, source_joint, weight: r.weight, offset: euler_deg_to_quat(r.offset_deg),
                    })
                }))
            }
            RigConstraint3D::Position(p) => {
                if !p.enabled { continue; }
                bindings.joint(&p.joint).and_then(|joint| bindings.joint(&p.source_joint).map(|source_joint| {
                    BoneConstraint3D::Position(PositionConstraint3D {
                        joint, source_joint, weight: p.weight, offset: Vec3::from_array(p.offset),
                    })
                }))
            }
        };
        match compiled {
            Ok(compiled) => {
                rig.constraints.push(compiled);
                constraint_indices.push(index);
            }
            Err(error) => report(field, error),
        }
    }
    if let Some(foot_ik) = &authored.foot_ik {
        match bindings.joint(&foot_ik.pelvis) {
            Ok(pelvis) if foot_ik.enabled => {
                let mut feet = Vec::with_capacity(foot_ik.feet.len());
                for (index, foot) in foot_ik.feet.iter().enumerate() {
                    let field = format!("rig_3d.foot_ik.feet[{index}]");
                    let chain = match bindings.chain_refs(skeleton, &foot.hip, &foot.knee, &foot.ankle, "Foot IK") {
                        Ok(chain) => chain,
                        Err(error) => { report(field, error); continue; }
                    };
                    let toe = match &foot.toe {
                        Some(toe_ref) => match bindings.joint(toe_ref) {
                            Ok(idx) => Some(idx),
                            Err(error) => { report(field, error); continue; }
                        },
                        None => None,
                    };
                    let foot_up_axis = Vec3::from_array(foot.foot_up_axis)
                        .try_normalize()
                        .filter(|v| v.is_finite())
                        .unwrap_or(Vec3::Y);
                    feet.push(FootChain3D {
                        hip: chain[0], knee: chain[1], ankle: chain[2], toe,
                        pole_offset: Vec3::from_array(foot.pole_offset),
                        foot_height: foot.foot_height,
                        foot_up_axis,
                        weight: foot.weight,
                    });
                }
                rig.foot_grounding = Some(FootGroundingIk3D {
                    enabled: foot_ik.enabled,
                    pelvis,
                    max_pelvis_drop: foot_ik.max_pelvis_drop,
                    pelvis_smooth_speed: foot_ik.pelvis_smooth_speed,
                    foot_smooth_speed: foot_ik.foot_smooth_speed,
                    align_foot_rotation: foot_ik.align_foot_rotation,
                    max_foot_tilt_deg: foot_ik.max_foot_tilt_deg,
                    weight: foot_ik.weight,
                    feet,
                });
            }
            Ok(_) => {}
            Err(error) => report("rig_3d.foot_ik.pelvis".into(), error),
        }
    }
    CompiledRig3D { rig, layer_indices, constraint_indices, diagnostics }
}
