//! The CLI writes these templates and the Editor verifies them before publication.
const INDEX: &str = include_str!("host/index.html");
const REPORT: &str = include_str!("host/report.js");
pub const SCRIPT: &str = include_str!("host/host.js");
pub const LOADER: &str = include_str!("host/single.js");

pub fn directory_html() -> String { INDEX.replace("/* ME_WEB_REPORT */", REPORT) }

pub fn single_preamble<E>(quote: impl Fn(&str) -> Result<String, E>) -> Result<String, E> {
    let (head, _) = INDEX.split_once("<script>").expect("Web report bootstrap");
    let runtime = format!("{REPORT}\nif (window.__MENGINE_LAUNCH_REPORT__.status === 'Booting') {{\n{SCRIPT}\n}}\n");
    let html = quote(&format!("{head}</body></html>"))?;
    let runtime = quote(&runtime)?;
    Ok(format!("const html = {html};\nconst runtime = {runtime};\nconst files = new Map([\n"))
}
