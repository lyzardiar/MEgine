//! Android APK validation and NativeActivity player.

mod boot;
mod report;
#[cfg(any(target_os = "android", test))]
mod session;

pub use boot::{ASSET_INDEX, AndroidAssetIndex, AndroidAssetEntry, BootAssets, RuntimeScene};
pub use report::{BootError, BootStage, ErrorCode};

#[cfg(target_os = "android")]
mod audio;
#[cfg(target_os = "android")]
mod jni_bridge;
#[cfg(target_os = "android")]
mod logcat;
#[cfg(target_os = "android")]
mod permissions;
#[cfg(target_os = "android")]
mod presentation;
#[cfg(target_os = "android")]
mod runner;
#[cfg(any(target_os = "android", test))]
mod static_meshes;
#[cfg(target_os = "android")]
mod surface;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    logcat::install(app.internal_data_path().map(|home| home.join("MEngine/Logs/Player.log")));
    let mut report = report::LaunchReport::new();
    let caught = catch_unwind(AssertUnwindSafe(|| {
        jni_bridge::identity(&app, &mut report);
        report.emit("Booting");
        runner::run(app, &mut report)
    }));
    match caught {
        Ok(Ok(())) => {}
        Ok(Err(error)) => report.fail(error),
        Err(panic) => {
            let message = panic.downcast_ref::<String>().map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("Rust panic");
            report.fail(BootError::new(report.stage, ErrorCode::UnhandledRustPanic, message));
        }
    }
}
