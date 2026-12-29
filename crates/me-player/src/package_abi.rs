//! Scene archive version consumed by the Windows player in a dedicated PE section.

// The build script retains this symbol when the linker discards unused sections.
#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".meabi")]
static ME_PLAYER_SCENE_ABI: [u8; 8] = *me_scene::format::SCENE_BIN_MAGIC;
