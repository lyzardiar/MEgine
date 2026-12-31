use super::*;
use crate::android_permission_api::{AndroidPermissionBackend, AndroidPermissionRuntime, AndroidPermissionStatus};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

const CAMERA: &str = "android.permission.CAMERA";

struct Permissions(Arc<AtomicUsize>);

impl AndroidPermissionBackend for Permissions {
    fn status(&self, name: &str) -> AndroidPermissionStatus {
        assert_eq!(name, CAMERA);
        match self.0.load(Ordering::Relaxed) {
            0 => AndroidPermissionStatus::Denied,
            1 => AndroidPermissionStatus::Pending,
            _ => AndroidPermissionStatus::Granted,
        }
    }

    fn request(&self, name: &str) {
        assert_eq!(name, CAMERA);
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn android_permissions_require_an_explicit_successful_callback_and_a_declaration() {
    let project = Project::new();
    project.write("assets/permissions.js", r#"
        const camera = "android.permission.CAMERA";
        const microphone = "android.permission.RECORD_AUDIO";
        const same = (value, expected) => { if (value !== expected) throw Error(`${value} !== ${expected}`); };
        globalThis.unsupported = () => {
            same(ME.androidPermissions.getStatus(camera), "unsupported");
            same(ME.androidPermissions.request(camera), false);
        };
        globalThis.discardRequest = () => {
            same(ME.androidPermissions.getStatus(camera), "denied");
            same(ME.androidPermissions.request(camera), true);
            throw Error("discard permission request");
        };
        globalThis.requestCamera = () => {
            same(ME.androidPermissions.getStatus(microphone), "undeclared");
            same(ME.androidPermissions.request(microphone), false);
            same(ME.androidPermissions.request(camera), true);
            same(ME.androidPermissions.request(camera), false);
        };
        globalThis.pending = () => {
            same(ME.androidPermissions.getStatus(camera), "pending");
            same(ME.androidPermissions.request(camera), false);
        };
        globalThis.granted = () => {
            same(ME.androidPermissions.getStatus(camera), "granted");
            same(ME.androidPermissions.request(camera), false);
        };
    "#);
    let requests = Arc::new(AtomicUsize::new(0));
    let mut app = app();
    let actor = app.world.spawn(TestScene::new("actor", 1)).id();
    let options = ScriptSessionOptions::player(project.root(), Some("assets/permissions.js".into())).with_adapter(TestAdapter);
    begin_play_session(&mut app.world, options).unwrap();
    call_canvas_global_callback(&mut app.world, actor, "unsupported", 1).unwrap();
    app.world.insert_resource(AndroidPermissionRuntime::new(vec![CAMERA.to_owned()], Permissions(Arc::clone(&requests))));
    let error = call_canvas_global_callback(&mut app.world, actor, "discardRequest", 1).unwrap_err();
    assert!(error.to_string().contains("discard permission request"));
    assert_eq!(requests.load(Ordering::Relaxed), 0);
    call_canvas_global_callback(&mut app.world, actor, "requestCamera", 1).unwrap();
    call_canvas_global_callback(&mut app.world, actor, "pending", 1).unwrap();
    assert_eq!(requests.load(Ordering::Relaxed), 1);
    requests.store(2, Ordering::Relaxed);
    call_canvas_global_callback(&mut app.world, actor, "granted", 1).unwrap();
}
