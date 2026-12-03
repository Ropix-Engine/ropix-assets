// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum AlphaMode {
    #[default]
    Auto,
    Opaque,
    Mask,
    Blend,
}

/// Magnification filter for a texture binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MagFilter {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MinFilter {
    Nearest,
    Linear,
    NearestMipmapNearest,
    LinearMipmapNearest,
    NearestMipmapLinear,
    LinearMipmapLinear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum WrappingMode {
    ClampToEdge,
    MirroredRepeat,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextureSampler {
    pub mag: Option<MagFilter>,
    pub min: Option<MinFilter>,
    /// Horizontal and vertical wrap modes, in that order.
    pub wrap: [WrappingMode; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextureSampling {
    pub tex_coord: u32,
    pub sampler: Option<TextureSampler>,
}

/// CPU-side PBR material description extracted from an asset.
///
/// texture indices reference `ImportedAsset::textures`. Interpret color space per role,
/// since the same decoded image may be bound to multiple roles.
/// - `base_color_texture` and `emissive_texture` store sRGB color data.
/// - `normal_texture`, `metallic_roughness_texture`, and `occlusion_texture` store linear data.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Material {
    pub name: Option<String>,
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub metallic: f32,
    pub normal_scale: f32,
    pub emissive_factor: [f32; 3],
    pub ao_strength: f32,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub base_color_texture: Option<usize>,
    pub normal_texture: Option<usize>,
    pub metallic_roughness_texture: Option<usize>,
    pub emissive_texture: Option<usize>,
    pub occlusion_texture: Option<usize>,
    /// Sampling for base color, normal, metallic-roughness, emissive and occlusion, in order.
    #[cfg_attr(feature = "serde", serde(default))]
    pub texture_sampling: [Option<TextureSampling>; 5],
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: None,
            base_color: [1.0, 1.0, 1.0, 1.0],
            roughness: 1.0,
            metallic: 1.0,
            normal_scale: 1.0,
            emissive_factor: [0.0, 0.0, 0.0],
            ao_strength: 1.0,
            alpha_mode: AlphaMode::Auto,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_texture: None,
            normal_texture: None,
            metallic_roughness_texture: None,
            emissive_texture: None,
            occlusion_texture: None,
            texture_sampling: [None; 5],
        }
    }
}
