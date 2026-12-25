//! Sprite binding choices and ordered IK chains are indivisible Inspector edits.
use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, asset_identity, required}};
use crate::{SerializedSpriteIk2D as Ik, SerializedTwoBoneIkChain2D as Chain};
use me_render::{IkEffector2D, sprite_ik::MAX_IK_SOLVERS_PER_SKIN};

pub(super) const BINDING: Field = Field {
    key: "sprite_skin_2d.binding",
    read: |row| row.sprite_skin_2d.as_ref().map(|skin| {
        let identity = asset_identity((skin.rig_guid, &skin.rig_path, 0));
        Value::project(&(skin.rig_guid, &skin.rig_path, skin.shared_member), &(identity, skin.shared_member))
    }).transpose(),
    write: |row, value| {
        let skin = row.sprite_skin_2d.as_mut().ok_or(Error::ComponentMissing)?;
        (skin.rig_guid, skin.rig_path, skin.shared_member) = required(value)?.decode()?;
        Ok(())
    },
};

pub(super) const LIBRARY: Field = Field {
    key: "shared_sprite_skeleton_2d.library",
    read: |row| row.shared_sprite_skeleton_2d.as_ref().map(|library| {
        Value::project(library, &asset_identity((Some(library.library_guid), &library.library_path, 0)))
    }).transpose(),
    write: |row, value| {
        *row.shared_sprite_skeleton_2d.as_mut().ok_or(Error::ComponentMissing)? = required(value)?.decode()?;
        Ok(())
    },
};

// Historical NaN payloads must survive unrelated edits, undo, and Revert.
type Chains = Vec<(Chain, u32, [u32; 2])>;

fn bits(solvers: &[Chain]) -> Chains {
    solvers.iter().cloned().map(|mut chain| {
        let weight = std::mem::take(&mut chain.weight).to_bits();
        let offset = match &mut chain.effector {
            IkEffector2D::LocalOffset { offset } => std::mem::take(offset).map(f32::to_bits),
            _ => [0; 2],
        };
        (chain, weight, offset)
    }).collect()
}

fn chains(bits: Chains) -> Vec<Chain> {
    bits.into_iter().map(|(mut chain, weight, xy)| {
        chain.weight = f32::from_bits(weight);
        if let IkEffector2D::LocalOffset { offset } = &mut chain.effector { *offset = xy.map(f32::from_bits); }
        chain
    }).collect()
}

fn same_solvers(a: &[Chain], b: &[Chain]) -> bool {
    if a == b { return true; }
    a.len() == b.len() && a.iter().any(|chain| chain.weight.is_nan()
        || matches!(chain.effector, IkEffector2D::LocalOffset { offset } if offset.into_iter().any(f32::is_nan))) && bits(a) == bits(b)
}

pub(crate) fn same_ik(before: Option<&Ik>, after: Option<&Ik>) -> bool {
    match (before, after) {
        (Some(a), Some(b)) => a.enabled == b.enabled && a.next_solver_id == b.next_solver_id
            && (a.weight == b.weight || a.weight.to_bits() == b.weight.to_bits()) && same_solvers(&a.solvers, &b.solvers),
        _ => before.is_none() && after.is_none(),
    }
}

fn normalize_counter(ik: &mut Ik) {
    let largest = ik.solvers.iter().map(|solver| solver.id).max().unwrap_or(0);
    ik.next_solver_id = ik.next_solver_id.max(largest.saturating_add(1));
}

pub(super) const IK: Component = Component {
    whole: Field {
        key: "sprite_ik_2d",
        read: |row| row.sprite_ik_2d.as_ref().map(|ik| match Value::new(ik) {
            Err(Error::NonFinite) => Value::archived(ik, (ik.enabled, ik.weight.to_bits(), ik.next_solver_id, bits(&ik.solvers))),
            value => value,
        }).transpose(),
        write: |row, value| {
            row.sprite_ik_2d = value.map(|v| v.decode_archived(|(enabled, weight, next_solver_id, solvers)| Ik {
                enabled, weight: f32::from_bits(weight), next_solver_id, solvers: chains(solvers),
            })).transpose()?;
            if let Some(ik) = &mut row.sprite_ik_2d { normalize_counter(ik); }
            Ok(())
        },
    },
    fields: &[
        Field {
            key: "sprite_ik_2d.enabled",
            read: |row| row.sprite_ik_2d.as_ref().map(|ik| Value::new(&ik.enabled)).transpose(),
            write: |row, value| {
                row.sprite_ik_2d.as_mut().ok_or(Error::ComponentMissing)?.enabled = required(value)?.decode()?;
                Ok(())
            },
        },
        Field {
            key: "sprite_ik_2d.weight",
            read: |row| row.sprite_ik_2d.as_ref().map(|ik| Value::archived(&ik.weight, ik.weight.to_bits())).transpose(),
            write: |row, value| {
                row.sprite_ik_2d.as_mut().ok_or(Error::ComponentMissing)?.weight = required(value)?.decode_archived(f32::from_bits)?;
                Ok(())
            },
        },
        Field {
            key: "sprite_ik_2d.solvers",
            read: |row| row.sprite_ik_2d.as_ref().map(|ik| match Value::new(&ik.solvers) {
                Err(Error::NonFinite) => Value::archived(&ik.solvers, bits(&ik.solvers)),
                value => value,
            }).transpose(),
            write: |row, value| {
                let ik = row.sprite_ik_2d.as_mut().ok_or(Error::ComponentMissing)?;
                ik.solvers = required(value)?.decode_archived(chains)?;
                // Never expose or reuse a deleted chain's ID when the source list changes.
                normalize_counter(ik);
                Ok(())
            },
        },
    ],
    present: |row| row.sprite_ik_2d.is_some(),
    optional: true,
};

pub(crate) fn validate_ik(before: Option<&Ik>, after: Option<&Ik>) -> Result<(), Error> {
    let Some(ik) = after else { return Ok(()); };
    let valid = |value: f32, old: Option<f32>| (0.0..=1.0).contains(&value) || Some(value.to_bits()) == old.map(f32::to_bits);
    if !valid(ik.weight, before.map(|old| old.weight)) { return Err(Error::InvalidValue("sprite_ik_2d.weight must be in 0..=1".into())); }
    let old = before.map_or(&[][..], |v| &v.solvers);
    if same_solvers(&ik.solvers, old) { return Ok(()); }
    if ik.solvers.len() > MAX_IK_SOLVERS_PER_SKIN.max(old.len()) {
        return Err(Error::InvalidValue(format!("Sprite IK supports at most {MAX_IK_SOLVERS_PER_SKIN} chains")));
    }
    let mut ids = std::collections::HashSet::new();
    for chain in &ik.solvers {
        if chain.id == 0 || !ids.insert(chain.id) { return Err(Error::InvalidValue("Sprite IK chain IDs must be unique and nonzero".into())); }
        let previous = old.iter().find(|v| v.id == chain.id);
        if !valid(chain.weight, previous.map(|v| v.weight)) { return Err(Error::InvalidValue("Sprite IK chain weight must be in 0..=1".into())); }
        if let IkEffector2D::LocalOffset { offset } = chain.effector
            && !offset.into_iter().all(f32::is_finite)
            && !previous.is_some_and(|old| matches!(old.effector, IkEffector2D::LocalOffset { offset: xy } if xy.map(f32::to_bits) == offset.map(f32::to_bits)))
        { return Err(Error::InvalidValue("Sprite IK effector offset must be finite".into())); }
    }
    Ok(())
}
