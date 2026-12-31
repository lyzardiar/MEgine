//! Platform font-system initialization. Canvas shaping and rasterization stay shared.

use cosmic_text::FontSystem;

pub(crate) const BUILTIN_TTF: &[u8] = include_bytes!("../assets/fonts/engine-builtin-sans.ttf");

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn set_default_families(db: &mut cosmic_text::fontdb::Database) {
    const SANS: [&str; 5] = ["Segoe UI", "Inter", "Noto Sans", "DejaVu Sans", "Arial"];
    const SERIF: [&str; 4] = ["Georgia", "Times New Roman", "Noto Serif", "DejaVu Serif"];
    const MONO: [&str; 4] = ["Cascadia Mono", "Consolas", "JetBrains Mono", "DejaVu Sans Mono"];
    let (mut best_sans, mut best_serif, mut best_mono) = (None::<usize>, None::<usize>, None::<usize>);
    let mut fallback = None::<String>;
    for face in db.faces() {
        for (name, _) in &face.families {
            if fallback.is_none() {
                fallback = Some(name.clone());
            }
            if best_sans != Some(0) && let Some(i) = SANS.iter().position(|&p| p == name) {
                best_sans = Some(best_sans.map_or(i, |cur| cur.min(i)));
            }
            if best_serif != Some(0) && let Some(i) = SERIF.iter().position(|&p| p == name) {
                best_serif = Some(best_serif.map_or(i, |cur| cur.min(i)));
            }
            if best_mono != Some(0) && let Some(i) = MONO.iter().position(|&p| p == name) {
                best_mono = Some(best_mono.map_or(i, |cur| cur.min(i)));
            }
        }
        if best_sans == Some(0) && best_serif == Some(0) && best_mono == Some(0) {
            break;
        }
    }
    let sans = best_sans.map(|i| SANS[i].to_owned()).or(fallback);
    if let Some(ref fam) = sans {
        db.set_sans_serif_family(fam.clone());
    }
    if let Some(fam) = best_serif.map(|i| SERIF[i].to_owned()).or_else(|| sans.clone()) {
        db.set_serif_family(fam);
    }
    if let Some(fam) = best_mono.map(|i| MONO[i].to_owned()).or(sans) {
        db.set_monospace_family(fam);
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn shared_system_db() -> &'static cosmic_text::fontdb::Database {
    static SHARED_DB: std::sync::OnceLock<cosmic_text::fontdb::Database> = std::sync::OnceLock::new();
    SHARED_DB.get_or_init(|| {
        let mut db = cosmic_text::fontdb::Database::new();
        #[cfg(target_os = "windows")]
        {
            const CURATED_FONTS: &[&str] = &[
                "segoeui.ttf",
                "segoeuib.ttf",
                "segoeuii.ttf",
                "segoeuiz.ttf",
                "segoeuil.ttf",
                "seguisb.ttf",
                "seguisym.ttf",
                "consola.ttf",
                "consolab.ttf",
                "CascadiaMono.ttf",
                "CascadiaCode.ttf",
                "msyh.ttc",
                "msyhbd.ttc",
                "simsun.ttc",
                "simhei.ttf",
                "yugothr.ttc",
                "malgun.ttf",
                "arial.ttf",
                "arialbd.ttf",
            ];
            let windir = std::env::var_os("WINDIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
            let fonts_dir = windir.join("Fonts");
            let mut loaded = 0usize;
            for file in CURATED_FONTS {
                if db.load_font_file(fonts_dir.join(file)).is_ok() {
                    loaded += 1;
                }
            }
            if loaded == 0 {
                db.load_system_fonts();
            }
        }
        #[cfg(not(target_os = "windows"))]
        db.load_system_fonts();
        db.load_font_data(BUILTIN_TTF.to_vec());
        set_default_families(&mut db);
        db
    })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn system_locale() -> String {
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .ok()
        .and_then(|raw| {
            let trimmed = raw.split('.').next()?.trim().replace('_', "-");
            (!trimmed.is_empty() && trimmed != "C" && trimmed != "POSIX").then_some(trimmed)
        })
        .unwrap_or_else(|| "en-US".into())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn font_system() -> FontSystem {
    FontSystem::new_with_locale_and_db(system_locale(), shared_system_db().clone())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn font_system() -> FontSystem { embedded_font_system() }

#[cfg(any(test, target_os = "android"))]
mod android;

#[cfg(target_os = "android")]
pub(crate) fn font_system() -> FontSystem {
    use cosmic_text::fontdb::Database;
    static SHARED_DB: std::sync::OnceLock<Database> = std::sync::OnceLock::new();
    let db = SHARED_DB.get_or_init(|| {
        let mut db = Database::new();
        // fontdb shares the loaded bytes across database clones and selected Canvas faces.
        for file in ["/system/fonts/Roboto-Regular.ttf", "/system/fonts/RobotoFlex-Regular.ttf"] {
            if let Ok(bytes) = std::fs::read(file) {
                db.load_font_data(bytes);
                if db.faces().next().is_some() { break; }
            }
        }
        android::load_chinese(&mut db, &["/system/fonts", "/product/fonts", "/system_ext/fonts", "/vendor/fonts"]);
        with_builtin_fallback(db)
    });
    FontSystem::new_with_locale_and_db("en-US".into(), db.clone())
}

#[cfg(any(test, target_arch = "wasm32"))]
fn embedded_font_system() -> FontSystem {
    FontSystem::new_with_locale_and_db("en-US".into(), with_builtin_fallback(cosmic_text::fontdb::Database::new()))
}

#[cfg(any(test, target_arch = "wasm32", target_os = "android"))]
fn with_builtin_fallback(mut db: cosmic_text::fontdb::Database) -> cosmic_text::fontdb::Database {
    db.load_font_data(BUILTIN_TTF.to_vec());
    let family = db.faces().next().and_then(|face| face.families.first().map(|(name, _)| name.clone()))
        .expect("embedded Canvas Sans must have a family");
    db.set_sans_serif_family(family.clone());
    db.set_serif_family(family.clone());
    db.set_monospace_family(family);
    db
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_text::{Attrs, Buffer, Metrics, Shaping};

    #[test]
    fn webgpu_embedded_font_system_shapes_without_system_fonts() {
        let mut system = embedded_font_system();
        assert_eq!(system.db().faces().count(), 1);
        let mut buffer = Buffer::new(&mut system, Metrics::new(18.0, 23.0));
        buffer.set_text("Canvas 2D", &Attrs::new().family(cosmic_text::Family::SansSerif), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut system, false);
        let run = buffer.layout_runs().next().unwrap();
        assert!(run.line_w > 0.0);
        assert!(run.glyphs.iter().all(|glyph| glyph.glyph_id != 0));
    }
}
