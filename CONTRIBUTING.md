# Contributing to Ropix Assets

Thank you for your interest in contributing to `ropix-assets`. Contributors work entirely through public forks and pull requests; no access to proprietary Ropix Engine repositories is required.

## Local setup

Install stable Rust (MSRV 1.96 or newer) and clone your fork:

```bash
git clone https://github.com/<your-username>/ropix-assets.git
cd ropix-assets
cargo test --locked
```

## Repository architecture

- `src/import/`: top-level `import` / `import_bytes` entry points, `ImportOptions`, `ResourceLimits`, `ExternalResources`, and the glTF/GLB importer.
- `src/mesh.rs`: `Vertex`, `MeshPart`, `Mesh`, `Bounds`, and mesh validation.
- `src/material.rs`: PBR `Material` and `AlphaMode`.
- `src/texture.rs`: `Texture`, `ColorSpace`, `TextureLimits`, PNG/JPEG decoding, and thumbnails.
- `src/skeleton.rs`: `Skeleton`, `Joint`, `JointPose`, cycle validation, skin matrix evaluation, and weight normalization.
- `src/animation.rs`: `AnimationClip`, `AnimationChannel`, `Keyframe`, and validation.
- `src/primitives.rs`: procedural CPU mesh generators (`cube`, `plane`, `sphere`, `cylinder`, `capsule`, `wedge`, `cone`).
- `src/path.rs`: relative path containment and external URI validation.
- `src/metadata.rs`: format detection, metadata, and non-fatal warnings.
- `src/error.rs`: typed `Error` enum.

See [docs/architecture.md](docs/architecture.md) for more detail on boundaries and design principles.

## Verification commands

Before opening a pull request, run:

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --all-features
cargo doc --locked --no-deps
```

## Coding conventions

- Prefer simple, idiomatic Rust with clear ownership and minimal unnecessary abstraction.
- Keep dependencies minimal and CPU-only. Do not introduce GPU or game-engine dependencies.
- Treat all imported files and byte buffers as untrusted input. Validate indices, bounds, dimensions, and paths, and avoid panics on malformed input.
- Add unit or integration tests for new functionality and regression tests for bug fixes. Do not commit proprietary or unlicensed binary test assets; prefer small generated fixtures or permissively licensed assets with clear attribution.

## Pull request workflow

1. Fork the repository and create a topic branch from `main`.
2. Keep commits focused and write concise commit messages.
3. Open a pull request against `main` using the PR template.
4. Draft pull requests are welcome for early technical discussion and design feedback, though incomplete or unverified code will not be merged.
5. All public CI checks and review conversations must be resolved before merge.

## Licensing and attribution

By submitting a contribution to `ropix-assets`, you confirm that you have the rights to submit it and agree that your contribution is licensed under the Mozilla Public License 2.0 (MPL-2.0). No contributor copyright assignment agreement is required. Contributors retain credit in Git history and release notes.

## AI-assisted contributions

AI-assisted development is permitted, provided you have personally read, understood, reviewed, and verified all submitted code and tests. Please disclose substantial AI assistance in the pull request description.

## Security

Please do not open public issues for security vulnerabilities. See [SECURITY.md](SECURITY.md) for private reporting instructions.
