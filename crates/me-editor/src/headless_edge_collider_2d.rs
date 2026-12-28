use crate::{
    edge_collider_2d_verification_args as cli,
    headless_physics_3d::evidence::{Result, output_directory_under, write_json},
    headless_polygon_collider_2d::{EditorRuntime, run_edge_author_cases},
};
use serde_json::json;
use std::ffi::OsString;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let options = cli::parse(args, true)?;
    Some(options.and_then(|options| {
        std::thread::Builder::new().name("edge-collider-2d-editor-proof".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(options)).map_err(|error| error.to_string())?.join().map_err(|_| "Edge Collider 2D Editor proof panicked".to_owned())?
    }))
}

fn verify(options: cli::Options) -> Result {
    let output = output_directory_under(&options.output, cli::PROOF)?;
    let case = options.case.as_deref();
    let author = run_edge_author_cases(&output, case, options.capture);
    let author_failed = author.iter().filter(|row| row["ok"] != true).count();
    write_json(&output.join("editor-edge-author-receipt.json"), &json!({
        "schema_version":1, "host":"editor", "case_filter":case, "cases":author, "failed":author_failed,
        "exit_code":u8::from(author_failed != 0),
    }))?;
    let saved = if case == Some("EC-08") { "EC-08.play-stop-wide" } else { "EC-07-wide" };
    let saved = output.join(saved).join("project/assets/edge.mscene.ron");
    let authored = options.authored.as_deref().or_else(|| (author_failed == 0 && saved.is_file() && (case.is_none() || case == Some("EC-08")))
        .then_some(saved.as_path()));
    let runtime = me_scene_importer::edge_collider_2d_probe::run_with_inputs(&mut EditorRuntime::default(), "editor", &output, case, options.fixtures.as_deref(), authored);
    if author_failed != 0 { return Err(format!("{author_failed} Scene author checks failed in {}", output.display())); }
    runtime
}
