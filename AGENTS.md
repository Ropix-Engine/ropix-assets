# Ropix Assets engineering

`ropix-assets` is a standalone, open-source (MPL-2.0), CPU-only Rust asset importing library.

- Never add dependencies on private Ropix repositories, GPU backends (`wgpu`), or game engines.
- Treat all input files and byte buffers as untrusted. Enforce `ResourceLimits` and `ExternalResources` containment; never fetch remote URIs automatically.
- Keep public APIs small, idiomatic, and documented. Preserve `Vertex`'s 56-byte `#[repr(C)]` `Pod`/`Zeroable` layout unless making an intentional breaking change.
- Run `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo test --locked --all-features`, and `cargo doc --locked --no-deps` before committing.
- Keep `LICENSE` (official MPL-2.0) and SPDX headers intact on covered source files.
