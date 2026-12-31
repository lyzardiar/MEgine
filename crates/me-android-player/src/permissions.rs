use android_activity::AndroidApp;
use jni::objects::JValue;
use me_script::android_permission_api::{AndroidPermissionBackend, AndroidPermissionStatus};

pub(super) struct Permissions(pub AndroidApp);

impl AndroidPermissionBackend for Permissions {
    fn status(&self, name: &str) -> AndroidPermissionStatus {
        use AndroidPermissionStatus::*;
        match crate::jni_bridge::with_activity(&self.0, |env, activity| {
            let name = env.new_string(name)?;
            env.call_method(activity, jni::jni_str!("getEnginePermissionStatus"), jni::jni_sig!("(Ljava/lang/String;)I"),
                &[JValue::Object(name.as_ref())])?.i()
        }) {
            Ok(0) => Denied,
            Ok(1) => Granted,
            Ok(2) => Pending,
            _ => Unavailable,
        }
    }

    fn request(&self, name: &str) {
        if let Err(error) = crate::jni_bridge::with_activity(&self.0, |env, activity| {
            let name = env.new_string(name)?;
            env.call_method(activity, jni::jni_str!("requestEnginePermission"), jni::jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(name.as_ref())])?;
            Ok(())
        }) {
            tracing::warn!(%error, permission = name, "Android permission request unavailable");
        }
    }
}
