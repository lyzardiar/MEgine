use super::{AssetFavorite, AssetTypeFilter, DiskAssetEntry, EditorState};
use std::{cell::OnceCell, collections::HashMap, ops::Index, path::PathBuf, rc::Rc};

/// The query owns compact indices into the current Project catalog. Keeping the
/// results alive lets the layout and pointer dispatcher detect changed rows.
pub(crate) struct ProjectResults {
    scope: Rc<Scope>,
    search: String,
    folded_query: String,
    indices: Rc<[usize]>,
}

struct Scope {
    revision: u64,
    folder: PathBuf,
    favorite: Option<AssetFavorite>,
    filter: AssetTypeFilter,
    indices: Rc<[usize]>,
    // Fill this only for a text search, and keep original lower-case names in
    // the catalog rather than allocating a second copy.
    folded_names: OnceCell<HashMap<usize, Box<str>>>,
}

impl Scope {
    fn matches(&self, state: &EditorState) -> bool {
        self.revision == state.asset_index_revision
            && self.folder == state.current_dir
            && self.favorite == state.project_favorite
            && self.filter == state.project_type_filter
    }

    fn new(state: &EditorState) -> Self {
        Self {
            revision: state.asset_index_revision,
            folder: state.current_dir.clone(),
            favorite: state.project_favorite,
            filter: state.project_type_filter,
            indices: scope_indices(state),
            folded_names: OnceCell::new(),
        }
    }

    fn matching(&self, state: &EditorState, candidates: &[usize], query: &Query<'_>) -> Rc<[usize]> {
        let folded = (!query.names.is_empty()).then(|| self.folded_names.get_or_init(|| {
            self.indices
                .iter()
                .filter_map(|&index| {
                    let name = &state.asset_index[index].name;
                    if name.is_ascii() && !name.bytes().any(|byte| byte.is_ascii_uppercase()) {
                        return None;
                    }
                    let lower = name.to_lowercase();
                    (lower != *name).then(|| (index, lower.into_boxed_str()))
                })
                .collect()
        }));
        candidates
            .iter()
            .copied()
            .filter(|&index| {
                let entry = &state.asset_index[index];
                let name = folded.and_then(|map| map.get(&index)).map_or(entry.name.as_str(), Box::as_ref);
                query.names.iter().all(|term| name.contains(*term))
                    && (query.types.is_empty() || query.types.iter().any(|kind| query_type(state, index, entry, kind)))
                    && query.labels.iter().all(|label| state.asset_refresh.labels.contains(index, label))
            })
            .collect()
    }
}

#[derive(Default)]
struct Query<'a> {
    names: Vec<&'a str>,
    types: Vec<&'a str>,
    labels: Vec<&'a str>,
}

impl<'a> Query<'a> {
    fn parse(folded: &'a str) -> Self {
        let mut query = Self::default();
        for term in folded.split_whitespace() {
            if let Some(kind) = term.strip_prefix("t:") { query.types.push(kind); }
            else if let Some(label) = term.strip_prefix("l:") { query.labels.push(label); }
            else { query.names.push(term); }
        }
        // Pure filename searches still match a literal phrase, including inner spaces.
        if query.plain() { query.names = vec![folded]; }
        query
    }

    fn plain(&self) -> bool { self.types.is_empty() && self.labels.is_empty() }
}

impl EditorState {
    pub(crate) fn project_matches(&self) -> Option<Rc<[usize]>> {
        let search = self.project_search.trim();
        if search.is_empty()
            && self.project_favorite.is_none()
            && self.project_type_filter == AssetTypeFilter::All
        {
            return None;
        }
        let mut results = self.project_results.borrow_mut();
        let previous = results.as_ref().filter(|result| result.scope.matches(self));
        if let Some(previous) = previous
            && previous.search == search
        {
            return Some(Rc::clone(&previous.indices));
        }
        let scope = previous.map_or_else(
            || Rc::new(Scope::new(self)),
            |result| Rc::clone(&result.scope),
        );
        let folded_query = search.to_lowercase();
        let indices = if folded_query.is_empty() {
            Rc::clone(&scope.indices)
        } else if let Some(previous) = previous
            && previous.folded_query == folded_query
        {
            Rc::clone(&previous.indices)
        } else {
            let query = Query::parse(&folded_query);
            // Typing "t" -> "t:prefab" or "l:u" -> "l:ui" can widen the result.
            let candidates = previous
                .filter(|previous| query.plain() && folded_query.starts_with(&previous.folded_query))
                .map_or(scope.indices.as_ref(), |previous| previous.indices.as_ref());
            scope.matching(self, candidates, &query)
        };
        *results = Some(ProjectResults {
            scope,
            search: search.to_owned(),
            folded_query,
            indices: Rc::clone(&indices),
        });
        Some(indices)
    }

