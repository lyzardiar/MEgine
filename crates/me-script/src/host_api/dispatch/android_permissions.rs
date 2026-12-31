use super::{Invocation, Snapshot, StagedOp};
use rquickjs::{Ctx, Exception, IntoJs, Value};
use std::cell::RefCell;

pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, snapshot: &Snapshot, op: &str, value: Value<'js>) -> rquickjs::Result<Value<'js>> {
    let name = value.as_string().ok_or_else(|| Exception::throw_type(ctx, "Android permission name must be a string"))?.to_string()?;
    let permissions = snapshot.android_permissions.as_ref();
    if op == "androidPermissions.getStatus" {
        return permissions.map_or("unsupported", |runtime| runtime.status(&name)).into_js(ctx);
    }
    let mut current = current.borrow_mut();
    let invocation = current.as_mut().expect("active invocation");
    let accepted = invocation.reload.is_none()
        && permissions.is_some_and(|runtime| runtime.can_request(&name))
        && !invocation.ops.iter().any(|op| matches!(op, StagedOp::AndroidPermissionRequest(pending) if *pending == name));
    if accepted { invocation.ops.push(StagedOp::AndroidPermissionRequest(name)); }
    accepted.into_js(ctx)
}
