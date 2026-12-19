use super::{Builder, Endpoint, TargetMap, encoded_size, local_index};
use serde_json::{Value, json};

fn property_path(row: &Value) -> Option<Vec<String>> {
    let parts = row["propertyPath"].as_array()?;
    if parts.is_empty() || parts.len() > 64 {
        return None;
    }
    parts
        .iter()
        .map(|value| {
            let key = value.as_str()?;
            // Hierarchy and serialization bookkeeping are managed by the expander.
            if key.is_empty()
                || key.len() > 1024
                || matches!(
                    key,
                    "__id__"
                        | "__uuid__"
                        | "__type__"
                        | "_parent"
                        | "_children"
                        | "_components"
                        | "_prefab"
                        | "__prefab"
                        | "node"
                )
            {
                return None;
            }
            Some(key.to_owned())
        })
        .collect()
}

impl Builder<'_> {
    fn resolve_target(&self, scope: usize, info: &Value) -> Option<usize> {
        let info = &self.objects[self.ref_index(info)?];
        if info["__type__"] != "cc.TargetInfo" {
            return None;
        }
        let keys = info["localID"].as_array()?;
        let (last, prefix) = keys.split_last()?;
        let mut table: &TargetMap = self.maps.get(&scope)?;
        for key in prefix {
            let Endpoint::Scope(next) = table.get(key.as_str()?)? else {
                return None;
            };
            table = self.maps.get(next)?;
        }
        match table.get(last.as_str()?)? {
            Endpoint::Object(index) => Some(*index),
            _ => None,
        }
    }

    fn apply_instance(&mut self, scope: usize, instance: usize) -> Result<(), super::Issue> {
        for field in [
            "mountedChildren",
            "removedComponents",
            "mountedComponents",
            "propertyOverrides",
        ] {
            let Some(rows) = self.objects[instance][field].as_array() else {
                if !self.objects[instance][field].is_null() {
                    self.warn("PREFAB_INSTANCE_OPERATION_UNSUPPORTED", instance, field);
                }
                continue;
            };
            let count = rows.len();
            for i in 0..count {
                self.tick()?;
                let Some(row) = self.ref_index(&self.objects[instance][field][i]) else {
                    self.warn("PREFAB_INSTANCE_OPERATION_UNRESOLVED", instance, field);
                    continue;
                };
                let applied = match field {
                    // Mounted child trees can introduce additional instance scopes.
                    // Leave them unmaterialized until their scope map can be rebuilt.
                    "mountedChildren" => false,
                    "removedComponents" => self.remove_component(scope, row),
                    "mountedComponents" => self.mount_components(scope, row)?,
                    _ => self.property_override(scope, row)?,
                };
                if !applied {
                    self.warn("PREFAB_INSTANCE_OPERATION_UNSUPPORTED", row, field);
                }
            }
        }
        Ok(())
    }

    fn remove_component(&mut self, scope: usize, row: usize) -> bool {
        let Some(component) = self.resolve_target(scope, &json!({"__id__":row})) else {
            return false;
        };
        let Some(owner) = self.ref_index(&self.objects[component]["node"]) else {
            return false;
        };
        let Some(list) = self.objects[owner]["_components"].as_array_mut() else {
            return false;
        };
        let Some(slot) = list.iter().position(|r| local_index(r) == Some(component)) else {
            return false;
        };
        list.remove(slot);
        true
    }

    fn mount_components(&mut self, scope: usize, row: usize) -> Result<bool, super::Issue> {
        let record = &self.objects[row];
        if record["__type__"] != "cc.MountedComponentsInfo" {
            return Ok(false);
        }
        let Some(owner) = self.resolve_target(scope, &record["targetInfo"]) else {
            return Ok(false);
        };
        if self.objects[owner]["__type__"] != "cc.Node" {
            return Ok(false);
        }
        let Some(components) = record["components"].as_array() else {
            return Ok(false);
        };
        let count = components.len();
        for n in 0..count {
            self.tick()?;
            let Some(comp) = self.ref_index(&self.objects[row]["components"][n]) else {
                return Ok(false);
            };
            let obj = &self.objects[comp];
            if !obj.is_object() || !obj["__type__"].is_string() || obj.get("node").is_none() {
                return Ok(false);
            }
            if self.objects[owner]["_components"].is_null() {
                self.objects[owner]["_components"] = json!([]);
            }
            let Some(list) = self.objects[owner]["_components"].as_array_mut() else {
                return Ok(false);
            };
            if !list.iter().any(|r| local_index(r) == Some(comp)) {
                list.push(json!({"__id__":comp}));
            }
            self.objects[comp]["node"] = json!({"__id__":owner});
        }
        Ok(true)
    }

    fn property_override(&mut self, scope: usize, row: usize) -> Result<bool, super::Issue> {
        let record = &self.objects[row];
        if record["__type__"] != "CCPropertyOverrideInfo" {
            return Ok(false);
        }
        let Some(target) = self.resolve_target(scope, &record["targetInfo"]) else {
            return Ok(false);
        };
        let Some(path) = property_path(record) else {
            return Ok(false);
        };
        let Some(value) = record.get("value") else {
            return Ok(false);
        };
        let size = encoded_size(value);
        self.charge(size)?;
        let value = self.objects[row]["value"].clone();
        Ok(self.set_property(target, &path, value))
    }

    fn cross_override(&mut self, row: usize) {
        let record = &self.objects[row];
        let endpoints = (|| {
            if record["__type__"] != "cc.TargetOverrideInfo" {
                return None;
            }
            let source = self.ref_index(&record["source"])?;
            let source = if record["sourceInfo"].is_null() {
                source
            } else {
                self.resolve_target(source, &record["sourceInfo"])?
            };
            let scope = self.ref_index(&record["target"])?;
            Some((
                source,
                self.resolve_target(scope, &record["targetInfo"])?,
                property_path(record)?,
            ))
        })();
        if let Some((source, target, path)) = endpoints {
            if self.set_property(source, &path, json!({"__id__":target})) {
                return;
            }
        }
        self.warn("PREFAB_TARGET_OVERRIDE_UNRESOLVED", row, "targetOverrides");
    }

    fn set_property(&mut self, mut root: usize, path: &[String], value: Value) -> bool {
        let Some((last, parents)) = path.split_last() else {
            return false;
        };
        let mut start = 0;
        let mut owner = &self.objects[root];
        for (i, key) in parents.iter().enumerate() {
            let Some(next) = child(owner, key) else {
                return false;
            };
            if next.get("__id__").is_some() {
                let Some(index) = self.ref_index(next) else {
                    return false;
                };
                root = index;
                owner = &self.objects[root];
                start = i + 1;
            } else {
                owner = next;
            }
        }
        let mut owner = &mut self.objects[root];
        for key in &parents[start..] {
            let next = if let Value::Array(array) = owner {
                key.parse::<usize>().ok().and_then(|i| array.get_mut(i))
            } else {
                owner.get_mut(key)
            };
            let Some(next) = next else {
                return false;
            };
            owner = next;
        }
        match owner {
            Value::Object(fields) => {
                fields.insert(last.clone(), value);
                true
            }
            Value::Array(items) if last == "length" => {
                let Some(len) = value.as_u64().and_then(|v| usize::try_from(v).ok()) else {
                    return false;
                };
                // Growing a sparse JavaScript array could allocate unbounded JSON
                // slots. Report this case; shrinking is representable exactly.
                if len > items.len() {
                    return false;
                }
                items.truncate(len);
                true
            }
            Value::Array(items) => {
                let Some(slot) = last.parse::<usize>().ok().and_then(|i| items.get_mut(i)) else {
                    return false;
                };
                *slot = value;
                true
            }
            _ => false,
        }
    }
}

fn child<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Array(array) => array.get(key.parse::<usize>().ok()?),
        other => other.get(key),
    }
}
