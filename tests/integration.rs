// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use ropix_assets::{
    AlphaMode, AssetFormat, ChannelProperty, ColorSpace, Error, ExternalResources, ImportOptions,
    Interpolation, KeyframeValue, MinFilter, WrappingMode, import, import_bytes,
    model_dependencies,
};
use std::{fs, io::Cursor};

fn pack_glb(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json_bytes = json.as_bytes().to_vec();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin.to_vec();
    while !bin_bytes.len().is_multiple_of(4) {
        bin_bytes.push(0);
    }
    let has_bin = !bin_bytes.is_empty();
    let total_len = 12 + 8 + json_bytes.len() + if has_bin { 8 + bin_bytes.len() } else { 0 };

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());

    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);

    if has_bin {
        out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E4942u32.to_le_bytes());
        out.extend_from_slice(&bin_bytes);
    }
    out
}

fn minimal_png(rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba(rgba));
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

fn minimal_jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(4, 4, image::Rgb([120, 80, 40]));
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Jpeg)
        .unwrap();
    buf
}

fn push_f32s(buf: &mut Vec<u8>, vals: &[f32]) -> (usize, usize) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
    let offset = buf.len();
    for v in vals {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    (offset, buf.len() - offset)
}

fn push_u16s(buf: &mut Vec<u8>, vals: &[u16]) -> (usize, usize) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
    let offset = buf.len();
    for v in vals {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    (offset, buf.len() - offset)
}

fn push_bytes(buf: &mut Vec<u8>, data: &[u8]) -> (usize, usize) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
    let offset = buf.len();
    buf.extend_from_slice(data);
    (offset, buf.len() - offset)
}

