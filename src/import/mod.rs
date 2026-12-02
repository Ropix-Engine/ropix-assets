// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

pub mod gltf;

use crate::{
    animation::AnimationClip,
    error::{Error, Result},
    material::Material,
    mesh::Mesh,
    metadata::{AssetFormat, ImportMetadata, ImportWarning, detect_format},
    skeleton::{MAX_SKELETON_JOINTS, Skeleton},
    texture::{
        ColorSpace, DEFAULT_MAX_TEXTURE_ALLOC, DEFAULT_MAX_TEXTURE_DIM, Texture, TextureLimits,
        decode_texture_bytes,
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub use self::gltf::model_dependencies;

/// policy controlling whether external relative files referenced by an asset may be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ExternalResources {
    /// disallow reading any external files (only embedded buffers/images and `data:` URIs allowed).
    Deny,
    /// allow external relative files only when their canonical path stays inside `root`.
    AllowInRoot(PathBuf),
    /// allow external relative files confined to the directory containing the imported asset file.
    #[default]
    AllowRelativeToFile,
}

/// resource ceilings enforced during importing to guard against malformed or adversarial assets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceLimits {
    pub max_file_bytes: usize,
    pub max_vertices: usize,
    pub max_indices: usize,
    pub max_nodes: usize,
    pub max_texture_dim: u32,
    pub max_texture_alloc: u64,
    pub max_joints: usize,
    pub max_keyframes: usize,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 256 * 1024 * 1024,
            max_vertices: 4_000_000,
            max_indices: 12_000_000,
            max_nodes: 8192,
            max_texture_dim: DEFAULT_MAX_TEXTURE_DIM,
            max_texture_alloc: DEFAULT_MAX_TEXTURE_ALLOC,
            max_joints: MAX_SKELETON_JOINTS,
            max_keyframes: 1_000_000,
        }
    }
}

impl ResourceLimits {
    pub fn texture_limits(&self) -> TextureLimits {
        TextureLimits {
            max_width: self.max_texture_dim,
            max_height: self.max_texture_dim,
            max_alloc: self.max_texture_alloc,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportOptions {
    pub limits: ResourceLimits,
    pub external_resources: ExternalResources,
    pub generate_normals: bool,
    pub validate_mesh: bool,
    pub read_tangents: bool,
    pub read_colors: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            limits: ResourceLimits::default(),
            external_resources: ExternalResources::AllowRelativeToFile,
            generate_normals: true,
            validate_mesh: true,
            read_tangents: true,
            read_colors: true,
        }
    }
}

impl ImportOptions {
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            external_resources: ExternalResources::AllowInRoot(root.into()),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportedAsset {
    pub format: AssetFormat,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub skeleton: Option<Skeleton>,
    pub animations: Vec<AnimationClip>,
    pub dependencies: Vec<PathBuf>,
    pub warnings: Vec<ImportWarning>,
    pub metadata: ImportMetadata,
}

/// imports a 3D model (glTF/GLB) or standalone texture (PNG/JPEG) from disk.
pub fn import(path: impl AsRef<Path>, options: &ImportOptions) -> Result<ImportedAsset> {
    let path = path.as_ref();
    let meta = fs::metadata(path).map_err(|e| Error::io(path, e))?;
    let size = meta.len() as usize;
    if size > options.limits.max_file_bytes {
        return Err(Error::LimitExceeded {
            what: "file size",
            actual: size,
            limit: options.limits.max_file_bytes,
        });
    }
    let bytes = fs::read(path).map_err(|e| Error::io(path, e))?;
    let format = detect_format(Some(path), &bytes)
        .ok_or_else(|| Error::UnsupportedFormat(path.display().to_string()))?;

    match format {
        AssetFormat::Glb | AssetFormat::Gltf => {
            gltf::import_gltf_from_path(path, &bytes, format, options)
        }
        AssetFormat::Png | AssetFormat::Jpeg => {
            let name = path.file_name().and_then(|n| n.to_str()).map(str::to_owned);
            let tex = decode_texture_bytes(
                &bytes,
                name,
                ColorSpace::Srgb,
                options.limits.texture_limits(),
            )?;
            Ok(ImportedAsset {
                format,
                meshes: Vec::new(),
                materials: Vec::new(),
                textures: vec![tex],
                skeleton: None,
                animations: Vec::new(),
                dependencies: Vec::new(),
                warnings: Vec::new(),
                metadata: ImportMetadata {
                    source_bytes: bytes.len(),
                    ..ImportMetadata::default()
                },
            })
        }
    }
}

/// imports an asset from an in-memory byte slice.
///
/// external file references are never read from disk when importing from bytes unless
/// `options.external_resources` explicitly specifies `AllowInRoot`.
pub fn import_bytes(
    bytes: &[u8],
    format_hint: Option<AssetFormat>,
    options: &ImportOptions,
) -> Result<ImportedAsset> {
    if bytes.len() > options.limits.max_file_bytes {
        return Err(Error::LimitExceeded {
            what: "file size",
            actual: bytes.len(),
            limit: options.limits.max_file_bytes,
        });
    }
    let format = format_hint
        .or_else(|| detect_format(None, bytes))
        .ok_or_else(|| Error::UnsupportedFormat("unrecognized byte buffer".into()))?;

    match format {
        AssetFormat::Glb | AssetFormat::Gltf => {
            gltf::import_gltf_from_bytes(bytes, format, options)
        }
        AssetFormat::Png | AssetFormat::Jpeg => {
            let tex = decode_texture_bytes(
                bytes,
                None,
                ColorSpace::Srgb,
                options.limits.texture_limits(),
            )?;
            Ok(ImportedAsset {
                format,
                meshes: Vec::new(),
                materials: Vec::new(),
                textures: vec![tex],
                skeleton: None,
                animations: Vec::new(),
                dependencies: Vec::new(),
                warnings: Vec::new(),
                metadata: ImportMetadata {
                    source_bytes: bytes.len(),
                    ..ImportMetadata::default()
                },
            })
        }
    }
}
