// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use ropix_assets::{PRIMITIVES, primitive_mesh};

fn main() {
    for &name in PRIMITIVES {
        let mesh = primitive_mesh(name).expect("known primitive");
        let part = &mesh.parts[0];
        println!(
            "{name:<10} vertices={:<4} triangles={:<4} radius={:.3}",
            part.vertices.len(),
            part.indices.len() / 3,
            mesh.bounds.radius,
        );
    }
}
