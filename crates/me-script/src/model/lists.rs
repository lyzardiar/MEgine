use super::{AssetGuid, MAX_SCRIPT_LIST_LEN, ScriptAssetItem, ScriptEntityRef, ScriptFieldValue};

macro_rules! list_access {
    ($($list:ident => $item:ident),+ $(,)?) => {
        pub fn list_len(&self) -> Option<usize> {
            match self {
                $(Self::$list(items) => Some(items.len()),)+
                Self::AssetList(items) => Some(items.len()),
                _ => None,
            }
        }

        pub fn list_get(&self, index: usize) -> Option<Self> {
            match self {
                $(Self::$list(items) => items.get(index).cloned().map(Self::$item),)+
                Self::AssetList(items) => items.get(index).map(|item| Self::AssetRef { guid: item.guid, path: item.path.clone() }),
                _ => None,
            }
        }

        pub fn list_set(&mut self, index: usize, item: Self) -> bool {
            if !self.list_len().is_some_and(|len| index < len) { return false; }
            match (self, item) {
                $((Self::$list(items), Self::$item(value)) => items[index] = value,)+
                (Self::AssetList(items), Self::AssetRef { guid, path }) => items[index] = ScriptAssetItem { guid, path },
                _ => return false,
            }
            true
        }

        pub fn list_push(&mut self, item: Self) -> bool {
            if !self.list_len().is_some_and(|len| len < MAX_SCRIPT_LIST_LEN) { return false; }
            match (self, item) {
                $((Self::$list(items), Self::$item(value)) => items.push(value),)+
                (Self::AssetList(items), Self::AssetRef { guid, path }) => items.push(ScriptAssetItem { guid, path }),
                _ => return false,
            }
            true
        }

        pub fn list_remove(&mut self, index: usize) -> bool {
            if !self.list_len().is_some_and(|len| index < len) { return false; }
            match self {
                $(Self::$list(items) => { items.remove(index); },)+
                Self::AssetList(items) => { items.remove(index); }
                _ => return false,
            }
            true
        }

        pub fn list_swap(&mut self, a: usize, b: usize) -> bool {
            if !self.list_len().is_some_and(|len| a.max(b) < len) { return false; }
            match self {
                $(Self::$list(items) => items.swap(a, b),)+
                Self::AssetList(items) => items.swap(a, b),
                _ => return false,
            }
            true
        }
    };
}

impl ScriptFieldValue {
    list_access!(BoolList => Bool, I32List => I32, F32List => F32, Vec2List => Vec2, Vec3List => Vec3,
        ColorList => Color, StringList => Str, EntityList => EntityRef);

    pub fn entity_refs(&self) -> &[ScriptEntityRef] {
        match self {
            Self::EntityRef(value) => std::slice::from_ref(value),
            Self::EntityList(values) => values,
            _ => &[],
        }
    }

    pub fn entity_refs_mut(&mut self) -> &mut [ScriptEntityRef] {
        match self {
            Self::EntityRef(value) => std::slice::from_mut(value),
            Self::EntityList(values) => values,
            _ => &mut [],
        }
    }

    pub fn asset_refs(&self) -> impl Iterator<Item = (Option<AssetGuid>, &str)> {
        let (single, list): (_, &[ScriptAssetItem]) = match self {
            Self::AssetRef { guid, path } => (Some((*guid, path.as_str())), &[]),
            Self::AssetList(items) => (None, items),
            _ => (None, &[]),
        };
        single.into_iter().chain(list.iter().map(|item| (item.guid, item.path.as_str())))
    }

    pub fn asset_refs_mut(&mut self) -> impl Iterator<Item = (&mut Option<AssetGuid>, &mut String)> {
        let (single, list): (_, &mut [ScriptAssetItem]) = match self {
            Self::AssetRef { guid, path } => (Some((guid, path)), &mut []),
            Self::AssetList(items) => (None, items),
            _ => (None, &mut []),
        };
        single.into_iter().chain(list.iter_mut().map(|item| (&mut item.guid, &mut item.path)))
    }
}
