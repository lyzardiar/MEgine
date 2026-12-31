use cosmic_text::fontdb::Database;
use std::{fs, io::Read, path::Path};

const FILE_LIMIT: u64 = 48 * 1024 * 1024;

fn covers_chinese(bytes: &[u8]) -> bool {
    let count = ttf_parser::fonts_in_collection(bytes).unwrap_or(1).min(32);
    (0..count).any(|index| ttf_parser::Face::parse(bytes, index).is_ok_and(|face| {
        ['中', '文', '游', '戏'].iter().all(|&ch| face.glyph_index(ch).is_some_and(|id| id.0 != 0))
    }))
}

fn rank(name: &str) -> u8 {
    if name == "notosanscjk-regular.ttc" { return 0; }
    let cjk = ["cjk", "hans", "droidsansfallback", "sourcehan", "sanssc", "noto_sans_sc", "chinese", "mihsans", "misans"]
        .iter().any(|part| name.contains(part));
    let regular = name.contains("regular") || name.contains("fallback");
    match (cjk, regular) { (true, true) => 1, (true, false) => 2, (false, true) => 3, _ => 4 }
}

// Some Android builds allow opening a known font but forbid listing its directory.
pub(super) fn load_chinese(db: &mut Database, roots: &[&str]) {
    let mut budget = 128 * 1024 * 1024;
    let mut try_load = |path: &Path| {
        let Ok(file) = fs::File::open(path) else { return false; };
        let Ok(meta) = file.metadata() else { return false; };
        if !meta.is_file() || meta.len() > FILE_LIMIT || meta.len() > budget { return false; }
        budget -= meta.len();
        let mut bytes = Vec::new();
        if file.take(meta.len()).read_to_end(&mut bytes).is_err() || !covers_chinese(&bytes) { return false; }
        let before = db.faces().count();
        db.load_font_data(bytes);
        db.faces().count() > before
    };
    for root in roots {
        if try_load(&Path::new(root).join("NotoSansCJK-Regular.ttc")) { return; }
    }
    let mut candidates = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else { continue; };
        for entry in entries.flatten().take(1024) {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if ![".ttf", ".ttc", ".otf", ".otc"].iter().any(|ext| name.ends_with(ext)) { continue; }
            let priority = rank(&name);
            if priority == 0 { continue; }
            let Ok(meta) = entry.metadata() else { continue; };
            if meta.is_file() && meta.len() <= FILE_LIMIT {
                // Prefer large, broad-coverage faces among vendor-specific names.
                candidates.push((priority, std::cmp::Reverse(meta.len()), entry.path()));
            }
        }
    }
    candidates.sort_unstable();
    for (_, _, path) in candidates.into_iter().take(48) {
        if try_load(&path) { return; }
    }
    tracing::warn!("No system Chinese fallback found. Package a CJK font with the project.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_do_not_override_glyph_coverage() {
        assert!(!covers_chinese(super::super::BUILTIN_TTF));
        assert!(!covers_chinese(b"not a valid font"));
        assert!(rank("droidsansfallback.ttf") < rank("vendor-regular.otf"));
        assert!(rank("notosanscjk-regular.ttc") < rank("notosanscjk-bold.ttc"));
        let mut db = Database::new();
        load_chinese(&mut db, &["assets/fonts"]);
        assert_eq!(db.faces().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn discovers_renamed_collection_after_invalid_preferred_font() {
        let source = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts/msyh.ttc");
        if !source.is_file() { return; }
        let root = std::env::temp_dir().join(format!("me-fonts-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("NotoSansCJK-Regular.ttc"), b"bad").unwrap();
        fs::copy(source, root.join("VendorUI.TTC")).unwrap();
        let mut db = Database::new();
        load_chinese(&mut db, &[root.to_str().unwrap()]);
        fs::remove_dir_all(root).unwrap();
        assert!(db.faces().next().is_some());
    }
}
