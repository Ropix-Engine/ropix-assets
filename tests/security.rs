// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use ropix_assets::{
    AssetFormat, Error, ImportOptions, ResourceLimits, import, import_bytes, model_dependencies,
};
use std::fs;

fn pack_glb(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json_bytes = json.as_bytes().to_vec();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin.to_vec();
    while !bin_bytes.len().is_multiple_of(4) {
        bin_bytes.push(0);
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin_bytes);
    out
}

#[test]
fn rejects_malformed_and_truncated_glb() {
    assert!(
        import_bytes(
            b"glTF\x02\0\0",
            Some(AssetFormat::Glb),
            &ImportOptions::default()
        )
        .is_err()
    );
    assert!(import_bytes(b"not a valid asset", None, &ImportOptions::default()).is_err());
}

#[test]
fn rejects_out_of_bounds_indices_and_nan_positions() {
    let mut bin = Vec::new();
    for f in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    for i in [0u16, 1, 99] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let json = format!(
        r#"{{
          "asset": {{ "version": "2.0" }},
          "scene": 0,
          "scenes": [{{ "nodes": [0] }}],
          "nodes": [{{ "mesh": 0 }}],
          "meshes": [{{ "primitives": [{{ "attributes": {{ "POSITION": 0 }}, "indices": 1 }}] }}],
          "buffers": [{{ "byteLength": {} }}],
          "bufferViews": [
            {{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }},
            {{ "buffer": 0, "byteOffset": 36, "byteLength": 6 }}
          ],
          "accessors": [
            {{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0] }},
            {{ "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }}
          ]
        }}"#,
        bin.len()
    );
    let glb = pack_glb(&json, &bin);
    let err = import_bytes(&glb, None, &ImportOptions::default()).unwrap_err();
    assert!(matches!(err, Error::InvalidMesh(_)));

    // NaN vertex position
    let mut nan_bin = Vec::new();
    for f in [f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        nan_bin.extend_from_slice(&f.to_le_bytes());
    }
    for i in [0u16, 1, 2] {
        nan_bin.extend_from_slice(&i.to_le_bytes());
    }
    let nan_glb = pack_glb(&json, &nan_bin);
    let err = import_bytes(&nan_glb, None, &ImportOptions::default()).unwrap_err();
    assert!(matches!(err, Error::InvalidMesh(_)));
}

#[test]
fn rejects_remote_uri_and_path_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(dir.path().join("secret.bin"), b"secret").unwrap();

    for bad_uri in [
        "../secret.bin",
        "https://example.com/evil.bin",
        "http://127.0.0.1/evil.bin",
        "file:///etc/passwd",
        "%2e%2e/secret.bin",
    ] {
        let gltf = format!(
            r#"{{
              "asset": {{ "version": "2.0" }},
              "buffers": [{{ "uri": "{bad_uri}", "byteLength": 6 }}]
            }}"#
        );
        let path = root.join("bad.gltf");
        fs::write(&path, gltf).unwrap();
        assert!(
            model_dependencies(&path, &root).is_err(),
            "expected URI {bad_uri} to be rejected"
        );
        assert!(
            import(&path, &ImportOptions::with_root(&root)).is_err(),
            "expected import with URI {bad_uri} to fail"
        );
    }
}

#[test]
fn rejects_cyclic_node_hierarchy_and_enforces_limits() {
    let json = r#"{
      "asset": { "version": "2.0" },
      "scene": 0,
      "scenes": [{ "nodes": [0] }],
      "nodes": [
        { "children": [1] },
        { "children": [0] }
      ]
    }"#;
    let err = import_bytes(
        json.as_bytes(),
        Some(AssetFormat::Gltf),
        &ImportOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, Error::Gltf(message) if message.contains("cyclic")));

    let opts = ImportOptions {
        limits: ResourceLimits {
            max_nodes: 1,
            ..ResourceLimits::default()
        },
        ..ImportOptions::default()
    };
    let err = import_bytes(json.as_bytes(), Some(AssetFormat::Gltf), &opts).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            what: "scene nodes",
            ..
        }
    ));

    // file size limit check
    let small = ImportOptions {
        limits: ResourceLimits {
            max_file_bytes: 8,
            ..ResourceLimits::default()
        },
        ..ImportOptions::default()
    };
    let err = import_bytes(json.as_bytes(), Some(AssetFormat::Gltf), &small).unwrap_err();
    assert!(matches!(
        err,
        Error::LimitExceeded {
            what: "file size",
            ..
        }
    ));
}

#[cfg(unix)]
#[test]
fn rejects_symlink_escaping_asset_root() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    fs::create_dir(&root).unwrap();
    let outside = dir.path().join("outside.bin");
    fs::write(&outside, b"outside").unwrap();
    symlink(&outside, root.join("link.bin")).unwrap();

    let gltf = r#"{
      "asset": { "version": "2.0" },
      "buffers": [{ "uri": "link.bin", "byteLength": 7 }]
    }"#;
    let path = root.join("sym.gltf");
    fs::write(&path, gltf).unwrap();

    let err = model_dependencies(&path, &root).unwrap_err();
    assert!(matches!(err, Error::PathOutsideRoot { .. }));
}

#[test]
fn rejects_incomplete_image_and_attribute_references() {
    let opts = ImportOptions::default();
    for json in [
        r#"{"asset":{"version":"2.0"},"images":[{}]}"#,
        r#"{"asset":{"version":"2.0"},"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]}"#,
    ] {
        assert!(matches!(
            import_bytes(json.as_bytes(), Some(AssetFormat::Gltf), &opts),
            Err(Error::Gltf(_))
        ));
    }
}
