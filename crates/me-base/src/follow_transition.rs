/// How a camera transitions when its target changes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum FollowTransitionMode {
    #[default]
    Smooth,
    Snap,
}
