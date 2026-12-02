# Ropix Assets

Ropix Assets is an open-source Rust library for importing, validating, and processing 3D game assets. Originally developed for [Ropix Engine](https://ropix.studio), it is designed to be usable independently in other Rust applications, tools, and game engines without requiring access to any proprietary Ropix repositories.

Note: `ropix-assets` is open source under MPL-2.0. Ropix Engine itself remains proprietary software developed by Ropix Studio.

## Supported formats

- **glTF 2.0** (`.gltf` with external or `data:` URI buffers and images)
- **GLB** (`.glb` binary glTF 2.0)
- **PNG** (`.png`, decoded to RGBA8)
- **JPEG** (`.jpg`, `.jpeg`, decoded to RGBA8)

## Implemented functionality

- **Mesh importing and validation**: vertex positions, normals (with optional automatic generation), texture coordinates, optional tangents and vertex colors, triangle indices, negative-determinant winding correction, bounding spheres/AABBs, joint indices, and normalized 4-bone skinning weights.
- **Material importing**: PBR metallic-roughness factors, base color, normal maps and scale, emissive factor and maps, occlusion maps and strength, alpha modes (`Auto`, `Opaque`, `Mask`, `Blend`), alpha cutoff, double-sided flag, and texture color-space metadata (`Srgb` vs `Linear`).
- **Texture decoding**: CPU-side PNG and JPEG decoding to RGBA8 with configurable dimension and memory limits, transparency detection, and thumbnail generation.
- **Skeletons and animations**: joint hierarchies, inverse bind matrices, cycle detection, skinning matrix evaluation (`global * inverse_bind`), and skeletal animation channels (translation, rotation, scale; step, linear, and cubic spline interpolation).
- **Procedural primitives**: unit-scale CPU mesh generators for `cube`, `plane`, `sphere`, `cylinder`, `capsule`, `wedge`, and `cone`.
- **Untrusted input protection**: configurable `ResourceLimits`, explicit `ExternalResources` policy, relative path containment, symlink escape rejection, percent-encoding rejection, and no automatic network requests.

## Installation

Add `ropix-assets` as a Git dependency (pinned to a tag or commit):

```toml
[dependencies]
ropix-assets = { git = "https://github.com/Ropix-Engine/ropix-assets", tag = "v0.1.0" }
```

Optional features:

- `serde`: enables `Serialize` and `Deserialize` on asset data structures.

## Basic usage

```rust
use ropix_assets::{ImportOptions, import};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let asset = import("assets/environment.glb", &ImportOptions::default())?;

    println!("Meshes: {}", asset.meshes.len());
    println!("Materials: {}", asset.materials.len());
    println!("Textures: {}", asset.textures.len());
    Ok(())
}
```

To import from an in-memory byte slice without touching the filesystem:

```rust
use ropix_assets::{ExternalResources, ImportOptions, import_bytes};

let opts = ImportOptions {
    external_resources: ExternalResources::Deny,
    ..ImportOptions::default()
};
let asset = import_bytes(glb_bytes, None, &opts)?;
```

## Development and testing

Requires stable Rust (MSRV 1.96, Rust 2024 edition).

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --all-features
cargo doc --locked --no-deps
cargo run --locked --example generate_primitives
cargo bench --locked --bench import_bench
```

## Known limitations

- Only triangle primitive topology (`Mode::Triangles`) is supported; points, lines, and triangle strips are rejected.
- Morph targets (blend shapes) and non-skeletal node animation channels are skipped with a non-fatal `ImportWarning`.
- Cubic spline animation channels currently sample keyframe values without storing separate in/out tangent vectors.
- KTX2, Basis Universal, Draco mesh compression, and glTF material extensions beyond core PBR metallic-roughness are not yet supported.
- Untrusted input validation and resource limits mitigate common parser hazards, but no parser should be treated as unconditionally immune to adversarial inputs.

## Contributing

Contributions are welcome via public forks and pull requests. No access to proprietary Ropix repositories is needed. See [CONTRIBUTING.md](CONTRIBUTING.md) for local setup, coding conventions, and review expectations.

## License

`ropix-assets` is licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE). See [docs/licensing.md](docs/licensing.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for details on license boundaries and third-party notices.

Website: [https://ropix.studio](https://ropix.studio)
