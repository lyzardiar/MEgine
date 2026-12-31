//! Script access to the project's declared Android permissions.

use bevy_ecs::prelude::Resource;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AndroidPermissionStatus { Granted, Denied, Pending, Unavailable }

pub trait AndroidPermissionBackend: Send + Sync + 'static {
    fn status(&self, name: &str) -> AndroidPermissionStatus;
    fn request(&self, name: &str);
}

struct Permissions {
    declarations: Vec<String>,
    backend: Box<dyn AndroidPermissionBackend>,
}

#[derive(Clone, Resource)]
pub struct AndroidPermissionRuntime(Arc<Permissions>);

impl PartialEq for AndroidPermissionRuntime {
    fn eq(&self, other: &Self) -> bool { Arc::ptr_eq(&self.0, &other.0) }
}

impl AndroidPermissionRuntime {
    pub fn new(declarations: Vec<String>, backend: impl AndroidPermissionBackend) -> Self {
        Self(Arc::new(Permissions { declarations, backend: Box::new(backend) }))
    }

    pub(crate) fn status(&self, name: &str) -> &'static str {
        if !self.is_declared(name) { return "undeclared"; }
        match self.0.backend.status(name) {
            AndroidPermissionStatus::Granted => "granted",
            AndroidPermissionStatus::Denied => "denied",
            AndroidPermissionStatus::Pending => "pending",
            AndroidPermissionStatus::Unavailable => "unavailable",
        }
    }

    pub(crate) fn can_request(&self, name: &str) -> bool {
        self.is_declared(name) && self.0.backend.status(name) == AndroidPermissionStatus::Denied
    }

    pub(crate) fn request(&self, name: &str) {
        if self.can_request(name) { self.0.backend.request(name); }
    }

    fn is_declared(&self, name: &str) -> bool {
        self.0.declarations.iter().any(|declared| declared == name)
    }
}
