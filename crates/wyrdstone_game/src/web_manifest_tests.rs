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

//! Browsers reject a web app icon whose file does not have the declared size.
//! The icons are read from disk so that they stay out of the game binary.

use std::path::Path;

use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use bevy::render::render_asset::RenderAssetUsages;

#[test]
fn every_manifest_icon_exists_with_its_declared_size() {
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    let manifest = std::fs::read_to_string(web.join("manifest.webmanifest")).expect("manifest");
    let manifest: serde_json::Value = serde_json::from_str(&manifest).expect("manifest JSON");
    let icons = manifest["icons"].as_array().expect("icon list");
    assert!(!icons.is_empty());
    for icon in icons {
        let src = icon["src"].as_str().expect("icon src");
        let bytes = std::fs::read(web.join(src)).unwrap_or_else(|e| panic!("{src}: {e}"));
        let image = Image::from_buffer(
            &bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::Default,
            RenderAssetUsages::default(),
        )
        .unwrap_or_else(|e| panic!("{src}: {e}"));
        let size = format!("{}x{}", image.width(), image.height());
        assert_eq!(icon["sizes"].as_str(), Some(size.as_str()), "{src}");
    }
}
