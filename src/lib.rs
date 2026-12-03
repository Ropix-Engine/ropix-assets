// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! CPU-side 3D asset importing, validation, and procedural primitive generation.
//!
//! `ropix-assets` provides engine-independent representations for meshes, PBR materials,
//! decoded textures, skeletons, and skeletal animation channels imported from glTF 2.0,
//! GLB, PNG, and JPEG files.

pub mod animation;
pub mod error;
pub mod import;
pub mod material;
pub mod mesh;
pub mod metadata;
pub mod path;
pub mod primitives;
pub mod skeleton;
pub mod texture;

pub use animation::{
    AnimationChannel, AnimationClip, ChannelProperty, Interpolation, Keyframe, KeyframeValue,
};
pub use error::{Error, Result};
pub use import::{
    ExternalResources, ImportOptions, ImportedAsset, ResourceLimits, import, import_bytes,
    model_dependencies,
};
pub use material::{
    AlphaMode, MagFilter, Material, MinFilter, TextureSampler, TextureSampling, WrappingMode,
};
pub use mesh::{Bounds, Mesh, MeshPart, Topology, Vertex};
pub use metadata::{
    AssetFormat, ImportMetadata, ImportWarning, detect_format, detect_format_from_bytes,
    detect_format_from_path,
};
pub use path::{asset_path, resolve_external_uri, safe_relative};
pub use primitives::{
    PRIMITIVES, PrimitiveKind, capsule, cone, cube, cylinder, is_primitive, plane, primitive_mesh,
    sphere, wedge,
};
pub use skeleton::{
    Joint, JointPose, MAX_JOINTS_PER_RIG, MAX_SKELETON_JOINTS, Skeleton, normalize_skin_weights,
};
pub use texture::{
    ColorSpace, DEFAULT_MAX_TEXTURE_ALLOC, DEFAULT_MAX_TEXTURE_DIM, PixelFormat, Texture,
    TextureLimits, TextureMeta, decode_texture_bytes, decode_texture_path, thumbnail_rgba,
};
