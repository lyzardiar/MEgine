//! Build a two-bone solver from the selected joint and its actual ancestors.
use super::{author::*, *};
use me_scene::{SceneOp, TransactionBatch};

pub(super) struct Candidate<'a> {
    pub id: u32,
    name: &'a str,
    chain: TwoBoneIkChain2D,
    local: me_ecs::LocalTransform,
}

impl Candidate<'_> {
    pub fn label(&self) -> String {
        let offset = if matches!(self.chain.effector, IkEffector2D::LocalOffset { .. }) { " + [1, 0]" } else { "" };
        format!("#{}{} {}  ({} → {})", self.id, offset, self.name, self.chain.root_joint_id, self.chain.mid_joint_id)
    }
}

pub(super) fn candidates<'a>(app: &App, state: &EditorState, host: Entity, rig: &'a ResolvedSpriteRig2D, ik: &SpriteIk2D) -> Vec<Candidate<'a>> {
    if !can_add(ik) { return Vec::new(); }
    let Some(frame) = goals::GoalPose::sample(app, state, host, host, true) else { return Vec::new() };
    let reserved = diagnostics::reserved_joints(rig, ik, None);
    rig.asset().skeleton.joints.iter().filter_map(|end| {
        let parent = joint(rig, end.parent_id?)?;
        let (root_joint_id, mid_joint_id, effector) = match parent.parent_id {
            Some(root) => (root, parent.id, IkEffector2D::Joint { tip_joint_id: end.id }),
            None if children(rig, end.id).next().is_none() => (parent.id, end.id, IkEffector2D::default()),
            None => return None,
        };
        if reserved.contains(&root_joint_id) || reserved.contains(&mid_joint_id) { return None; }
        let mut chain = TwoBoneIkChain2D { root_joint_id, mid_joint_id, effector, ..Default::default() };
        let [root, mid, tip] = matrices(rig, &chain, Some(&frame.joints))?;
        let upper = (mid.w_axis - root.w_axis).truncate().truncate();
        let lower = (tip.w_axis - mid.w_axis).truncate().truncate();
        if [upper.length(), lower.length()].into_iter().any(|len| !len.is_finite() || len < 1e-5) { return None; }
        // PreserveAnatomy evaluates the bend in rig space, before the renderer's flips.
        if upper.perp_dot(lower) < 0.0 { chain.bend_direction = BendDirection2D::Clockwise; }
        Some(Candidate { id: end.id, name: &end.name, chain, local: frame.local(tip, me_base::Vec3::ONE)? })
    }).collect()
}

pub(super) fn create(state: &mut EditorState, app: &mut App, host: Entity, id: u32) {
    let Some(rig) = rig(&app.world, host) else { return };
    let Some(mut ik) = app.world.get::<SpriteIk2D>(host).cloned() else { return };
    let Some(candidate) = candidates(app, state, host, rig, &ik).into_iter().find(|tip| tip.id == id) else { return };
    let Some(cid) = ik.add_chain() else { return };
    let chain = ik.chain_mut(cid).unwrap();
    *chain = TwoBoneIkChain2D { id: cid, name: format!("{} IK", candidate.name), ..candidate.chain };
    let target = goals::create(&app.world, host, chain, candidate.local);
    let set = SceneOp::SetSpriteIk2D { entity_bits: host.to_bits(), value: Some(snapshot(&app.world, &ik)) };
    if state.commit_tx(app, TransactionBatch { label: "Create IK Chain and Target".into(), ops: vec![set, target] }).is_some() {
        app.world.get_resource_or_init::<UiState>().folded.remove(&(host, cid));
        state.ik2d_expanded_chain = Some((host, cid));
    }
}