    pub(crate) fn project_view<'a>(&'a self, matches: Option<&'a [usize]>) -> Items<'a> {
        match matches {
            Some(indices) => Items {
                entries: &self.asset_index,
                indices: Some(indices),
            },
            None => Items {
                entries: &self.disk_entries,
                indices: None,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Items<'a> {
    entries: &'a [DiskAssetEntry],
    indices: Option<&'a [usize]>,
}

impl<'a> Items<'a> {
    pub(crate) fn len(self) -> usize {
        self.indices
            .map_or(self.entries.len(), |indices| indices.len())
    }

    pub(crate) fn is_empty(self) -> bool {
        self.len() == 0
    }

    pub(crate) fn get(self, index: usize) -> Option<&'a DiskAssetEntry> {
        let index = match self.indices {
            Some(indices) => *indices.get(index)?,
            None => index,
        };
        self.entries.get(index)
    }

    pub(crate) fn iter(self) -> impl ExactSizeIterator<Item = &'a DiskAssetEntry> {
        (0..self.len()).map(move |index| self.get(index).expect("valid catalog entry"))
    }
}

impl Index<usize> for Items<'_> {
    type Output = DiskAssetEntry;

    fn index(&self, index: usize) -> &Self::Output {
        self.get(index).expect("valid Project row")
    }
}

fn query_type(state: &EditorState, index: usize, entry: &DiskAssetEntry, kind: &str) -> bool {
    const PREFAB: &[u8] = b".prefab.ron";
    let filter = match kind {
        "folder" | "folders" => return entry.is_dir,
        "prefab" | "prefabs" => return !entry.is_dir && (entry.ext == "prefab" || entry.name.as_bytes().last_chunk::<{ PREFAB.len() }>().is_some_and(|suffix| suffix.eq_ignore_ascii_case(PREFAB))),
        "model" | "models" => AssetTypeFilter::Models,
        "texture" | "textures" | "texture2d" => AssetTypeFilter::Textures,
        "sprite" | "sprites" => AssetTypeFilter::Sprites,
        "scene" | "scenes" => AssetTypeFilter::Scenes,
        "material" | "materials" => AssetTypeFilter::Materials,
        "script" | "scripts" => AssetTypeFilter::Scripts,
        "font" | "fonts" => AssetTypeFilter::Fonts,
        "localization" => AssetTypeFilter::Localization,
        "audio" | "audioclip" => AssetTypeFilter::Audio,
        _ => return !kind.is_empty() && !entry.is_dir && entry.ext == kind,
    };
    type_match(state, index, entry, filter)
}

fn type_match(state: &EditorState, index: usize, e: &DiskAssetEntry, filter: AssetTypeFilter) -> bool {
    let texture = |e: &DiskAssetEntry| matches!(
        e.ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "hdr" | "ktx2" | "dds" | "bmp" | "tga" | "exr"
    );
    let material = |e: &DiskAssetEntry| {
        crate::project_panel::material_previews::supports(&e.path)
            || e.ext == "mat"
            || me_asset::physics_material_2d::is_material_path(&e.path)
    };
    let audio = |e: &DiskAssetEntry| crate::state::audio::is_audio(&e.path);
    let script = |e: &DiskAssetEntry| {
        me_asset::is_script_asset(&e.path) || matches!(e.ext.as_str(), "rs" | "wgsl")
    };
    match filter {
        AssetTypeFilter::All => true,
        AssetTypeFilter::Models => {
            !e.is_dir && matches!(e.ext.as_str(), "glb" | "gltf" | "fbx" | "obj")
        }
        AssetTypeFilter::Textures => {
            !e.is_dir && texture(e)
        }
        AssetTypeFilter::Sprites => {
            !e.is_dir && crate::canvas_ops::image_asset(&e.path) && state.asset_refresh.sprite_picker_eligible(index)
        }
        AssetTypeFilter::Scenes => {
            !e.is_dir && (crate::scene_document::is_scene_document(&e.path) || e.ext == "mscene")
        }
        AssetTypeFilter::Materials => !e.is_dir && material(e),
        AssetTypeFilter::Scripts => !e.is_dir && script(e),
        AssetTypeFilter::Fonts => !e.is_dir && crate::font_importer::supported(&e.ext),
        AssetTypeFilter::Localization => {
            !e.is_dir && crate::localization_actions::is_table(&e.path)
        }
        AssetTypeFilter::Audio => !e.is_dir && audio(e),
    }
}

