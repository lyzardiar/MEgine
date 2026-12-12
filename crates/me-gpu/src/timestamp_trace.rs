//! Persist opt-in readback evidence after the ring leaves the measured workload.

use std::{
    fs::{self, File}, io::{self, BufWriter, Write}, path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicU64, Ordering}},
};
use wgpu::wgc::readback_trace::{ReadbackEventKind, ReadbackTrace};

pub(super) const OUTPUT_ENV: &str = "ME_GP07_READBACK_TRACE";
pub(super) const CAPACITY: usize = 65_536;
static OUTPUT_ID: AtomicU64 = AtomicU64::new(0);

pub(super) struct TraceOutput {
    directory: PathBuf,
    trace: Arc<ReadbackTrace>,
}

impl TraceOutput {
    pub(super) fn new(directory: PathBuf, trace: Arc<ReadbackTrace>) -> Self { Self { directory, trace } }

    pub(super) fn write(&self) {
        if let Err(error) = self.write_csv() {
            eprintln!("GP-07 readback trace {}: {error}", self.directory.display());
        }
    }

    fn write_csv(&self) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let id = OUTPUT_ID.fetch_add(1, Ordering::Relaxed);
        let path = self.directory.join(format!("readback-{}-{id}.csv", std::process::id()));
        write_trace(&path, &self.trace)
    }
}

fn write_trace(path: &Path, trace: &ReadbackTrace) -> io::Result<()> {
    let (events, dropped) = trace.snapshot();
    let mut writer = BufWriter::new(File::create_new(path)?);
    writeln!(writer, "# dropped_events={dropped}")?;
    writeln!(writer, "time_ns,event,buffer_id,reservation_id,submission_index,fence_watermark,detail")?;
    for event in events {
        let (kind, detail) = match event.kind {
            ReadbackEventKind::QueueSubmitStart => ("queue_submit_start", 0),
            ReadbackEventKind::QueueSubmitEnd => ("queue_submit_end", 0),
            ReadbackEventKind::Submitted => ("submitted", 0),
            ReadbackEventKind::Fence => ("fence", 0),
            ReadbackEventKind::Registered { wait_for } => ("registered", wait_for),
            ReadbackEventKind::SignalPublished { success } => ("signal_published", u64::from(success)),
            ReadbackEventKind::Retired => ("retired", 0),
        };
        writeln!(writer, "{},{kind},{},{},{},{},{detail}", event.time_ns, event.buffer_id, event.reservation, event.submission, event.fence)?;
    }
    writer.flush()
}
