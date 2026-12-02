# Architecture

`ropix-assets` is the CPU-side asset importing and processing layer for Ropix Engine and standalone Rust applications.

## Dependency direction

```text
ropix-editor (private)
     |
ropix-engine (private)
     |
ropix-assets (public, MPL-2.0)
     |
Public Rust crates (bytemuck, glam, gltf, image, optional serde)
```

`ropix-assets` must never depend on any private Ropix repository, GPU graphics backend (`wgpu`), windowing system, or ECS/runtime framework.

## Responsibility boundary

| Concern | Owner |
| --- | --- |
| Format detection, glTF/GLB parsing, PNG/JPEG decoding | `ropix-assets` |
| CPU mesh/material/texture/skeleton/animation types | `ropix-assets` |
| Mesh, index, weight, and skeleton hierarchy validation | `ropix-assets` |
| Relative path containment and dependency discovery | `ropix-assets` |
| Procedural primitive generation | `ropix-assets` |
| GPU buffer/texture upload (`wgpu`), shaders, render pipelines | `ropix-engine` |
| Runtime asset caches (`Arc<Mesh>`, `Arc<RgbaImage>`) | `ropix-engine` |
| ECS, physics, audio, animation playback, Horror Director | `ropix-engine` |
| Scene editor UI, gizmos, viewport, undo history | `ropix-editor` |

## Untrusted input handling

Every import entry point enforces:

1. File and buffer size limits (`ResourceLimits::max_file_bytes`).
2. Explicit external resource policy (`ExternalResources::Deny`, `AllowInRoot`, or `AllowRelativeToFile`) with canonical path containment and rejection of remote URI schemes and percent-encoded paths.
3. Bounded image decoding (`TextureLimits` on width, height, and decoded allocation size) for both standalone images and images embedded inside glTF/GLB containers.
4. Bounded node traversal, vertex/index counts, joint counts, and keyframe counts.
5. Finite floating-point checks on positions, normals, UVs, weights, inverse bind matrices, and animation keyframes.
