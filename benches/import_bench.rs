// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use ropix_assets::{
    ColorSpace, ImportOptions, PRIMITIVES, TextureLimits, decode_texture_bytes, import_bytes,
    primitive_mesh,
};
use std::{hint::black_box, io::Cursor, time::Instant};

fn bench(label: &str, iters: u32, mut f: impl FnMut()) {
    // warm up
    for _ in 0..5 {
        f();
    }
    let start = Instant::now();
    for _ in 0..iters {
        f();
    }
    let elapsed = start.elapsed();
    let per_iter_us = elapsed.as_secs_f64() * 1_000_000.0 / f64::from(iters);
    println!("{label:<32} {iters:>6} iters  {per_iter_us:>10.2} us/iter");
}

fn build_sample_glb() -> Vec<u8> {
    let mesh = primitive_mesh("sphere").unwrap();
    let part = &mesh.parts[0];
    let mut bin = Vec::new();
    let pos_off = 0usize;
    for v in &part.vertices {
        for c in v.position {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_off;
    let idx_off = bin.len();
    for &i in &part.indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let idx_len = bin.len() - idx_off;

    let json = format!(
        r#"{{
          "asset": {{ "version": "2.0" }},
          "scene": 0,
          "scenes": [{{ "nodes": [0] }}],
          "nodes": [{{ "mesh": 0 }}],
          "meshes": [{{ "primitives": [{{ "attributes": {{ "POSITION": 0 }}, "indices": 1 }}] }}],
          "buffers": [{{ "byteLength": {} }}],
          "bufferViews": [
            {{ "buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len} }},
            {{ "buffer": 0, "byteOffset": {idx_off}, "byteLength": {idx_len} }}
          ],
          "accessors": [
            {{ "bufferView": 0, "componentType": 5126, "count": {}, "type": "VEC3", "min": [-0.5,-0.5,-0.5], "max": [0.5,0.5,0.5] }},
            {{ "bufferView": 1, "componentType": 5125, "count": {}, "type": "SCALAR" }}
          ]
        }}"#,
        bin.len(),
        part.vertices.len(),
        part.indices.len()
    );

    let mut json_bytes = json.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

fn build_sample_png() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(256, 256, |x, y| {
        image::Rgba([(x & 255) as u8, (y & 255) as u8, ((x ^ y) & 255) as u8, 255])
    });
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

fn main() {
    bench("primitive_generation_all_7", 1000, || {
        for &name in PRIMITIVES {
            black_box(primitive_mesh(name));
        }
    });

    let glb = build_sample_glb();
    let opts = ImportOptions::default();
    bench("import_glb_sphere_mesh", 500, || {
        black_box(import_bytes(&glb, None, &opts).unwrap());
    });

    let png = build_sample_png();
    let limits = TextureLimits::default();
    bench("decode_png_256x256_rgba8", 200, || {
        black_box(decode_texture_bytes(&png, None, ColorSpace::Srgb, limits).unwrap());
    });
}
