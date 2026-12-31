use android_activity::AndroidApp;
use jni::{Env, JavaVM, errors::Result, objects::{JIntArray, JObject, JString, JValue}, refs::Global};

use crate::report::LaunchReport;

pub(super) fn with_activity<T>(app: &AndroidApp, call: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
    // The VM and global Activity reference are owned by AndroidApp for this call.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        let raw = app.activity_as_ptr().cast();
        let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
        let result = call(env, &activity);
        if result.is_err() && env.exception_check() { env.exception_clear(); }
        result
    })
}

pub fn identity(app: &AndroidApp, report: &mut LaunchReport) {
    let result = with_activity(app, |env, activity| {
        report.sdk_int = env.get_static_field(jni::jni_str!("android/os/Build$VERSION"), jni::jni_str!("SDK_INT"), jni::jni_sig!("I"))?.i()? as u32;
        let name = env.call_method(activity, jni::jni_str!("getPackageName"), jni::jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        let name = JString::cast_local(env, name)?;
        report.package_id = name.try_to_string(env)?;
        Ok(())
    });
    if let Err(error) = result { tracing::warn!(%error, "Android identity unavailable"); }
}

pub fn safe_area(app: &AndroidApp, size: [u32; 2]) -> Option<[f32; 4]> {
    if size.contains(&0) { return None; }
    let [left, top, right, bottom, _, width, height] = with_activity(app, |env, activity| {
        let insets = env.call_method(activity, jni::jni_str!("getSafeAreaSnapshotPx"), jni::jni_sig!("()[I"), &[])?.l()?;
        let insets = JIntArray::cast_local(env, insets)?;
        let mut snapshot = [0; 7];
        insets.get_region(env, 0, &mut snapshot)?;
        Ok(snapshot)
    }).ok()?;
    (width > 0 && height > 0 && [width as u32, height as u32] == size)
        .then(|| [left, top, right, bottom].map(|edge| edge.max(0) as f32))
}

pub fn legacy_primary_touch(app: &AndroidApp) -> bool {
    with_activity(app, |env, activity| {
        let intent = env.call_method(activity, jni::jni_str!("getIntent"), jni::jni_sig!("()Landroid/content/Intent;"), &[])?.l()?;
        if intent.is_null() { return Ok(false); }
        let key = env.new_string("mengine_legacy_primary_touch")?;
        env.call_method(&intent, jni::jni_str!("getBooleanExtra"), jni::jni_sig!("(Ljava/lang/String;Z)Z"),
            &[JValue::Object(key.as_ref()), JValue::Bool(jni::sys::JNI_FALSE)])?.z()
    }).unwrap_or(false)
}

pub fn fatal_dialog(app: &AndroidApp, error: &crate::BootError) -> bool {
    with_activity(app, |env, activity| {
        let code = env.new_string(format!("{:?}", error.code))?;
        let message = env.new_string(error.to_string())?;
        env.call_method(activity, jni::jni_str!("showFatalErrorDialog"), jni::jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
            &[JValue::Object(code.as_ref()), JValue::Object(message.as_ref())])?;
        Ok(())
    }).is_ok()
}
