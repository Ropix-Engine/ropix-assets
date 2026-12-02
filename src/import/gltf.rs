// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::{
    animation::{
        AnimationChannel, AnimationClip, ChannelProperty, Interpolation, Keyframe, KeyframeValue,
    },
    error::{Error, Result},
    import::{ExternalResources, ImportOptions, ImportedAsset},
    material::{AlphaMode, Material},
    mesh::{Bounds, Mesh, MeshPart, Topology, Vertex},
    metadata::{AssetFormat, ImportMetadata, ImportWarning},
    path::resolve_external_uri,
    skeleton::{Joint, JointPose, MAX_JOINTS_PER_RIG, Skeleton, normalize_skin_weights},
    texture::{ColorSpace, Texture, decode_texture_bytes},
};
use glam::{Mat4, Vec3};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

/// discovers external relative file dependencies referenced by a glTF/GLB file,
/// validating that every reference is a safe relative URI contained inside `root`.
pub fn model_dependencies(path: &Path, root: &Path) -> Result<Vec<PathBuf>> {
    let model = gltf::Gltf::open(path)?;
    let base = path
        .parent()
        .ok_or_else(|| Error::InvalidPath(path.display().to_string()))?;
    collect_dependencies(&model.document, base, root)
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
    let base_dir = path.parent().map(Path::to_path_buf);
    import_gltf_inner(bytes, format, base_dir.as_deref(), options)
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

fn resolve_uri_with_policy(
    uri: &str,
    base_dir: Option<&Path>,
    policy: &ExternalResources,
) -> Result<PathBuf> {
    match policy {
        ExternalResources::Deny => Err(Error::ExternalResourceDenied(uri.to_owned())),
        ExternalResources::AllowInRoot(root) => {
            let base = base_dir.unwrap_or(root.as_path());
            resolve_external_uri(base, root, uri)
        }
        ExternalResources::AllowRelativeToFile => {
            let base = base_dir.ok_or_else(|| Error::ExternalResourceDenied(uri.to_owned()))?;
            resolve_external_uri(base, base, uri)
        }
    }
}

fn read_bounded_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).map_err(|e| Error::io(path, e))?;
    let size = meta.len() as usize;
    if size > limit {
        return Err(Error::LimitExceeded {
            what: "external file size",
            actual: size,
            limit,
        });
    }
    fs::read(path).map_err(|e| Error::io(path, e))
}

fn decode_data_uri(uri: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let rest = uri
        .strip_prefix("data:")
        .ok_or_else(|| Error::UnsupportedUri(uri.to_owned()))?;
    let (meta, payload) = rest
        .split_once(',')
        .ok_or_else(|| Error::UnsupportedUri("malformed data URI".into()))?;
    if !meta.ends_with(";base64") {
        return Err(Error::UnsupportedUri(
            "only base64 data URIs are supported".into(),
        ));
    }
    // rough upper bound before allocating
    let est = (payload.len() / 4).saturating_mul(3).saturating_add(3);
    if est > max_bytes {
        return Err(Error::LimitExceeded {
            what: "data URI payload",
            actual: est,
            limit: max_bytes,
        });
    }
    decode_base64(payload)
}

fn decode_base64(input: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            break;
        }
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => {
                return Err(Error::UnsupportedUri(
                    "invalid base64 byte in data URI".into(),
                ));
            }
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