#[test]
fn imports_textured_multi_material_glb_from_bytes() {
    let mut bin = Vec::new();
    let (pos_off, pos_len) = push_f32s(
        &mut bin,
        &[
            0.0, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            0.0, 1.0, 0.0, // v2
        ],
    );
    let (uv_off, uv_len) = push_f32s(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let (idx_off, idx_len) = push_u16s(&mut bin, &[0, 1, 2]);
    let albedo = minimal_png([200, 100, 50, 255]);
    let normal = minimal_png([128, 128, 255, 255]);
    let (alb_off, alb_len) = push_bytes(&mut bin, &albedo);
    let (nrm_off, nrm_len) = push_bytes(&mut bin, &normal);

    let json = format!(
        r#"{{
          "asset": {{ "version": "2.0", "generator": "ropix-assets-test" }},
          "scene": 0,
          "scenes": [{{ "name": "Main", "nodes": [0] }}],
          "nodes": [{{ "mesh": 0 }}],
          "meshes": [{{
            "primitives": [
              {{ "attributes": {{ "POSITION": 0, "TEXCOORD_0": 1, "TEXCOORD_1": 1 }}, "indices": 2, "material": 0 }},
              {{ "attributes": {{ "POSITION": 0, "TEXCOORD_0": 1 }}, "indices": 2, "material": 1 }}
            ]
          }}],
          "materials": [
            {{
              "name": "Textured",
              "pbrMetallicRoughness": {{
                "baseColorFactor": [0.9, 0.8, 0.7, 1.0],
                "metallicFactor": 0.2,
                "roughnessFactor": 0.6,
                "baseColorTexture": {{ "index": 0 }}
              }},
              "normalTexture": {{ "index": 1, "scale": 0.75, "texCoord": 1 }},
              "alphaMode": "MASK",
              "alphaCutoff": 0.4,
              "doubleSided": true
            }},
            {{
              "name": "Emissive",
              "emissiveFactor": [1.0, 0.5, 0.0],
              "alphaMode": "BLEND"
            }}
          ],
          "textures": [{{ "source": 0 }}, {{ "source": 1, "sampler": 0 }}],
          "samplers": [{{ "minFilter": 9987, "wrapS": 33071 }}],
          "images": [
            {{ "name": "albedo", "bufferView": 3, "mimeType": "image/png" }},
            {{ "name": "normal", "bufferView": 4, "mimeType": "image/png" }}
          ],
          "buffers": [{{ "byteLength": {} }}],
          "bufferViews": [
            {{ "buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len} }},
            {{ "buffer": 0, "byteOffset": {uv_off}, "byteLength": {uv_len} }},
            {{ "buffer": 0, "byteOffset": {idx_off}, "byteLength": {idx_len} }},
            {{ "buffer": 0, "byteOffset": {alb_off}, "byteLength": {alb_len} }},
            {{ "buffer": 0, "byteOffset": {nrm_off}, "byteLength": {nrm_len} }}
          ],
          "accessors": [
            {{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0] }},
            {{ "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" }},
            {{ "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" }}
          ]
        }}"#,
        bin.len()
    );

    let glb = pack_glb(&json, &bin);
    let asset = import_bytes(&glb, None, &ImportOptions::default()).unwrap();

    assert_eq!(asset.format, AssetFormat::Glb);
    assert_eq!(
        asset.metadata.generator.as_deref(),
        Some("ropix-assets-test")
    );
    assert_eq!(asset.meshes.len(), 1);
    assert_eq!(asset.meshes[0].parts.len(), 2);
    assert_eq!(asset.materials.len(), 2);
    assert_eq!(asset.textures.len(), 2);
    assert_eq!(asset.textures[0].color_space, ColorSpace::Srgb);
    assert_eq!(asset.textures[1].color_space, ColorSpace::Linear);

    let m0 = &asset.materials[0];
    assert_eq!(m0.alpha_mode, AlphaMode::Mask);
    assert!((m0.alpha_cutoff - 0.4).abs() < 1e-6);
    assert!(m0.double_sided);
    assert_eq!(m0.base_color_texture, Some(0));
    assert_eq!(m0.normal_texture, Some(1));
    let sampling = m0.texture_sampling[1].unwrap();
    assert_eq!(sampling.tex_coord, 1);
    let sampler = sampling.sampler.unwrap();
    assert_eq!(sampler.min, Some(MinFilter::LinearMipmapLinear));
    assert_eq!(
        sampler.wrap,
        [WrappingMode::ClampToEdge, WrappingMode::Repeat]
    );
    let part = &asset.meshes[0].parts[0];
    assert_eq!(part.uv_set, 0);
    assert_eq!(part.tex_coords[&1][1], [1.0, 0.0]);

    let mut opts = ImportOptions::default();
    opts.limits.max_total_texture_bytes = 16;
    assert!(matches!(
        import_bytes(&glb, None, &opts),
        Err(Error::LimitExceeded {
            what: "decoded texture bytes",
            ..
        })
    ));

    let m1 = &asset.materials[1];
    assert_eq!(m1.alpha_mode, AlphaMode::Blend);
    assert_eq!(m1.emissive_factor, [1.0, 0.5, 0.0]);
}

