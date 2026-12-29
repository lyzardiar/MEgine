use crate::shell::{CYAN, Color, MINT, MUTED, PURPLE, SLATE};
use me_project::ProjectTemplate::{self, Basic3D, Canvas2D, CavernLantern, Empty, Pixel2D};

pub const GRID_WIDTH: f32 = 760.0;

pub struct Card {
    pub template: ProjectTemplate,
    pub id: &'static str,
    pub summary: &'static str,
}

pub const CARDS: [Card; 4] = [
    Card { template: Canvas2D, id: "TemplateCard_2D", summary: "Orthographic camera, 4 Sprites, Canvas HUD and script SDK" },
    Card { template: Pixel2D, id: "TemplateCard_Pixel2D", summary: "320x180 pixel-perfect camera, 32 PPU Nearest sprites and Tiled stage" },
    Card { template: Basic3D, id: "TemplateCard_3D", summary: "Perspective camera, directional light, ground and HeroCube" },
    Card { template: Empty, id: "TemplateCard_Empty", summary: "Clean startup scene with camera only and zero sample assets" },
];

pub const SAMPLE_CARDS: [Card; 1] = [
    Card { template: CavernLantern, id: "TemplateCard_CavernLantern", summary: "A playable pixel-art platformer with 2D lighting, tilemaps and Canvas UI" },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TemplatePage { Starters, Samples }

impl TemplatePage {
    pub const ALL: [Self; 2] = [Self::Starters, Self::Samples];

    pub fn for_template(template: ProjectTemplate) -> Self {
        if SAMPLE_CARDS.iter().any(|card| card.template == template) { Self::Samples } else { Self::Starters }
    }

    pub fn id(self) -> &'static str {
        match self { Self::Starters => "NewProjStartersTab", Self::Samples => "NewProjSamplesTab" }
    }

    pub fn label(self) -> &'static str {
        match self { Self::Starters => "Starters", Self::Samples => "Samples" }
    }

    pub fn cards(self) -> &'static [Card] {
        match self { Self::Starters => &CARDS, Self::Samples => &SAMPLE_CARDS }
    }
}

pub fn badge(template: Option<ProjectTemplate>) -> (&'static str, Color) {
    match template {
        Some(Canvas2D) => ("2D", CYAN),
        Some(Pixel2D) => ("PX", MINT),
        Some(Basic3D) => ("3D", PURPLE),
        Some(Empty) => ("EMP", SLATE),
        Some(ProjectTemplate::CavernLantern) => ("2D", MINT),
        None => ("PRJ", MUTED),
    }
}

pub fn detail_name(template: Option<ProjectTemplate>) -> &'static str {
    match template {
        Some(Canvas2D) => "Canvas 2D",
        Some(template) => template.display_name(),
        None => "Existing project",
    }
}
