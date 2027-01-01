use super::Options;
use me_project::player_settings::{ProjectPlayerSettings, WindowMode};
use winit::{dpi::PhysicalSize, window::{Fullscreen, Icon, Window, WindowAttributes}};

pub(super) struct LaunchWindow {
    settings: ProjectPlayerSettings,
    fallback: [u32; 2],
    portrait: Option<[u32; 2]>,
    icon: Option<Icon>,
}

impl LaunchWindow {
    pub(super) fn new(mut settings: ProjectPlayerSettings, options: &Options, portrait: Option<[u32; 2]>) -> Self {
        let fallback = [options.width, options.height];
        if options.explicit_viewport {
            settings.resolution = Some(fallback);
            settings.mode = WindowMode::Windowed;
        }
        Self { settings, fallback, portrait, icon: None }
    }

    pub(super) fn load(root: &std::path::Path, options: &Options, portrait: Option<[u32; 2]>) -> me_project::Result<Self> {
        let mut window = Self::new(ProjectPlayerSettings::load(root)?, options, portrait);
        if let Some(guid) = window.settings.window_icon {
            let pixels = if root.join("build-manifest.ron").is_file() {
                me_asset::window_icon::from_package(root)
            } else {
                me_asset::window_icon::from_project(root, guid)
            }.map_err(|error| me_project::ProjectError::at("InvalidWindowIcon", root, error))?;
            let (width, height) = pixels.dimensions();
            window.icon = Some(Icon::from_rgba(pixels.into_raw(), width, height).map_err(|error| me_project::ProjectError::at("InvalidWindowIcon", root, error))?);
        }
        Ok(window)
    }

    pub(super) fn splash(&self) -> &me_project::player_settings::SplashSettings { &self.settings.splash }

    pub(super) fn attributes(&self, monitor: impl FnOnce() -> Option<[u32; 2]>) -> WindowAttributes {
        let [w, h] = self.settings.resolution.unwrap_or_else(|| {
            self.portrait.map_or(self.fallback, |reference| super::portrait_window_size(reference, monitor()))
        });
        let attrs = Window::default_attributes()
            .with_title(&self.settings.title)
            .with_window_icon(self.icon.clone())
            .with_visible(!cfg!(windows))
            .with_inner_size(PhysicalSize::new(w, h))
            .with_resizable(self.settings.resizable);
        match self.settings.mode {
            WindowMode::Windowed => attrs,
            WindowMode::Maximized => attrs.with_maximized(true),
            WindowMode::Borderless => attrs.with_fullscreen(Some(Fullscreen::Borderless(None))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_settings_load_icon_by_guid_or_strictly_from_the_package() {
        use me_asset::{AssetMeta, ImporterKind, window_icon};
        use std::fs;
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = project.path();
        let options = Options::parse(std::iter::empty()).unwrap().unwrap();
        let load = || LaunchWindow::load(root, &options, None);
        assert!(load().unwrap().attributes(|| None).window_icon.is_none());
        let source = root.join("assets/icon.png");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        let pixels = image::RgbaImage::from_pixel(16, 16, image::Rgba([32, 64, 255, 200]));
        pixels.save(&source).unwrap();
        let meta = AssetMeta::for_path("assets/icon.png", ImporterKind::TextureColor);
        meta.write(&source).unwrap();
        let settings = ProjectPlayerSettings { window_icon: Some(meta.guid), ..Default::default() };
        let path = root.join(me_project::player_settings::PLAYER_SETTINGS_PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, ron::to_string(&settings).unwrap()).unwrap();
        assert!(load().unwrap().attributes(|| None).window_icon.is_some());
        fs::write(root.join("build-manifest.ron"), "()").unwrap();
        assert_eq!(load().err().unwrap().code, "InvalidWindowIcon");
        let packaged = root.join(window_icon::PACKAGE_PATH);
        fs::create_dir_all(packaged.parent().unwrap()).unwrap();
        fs::write(&packaged, window_icon::packaged_png(&pixels).unwrap()).unwrap();
        fs::remove_file(&source).unwrap();
        assert!(load().unwrap().attributes(|| None).window_icon.is_some());
        fs::write(&packaged, b"corrupted").unwrap();
        assert_eq!(load().err().unwrap().code, "InvalidWindowIcon");
    }

    #[test]
    fn player_settings_choose_window_mode_size_and_cli_precedence() {
        let reference = Some([750, 1334]);
        let options = Options::parse(std::iter::empty()).unwrap().unwrap();
        let auto = LaunchWindow::new(ProjectPlayerSettings::default(), &options, reference);
        assert_eq!(auto.attributes(|| Some([1920, 1080])).inner_size, Some(PhysicalSize::new(522, 929).into()));
        let mut settings = ProjectPlayerSettings { title: "星港".into(), mode: WindowMode::Maximized, resolution: Some([960, 640]), resizable: false, ..Default::default() };
        let attrs = LaunchWindow::new(settings.clone(), &options, reference).attributes(|| panic!("fixed size"));
        assert!(attrs.maximized && !attrs.resizable && attrs.fullscreen.is_none());
        assert_eq!(attrs.title, "星港");
        assert_eq!(attrs.inner_size, Some(PhysicalSize::new(960, 640).into()));
        settings.mode = WindowMode::Borderless;
        let attrs = LaunchWindow::new(settings.clone(), &options, None).attributes(|| None);
        assert!(matches!(attrs.fullscreen, Some(Fullscreen::Borderless(None))));
        let cli = Options::parse(["--height", "480"].into_iter().map(Into::into)).unwrap().unwrap();
        let attrs = LaunchWindow::new(settings, &cli, reference).attributes(|| panic!("CLI wins"));
        assert!(!attrs.maximized && attrs.fullscreen.is_none());
        assert_eq!(attrs.inner_size, Some(PhysicalSize::new(cli.width, 480).into()));
    }
}
