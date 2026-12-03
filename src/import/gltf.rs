// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::{
    animation::{
        AnimationChannel, AnimationClip, ChannelProperty, Interpolation, Keyframe, KeyframeValue,
    },
    error::{Error, Result},
    import::{
        ExternalResources, ImportOptions, ImportedAsset, check_limit, read_bounded, read_file,
    },
    material::{
        AlphaMode, MagFilter, Material, MinFilter, TextureSampler, TextureSampling, WrappingMode,
    },
    mesh::{Bounds, Mesh, MeshPart, Topology, Vertex},
    metadata::{AssetFormat, ImportMetadata, ImportWarning},
    path::resolve_external_uri,
    skeleton::{Joint, JointPose, Skeleton, normalize_skin_weights},
    texture::{ColorSpace, Texture, decode_texture_bytes_with_budget},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use cap_std::{ambient_authority, fs::Dir};
use glam::{Mat4, Vec3};
use gltf::accessor::{DataType, Dimensions};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};

/// discovers external relative file dependencies referenced by a glTF/GLB file,
/// validating that every reference is a safe relative URI contained inside `root`.
pub fn model_dependencies(path: &Path, root: &Path) -> Result<Vec<PathBuf>> {
    let bytes = read_file(path, super::ResourceLimits::default().max_file_bytes)?;
    let (doc, _) = parse(&bytes)?;
    let base = path
        .parent()
        .ok_or_else(|| Error::InvalidPath(path.display().to_string()))?;
    collect_dependencies(&doc, base, root)
}

fn collect_dependencies(doc: &gltf::Document, base: &Path, root: &Path) -> Result<Vec<PathBuf>> {
    let buffer_uris = doc.buffers().filter_map(|b| match b.source() {
        gltf::buffer::Source::Uri(u) => Some(u),
        _ => None,
    });
    let image_uris = doc.images().filter_map(|i| match i.source() {
        gltf::image::Source::Uri { uri, .. } => Some(uri),
        _ => None,
    });
    let mut deps = Vec::new();
    for uri in buffer_uris.chain(image_uris) {
        if uri.starts_with("data:") {
            continue;
        }
        deps.push(resolve_external_uri(base, root, uri)?);
    }
    Ok(deps)
}

pub(crate) fn import_gltf_from_path(
    path: &Path,
    bytes: &[u8],
    format: AssetFormat,
    options: &ImportOptions,
) -> Result<ImportedAsset> {
    import_gltf_inner(bytes, format, path.parent(), options)
}

pub(crate) fn import_gltf_from_bytes(
    bytes: &[u8],
    format: AssetFormat,
    options: &ImportOptions,
) -> Result<ImportedAsset> {
    let base_dir = match &options.external_resources {
        ExternalResources::AllowInRoot(root) => Some(root.as_path()),
        _ => None,
    };
    import_gltf_inner(bytes, format, base_dir, options)
}

fn read_external(
    uri: &str,
    base: Option<&Path>,
    policy: &ExternalResources,
    limit: usize,
) -> Result<(PathBuf, Vec<u8>)> {
    let (base, root) = match policy {
        ExternalResources::Deny => return Err(Error::ExternalResourceDenied(uri.to_owned())),
        ExternalResources::AllowInRoot(root) => (base.unwrap_or(root), root.as_path()),
        ExternalResources::AllowRelativeToFile => {
            let base = base.ok_or_else(|| Error::ExternalResourceDenied(uri.to_owned()))?;
            (base, base)
        }
    };
    let path = resolve_external_uri(base, root, uri)?;
    let root = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    let base = if base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        base
    };
    let base = base.canonicalize().map_err(|e| Error::io(base, e))?;
    let relative = base
        .strip_prefix(&root)
        .map_err(|_| Error::PathOutsideRoot {
            path: uri.to_owned(),
        })?
        .join(uri);
    // the check above preserves the dependency path for packaging. open relative to
    // a directory handle so a changed symlink can't redirect the subsequent read.
    let dir = Dir::open_ambient_dir(&root, ambient_authority()).map_err(|e| Error::io(&root, e))?;
    if !dir
        .metadata(&relative)
        .map_err(|e| Error::io(&path, e))?
        .is_file()
    {
        return Err(Error::InvalidPath(uri.to_owned()));
    }
    let file = dir
        .open(&relative)
        .map_err(|e| Error::io(&path, e))?
        .into_std();
    let bytes = read_bounded(&path, file, limit)?;
    Ok((path, bytes))
}