#[test]
fn imports_skinned_animated_glb() {
    let mut bin = Vec::new();
    let (pos_off, pos_len) = push_f32s(&mut bin, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let (idx_off, idx_len) = push_u16s(&mut bin, &[0, 1, 2]);
    let (jnt_off, jnt_len) = push_u16s(&mut bin, &[0, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0]);
    let (wgt_off, wgt_len) = push_f32s(
        &mut bin,
        &[1.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    );
    let identity: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let mut ibm = Vec::new();
    ibm.extend_from_slice(&identity);
    ibm.extend_from_slice(&identity);
    let (ibm_off, ibm_len) = push_f32s(&mut bin, &ibm);
    let (t_off, t_len) = push_f32s(&mut bin, &[0.0, 0.5, 1.0]);
    let (rot_off, rot_len) = push_f32s(
        &mut bin,
        &[
            0.0, 0.0, 0.0, 1.0, // t=0
            0.0, 0.0, 0.70710677, 0.70710677, // t=0.5
            0.0, 0.0, 0.0, 1.0, // t=1
        ],
    );

    let (cubic_off, cubic_len) = push_f32s(
        &mut bin,
        &[
            0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0,
            14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 21.0, 22.0, 23.0, 24.0,
        ],
    );

    let json = format!(
        r#"{{
          "asset": {{ "version": "2.0" }},
          "scene": 0,
          "scenes": [{{ "nodes": [0, 1] }}],
          "nodes": [
            {{ "name": "SkinnedMesh", "mesh": 0, "skin": 0 }},
            {{ "name": "Root", "children": [2] }},
            {{ "name": "Child", "translation": [0.0, 1.0, 0.0] }}
          ],
          "skins": [{{
            "joints": [1, 2],
            "inverseBindMatrices": 4
          }}],
          "meshes": [{{
            "primitives": [{{
              "attributes": {{ "POSITION": 0, "JOINTS_0": 2, "WEIGHTS_0": 3 }},
              "indices": 1
            }}]
          }}],
          "animations": [{{
            "name": "Swing",
            "samplers": [
              {{ "input": 5, "output": 6, "interpolation": "LINEAR" }},
              {{ "input": 5, "output": 7, "interpolation": "CUBICSPLINE" }}
            ],
            "channels": [
              {{ "sampler": 0, "target": {{ "node": 1, "path": "rotation" }} }},
              {{ "sampler": 1, "target": {{ "node": 2, "path": "translation" }} }}
            ]
          }}],
          "buffers": [{{ "byteLength": {} }}],
          "bufferViews": [
            {{ "buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len} }},
            {{ "buffer": 0, "byteOffset": {idx_off}, "byteLength": {idx_len} }},
            {{ "buffer": 0, "byteOffset": {jnt_off}, "byteLength": {jnt_len} }},
            {{ "buffer": 0, "byteOffset": {wgt_off}, "byteLength": {wgt_len} }},
            {{ "buffer": 0, "byteOffset": {ibm_off}, "byteLength": {ibm_len} }},
            {{ "buffer": 0, "byteOffset": {t_off}, "byteLength": {t_len} }},
            {{ "buffer": 0, "byteOffset": {rot_off}, "byteLength": {rot_len} }},
            {{ "buffer": 0, "byteOffset": {cubic_off}, "byteLength": {cubic_len} }}
          ],
          "accessors": [
            {{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0] }},
            {{ "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }},
            {{ "bufferView": 2, "componentType": 5123, "count": 3, "type": "VEC4" }},
            {{ "bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4" }},
            {{ "bufferView": 4, "componentType": 5126, "count": 2, "type": "MAT4" }},
            {{ "bufferView": 5, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0.0], "max": [1.0] }},
            {{ "bufferView": 6, "componentType": 5126, "count": 3, "type": "VEC4" }},
            {{ "bufferView": 7, "componentType": 5126, "count": 9, "type": "VEC3" }}
          ]
        }}"#,
        bin.len()
    );

    let glb = pack_glb(&json, &bin);
    let asset = import_bytes(&glb, None, &ImportOptions::default()).unwrap();

    let skel = asset.skeleton.as_ref().expect("expected skeleton");
    assert_eq!(skel.joints.len(), 2);
    assert_eq!(skel.joints[0].name, "Root");
    assert_eq!(skel.joints[1].parent, Some(0));

    assert_eq!(asset.animations.len(), 1);
    let clip = &asset.animations[0];
    assert_eq!(clip.name, "Swing");
    assert!((clip.duration - 1.0).abs() < 1e-6);
    assert_eq!(clip.channels.len(), 2);
    assert_eq!(clip.channels[0].property, ChannelProperty::Rotation);
    assert_eq!(clip.channels[0].interpolation, Interpolation::Linear);
    assert_eq!(clip.channels[0].keyframes.len(), 3);
    let cubic = &clip.channels[1];
    assert_eq!(cubic.interpolation, Interpolation::CubicSpline);
    assert_eq!(cubic.keyframes[1].time, 0.5);
    assert_eq!(
        cubic.keyframes[1].value,
        KeyframeValue::Vec3([10.0, 11.0, 12.0])
    );
    assert_eq!(
        cubic.keyframes[1].tangents,
        Some([
            KeyframeValue::Vec3([7.0, 8.0, 9.0]),
            KeyframeValue::Vec3([13.0, 14.0, 15.0]),
        ])
    );
}

#[test]
fn imports_external_gltf_with_dependencies_and_standalone_jpeg() {
    let dir = tempfile::tempdir().unwrap();
    let mut bin = Vec::new();
    let (pos_off, pos_len) = push_f32s(&mut bin, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let (idx_off, idx_len) = push_u16s(&mut bin, &[0, 1, 2]);
    let (uv_off, uv_len) = push_f32s(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    fs::write(dir.path().join("mesh.bin"), &bin).unwrap();
    fs::write(dir.path().join("tex.jpg"), minimal_jpeg()).unwrap();

    let gltf_json = format!(
        r#"{{
          "asset": {{ "version": "2.0" }},
          "scene": 0,
          "scenes": [{{ "nodes": [0] }}],
          "nodes": [{{ "mesh": 0 }}],
          "meshes": [{{ "primitives": [{{ "attributes": {{ "POSITION": 0, "TEXCOORD_0": 2 }}, "indices": 1, "material": 0 }}] }}],
          "materials": [{{ "pbrMetallicRoughness": {{ "baseColorTexture": {{ "index": 0 }} }} }}],
          "textures": [{{ "source": 0 }}],
          "images": [{{ "uri": "tex.jpg" }}],
          "buffers": [{{ "uri": "mesh.bin", "byteLength": {} }}],
          "bufferViews": [
            {{ "buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len} }},
            {{ "buffer": 0, "byteOffset": {idx_off}, "byteLength": {idx_len} }},
            {{ "buffer": 0, "byteOffset": {uv_off}, "byteLength": {uv_len} }}
          ],
          "accessors": [
            {{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0] }},
            {{ "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }},
            {{ "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" }}
          ]
        }}"#,
        bin.len()
    );
    let gltf_path = dir.path().join("scene.gltf");
    fs::write(&gltf_path, gltf_json).unwrap();

    let deps = model_dependencies(&gltf_path, dir.path()).unwrap();
    assert_eq!(deps.len(), 2);

    let asset = import(&gltf_path, &ImportOptions::with_root(dir.path())).unwrap();
    assert_eq!(asset.format, AssetFormat::Gltf);
    assert_eq!(asset.meshes.len(), 1);
    assert_eq!(asset.textures.len(), 1);
    assert_eq!(asset.dependencies.len(), 2);

    #[cfg(unix)]
    {
        // dependency paths should retain the URI name, even when it is a local symlink
        use std::os::unix::fs::symlink;
        let link = dir.path().join("linked.jpg");
        symlink(dir.path().join("tex.jpg"), &link).unwrap();
        let json = fs::read_to_string(&gltf_path)
            .unwrap()
            .replace("tex.jpg", "linked.jpg");
        fs::write(&gltf_path, json).unwrap();
        let asset = import(&gltf_path, &ImportOptions::with_root(dir.path())).unwrap();
        assert!(asset.dependencies.contains(&link));
        assert_eq!(asset.textures.len(), 1);
    }

    // denying external resources must fail cleanly
    let deny_opts = ImportOptions {
        external_resources: ExternalResources::Deny,
        ..ImportOptions::default()
    };
    assert!(import(&gltf_path, &deny_opts).is_err());

    // standalone JPEG import
    let img_asset = import(dir.path().join("tex.jpg"), &ImportOptions::default()).unwrap();
    assert_eq!(img_asset.format, AssetFormat::Jpeg);
    assert_eq!(img_asset.textures.len(), 1);
    assert_eq!(img_asset.textures[0].width, 4);
}
