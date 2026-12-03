# Changelog

All notable changes to `ropix-assets` are documented in this file.

## Unreleased

- Preserve per-texture UV sets and samplers, and cubic animation tangents.
- Validate glTF structure and enforce input and decoded resource budgets before expanding buffers.
- Confine external resource reads to the configured asset directory.

## [0.1.0] - Unreleased

### Added

- Standalone CPU-only Rust library extracted from Ropix Engine under MPL-2.0.
- glTF 2.0 and GLB importing from filesystem paths and in-memory byte slices (`import`, `import_bytes`).
- Mesh validation (finite attributes, triangle index bounds, negative-determinant winding correction, normal generation, optional tangents and vertex colors, bounding volumes).
- PBR material importing (base color, metallic/roughness, normal, emissive, occlusion, alpha modes, double-sided flag, and texture color-space metadata).
- PNG and JPEG texture decoding to RGBA8 with configurable dimension and memory limits plus thumbnail generation.
- Skeleton hierarchy importing, cycle detection, skinning weight normalization, and CPU skin matrix evaluation.
- Skeletal animation channel importing (translation, rotation, scale; step, linear, and cubic spline interpolation).
- Procedural primitive generators: `cube`, `plane`, `sphere`, `cylinder`, `capsule`, `wedge`, and `cone`.
- External resource containment (`ExternalResources`, `safe_relative`, `asset_path`, `model_dependencies`) rejecting path traversal, symlinks outside root, percent-encoded paths, and remote URI schemes.
- Optional `serde` feature flag.
- Standalone unit tests, integration tests, malformed-input security tests, examples, and benchmarks.