fn import_gltf_inner(
    bytes: &[u8],
    format: AssetFormat,
    base_dir: Option<&Path>,
    options: &ImportOptions,
) -> Result<ImportedAsset> {
    let gltf = gltf::Gltf::from_slice(bytes)?;
    let doc = &gltf.document;
    let limits = &options.limits;

    let mut dependencies = Vec::new();
    let mut warnings = Vec::new();

    // load buffers under explicit external resource policy and size limits
    let mut buffers: Vec<Vec<u8>> = Vec::with_capacity(doc.buffers().len());
    let mut total_buffer_bytes = 0usize;
    for buf in doc.buffers() {
        let data = match buf.source() {
            gltf::buffer::Source::Bin => gltf
                .blob
                .clone()
                .ok_or_else(|| Error::Gltf("GLB binary chunk is missing".into()))?,
            gltf::buffer::Source::Uri(uri) if uri.starts_with("data:") => {
                decode_data_uri(uri, limits.max_file_bytes)?
            }
            gltf::buffer::Source::Uri(uri) => {
                let resolved = resolve_uri_with_policy(uri, base_dir, &options.external_resources)?;
                dependencies.push(resolved.clone());
                read_bounded_file(&resolved, limits.max_file_bytes)?
            }
        };
        total_buffer_bytes = total_buffer_bytes.saturating_add(data.len());
        if total_buffer_bytes > limits.max_file_bytes {
            return Err(Error::LimitExceeded {
                what: "total buffer bytes",
                actual: total_buffer_bytes,
                limit: limits.max_file_bytes,
            });
        }
        buffers.push(data);
    }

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
    let mut image_to_tex: HashMap<usize, usize> = HashMap::new();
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
                buf[start..end].to_vec()
            }
            gltf::image::Source::Uri { uri, .. } if uri.starts_with("data:") => {
                decode_data_uri(uri, limits.max_file_bytes)?
            }
            gltf::image::Source::Uri { uri, .. } => {
                let resolved = resolve_uri_with_policy(uri, base_dir, &options.external_resources)?;
                dependencies.push(resolved.clone());
                read_bounded_file(&resolved, limits.max_file_bytes)?
            }
        };
        let tex = decode_texture_bytes(&raw_bytes, name, space, limits.texture_limits())?;
        let tex_idx = textures.len();
        textures.push(tex);
        image_to_tex.insert(idx, tex_idx);
    }

    // extract materials
    let mut materials: Vec<Material> = Vec::with_capacity(doc.materials().len());
    for mat in doc.materials() {
        let pbr = mat.pbr_metallic_roughness();
        let pick = |img_idx: usize| image_to_tex.get(&img_idx).copied();
        let normal_tex = mat.normal_texture();
        let ao_tex = mat.occlusion_texture();
        let alpha_mode = match mat.alpha_mode() {
            gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
            gltf::material::AlphaMode::Mask => AlphaMode::Mask,
            gltf::material::AlphaMode::Blend => AlphaMode::Blend,
        };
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
            base_color_texture: pbr
                .base_color_texture()
                .and_then(|t| pick(t.texture().source().index())),
            normal_texture: normal_tex.and_then(|t| pick(t.texture().source().index())),
            metallic_roughness_texture: pbr
                .metallic_roughness_texture()
                .and_then(|t| pick(t.texture().source().index())),
            emissive_texture: mat
                .emissive_texture()
                .and_then(|t| pick(t.texture().source().index())),
            occlusion_texture: ao_tex.and_then(|t| pick(t.texture().source().index())),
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
            node_parents.insert(child.index(), node.index());
        }
    }

    // collect skins used by meshes (plus ancestor nodes so root motion stays accurate)
    let used_skins: BTreeSet<usize> = gltf_nodes
        .iter()
        .filter_map(|n| n.mesh().and_then(|_| n.skin()).map(|s| s.index()))
        .collect();

    let mut joints: Vec<Joint> = Vec::new();
    let mut skin_bindings: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut node_to_joint_idx: HashMap<usize, usize> = HashMap::new();

    for skin in doc.skins().filter(|s| used_skins.contains(&s.index())) {
        let mut joint_nodes: Vec<usize> = skin.joints().map(|n| n.index()).collect();
        let count = joint_nodes.len();
        if count == 0 || count > MAX_JOINTS_PER_RIG {
            return Err(Error::InvalidSkeleton(format!(
                "glTF skin {} has {} joints (expected 1..={MAX_JOINTS_PER_RIG})",
                skin.index(),
                count
            )));
        }
        let base = joints.len();
        let mut local_map: HashMap<usize, usize> = joint_nodes
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, base + i))
            .collect();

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
                local_map.insert(parent, base + joint_nodes.len());
                joint_nodes.push(parent);
                cur = parent;
            }
        }

        let reader = skin.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
        let inv_binds: Vec<Mat4> = reader
            .read_inverse_bind_matrices()
            .map(|iter| {
                iter.take(count)
                    .map(|m| Mat4::from_cols_array_2d(&m))
                    .collect()
            })
            .unwrap_or_else(|| vec![Mat4::IDENTITY; count]);
        if inv_binds.len() != count {
            return Err(Error::InvalidSkeleton(format!(
                "glTF skin {} has {} inverse bind matrices for {} joints",
                skin.index(),
                inv_binds.len(),
                count
            )));
        }

        skin_bindings.insert(skin.index(), (base, count));
        for (i, node_id) in joint_nodes.into_iter().enumerate() {
            let node = &gltf_nodes[node_id];
            let name = node
                .name()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("joint_{}", base + i));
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
    let mut pending: Vec<_> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut visited = 0usize;
    let mut total_vertices = 0usize;
    let mut total_indices = 0usize;

    while let Some((node, parent_xform)) = pending.pop() {
        visited += 1;
        if visited > limits.max_nodes {
            return Err(Error::LimitExceeded {
                what: "scene nodes",
                actual: visited,
                limit: limits.max_nodes,
            });
        }
        let world = parent_xform * Mat4::from_cols_array_2d(&node.transform().matrix());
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
            let reader = prim.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
            let positions: Vec<Vec3> = reader
                .read_positions()
                .ok_or_else(|| Error::InvalidMesh("glTF primitive is missing POSITION".into()))?
                .map(|p| mesh_xform.transform_point3(p.into()))
                .collect();

            total_vertices = total_vertices.saturating_add(positions.len());
            if total_vertices > limits.max_vertices {
                return Err(Error::LimitExceeded {
                    what: "vertices",
                    actual: total_vertices,
                    limit: limits.max_vertices,
                });
            }

            let mut indices: Vec<u32> = reader
                .read_indices()
                .map(|i| i.into_u32().collect())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());

            total_indices = total_indices.saturating_add(indices.len());
            if total_indices > limits.max_indices {
                return Err(Error::LimitExceeded {
                    what: "indices",
                    actual: total_indices,
                    limit: limits.max_indices,
                });
            }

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
                    iter.map(|n| inv.transform_vector3(n.into()).normalize_or_zero())
                        .collect()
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

            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|uv| uv.into_f32().collect())
                .unwrap_or_default();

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

            let (raw_joints, raw_weights) = if skin_binding.is_some() {
                let rj: Vec<[u32; 4]> = reader
                    .read_joints(0)
                    .map(|j| j.into_u16().map(|a| a.map(u32::from)).collect())
                    .unwrap_or_default();
                let rw: Vec<[f32; 4]> = reader
                    .read_weights(0)
                    .map(|w| w.into_f32().collect())
                    .unwrap_or_default();
                (rj, rw)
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
                        let rj = raw_joints.get(i).copied().unwrap_or([0; 4]);
                        let rw = raw_weights.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]);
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

            let mat_idx = prim.material().index();
            let part = MeshPart {
                vertices,
                indices,
                topology: Topology::Triangles,
                material: mat_idx,
                tangents,
                colors,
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
            let Some(&joint_idx) = node_to_joint_idx.get(&target_node) else {
                warnings.push(ImportWarning::new(
                    "animation_channel_skipped",
                    format!("animation '{name}' targets non-joint node {target_node}"),
                ));
                continue;
            };
            let joint_name = skeleton
                .as_ref()
                .and_then(|s| s.joints.get(joint_idx))
                .map(|j| j.name.clone())
                .unwrap_or_else(|| format!("joint_{joint_idx}"));
            let reader = ch.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
            let Some(inputs) = reader.read_inputs() else {
                continue;
            };
            let times: Vec<f32> = inputs.collect();
            let Some(outputs) = reader.read_outputs() else {
                continue;
            };
            let interp = match ch.sampler().interpolation() {
                gltf::animation::Interpolation::Step => Interpolation::Step,
                gltf::animation::Interpolation::Linear => Interpolation::Linear,
                gltf::animation::Interpolation::CubicSpline => Interpolation::CubicSpline,
            };
            let (property, values): (ChannelProperty, Vec<KeyframeValue>) = match outputs {
                gltf::animation::util::ReadOutputs::Translations(iter) => (
                    ChannelProperty::Translation,
                    iter.map(KeyframeValue::Vec3).collect(),
                ),
                gltf::animation::util::ReadOutputs::Rotations(iter) => (
                    ChannelProperty::Rotation,
                    iter.into_f32().map(KeyframeValue::Quat).collect(),
                ),
                gltf::animation::util::ReadOutputs::Scales(iter) => (
                    ChannelProperty::Scale,
                    iter.map(KeyframeValue::Vec3).collect(),
                ),
                gltf::animation::util::ReadOutputs::MorphTargetWeights(_) => {
                    warnings.push(ImportWarning::new(
                        "morph_target_unsupported",
                        format!("morph target animation skipped in '{name}'"),
                    ));
                    continue;
                }
            };

            // cubic spline stores 3 values per keyframe (in-tangent, value, out-tangent);
            // sample the center value when lengths match 3 * times.len()
            let sampled_values: Vec<KeyframeValue> =
                if interp == Interpolation::CubicSpline && values.len() == times.len() * 3 {
                    (0..times.len()).map(|i| values[i * 3 + 1]).collect()
                } else {
                    values
                };

            if times.len() != sampled_values.len() || times.is_empty() {
                warnings.push(ImportWarning::new(
                    "animation_length_mismatch",
                    format!("skipped channel on '{joint_name}' with mismatched keyframe counts"),
                ));
                continue;
            }

            total_keyframes = total_keyframes.saturating_add(times.len());
            if total_keyframes > limits.max_keyframes {
                return Err(Error::LimitExceeded {
                    what: "animation keyframes",
                    actual: total_keyframes,
                    limit: limits.max_keyframes,
                });
            }

            let mut keyframes = Vec::with_capacity(times.len());
            let mut prev_t = -1.0_f32;
            for (t, v) in times.into_iter().zip(sampled_values) {
                if t.is_finite() && t >= 0.0 && t > prev_t && v.is_finite() {
                    duration = duration.max(t);
                    prev_t = t;
                    keyframes.push(Keyframe { time: t, value: v });
                }
            }
            if !keyframes.is_empty() {
                channels.push(AnimationChannel {
                    joint_name,
                    joint_index: Some(joint_idx),
                    property,
                    interpolation: interp,
                    keyframes,
                });
            }
        }
        if !channels.is_empty() {
            let clip = AnimationClip {
                name,
                duration: duration.max(0.01),
                channels,
            };
            if clip.validate().is_ok() {
                animations.push(clip);
            }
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