fn scope_indices(state: &EditorState) -> Rc<[usize]> {
    let favorite = state.project_favorite.map(|favorite| match favorite {
        AssetFavorite::AllModels => AssetTypeFilter::Models,
        AssetFavorite::AllTextures => AssetTypeFilter::Textures,
        AssetFavorite::AllScenes => AssetTypeFilter::Scenes,
        AssetFavorite::AllMaterials => AssetTypeFilter::Materials,
        AssetFavorite::AllFonts => AssetTypeFilter::Fonts,
        AssetFavorite::AllScripts => AssetTypeFilter::Scripts,
        AssetFavorite::AllAudio => AssetTypeFilter::Audio,
    });
    state
        .asset_index
        .iter()
        .enumerate()
        .filter(|(index, entry)| {
            if let Some(filter) = favorite {
                type_match(state, *index, entry, filter)
            } else {
                entry.path.starts_with(&state.current_dir)
            }
        })
        .filter(|(index, entry)| type_match(state, *index, entry, state.project_type_filter))
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_searchperf_twenty_thousand_entries_reuse_scope_and_folded_names() {
        let mut state = EditorState::default();
        let root = state.current_dir.clone();
        state.asset_index = (0..20_000)
            .map(|index| {
                let folder = if index < 15_000 { "A" } else { "B" };
                let name = if index % 100 == 0 {
                    format!("ÉTOILE-{index:05}.png")
                } else {
                    format!("texture-{index:05}.png")
                };
                DiskAssetEntry {
                    path: root.join(folder).join(&name),
                    name,
                    is_dir: false,
                    ext: "png".into(),
                }
            })
            .collect();
        state.project_type_filter = AssetTypeFilter::Textures;
        state.current_dir = root.join("A");

        let all = state.project_matches().unwrap();
        assert_eq!(all.len(), 15_000);
        let scope = Rc::clone(&state.project_results.borrow().as_ref().unwrap().scope);
        assert!(
            scope.folded_names.get().is_none(),
            "a type filter alone needs no folded names"
        );
        state.project_search = "étoile".into();
        let stars = state.project_matches().unwrap();
        assert_eq!(stars.len(), 150);
        assert_eq!(
            scope.folded_names.get().unwrap().len(),
            150,
            "already lowercase names are borrowed"
        );
        let original = state.project_view(Some(&stars)).get(0).unwrap();
        assert!(std::ptr::eq(original, &state.asset_index[stars[0]]));

        state.project_scroll = 300.0;
        assert!(Rc::ptr_eq(&stars, &state.project_matches().unwrap()));
        state.project_search = " ÉTOILE ".into();
        assert!(Rc::ptr_eq(&stars, &state.project_matches().unwrap()));
        // Use a real typed extension of the normalized query.
        state.project_search = "ÉTOILE-00100".into();
        assert_eq!(&*state.project_matches().unwrap(), &[100]);
        let narrowed_scope = Rc::clone(&state.project_results.borrow().as_ref().unwrap().scope);
        assert!(Rc::ptr_eq(&scope, &narrowed_scope));
        state.project_search = "étoile".into();
        assert_eq!(
            &*state.project_matches().unwrap(),
            &*stars,
            "Backspace widens within the scope"
        );

        state.project_favorite = Some(AssetFavorite::AllTextures);
        let favorite = state.project_matches().unwrap();
        assert_eq!(favorite.len(), 200);
        assert_eq!(favorite.last(), Some(&19_900));
        state.asset_index[19_900].name = "other.png".into();
        state.asset_index_revision += 1;
        let refreshed = state.project_matches().unwrap();
        assert_eq!(refreshed.len(), 199);
        assert!(refreshed.last().unwrap() < &19_900);
    }
}
