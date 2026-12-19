//! Moving selected Creator artwork is a local Inspector edit. Keep the saved
//! hierarchy immutable and rerasterize a separate draft only on release.
use super::{NodeIdentity, Selection, State, node_identity};
use crate::external_projects::cocos::Prepared;
use me_ui::{UiRect, UiTree};

pub(in crate::external_project_ui) struct Draft {
    uuid: String,
    xy: [f64; 2],
    prepared: Prepared,
}

pub(in crate::external_project_ui) struct Move {
    owner: usize,
    uuid: String,
    serial: u64,
    frame: UiRect,
    viewport: UiRect,
    start: [f64; 2],
    basis: [[f32; 2]; 2],
    pub(in crate::external_project_ui) offset: [f32; 2],
}

impl Move {
    pub(in crate::external_project_ui) fn position(&self) -> [f64; 2] {
        std::array::from_fn(|i| {
            self.start[i]
                + (self.offset[0] as f64 * self.basis[0][i] as f64
                    + self.offset[1] as f64 * self.basis[1][i] as f64)
        })
    }
}

impl State {
    pub(in crate::external_project_ui) fn layout_prepared(&self) -> Option<&Prepared> {
        if let Some(draft) = &self.preview.moved {
            return Some(&draft.prepared);
        }
        self.scene()?.preview.as_ref()
    }

    pub(in crate::external_project_ui) fn layout_hit(
        &self,
        tree: &UiTree,
        [x, y]: [f32; 2],
    ) -> Option<usize> {
        if self.dialog.is_some() || self.registry.busy() || self.preview.receiver.is_some() {
            return None;
        }
        let viewport = crate::workspace::find_rect(tree, "ExternalPreviewViewport")?;
        let frame = crate::workspace::find_rect(tree, "ExternalFrame")?;
        if !viewport.contains(x, y)
            || !frame.contains(x, y)
            || frame.width <= 0.
            || frame.height <= 0.
        {
            return None;
        }
        let (_, pixels) = self.frame()?;
        let size = [pixels.width(), pixels.height()];
        let pixel = [
            (x - frame.x) * size[0] as f32 / frame.width,
            (y - frame.y) * size[1] as f32 / frame.height,
        ];
        self.layout_prepared()?
            .pick(size, pixel, &self.preview.suppressed)
    }

    fn form_xy(&self, uuid: &str) -> Option<[f64; 2]> {
        let form = self.link.as_ref()?.form.as_ref()?;
        if form.uuid != uuid || form.path != self.scene()?.path {
            return None;
        }
        let field = |key: &str| {
            form.value(key)?
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
        };
        Some([field("pos_x")?, field("pos_y")?])
    }

    // The preview represents only the Position values used when it was built.
    // Reverting the form, changing selection, or switching documents drops it.
    pub(in crate::external_project_ui) fn reconcile_position_draft(&mut self) {
        if let Some(draft) = &self.preview.moved
            && self.form_xy(&draft.uuid) != Some(draft.xy)
        {
            self.preview.moved = None;
            self.render_filtered();
        }
    }

    pub(in crate::external_project_ui) fn begin_move(
        &self,
        tree: &UiTree,
        origin: [f32; 2],
    ) -> Option<Move> {
        if !self.editing_link() || self.link_busy() || self.session()?.stale {
            return None;
        }
        let link = self.link.as_ref()?;
        if !link.connected || link.remote_dirty {
            return None;
        }
        let form = link.form.as_ref()?;
        let Selection::Node(id) = self.selected.as_ref()? else {
            return None;
        };
        let owner = self.layout_hit(tree, origin)?;
        let scene = self.scene()?;
        let node = scene.node(owner)?;
        if &node.id != id {
            return None;
        }
        match node_identity(scene, node) {
            Some(NodeIdentity::SerializedId(uid)) if form.uuid == uid => (),
            Some(NodeIdentity::PrefabFileId(uid)) if form.file_id.as_deref() == Some(uid) => (),
            _ => return None,
        }
        let start = self.form_xy(&form.uuid)?;
        // Do not drag an object whose actual position differs from this frame.
        let shown = match &self.preview.moved {
            Some(draft) if draft.uuid == form.uuid => draft.xy,
            Some(_) => return None,
            None => [node.position[0] as f64, node.position[1] as f64],
        };
        if start.map(|v| v as f32) != shown.map(|v| v as f32) {
            return None;
        }
        let frame = crate::workspace::find_rect(tree, "ExternalFrame")?;
        let viewport = crate::workspace::find_rect(tree, "ExternalPreviewViewport")?;
        let (serial, pixels) = self.frame()?;
        let size = [pixels.width(), pixels.height()];
        let prepared = scene.preview.as_ref()?;
        let basis = [
            prepared.local_position_delta(
                scene,
                owner,
                size,
                [size[0] as f32 / frame.width, 0.],
            )?,
            prepared.local_position_delta(
                scene,
                owner,
                size,
                [0., size[1] as f32 / frame.height],
            )?,
        ];
        Some(Move {
            owner,
            serial,
            uuid: form.uuid.clone(),
            frame,
            viewport,
            start,
            basis,
            offset: [0.; 2],
        })
    }

    pub(in crate::external_project_ui) fn stage_move(
        &mut self,
        tree: &UiTree,
        point: [f32; 2],
        movement: Move,
    ) -> Option<()> {
        if self.dialog.is_some()
            || self.link_busy()
            || self.registry.busy()
            || self.preview.receiver.is_some()
            || self.preview.serial != movement.serial
            || !movement.viewport.contains(point[0], point[1])
            || self.form_xy(&movement.uuid)? != movement.start
            || self.session()?.stale
        {
            return None;
        }
        let frame = crate::workspace::find_rect(tree, "ExternalFrame")?;
        if [frame.x, frame.y, frame.width, frame.height]
            != [
                movement.frame.x,
                movement.frame.y,
                movement.frame.width,
                movement.frame.height,
            ]
        {
            return None;
        }
        let scene = self.scene()?;
        let node = scene.node(movement.owner)?;
        if !matches!(self.selected.as_ref(), Some(Selection::Node(id)) if id==&node.id) {
            return None;
        }
        let xy = movement.position();
        if xy == movement.start
            || !xy
                .iter()
                .all(|v| v.is_finite() && v.abs() <= super::form::MAX_MAGNITUDE)
        {
            return None;
        }
        let delta = [
            xy[0] as f32 - node.position[0],
            xy[1] as f32 - node.position[1],
        ];
        let prepared = scene
            .preview
            .as_ref()?
            .moved_subtree(scene, movement.owner, delta)?;
        let form = self.link.as_mut()?.form.as_mut()?;
        for (i, key) in ["pos_x", "pos_y"].into_iter().enumerate() {
            if xy[i] != movement.start[i] {
                form.set(key, xy[i].to_string());
            }
        }
        self.preview.moved = Some(Draft {
            uuid: movement.uuid,
            xy,
            prepared,
        });
        self.focus("ExternalPreviewViewport");
        self.render_filtered();
        Some(())
    }
}