fn decode_data_uri(uri: &str, limit: usize) -> Result<Vec<u8>> {
    let (meta, payload) = uri[5..]
        .split_once(',')
        .ok_or_else(|| Error::UnsupportedUri("malformed data URI".into()))?;
    if !meta.ends_with(";base64") || !payload.len().is_multiple_of(4) {
        return Err(Error::UnsupportedUri(
            "expected a padded base64 data URI".into(),
        ));
    }
    let padding = payload
        .as_bytes()
        .iter()
        .rev()
        .take(2)
        .take_while(|&&b| b == b'=')
        .count();
    let size = (payload.len() / 4 * 3).saturating_sub(padding);
    check_limit("data URI payload", size, limit)?;
    STANDARD
        .decode(payload)
        .map_err(|e| Error::UnsupportedUri(format!("invalid base64 data URI: {e}")))
}

fn parse(bytes: &[u8]) -> Result<(gltf::Document, Option<Cow<'_, [u8]>>)> {
    let (json, bin) = if bytes.starts_with(b"glTF") {
        let size = bytes
            .get(8..12)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes);
        if size.and_then(|n| usize::try_from(n).ok()) != Some(bytes.len()) {
            return Err(Error::Gltf("GLB header length does not match input".into()));
        }
        let glb = gltf::binary::Glb::from_slice(bytes)?;
        if !glb.json.len().is_multiple_of(4)
            || glb
                .bin
                .as_ref()
                .is_some_and(|bin| !bin.len().is_multiple_of(4))
        {
            return Err(Error::Gltf(
                "GLB chunks must be aligned to four bytes".into(),
            ));
        }
        (glb.json, glb.bin)
    } else {
        (Cow::Borrowed(bytes), None)
    };
    let json: gltf::json::Root =
        gltf::json::deserialize::from_slice(&json).map_err(gltf::Error::Deserialize)?;
    // gltf-json validates POSITION min/max by indexing the accessor array directly.
    for mesh in &json.meshes {
        for prim in &mesh.primitives {
            if prim
                .attributes
                .values()
                .any(|index| index.value() >= json.accessors.len())
            {
                return Err(Error::Gltf(
                    "mesh references a missing attribute accessor".into(),
                ));
            }
        }
    }
    for (i, img) in json.images.iter().enumerate() {
        match (&img.uri, &img.buffer_view, &img.mime_type) {
            (Some(_), None, _) | (None, Some(_), Some(_)) => {}
            _ => return Err(Error::Gltf(format!("image {i} has an invalid source"))),
        }
    }
    for anim in &json.animations {
        for ch in &anim.channels {
            if ch.target.node.value() >= json.nodes.len()
                || matches!(ch.target.path, gltf::json::validation::Checked::Invalid)
            {
                return Err(Error::InvalidAnimation(
                    "invalid animation channel target".into(),
                ));
            }
        }
    }
    Ok((gltf::Document::from_json(json)?, bin))
}

fn check_accessor_range(
    view: gltf::buffer::View<'_>,
    offset: usize,
    count: usize,
    size: usize,
) -> Result<()> {
    let stride = view.stride().unwrap_or(size);
    let end = count
        .checked_sub(1)
        .and_then(|n| n.checked_mul(stride))
        .and_then(|n| n.checked_add(offset))
        .and_then(|n| n.checked_add(size));
    if stride < size || end.is_none_or(|end| end > view.length()) {
        return Err(Error::Gltf("invalid accessor range or stride".into()));
    }
    Ok(())
}

