/*
 * Copyright 2026 Julien Bombled
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Bundled painted Norse fjord map, Match-3 sanctuary backdrop, buildings, and character portraits.

use bevy::image::{CompressedImageFormats, ImageSampler, ImageType, TextureError};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;
use wyrdstone_core::{ActiveTool, PatronGod};

use crate::theme::COLOR_BG_DEEP;

const FJORD_MAP_JPG: &[u8] = include_bytes!("../../../assets/sprites/fjord_map.jpg");
const MATCH3_BG_JPG: &[u8] = include_bytes!("../../../assets/sprites/match3_bg.jpg");
const BLDG_GREAT_HALL_PNG: &[u8] = include_bytes!("../../../assets/sprites/bldg_great_hall.png");
const BLDG_FORGE_PNG: &[u8] = include_bytes!("../../../assets/sprites/bldg_forge.png");
const BLDG_DOCK_PNG: &[u8] = include_bytes!("../../../assets/sprites/bldg_dock.png");
const BLDG_SHRINE_PNG: &[u8] = include_bytes!("../../../assets/sprites/bldg_shrine.png");
const BLDG_MEADERY_PNG: &[u8] = include_bytes!("../../../assets/sprites/bldg_meadery.png");
const BLDG_WATCHTOWER_PNG: &[u8] = include_bytes!("../../../assets/sprites/bldg_watchtower.png");
/// Embedded art of one building on the map. A tier variant that is `None` falls back to `base`.
struct MapArtSource {
    id: &'static str,
    /// Width of the ruin and tier 2 sprites, as a percentage of the map width.
    width_pct: f32,
    ruin: &'static [u8],
    humble: Option<&'static [u8]>,
    base: &'static [u8],
    majestic: Option<&'static [u8]>,
}

macro_rules! sprite_bytes {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/sprites/", $name, ".png"))
    };
}

const MAP_ART: [MapArtSource; 6] = [
    MapArtSource {
        id: wyrdstone_core::HUB_BUILDING_ID,
        width_pct: 14.0,
        ruin: sprite_bytes!("ruin_great_hall"),
        humble: Some(sprite_bytes!("map_bldg_great_hall_1")),
        base: sprite_bytes!("map_bldg_great_hall"),
        majestic: Some(sprite_bytes!("map_bldg_great_hall_3")),
    },
    MapArtSource {
        id: "forge",
        width_pct: 13.0,
        ruin: sprite_bytes!("ruin_forge"),
        humble: Some(sprite_bytes!("map_bldg_forge_1")),
        base: sprite_bytes!("map_bldg_forge"),
        majestic: Some(sprite_bytes!("map_bldg_forge_3")),
    },
    MapArtSource {
        id: "longship_dock",
        width_pct: 14.0,
        ruin: sprite_bytes!("ruin_longship_dock"),
        humble: Some(sprite_bytes!("map_bldg_longship_dock_1")),
        base: sprite_bytes!("map_bldg_longship_dock"),
        majestic: Some(sprite_bytes!("map_bldg_longship_dock_3")),
    },
    MapArtSource {
        id: "odin_shrine",
        width_pct: 14.0,
        ruin: sprite_bytes!("ruin_odin_shrine"),
        humble: Some(sprite_bytes!("map_bldg_odin_shrine_1")),
        base: sprite_bytes!("map_bldg_odin_shrine"),
        majestic: Some(sprite_bytes!("map_bldg_odin_shrine_3")),
    },
    MapArtSource {
        id: "meadery",
        width_pct: 13.5,
        ruin: sprite_bytes!("ruin_meadery"),
        humble: Some(sprite_bytes!("map_bldg_meadery_1")),
        base: sprite_bytes!("map_bldg_meadery"),
        majestic: Some(sprite_bytes!("map_bldg_meadery_3")),
    },
    MapArtSource {
        id: "watchtower",
        width_pct: 7.5,
        ruin: sprite_bytes!("ruin_watchtower"),
        humble: Some(sprite_bytes!("map_bldg_watchtower_1")),
        base: sprite_bytes!("map_bldg_watchtower"),
        majestic: Some(sprite_bytes!("map_bldg_watchtower_3")),
    },
];

/// How much narrower a tier 1 building is than a tier 2 one.
const HUMBLE_WIDTH_SCALE: f32 = 0.90;
/// How much wider a tier 3 building is than a tier 2 one.
const MAJESTIC_WIDTH_SCALE: f32 = 1.08;

/// Yggdrasil from sapling to full glory, one painting and map width per third of the wonder.
const WONDER_TREES: [(&[u8], f32); 3] = [
    (sprite_bytes!("wonder_yggdrasil_1"), 6.0),
    (sprite_bytes!("wonder_yggdrasil_2"), 9.0),
    (sprite_bytes!("wonder_yggdrasil_3"), 12.5),
];
/// Gate of the coming campaign, decoded only when something asks for it.
const BIFROST_GATE_PNG: &[u8] = sprite_bytes!("bifrost_gate");
/// Reserved map pin of the campaign: base x, base y and width, in map percentages.
#[allow(dead_code, reason = "reserved for the campaign pin, not spawned yet")]
pub const CAMPAIGN_PIN_PCT: (f32, f32, f32) = (66.0, 42.5, 13.0);
const PORTRAIT_JARL_PNG: &[u8] = include_bytes!("../../../assets/sprites/portrait_jarl.png");
const PORTRAIT_BROKK_PNG: &[u8] = include_bytes!("../../../assets/sprites/portrait_brokk.png");
const PORTRAIT_VOLVA_PNG: &[u8] = include_bytes!("../../../assets/sprites/portrait_volva.png");
const WYRDSTONE_LOGO_PNG: &[u8] = include_bytes!("../../../assets/sprites/wyrdstone_logo.png");
#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/sprites/app_icon.png");
const TOOL_MJOLNIR_PNG: &[u8] = include_bytes!("../../../assets/sprites/tool_mjolnir.png");
const TOOL_SURTR_PNG: &[u8] = include_bytes!("../../../assets/sprites/tool_surtr.png");
const TOOL_THOR_BOLT_PNG: &[u8] = include_bytes!("../../../assets/sprites/tool_thor_bolt.png");
const TOOL_BIFROST_PNG: &[u8] = include_bytes!("../../../assets/sprites/tool_bifrost.png");
const TOOL_DRAKKAR_PNG: &[u8] = include_bytes!("../../../assets/sprites/tool_drakkar.png");
const TOOL_LOKI_PNG: &[u8] = include_bytes!("../../../assets/sprites/tool_loki.png");
const BOSS_FENRIR_PNG: &[u8] = include_bytes!("../../../assets/sprites/boss_fenrir.png");
const BOSS_JORMUNGANDR_PNG: &[u8] = include_bytes!("../../../assets/sprites/boss_jormungandr.png");
const BOSS_SURTR_PNG: &[u8] = include_bytes!("../../../assets/sprites/boss_surtr.png");
const BOSS_HEL_PNG: &[u8] = include_bytes!("../../../assets/sprites/boss_hel.png");
const PATRON_THOR_PNG: &[u8] = include_bytes!("../../../assets/sprites/patron_thor.png");
const PATRON_FREYA_PNG: &[u8] = include_bytes!("../../../assets/sprites/patron_freya.png");
const PATRON_LOKI_PNG: &[u8] = include_bytes!("../../../assets/sprites/patron_loki.png");
const PATRON_ODIN_PNG: &[u8] = include_bytes!("../../../assets/sprites/patron_odin.png");
const AMULET_FREYA_PNG: &[u8] = include_bytes!("../../../assets/sprites/amulet_freya.png");
const AMULET_HEIMDALL_PNG: &[u8] = include_bytes!("../../../assets/sprites/amulet_heimdall.png");
const AMULET_THOR_PNG: &[u8] = include_bytes!("../../../assets/sprites/amulet_thor.png");
const AMULET_ODIN_PNG: &[u8] = include_bytes!("../../../assets/sprites/amulet_odin.png");
const AMULET_VIDAR_PNG: &[u8] = include_bytes!("../../../assets/sprites/amulet_vidar.png");
const COL_MIDGARD_PNG: &[u8] = include_bytes!("../../../assets/sprites/col_midgard.png");
const COL_NIDAVELLIR_PNG: &[u8] = include_bytes!("../../../assets/sprites/col_nidavellir.png");
const COL_ASGARD_PNG: &[u8] = include_bytes!("../../../assets/sprites/col_asgard.png");
const COL_JOTUNHEIM_PNG: &[u8] = include_bytes!("../../../assets/sprites/col_jotunheim.png");
const COL_VANAHEIM_PNG: &[u8] = include_bytes!("../../../assets/sprites/col_vanaheim.png");
const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const CINZEL_BOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/CinzelDecorative-Bold.ttf");

/// A decoded map sprite with the size it is drawn at.
#[derive(Clone)]
pub struct MapSprite {
    pub image: Handle<Image>,
    /// Height over width of the painting.
    pub aspect: f32,
    /// Width as a percentage of the map width.
    pub width_pct: f32,
}

/// Map sprites of one building: its ruin and one painting per tier.
pub struct MapBuildingArt {
    ruin: MapSprite,
    tiers: [MapSprite; 3],
}

impl MapBuildingArt {
    /// Sprite shown for `tier`; 0 is the ruin, higher tiers than painted reuse the last one.
    pub fn sprite(&self, tier: u32) -> &MapSprite {
        match tier {
            0 => &self.ruin,
            t => &self.tiers[(t as usize - 1).min(self.tiers.len() - 1)],
        }
    }
}

/// Handles to all bundled painted artworks and typography.
#[derive(Resource)]
pub struct FjordTextures {
    pub display_font: Handle<Font>,
    pub fjord_map: Handle<Image>,
    pub fjord_map_aspect: f32,
    pub match3_bg: Handle<Image>,
    pub logo: Handle<Image>,
    pub buildings: HashMap<String, Handle<Image>>,
    pub map_buildings: HashMap<String, MapBuildingArt>,
    pub wonder_trees: [MapSprite; 3],
    pub portraits: HashMap<String, Handle<Image>>,
    pub boss_portraits: HashMap<String, Handle<Image>>,
    pub patron_portraits: HashMap<PatronGod, Handle<Image>>,
    pub tool_icons: HashMap<ActiveTool, Handle<Image>>,
    pub amulet_icons: HashMap<String, Handle<Image>>,
    pub collection_icons: HashMap<String, Handle<Image>>,
}

/// Decodes the bundled app icon PNG into raw RGBA8 bytes and dimensions for native window icons.
#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
pub fn app_icon_rgba() -> (Vec<u8>, u32, u32) {
    let img = decode_image(APP_ICON_PNG);
    let w = img.width();
    let h = img.height();
    (img.data, w, h)
}

/// Portrait used for any speaker that has neither its own painting nor an alias.
const PORTRAIT_FALLBACK_KEY: &str = "jarl";

/// Speakers that share the painting of another character, or use the fallback explicitly.
const PORTRAIT_ALIASES: &[(&str, &str)] = &[
    ("smith", "brokk"),
    ("seer", "volva"),
    ("navigator", PORTRAIT_FALLBACK_KEY),
    ("innkeeper", PORTRAIT_FALLBACK_KEY),
];

/// Maps a speaker id to the key of the portrait texture that represents it.
pub fn portrait_key(speaker: &str) -> &str {
    if matches!(speaker, "jarl" | "brokk" | "volva") {
        return speaker;
    }
    PORTRAIT_ALIASES
        .iter()
        .find(|(name, _)| *name == speaker)
        .map(|(_, key)| *key)
        .unwrap_or(PORTRAIT_FALLBACK_KEY)
}

impl FjordTextures {
    /// Returns the painted illustration handle for a given building ID (Inspector view).
    pub fn building_image(&self, building_id: &str) -> Option<Handle<Image>> {
        self.buildings.get(building_id).cloned()
    }

    /// Returns the map art (ruin and tier sprites) of a building.
    pub fn map_art(&self, building_id: &str) -> Option<&MapBuildingArt> {
        self.map_buildings.get(building_id)
    }

    /// Returns the Yggdrasil painting matching the wonder progress, by thirds.
    pub fn wonder_tree(&self, stage: u8, max_stage: u8) -> &MapSprite {
        &self.wonder_trees[wonder_tree_index(stage, max_stage)]
    }

    /// Returns the painted character portrait for a Saga or chapter speaker.
    ///
    /// Speakers without their own painting resolve through [`portrait_key`], so every
    /// speaker renders with a portrait.
    pub fn portrait(&self, speaker: &str) -> Option<Handle<Image>> {
        self.portraits.get(portrait_key(speaker)).cloned()
    }

    /// Returns the painted skill icon for one of the six active tools.
    pub fn tool_icon(&self, tool: ActiveTool) -> Option<Handle<Image>> {
        self.tool_icons.get(&tool).cloned()
    }

    /// Returns the painted portrait for a Mythological Boss by ID.
    pub fn boss_portrait(&self, boss_id: &str) -> Option<Handle<Image>> {
        self.boss_portraits.get(boss_id).cloned()
    }

    /// Returns the painted portrait for a Norse Patron God.
    pub fn patron_portrait(&self, god: PatronGod) -> Option<Handle<Image>> {
        self.patron_portraits.get(&god).cloned()
    }

    /// Returns the painted medallion icon for a Nordic Amulet by ID.
    pub fn amulet_icon(&self, amulet_id: &str) -> Option<Handle<Image>> {
        self.amulet_icons.get(amulet_id).cloned()
    }

    /// Returns the painted realm crest for a Relic Collection by ID.
    pub fn collection_icon(&self, col_id: &str) -> Option<Handle<Image>> {
        self.collection_icons.get(col_id).cloned()
    }
}

/// PreStartup system decoding all bundled painted textures and the Latin-1 UI font into GPU assets.
pub fn init_fjord_textures(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut fonts: ResMut<Assets<Font>>,
) {
    // Replace Bevy's ASCII-only default font with Inter-Regular (full French/Latin-1 accents).
    match Font::try_from_bytes(INTER_REGULAR_TTF.to_vec()) {
        Ok(inter_font) => {
            fonts.insert(&Handle::default(), inter_font);
        }
        Err(err) => {
            warn!("Failed to load bundled Inter-Regular font: {err}");
        }
    }
    let display_font = match Font::try_from_bytes(CINZEL_BOLD_TTF.to_vec()) {
        Ok(font) => fonts.add(font),
        Err(err) => {
            warn!("Failed to load bundled Cinzel-Bold font: {err}");
            Handle::default()
        }
    };

    let fjord_map_image = decode_image(FJORD_MAP_JPG);
    let fjord_map_aspect = fjord_map_image.width() as f32 / fjord_map_image.height().max(1) as f32;
    let fjord_map = images.add(fjord_map_image);
    let match3_bg = images.add(decode_image(MATCH3_BG_JPG));
    let logo = images.add(decode_logo(WYRDSTONE_LOGO_PNG));

    let mut buildings = HashMap::new();
    buildings.insert(
        wyrdstone_core::HUB_BUILDING_ID.to_string(),
        images.add(decode_image(BLDG_GREAT_HALL_PNG)),
    );
    buildings.insert(
        "forge".to_string(),
        images.add(decode_image(BLDG_FORGE_PNG)),
    );
    buildings.insert(
        "longship_dock".to_string(),
        images.add(decode_image(BLDG_DOCK_PNG)),
    );
    buildings.insert(
        "odin_shrine".to_string(),
        images.add(decode_image(BLDG_SHRINE_PNG)),
    );
    buildings.insert(
        "meadery".to_string(),
        images.add(decode_image(BLDG_MEADERY_PNG)),
    );
    buildings.insert(
        "watchtower".to_string(),
        images.add(decode_image(BLDG_WATCHTOWER_PNG)),
    );

    let mut map_sprite = |bytes: &[u8], width_pct: f32| {
        let image = decode_image(bytes);
        let aspect = image.height() as f32 / image.width().max(1) as f32;
        MapSprite {
            image: images.add(image),
            aspect,
            width_pct,
        }
    };
    let mut map_buildings = HashMap::new();
    for source in &MAP_ART {
        let base = map_sprite(source.base, source.width_pct);
        let mut variant = |bytes: Option<&[u8]>, scale: f32| {
            let width_pct = source.width_pct * scale;
            match bytes {
                Some(bytes) => map_sprite(bytes, width_pct),
                None => MapSprite {
                    width_pct,
                    ..base.clone()
                },
            }
        };
        let art = MapBuildingArt {
            tiers: [
                variant(source.humble, HUMBLE_WIDTH_SCALE),
                base.clone(),
                variant(source.majestic, MAJESTIC_WIDTH_SCALE),
            ],
            ruin: map_sprite(source.ruin, source.width_pct),
        };
        map_buildings.insert(source.id.to_string(), art);
    }
    let wonder_trees = WONDER_TREES.map(|(bytes, width_pct)| map_sprite(bytes, width_pct));

    let mut portraits = HashMap::new();
    portraits.insert(
        "jarl".to_string(),
        images.add(decode_image(PORTRAIT_JARL_PNG)),
    );
    portraits.insert(
        "brokk".to_string(),
        images.add(decode_image(PORTRAIT_BROKK_PNG)),
    );
    portraits.insert(
        "volva".to_string(),
        images.add(decode_image(PORTRAIT_VOLVA_PNG)),
    );

    let mut tool_icons = HashMap::new();
    tool_icons.insert(
        ActiveTool::Mjolnir,
        images.add(decode_image(TOOL_MJOLNIR_PNG)),
    );
    tool_icons.insert(
        ActiveTool::SurtrEmber,
        images.add(decode_image(TOOL_SURTR_PNG)),
    );
    tool_icons.insert(
        ActiveTool::ThorBolt,
        images.add(decode_image(TOOL_THOR_BOLT_PNG)),
    );
    tool_icons.insert(
        ActiveTool::BifrostPrism,
        images.add(decode_image(TOOL_BIFROST_PNG)),
    );
    tool_icons.insert(
        ActiveTool::DrakkarCharge,
        images.add(decode_image(TOOL_DRAKKAR_PNG)),
    );
    tool_icons.insert(
        ActiveTool::LokiShuffle,
        images.add(decode_image(TOOL_LOKI_PNG)),
    );

    let mut boss_portraits = HashMap::new();
    boss_portraits.insert(
        "boss_fenrir".to_string(),
        images.add(decode_image(BOSS_FENRIR_PNG)),
    );
    boss_portraits.insert(
        "boss_jormungandr".to_string(),
        images.add(decode_image(BOSS_JORMUNGANDR_PNG)),
    );
    boss_portraits.insert(
        "boss_surtr".to_string(),
        images.add(decode_image(BOSS_SURTR_PNG)),
    );
    boss_portraits.insert(
        "boss_hel".to_string(),
        images.add(decode_image(BOSS_HEL_PNG)),
    );

    let mut patron_portraits = HashMap::new();
    patron_portraits.insert(PatronGod::Thor, images.add(decode_image(PATRON_THOR_PNG)));
    patron_portraits.insert(PatronGod::Freya, images.add(decode_image(PATRON_FREYA_PNG)));
    patron_portraits.insert(PatronGod::Loki, images.add(decode_image(PATRON_LOKI_PNG)));
    patron_portraits.insert(PatronGod::Odin, images.add(decode_image(PATRON_ODIN_PNG)));

    let mut amulet_icons = HashMap::new();
    amulet_icons.insert(
        "amulet_freya".to_string(),
        images.add(decode_image(AMULET_FREYA_PNG)),
    );
    amulet_icons.insert(
        "amulet_heimdall".to_string(),
        images.add(decode_image(AMULET_HEIMDALL_PNG)),
    );
    amulet_icons.insert(
        "amulet_thor".to_string(),
        images.add(decode_image(AMULET_THOR_PNG)),
    );
    amulet_icons.insert(
        "amulet_odin".to_string(),
        images.add(decode_image(AMULET_ODIN_PNG)),
    );
    amulet_icons.insert(
        "amulet_vidar".to_string(),
        images.add(decode_image(AMULET_VIDAR_PNG)),
    );

    let mut collection_icons = HashMap::new();
    collection_icons.insert(
        "col_midgard".to_string(),
        images.add(decode_image(COL_MIDGARD_PNG)),
    );
    collection_icons.insert(
        "col_nidavellir".to_string(),
        images.add(decode_image(COL_NIDAVELLIR_PNG)),
    );
    collection_icons.insert(
        "col_asgard".to_string(),
        images.add(decode_image(COL_ASGARD_PNG)),
    );
    collection_icons.insert(
        "col_jotunheim".to_string(),
        images.add(decode_image(COL_JOTUNHEIM_PNG)),
    );
    collection_icons.insert(
        "col_vanaheim".to_string(),
        images.add(decode_image(COL_VANAHEIM_PNG)),
    );

    commands.insert_resource(FjordTextures {
        display_font,
        fjord_map,
        fjord_map_aspect,
        match3_bg,
        logo,
        buildings,
        map_buildings,
        wonder_trees,
        portraits,
        boss_portraits,
        patron_portraits,
        tool_icons,
        amulet_icons,
        collection_icons,
    });
}

/// Decodes `wyrdstone_logo.png` and smoothly keys out its dark navy canvas so the sculpted
/// emblem and aurora glow float cleanly over the animated fjord sky without a box seam.
fn decode_logo(bytes: &[u8]) -> Image {
    let mut img = decode_image(bytes);
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 || img.data.len() < w * h * 4 {
        return img;
    }
    // Sample top-left corner as the backdrop key color.
    let bg_r = img.data[0] as f32;
    let bg_g = img.data[1] as f32;
    let bg_b = img.data[2] as f32;
    let half_w = w as f32 * 0.5;
    let half_h = h as f32 * 0.5;

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let r = img.data[idx] as f32;
            let g = img.data[idx + 1] as f32;
            let b = img.data[idx + 2] as f32;
            let a = img.data[idx + 3] as f32;

            let dr = r - bg_r;
            let dg = g - bg_g;
            let db = b - bg_b;
            let color_dist = (dr * dr + dg * dg + db * db).sqrt();
            // Smooth alpha ramp: dark navy backdrop fades completely to 0, while teal aurora
            // and bright gold/stone lettering stay 100% opaque.
            let key_alpha = ((color_dist - 16.0) / 34.0).clamp(0.0, 1.0);

            // Soft elliptical edge feathering so no outer corner artifact can survive.
            let nx = (x as f32 - half_w) / half_w;
            let ny = (y as f32 - half_h) / half_h;
            let edge_r = (nx * nx * 0.92 + ny * ny * 0.98).sqrt();
            let edge_fade = (1.0 - ((edge_r - 0.86) / 0.14).clamp(0.0, 1.0)).powf(1.4);

            img.data[idx + 3] = (a * key_alpha * edge_fade).clamp(0.0, 255.0) as u8;
        }
    }
    img
}

/// Start-of-image marker of a JPEG stream; every other embedded picture is a PNG.
const JPEG_MAGIC: [u8; 2] = [0xFF, 0xD8];
/// Size of the flat picture standing in for an embedded one that does not decode.
const FALLBACK_IMAGE_SIZE: u32 = 16;

fn try_decode_image(bytes: &[u8]) -> Result<Image, TextureError> {
    let extension = if bytes.starts_with(&JPEG_MAGIC) {
        "jpg"
    } else {
        "png"
    };
    Image::from_buffer(
        bytes,
        ImageType::Extension(extension),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn decode_image(bytes: &[u8]) -> Image {
    try_decode_image(bytes).unwrap_or_else(|err| {
        error!("Failed to decode a bundled picture: {err}");
        Image::new_fill(
            Extent3d {
                width: FALLBACK_IMAGE_SIZE,
                height: FALLBACK_IMAGE_SIZE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &COLOR_BG_DEEP.to_srgba().to_u8_array(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    })
}

fn wonder_tree_index(stage: u8, max_stage: u8) -> usize {
    (usize::from(stage) * 3 / usize::from(max_stage.max(1))).min(2)
}

/// Decodes the Bifrost gate of the coming campaign on demand.
#[allow(dead_code, reason = "reserved for the campaign pin, not spawned yet")]
pub fn load_bifrost_gate(images: &mut Assets<Image>) -> Handle<Image> {
    images.add(decode_image(BIFROST_GATE_PNG))
}

#[cfg(test)]
mod art_tests {
    use super::*;

    #[test]
    fn every_bundled_map_picture_decodes() {
        let mut pictures = vec![FJORD_MAP_JPG, MATCH3_BG_JPG, BIFROST_GATE_PNG];
        pictures.extend(WONDER_TREES.map(|(bytes, _)| bytes));
        for source in &MAP_ART {
            pictures.extend([Some(source.ruin), Some(source.base)].into_iter().flatten());
            pictures.extend([source.humble, source.majestic].into_iter().flatten());
        }
        for bytes in pictures {
            let image = try_decode_image(bytes).expect("bundled picture must decode");
            let pixels = image.width() as usize * image.height() as usize;
            assert_eq!(image.data.len(), pixels * 4, "expanded to RGBA");
        }
    }

    #[test]
    fn palette_sprites_keep_their_transparency() {
        let image = decode_image(MAP_ART[0].ruin);
        assert_eq!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert_eq!(image.data[3], 0, "the top-left corner is transparent");
    }

    #[test]
    fn a_broken_picture_falls_back_to_a_flat_image() {
        let image = decode_image(b"not a picture");
        assert_eq!(image.width(), FALLBACK_IMAGE_SIZE);
    }

    #[test]
    fn yggdrasil_grows_by_thirds() {
        let picks: Vec<usize> = (0..=10).map(|s| wonder_tree_index(s, 10)).collect();
        assert_eq!(picks, [0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 2]);
    }
}

#[cfg(test)]
mod portrait_tests {
    use super::portrait_key;

    #[test]
    fn chapter_speakers_resolve_to_a_painted_portrait() {
        for speaker in ["jarl", "smith", "navigator", "seer", "innkeeper"] {
            assert!(matches!(portrait_key(speaker), "jarl" | "brokk" | "volva"));
        }
    }

    #[test]
    fn aliases_and_fallback_are_explicit() {
        assert_eq!(portrait_key("smith"), "brokk");
        assert_eq!(portrait_key("seer"), "volva");
        assert_eq!(portrait_key("navigator"), "jarl");
        assert_eq!(portrait_key("unknown_speaker"), "jarl");
    }
}
