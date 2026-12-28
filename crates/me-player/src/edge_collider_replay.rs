use crate::{
    edge_collider_2d_verification_args as cli,
    physics_3d_capture::evidence::output_directory_under,
    polygon_collider_replay::Player,
};
use me_app::App;
use me_scene_importer::edge_collider_2d_probe::{self, Host, Result};
use std::{ffi::OsString, path::Path};

impl Host for Player {
    fn load(&mut self, root: &Path, scene: &Path) -> Result { Player::load(self, root, scene) }
    fn app(&mut self) -> &mut App { Player::app(self) }
}

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let options = cli::parse(args, false)?;
    Some(options.and_then(|options| {
        std::thread::Builder::new().name("edge-collider-2d-player-proof".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                if options.case.as_deref() == Some("EC-07") { return Err("EC-07 requires the Editor Scene host".into()); }
                let output = output_directory_under(&options.output, cli::PROOF)?;
                edge_collider_2d_probe::run_with_inputs(&mut Player::default(), "player", &output, options.case.as_deref(),
                    options.fixtures.as_deref(), options.authored.as_deref())
            }).map_err(|error| error.to_string())?.join().map_err(|_| "Edge Collider 2D Player proof panicked".to_owned())?
    }))
}
