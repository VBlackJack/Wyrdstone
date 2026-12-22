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

//! Shared RGBA pixel helpers: procedural compositing and mipmap chains for small-drawn textures.

use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

/// Textures no larger than this on either side are never drawn small enough to shimmer.
const MIPMAP_MIN_SIDE_PX: u32 = 64;
const LINEAR_STEPS: usize = 4096;

/// Alpha-composites one RGBA texel at `(x, y)` into a tightly packed RGBA8 buffer using Porter-Duff source-over.
pub fn blend_px(pixels: &mut [u8], width: usize, height: usize, x: usize, y: usize, rgba: [u8; 4]) {
    if x >= width || y >= height {
        return;
    }
    let idx = (y * width + x) * 4;
    if idx + 3 >= pixels.len() {
        return;
    }
    let src_a = rgba[3] as f32 / 255.0;
    let dst_a = pixels[idx + 3] as f32 / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0001 {
        return;
    }
    for c in 0..3 {
        let s = rgba[c] as f32;
        let d = pixels[idx + c] as f32;
        pixels[idx + c] = ((s * src_a + d * dst_a * (1.0 - src_a)) / out_a).clamp(0.0, 255.0) as u8;
    }
    pixels[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
}

/// Lookup tables between sRGB bytes and linear light.
struct SrgbTables {
    decode: [f32; 256],
    encode: Vec<u8>,
}

impl SrgbTables {
    fn new() -> Self {
        let mut decode = [0.0; 256];
        for (value, slot) in decode.iter_mut().enumerate() {
            *slot = Srgba::gamma_function(value as f32 / 255.0);
        }
        let encode = (0..=LINEAR_STEPS)
            .map(|step| {
                let linear = step as f32 / LINEAR_STEPS as f32;
                (Srgba::gamma_function_inverse(linear) * 255.0).round() as u8
            })
            .collect();
        Self { decode, encode }
    }

    fn encode(&self, linear: f32) -> u8 {
        self.encode[(linear.clamp(0.0, 1.0) * LINEAR_STEPS as f32) as usize]
    }
}

/// Halves an sRGB RGBA8 level with a 2x2 box filter in linear light, weighted by alpha so
/// transparent texels do not darken the edges of a cutout.
fn half_level(src: &[u8], width: usize, height: usize, tables: &SrgbTables) -> Vec<u8> {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut rgb = [0.0f32; 3];
            let mut alpha = 0.0f32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let sx = (x * 2 + dx).min(width - 1);
                let sy = (y * 2 + dy).min(height - 1);
                let px = &src[(sy * width + sx) * 4..][..4];
                let a = f32::from(px[3]);
                for (sum, &channel) in rgb.iter_mut().zip(px) {
                    *sum += tables.decode[usize::from(channel)] * a;
                }
                alpha += a;
            }
            let weight = if alpha > 0.0 { alpha.recip() } else { 0.0 };
            out.extend(rgb.map(|sum| tables.encode(sum * weight)));
            out.push((alpha * 0.25).round() as u8);
        }
    }
    out
}

/// Returns `image` with a full mip chain, for art that is drawn much smaller than its size.
pub fn with_mipmaps(mut image: Image) -> Image {
    add_mipmaps(&mut image, &SrgbTables::new());
    image
}

/// Appends a full mip chain to a single-level sRGB RGBA8 texture and samples it trilinearly.
fn add_mipmaps(image: &mut Image, tables: &SrgbTables) {
    let size = image.texture_descriptor.size;
    if image.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb
        || image.texture_descriptor.mip_level_count != 1
        || size.width.max(size.height) <= MIPMAP_MIN_SIDE_PX
    {
        return;
    }
    let (mut width, mut height) = (size.width as usize, size.height as usize);
    if image.data.len() != width * height * 4 {
        return;
    }
    let mut level = half_level(&image.data, width, height, tables);
    let mut levels = 1;
    loop {
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        image.data.extend_from_slice(&level);
        levels += 1;
        if width == 1 && height == 1 {
            break;
        }
        level = half_level(&level, width, height, tables);
    }
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::linear()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    #[test]
    fn mipmaps_go_down_to_one_texel_and_ignore_transparent_colour() {
        let size = 128;
        let mut data = Vec::with_capacity(size * size * 4);
        for i in 0..size * size {
            // Every other column is opaque white, the rest transparent black.
            data.extend_from_slice(if i % 2 == 0 {
                &[255, 255, 255, 255]
            } else {
                &[0, 0, 0, 0]
            });
        }
        let mut image = Image::new(
            Extent3d {
                width: size as u32,
                height: size as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        add_mipmaps(&mut image, &SrgbTables::new());
        assert_eq!(image.texture_descriptor.mip_level_count, 8);
        let texels: usize = (0..8).map(|level| (size >> level).pow(2)).sum();
        assert_eq!(image.data.len(), texels * 4);
        assert_eq!(&image.data[image.data.len() - 4..], &[255, 255, 255, 128]);
    }

    #[test]
    fn blend_px_composites_alpha_and_ignores_out_of_bounds() {
        let mut buf = vec![0u8; 2 * 2 * 4];
        blend_px(&mut buf, 2, 2, 0, 1, [200, 100, 50, 255]);
        assert_eq!(&buf[8..12], &[200, 100, 50, 255]);

        // Out-of-bounds coordinates are a safe no-op.
        blend_px(&mut buf, 2, 2, 2, 0, [10, 20, 30, 255]);
        blend_px(&mut buf, 2, 2, 0, 2, [10, 20, 30, 255]);
        assert_eq!(&buf[0..8], &[0; 8]);
        assert_eq!(&buf[12..16], &[0; 4]);
    }
}
