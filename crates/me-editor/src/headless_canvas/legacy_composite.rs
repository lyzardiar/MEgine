use super::Verification;
use std::path::Path;

impl Verification {
    pub(super) fn capture_legacy_composite(&mut self, path: &Path) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        self.refresh_tree_inputs();
        let checkout = std::env::current_dir()?;
        let fixture = path.parent().expect("legacy composite output directory").join("project");
        let roots = [(fixture.to_string_lossy(), "<fixture>"), (checkout.to_string_lossy(), "<checkout>")];
        let diagnostics = self.state.console_logs.iter().cloned().enumerate().map(|(index, mut entry)| {
            entry.time = format!("00:00:00.{index:03}");
            entry.message = stable_message(&entry.message, &roots);
            entry
        }).collect();
        let status = stable_message(&self.state.status_message, &roots);
        let live_console = std::mem::replace(&mut self.state.console_logs, diagnostics);
        let live_status = std::mem::replace(&mut self.state.status_message, status);
        let tree = self.build_tree();
        self.state.console_logs = live_console;
        self.state.status_message = live_status;
        self.capture_tree(&tree, None, path)
    }
}

fn stable_message(message: &str, roots: &[(std::borrow::Cow<'_, str>, &str)]) -> String {
    // Preserve the event, counters and diagnostic text. Only wall-clock values and the two known roots vary between runs.
    let message = if message.starts_with("Entered Play Mode (snapshot ") {
        "Entered Play Mode (snapshot 0.00 ms)".to_owned()
    } else if message.starts_with("Exited Play Mode & restored (") {
        "Exited Play Mode & restored (0.00 ms)".to_owned()
    } else if message.starts_with("Loaded '") && let Some((scene, elapsed)) = message.rsplit_once("' in ")
        && let Some((_, counts)) = elapsed.split_once(" ms (")
    {
        format!("{scene}' in 0 ms ({counts}")
    } else {
        message.to_owned()
    };
    roots.iter().fold(message, |text, (root, name)| text.replace(root.as_ref(), name))
}