fn check_accessors(
    doc: &gltf::Document,
    buffers: &[Cow<'_, [u8]>],
    max_sparse_indices: usize,
) -> Result<()> {
    for view in doc.views() {
        let len = view.buffer().length();
        if view.length() == 0
            || view
                .offset()
                .checked_add(view.length())
                .is_none_or(|end| end > len)
        {
            return Err(Error::Gltf(format!(
                "buffer view {} exceeds declared buffer length",
                view.index()
            )));
        }
    }
    let mut sparse_indices = 0usize;
    for a in doc.accessors() {
        if a.count() == 0 {
            return Err(Error::Gltf(format!(
                "accessor {} has no elements",
                a.index()
            )));
        }
        if let Some(view) = a.view() {
            check_accessor_range(view, a.offset(), a.count(), a.size())?;
        }
        if let Some(sparse) = a.sparse() {
            sparse_indices = sparse_indices.saturating_add(sparse.count());
            check_limit("sparse indices", sparse_indices, max_sparse_indices)?;
            let indices = sparse.indices();
            let values = sparse.values();
            let view = indices.view();
            if sparse.count() > a.count()
                || view.stride().is_some()
                || values.view().stride().is_some()
            {
                return Err(Error::Gltf("invalid sparse accessor layout".into()));
            }
            let size = indices.index_type().size();
            check_accessor_range(view.clone(), indices.offset(), sparse.count(), size)?;
            check_accessor_range(values.view(), values.offset(), sparse.count(), a.size())?;

            let start = view.offset() + indices.offset();
            let end = start + size * sparse.count();
            let mut prev = None;
            for bytes in buffers[view.buffer().index()][start..end].chunks_exact(size) {
                let mut index = [0u8; 4];
                index[..size].copy_from_slice(bytes);
                let index = u32::from_le_bytes(index) as usize;
                if index >= a.count() || prev.is_some_and(|p| index <= p) {
                    return Err(Error::Gltf("invalid sparse accessor index".into()));
                }
                prev = Some(index);
            }
        }
    }
    Ok(())
}

fn check_kind(a: &gltf::Accessor<'_>, dims: Dimensions, types: &[DataType]) -> Result<()> {
    if a.dimensions() != dims || !types.contains(&a.data_type()) {
        return Err(Error::Gltf(format!(
            "invalid accessor {} format",
            a.index()
        )));
    }
    Ok(())
}

fn texture_sampling(tex_coord: u32, texture: gltf::Texture<'_>) -> TextureSampling {
    let sampler = texture.sampler();
    let wrap = |w| match w {
        gltf::texture::WrappingMode::ClampToEdge => WrappingMode::ClampToEdge,
        gltf::texture::WrappingMode::MirroredRepeat => WrappingMode::MirroredRepeat,
        gltf::texture::WrappingMode::Repeat => WrappingMode::Repeat,
    };
    TextureSampling {
        tex_coord,
        sampler: sampler.index().map(|_| TextureSampler {
            mag: sampler.mag_filter().map(|f| match f {
                gltf::texture::MagFilter::Nearest => MagFilter::Nearest,
                gltf::texture::MagFilter::Linear => MagFilter::Linear,
            }),
            min: sampler.min_filter().map(|f| match f {
                gltf::texture::MinFilter::Nearest => MinFilter::Nearest,
                gltf::texture::MinFilter::Linear => MinFilter::Linear,
                gltf::texture::MinFilter::NearestMipmapNearest => MinFilter::NearestMipmapNearest,
                gltf::texture::MinFilter::LinearMipmapNearest => MinFilter::LinearMipmapNearest,
                gltf::texture::MinFilter::NearestMipmapLinear => MinFilter::NearestMipmapLinear,
                gltf::texture::MinFilter::LinearMipmapLinear => MinFilter::LinearMipmapLinear,
            }),
            wrap: [wrap(sampler.wrap_s()), wrap(sampler.wrap_t())],
        }),
    }
}

fn check_mesh_attributes(prim: &gltf::Primitive<'_>, count: usize) -> Result<()> {
    use DataType::{F32, U8, U16, U32};
    use Dimensions::{Scalar, Vec2, Vec3, Vec4};
    use gltf::mesh::Semantic;
    for (semantic, a) in prim.attributes() {
        match semantic {
            Semantic::Positions | Semantic::Normals => check_kind(&a, Vec3, &[F32])?,
            Semantic::Tangents => check_kind(&a, Vec4, &[F32])?,
            Semantic::TexCoords(_) => check_kind(&a, Vec2, &[F32, U8, U16])?,
            Semantic::Colors(_) if a.dimensions() == Vec3 => check_kind(&a, Vec3, &[F32, U8, U16])?,
            Semantic::Colors(_) | Semantic::Weights(0) => check_kind(&a, Vec4, &[F32, U8, U16])?,
            Semantic::Joints(0) => check_kind(&a, Vec4, &[U8, U16])?,
            Semantic::Joints(_) | Semantic::Weights(_) => {
                return Err(Error::InvalidMesh(
                    "more than four skin influences are unsupported".into(),
                ));
            }
        }
        if a.count() != count {
            return Err(Error::InvalidMesh(format!(
                "invalid {semantic:?} accessor count"
            )));
        }
    }
    if let Some(a) = prim.indices() {
        check_kind(&a, Scalar, &[U8, U16, U32])?;
    }
    Ok(())
}

fn import_gltf_inner(
    bytes: &[u8],
    format: AssetFormat,
    base_dir: Option<&Path>,
    options: &ImportOptions,
) -> Result<ImportedAsset> {
    let (doc, blob) = parse(bytes)?;
    let limits = &options.limits;
    check_limit("scene nodes", doc.nodes().len(), limits.max_nodes)?;

    let mut dependencies = Vec::new();
    let mut warnings = Vec::new();

    // load buffers under explicit external resource policy and size limits
    let mut buffers = Vec::with_capacity(doc.buffers().len());
    let mut total_buffer_bytes = 0usize;
    for buf in doc.buffers() {
        let remaining = limits.max_file_bytes - total_buffer_bytes;
        check_limit(
            "total buffer bytes",
            total_buffer_bytes.saturating_add(buf.length()),
            limits.max_file_bytes,
        )?;
        let data = match buf.source() {
            gltf::buffer::Source::Bin => Cow::Borrowed(
                blob.as_deref()
                    .filter(|_| buf.index() == 0)
                    .ok_or_else(|| Error::Gltf("invalid or missing GLB binary buffer".into()))?,
            ),
            gltf::buffer::Source::Uri(uri) if uri.starts_with("data:") => {
                Cow::Owned(decode_data_uri(uri, remaining)?)
            }
            gltf::buffer::Source::Uri(uri) => {
                let (path, data) =
                    read_external(uri, base_dir, &options.external_resources, remaining)?;
                dependencies.push(path);
                Cow::Owned(data)
            }
        };
        if data.len() < buf.length() {
            return Err(Error::Gltf(format!(
                "buffer {} is shorter than declared",
                buf.index()
            )));
        }
        total_buffer_bytes = total_buffer_bytes.saturating_add(data.len());
        check_limit(
            "total buffer bytes",
            total_buffer_bytes,
            limits.max_file_bytes,
        )?;
        buffers.push(data);
    }
    let max_sparse_indices = limits
        .max_vertices
        .saturating_add(limits.max_indices)
        .saturating_add(limits.max_keyframes)
        .saturating_add(limits.max_joints);
    check_accessors(&doc, &buffers, max_sparse_indices)?;

    // determine which images are used in linear vs sRGB slots
    let mut image_spaces: HashMap<usize, ColorSpace> = HashMap::new();
    for mat in doc.materials() {
        let pbr = mat.pbr_metallic_roughness();
        if let Some(t) = pbr.base_color_texture() {
            image_spaces.insert(t.texture().source().index(), ColorSpace::Srgb);
        }
        if let Some(t) = mat.emissive_texture() {
            image_spaces
                .entry(t.texture().source().index())
                .or_insert(ColorSpace::Srgb);
        }
        if let Some(t) = mat.normal_texture() {
            image_spaces
                .entry(t.texture().source().index())
                .or_insert(ColorSpace::Linear);
        }
        if let Some(t) = pbr.metallic_roughness_texture() {
            image_spaces
                .entry(t.texture().source().index())
                .or_insert(ColorSpace::Linear);
        }
        if let Some(t) = mat.occlusion_texture() {
            image_spaces
                .entry(t.texture().source().index())
                .or_insert(ColorSpace::Linear);
        }
    }

    // decode images through our bounded texture decoder
    let mut textures: Vec<Texture> = Vec::new();
    let mut encoded_bytes = 0usize;
    let mut decoded_bytes = 0u64;
    for img in doc.images() {
        let idx = img.index();
        let space = image_spaces.get(&idx).copied().unwrap_or(ColorSpace::Srgb);
        let name = img.name().map(str::to_owned);
        let raw_bytes = match img.source() {
            gltf::image::Source::View { view, .. } => {
                let buf = buffers
                    .get(view.buffer().index())
                    .ok_or_else(|| Error::Gltf(format!("image {idx} references missing buffer")))?;
                let start = view.offset();
                let end = start
                    .checked_add(view.length())
                    .ok_or_else(|| Error::Gltf("image buffer view offset overflow".into()))?;
                if end > buf.len() {
                    return Err(Error::Gltf(format!(
                        "image {idx} buffer view exceeds buffer length"
                    )));
                }
                Cow::Borrowed(&buf[start..end])
            }
            gltf::image::Source::Uri { uri, .. } if uri.starts_with("data:") => {
                Cow::Owned(decode_data_uri(uri, limits.max_file_bytes - encoded_bytes)?)
            }
            gltf::image::Source::Uri { uri, .. } => {
                let (path, data) = read_external(
                    uri,
                    base_dir,
                    &options.external_resources,
                    limits.max_file_bytes - encoded_bytes,
                )?;
                dependencies.push(path);
                Cow::Owned(data)
            }
        };
        encoded_bytes = encoded_bytes.saturating_add(raw_bytes.len());
        check_limit("encoded image bytes", encoded_bytes, limits.max_file_bytes)?;
        let tex = decode_texture_bytes_with_budget(
            &raw_bytes,
            name,
            space,
            limits.texture_limits(),
            limits.max_total_texture_bytes - decoded_bytes,
        )?;
        decoded_bytes += tex.pixels.len() as u64;
        textures.push(tex);
    }

    // extract materials
    let mut materials: Vec<Material> = Vec::with_capacity(doc.materials().len());
    for mat in doc.materials() {
        let pbr = mat.pbr_metallic_roughness();

        let normal_tex = mat.normal_texture();
        let ao_tex = mat.occlusion_texture();
        let alpha_mode = match mat.alpha_mode() {
            gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
            gltf::material::AlphaMode::Mask => AlphaMode::Mask,
            gltf::material::AlphaMode::Blend => AlphaMode::Blend,
        };
        let slots = [
            pbr.base_color_texture()
                .map(|t| (t.tex_coord(), t.texture())),
            normal_tex.as_ref().map(|t| (t.tex_coord(), t.texture())),
            pbr.metallic_roughness_texture()
                .map(|t| (t.tex_coord(), t.texture())),
            mat.emissive_texture().map(|t| (t.tex_coord(), t.texture())),
            ao_tex.as_ref().map(|t| (t.tex_coord(), t.texture())),
        ];
        let images = slots
            .each_ref()
            .map(|slot| slot.as_ref().map(|(_, t)| t.source().index()));
        materials.push(Material {
            name: mat.name().map(str::to_owned),
            base_color: pbr.base_color_factor(),
            roughness: pbr.roughness_factor(),
            metallic: pbr.metallic_factor(),
            normal_scale: normal_tex.as_ref().map_or(1.0, |t| t.scale()),
            emissive_factor: mat.emissive_factor(),
            ao_strength: ao_tex.as_ref().map_or(1.0, |t| t.strength()),
            alpha_mode,
            alpha_cutoff: mat.alpha_cutoff().unwrap_or(0.5),
            double_sided: mat.double_sided(),
            base_color_texture: images[0],
            normal_texture: images[1],
            metallic_roughness_texture: images[2],
            emissive_texture: images[3],
            occlusion_texture: images[4],
            texture_sampling: slots.map(|slot| slot.map(|(set, tex)| texture_sampling(set, tex))),
        });
    }

    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or_else(|| Error::Gltf("model does not contain a scene".into()))?;

    // build parent map for skeleton hierarchy reconstruction
    let gltf_nodes: Vec<_> = doc.nodes().collect();
    let mut node_parents: HashMap<usize, usize> = HashMap::new();
    for node in &gltf_nodes {
        for child in node.children() {
            if node_parents.insert(child.index(), node.index()).is_some() {
                return Err(Error::Gltf("glTF node has multiple parents".into()));
            }
        }
    }

    // collect skins used by meshes (plus ancestor nodes so root motion stays accurate)
    let used_skins: BTreeSet<usize> = gltf_nodes
        .iter()
        .filter_map(|n| n.mesh().and_then(|_| n.skin()).map(|s| s.index()))
        .collect();

    let mut name_bytes = 0usize;
    let mut joints: Vec<Joint> = Vec::new();
    let mut skin_bindings: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut node_to_joint_idx: HashMap<usize, usize> = HashMap::new();

    for skin in doc.skins().filter(|s| used_skins.contains(&s.index())) {
        let count = skin.joints().len();
        if count == 0 {
            return Err(Error::InvalidSkeleton(format!(
                "glTF skin {} has no joints",
                skin.index()
            )));
        }
        check_limit("joints per skin", count, limits.max_skin_joints)?;
        let base = joints.len();
        check_limit(
            "skeleton joints",
            base.saturating_add(count),
            limits.max_joints,
        )?;
        let mut joint_nodes: Vec<usize> = skin.joints().map(|n| n.index()).collect();
        let mut local_map: HashMap<usize, usize> = joint_nodes
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, base + i))
            .collect();
        if local_map.len() != count {
            return Err(Error::InvalidSkeleton(
                "glTF skin lists a joint more than once".into(),
            ));
        }

        // include non-joint ancestor nodes so world-space skinning stays exact
        for i in 0..count {
            let mut cur = joint_nodes[i];
            let mut depth = 0usize;
            while let Some(&parent) = node_parents.get(&cur) {
                depth += 1;
                if depth > limits.max_nodes {
                    return Err(Error::InvalidSkeleton(
                        "cyclic node hierarchy in glTF skin".into(),
                    ));
                }
                if local_map.contains_key(&parent) {
                    break;
                }
                check_limit(
                    "skeleton joints",
                    base.saturating_add(joint_nodes.len()).saturating_add(1),
                    limits.max_joints,
                )?;
                local_map.insert(parent, base + joint_nodes.len());
                joint_nodes.push(parent);
                cur = parent;
            }
        }

        let reader = skin.reader(|b| buffers.get(b.index()).map(Cow::as_ref));
        let inv_binds: Vec<Mat4> = if let Some(a) = skin.inverse_bind_matrices() {
            check_kind(&a, Dimensions::Mat4, &[DataType::F32])?;
            if a.count() != count {
                return Err(Error::InvalidSkeleton(format!(
                    "glTF skin {} has {} inverse bind matrices for {count} joints",
                    skin.index(),
                    a.count()
                )));
            }
            reader
                .read_inverse_bind_matrices()
                .ok_or_else(|| Error::InvalidSkeleton("missing inverse bind matrices".into()))?
                .map(|m| Mat4::from_cols_array_2d(&m))
                .collect()
        } else {
            Vec::new()
        };

        skin_bindings.insert(skin.index(), (base, count));
        for (i, node_id) in joint_nodes.into_iter().enumerate() {
            let node = &gltf_nodes[node_id];
            let name = if let Some(name) = node.name() {
                name_bytes = name_bytes.saturating_add(name.len());
                check_limit("joint name bytes", name_bytes, limits.max_file_bytes)?;
                name.to_owned()
            } else {
                format!("joint_{node_id}")
            };
            let parent = node_parents
                .get(&node_id)
                .and_then(|p| local_map.get(p).copied());
            let bind_pose =
                JointPose::from_matrix(Mat4::from_cols_array_2d(&node.transform().matrix()));
            let inverse_bind = inv_binds.get(i).copied().unwrap_or(Mat4::IDENTITY);
            node_to_joint_idx.entry(node_id).or_insert(base + i);
            joints.push(Joint {
                name,
                parent,
                bind_pose,
                inverse_bind,
                source_node: Some(node_id),
            });
        }
    }

    let skeleton = if joints.is_empty() {
        None
    } else {
        let skel = Skeleton::new(joints);
        skel.validate_with_limit(limits.max_joints)?;
        Some(skel)
    };

    // traverse scene nodes and build mesh parts
    let mut parts = Vec::new();
    check_limit("scene roots", scene.nodes().len(), limits.max_nodes)?;
    let mut pending: Vec<_> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut visited = vec![false; gltf_nodes.len()];
    let mut total_vertices = 0usize;
    let mut total_indices = 0usize;

    while let Some((node, parent_xform)) = pending.pop() {
        if std::mem::replace(&mut visited[node.index()], true) {
            return Err(Error::Gltf(
                "glTF scene has a repeated or cyclic node".into(),
            ));
        }
        let world = parent_xform * Mat4::from_cols_array_2d(&node.transform().matrix());
        if !world.is_finite() {
            return Err(Error::InvalidMesh("non-finite node transform".into()));
        }
        pending.extend(node.children().map(|child| (child, world)));
        let Some(mesh) = node.mesh() else { continue };

        let skin_binding = node
            .skin()
            .and_then(|s| skin_bindings.get(&s.index()).copied());
        let mesh_xform = if skin_binding.is_some() {
            Mat4::IDENTITY
        } else {
            world
        };

        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                return Err(Error::InvalidMesh(format!(
                    "unsupported primitive topology {:?} (only triangles are supported)",
                    prim.mode()
                )));
            }
            if prim.morph_targets().len() != 0 {
                return Err(Error::InvalidMesh(
                    "glTF morph targets are unsupported".into(),
                ));
            }
            let position = prim
                .get(&gltf::mesh::Semantic::Positions)
                .ok_or_else(|| Error::InvalidMesh("glTF primitive is missing POSITION".into()))?;
            let count = position.count();
            total_vertices = total_vertices.saturating_add(count);
            check_limit("vertices", total_vertices, limits.max_vertices)?;
            let index_count = prim.indices().map_or(count, |a| a.count());
            total_indices = total_indices.saturating_add(index_count);
            check_limit("indices", total_indices, limits.max_indices)?;
            check_limit("vertices in one primitive", count, u32::MAX as usize)?;
            check_mesh_attributes(&prim, count)?;

            let reader = prim.reader(|b| buffers.get(b.index()).map(Cow::as_ref));
            let positions: Vec<Vec3> = reader
                .read_positions()
                .ok_or_else(|| Error::InvalidMesh("glTF primitive is missing POSITION".into()))?
                .map(|p| mesh_xform.transform_point3(p.into()))
                .collect();
            let mut indices: Vec<u32> = reader
                .read_indices()
                .map(|i| i.into_u32().collect())
                .unwrap_or_else(|| (0..count as u32).collect());

            if indices.is_empty()
                || !indices.len().is_multiple_of(3)
                || !indices.iter().all(|&i| (i as usize) < positions.len())
                || !positions.iter().all(|p| p.is_finite())
            {
                return Err(Error::InvalidMesh(
                    "invalid triangle indices or non-finite positions".into(),
                ));
            }

            // negative scale flips triangle winding
            if mesh_xform.determinant() < 0.0 {
                for tri in indices.as_chunks_mut::<3>().0 {
                    tri.swap(1, 2);
                }
            }

            let normals: Vec<Vec3> = match reader.read_normals() {
                Some(iter) => {
                    let inv = mesh_xform.inverse().transpose();
                    iter.map(|n| {
                        let n = Vec3::from_array(n);
                        if !n.is_finite() {
                            return Err(Error::InvalidMesh("non-finite vertex normal".into()));
                        }
                        Ok(inv.transform_vector3(n).normalize_or_zero())
                    })
                    .collect::<Result<_>>()?
                }
                None if options.generate_normals => {
                    let mut acc = vec![Vec3::ZERO; positions.len()];
                    for tri in indices.as_chunks::<3>().0 {
                        let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
                        for i in [a, b, c] {
                            acc[i] += n;
                        }
                    }
                    acc.into_iter().map(Vec3::normalize_or_zero).collect()
                }
                None => vec![Vec3::Y; positions.len()],
            };

            let mat_idx = prim.material().index();
            let mut tex_coords = BTreeMap::new();
            let mut uv_set = 0;
            if let Some(mat) = mat_idx.map(|i| &materials[i]) {
                let mut sets = mat
                    .texture_sampling
                    .iter()
                    .flatten()
                    .map(|slot| slot.tex_coord);
                if let Some(first) = sets.next() {
                    uv_set = first;
                    for set in std::iter::once(first).chain(sets) {
                        if let std::collections::btree_map::Entry::Vacant(entry) =
                            tex_coords.entry(set)
                        {
                            let uv = reader.read_tex_coords(set).ok_or_else(|| {
                                Error::InvalidMesh(format!("texture requires TEXCOORD_{set}"))
                            })?;
                            entry.insert(uv.into_f32().collect::<Vec<_>>());
                        }
                    }
                }
            }
            let uvs = tex_coords
                .remove(&uv_set)
                .or_else(|| {
                    reader
                        .read_tex_coords(uv_set)
                        .map(|uv| uv.into_f32().collect())
                })
                .unwrap_or_default();
            if !uvs.iter().flatten().all(|v| v.is_finite())
                || !tex_coords
                    .values()
                    .flatten()
                    .flatten()
                    .all(|v| v.is_finite())
            {
                return Err(Error::InvalidMesh("non-finite texture coordinates".into()));
            }

            let tangents: Option<Vec<[f32; 4]>> = if options.read_tangents {
                reader.read_tangents().map(|iter| {
                    let sign = if mesh_xform.determinant() < 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    iter.map(|t| {
                        let v = mesh_xform
                            .transform_vector3(Vec3::new(t[0], t[1], t[2]))
                            .normalize_or_zero();
                        [v.x, v.y, v.z, t[3] * sign]
                    })
                    .collect()
                })
            } else {
                None
            };

            let colors: Option<Vec<[f32; 4]>> = if options.read_colors {
                reader.read_colors(0).map(|c| c.into_rgba_f32().collect())
            } else {
                None
            };

            let (raw_joints, raw_weights) = if let Some((_, joint_count)) = skin_binding {
                let joints: Vec<_> = reader
                    .read_joints(0)
                    .ok_or_else(|| {
                        Error::InvalidSkeleton("skinned primitive is missing JOINTS_0".into())
                    })?
                    .into_u16()
                    .map(|j| j.map(u32::from))
                    .collect();
                let weights: Vec<_> = reader
                    .read_weights(0)
                    .ok_or_else(|| {
                        Error::InvalidSkeleton("skinned primitive is missing WEIGHTS_0".into())
                    })?
                    .into_f32()
                    .collect();
                if joints.iter().flatten().any(|&j| j as usize >= joint_count)
                    || weights.iter().any(|w| {
                        let sum = w.iter().sum::<f32>();
                        !sum.is_finite() || sum <= 1.0e-6 || w.iter().any(|&v| v < 0.0)
                    })
                {
                    return Err(Error::InvalidSkeleton(
                        "invalid glTF joint indices or weights".into(),
                    ));
                }
                (joints, weights)
            } else {
                (Vec::new(), Vec::new())
            };

            let vertices: Vec<Vertex> = positions
                .into_iter()
                .enumerate()
                .map(|(i, pos)| {
                    min = min.min(pos);
                    max = max.max(pos);
                    let (j, w) = if let Some((base, count)) = skin_binding {
                        let rj = raw_joints[i];
                        let rw = raw_weights[i];
                        let (mut nj, nw) = normalize_skin_weights(rw, rj, count);
                        for slot in &mut nj {
                            *slot = (*slot).saturating_add(base as u32);
                        }
                        (nj, nw)
                    } else {
                        ([0; 4], [0.0; 4])
                    };
                    Vertex {
                        position: pos.to_array(),
                        normal: normals.get(i).copied().unwrap_or(Vec3::Y).to_array(),
                        uv: uvs.get(i).copied().unwrap_or([0.0; 2]),
                        joints: j,
                        weights: w,
                    }
                })
                .collect();

            let part = MeshPart {
                vertices,
                indices,
                topology: Topology::Triangles,
                material: mat_idx,
                tangents,
                colors,
                uv_set,
                tex_coords,
            };
            if options.validate_mesh {
                part.validate()?;
            }
            parts.push(part);
        }
    }

    if parts.is_empty() || !min.is_finite() || !max.is_finite() {
        return Err(Error::InvalidMesh(
            "model has no finite renderable geometry".into(),
        ));
    }

    let bounds = Bounds::from_min_max(min, max)?;
    let mesh = Mesh {
        name: scene.name().map(str::to_owned),
        parts,
        bounds,
    };

    // import skeletal animation channels
    let mut animations = Vec::new();
    let mut total_keyframes = 0usize;
    for (anim_idx, anim) in doc.animations().enumerate() {
        let name = anim
            .name()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("clip_{anim_idx}"));
        let mut channels = Vec::new();
        let mut duration = 0.0_f32;
        for ch in anim.channels() {
            let target_node = ch.target().node().index();
            let sampler = ch.sampler();
            let input = sampler.input();
            let output = sampler.output();
            let count = input.count();
            total_keyframes = total_keyframes.saturating_add(count);
            check_limit("animation keyframes", total_keyframes, limits.max_keyframes)?;
            let Some(&joint_idx) = node_to_joint_idx.get(&target_node) else {
                warnings.push(ImportWarning::new(
                    "animation_channel_skipped",
                    format!("animation {anim_idx} targets non-joint node {target_node}"),
                ));
                continue;
            };
            let joint_name = &skeleton.as_ref().unwrap().joints[joint_idx].name;
            name_bytes = name_bytes.saturating_add(joint_name.len());
            check_limit("joint name bytes", name_bytes, limits.max_file_bytes)?;
            use gltf::animation::{Property, util::ReadOutputs};
            check_kind(&input, Dimensions::Scalar, &[DataType::F32])?;
            let property = match ch.target().property() {
                Property::Translation => ChannelProperty::Translation,
                Property::Rotation => ChannelProperty::Rotation,
                Property::Scale => ChannelProperty::Scale,
                Property::MorphTargetWeights => {
                    warnings.push(ImportWarning::new(
                        "morph_target_unsupported",
                        format!("morph target animation skipped in clip {anim_idx}"),
                    ));
                    continue;
                }
            };
            if property == ChannelProperty::Rotation {
                check_kind(
                    &output,
                    Dimensions::Vec4,
                    &[
                        DataType::F32,
                        DataType::I8,
                        DataType::U8,
                        DataType::I16,
                        DataType::U16,
                    ],
                )?;
            } else {
                check_kind(&output, Dimensions::Vec3, &[DataType::F32])?;
            }
            let interp = match sampler.interpolation() {
                gltf::animation::Interpolation::Step => Interpolation::Step,
                gltf::animation::Interpolation::Linear => Interpolation::Linear,
                gltf::animation::Interpolation::CubicSpline => Interpolation::CubicSpline,
            };
            let cubic = interp == Interpolation::CubicSpline;
            let stride = if cubic { 3 } else { 1 };
            if count.checked_mul(stride) != Some(output.count()) {
                return Err(Error::InvalidAnimation(format!(
                    "animation {anim_idx} channel has inconsistent sample counts"
                )));
            }
            let reader = ch.reader(|b| buffers.get(b.index()).map(Cow::as_ref));
            let times = reader
                .read_inputs()
                .ok_or_else(|| Error::InvalidAnimation("missing animation time data".into()))?;
            let outputs = reader
                .read_outputs()
                .ok_or_else(|| Error::InvalidAnimation("missing animation sample data".into()))?;
            let mut samples: Box<dyn Iterator<Item = KeyframeValue>> = match outputs {
                ReadOutputs::Translations(iter) | ReadOutputs::Scales(iter) => {
                    Box::new(iter.map(KeyframeValue::Vec3))
                }
                ReadOutputs::Rotations(iter) => Box::new(iter.into_f32().map(KeyframeValue::Quat)),
                ReadOutputs::MorphTargetWeights(_) => {
                    return Err(Error::InvalidAnimation(
                        "unexpected morph target output".into(),
                    ));
                }
            };

            let mut keyframes = Vec::with_capacity(count);
            let mut next = || {
                samples
                    .next()
                    .ok_or_else(|| Error::InvalidAnimation("missing animation sample".into()))
            };
            for time in times {
                let incoming = cubic.then(&mut next).transpose()?;
                let value = next()?;
                let tangents = incoming.map(|v| next().map(|out| [v, out])).transpose()?;
                duration = duration.max(time);
                keyframes.push(Keyframe {
                    time,
                    value,
                    tangents,
                });
            }
            channels.push(AnimationChannel {
                joint_name: joint_name.clone(),
                joint_index: Some(joint_idx),
                property,
                interpolation: interp,
                keyframes,
            });
        }
        if !channels.is_empty() {
            let clip = AnimationClip {
                name,
                duration: if duration > 0.0 { duration } else { 0.01 },
                channels,
            };
            clip.validate()?;
            animations.push(clip);
        }
    }

    let asset_meta = doc.as_json().asset.clone();
    let metadata = ImportMetadata {
        generator: asset_meta.generator,
        copyright: asset_meta.copyright,
        version: Some(asset_meta.version),
        source_bytes: bytes.len(),
    };

    Ok(ImportedAsset {
        format,
        meshes: vec![mesh],
        materials,
        textures,
        skeleton,
        animations,
        dependencies,
        warnings,
        metadata,
    })
}
