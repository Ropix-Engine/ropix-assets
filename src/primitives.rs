// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::mesh::{Bounds, Mesh, MeshPart, Topology, Vertex};
use glam::Vec3;

pub const PRIMITIVES: &[&str] = &[
    "cube", "plane", "sphere", "cylinder", "capsule", "wedge", "cone",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PrimitiveKind {
    Cube,
    Plane,
    Sphere,
    Cylinder,
    Capsule,
    Wedge,
    Cone,
}

impl PrimitiveKind {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "cube" => Some(Self::Cube),
            "plane" => Some(Self::Plane),
            "sphere" => Some(Self::Sphere),
            "cylinder" => Some(Self::Cylinder),
            "capsule" => Some(Self::Capsule),
            "wedge" => Some(Self::Wedge),
            "cone" => Some(Self::Cone),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cube => "cube",
            Self::Plane => "plane",
            Self::Sphere => "sphere",
            Self::Cylinder => "cylinder",
            Self::Capsule => "capsule",
            Self::Wedge => "wedge",
            Self::Cone => "cone",
        }
    }
}

pub fn is_primitive(name: &str) -> bool {
    PRIMITIVES.contains(&name)
}

/// generates a unit-scale procedural primitive mesh by name.
pub fn primitive_mesh(name: &str) -> Option<Mesh> {
    let kind = PrimitiveKind::parse(name)?;
    Some(match kind {
        PrimitiveKind::Cube => cube(),
        PrimitiveKind::Plane => plane(),
        PrimitiveKind::Sphere => sphere(24, 16),
        PrimitiveKind::Cylinder => cylinder(24),
        PrimitiveKind::Capsule => capsule(20, 8),
        PrimitiveKind::Wedge => wedge(),
        PrimitiveKind::Cone => cone(24),
    })
}

fn single_part(name: &str, vertices: Vec<Vertex>, indices: Vec<u32>) -> Mesh {
    let bounds = Bounds::from_vertices(&vertices).expect("procedural primitive has finite bounds");
    Mesh {
        name: Some(name.to_owned()),
        parts: vec![MeshPart {
            vertices,
            indices,
            topology: Topology::Triangles,
            material: None,
            tangents: None,
            colors: None,
            uv_set: 0,
            tex_coords: Default::default(),
        }],
        bounds,
    }
}

pub fn cube() -> Mesh {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (normal, right, up) in [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (-Vec3::Z, -Vec3::X, Vec3::Y),
        (Vec3::X, -Vec3::Z, Vec3::Y),
        (-Vec3::X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, -Vec3::Z),
        (-Vec3::Y, Vec3::X, Vec3::Z),
    ] {
        let base = vertices.len() as u32;
        for [u, v] in [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]] {
            let pos = normal * 0.5 + right * (u - 0.5) + up * (0.5 - v);
            vertices.push(Vertex::rigid(pos.to_array(), normal.to_array(), [u, v]));
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    single_part("cube", vertices, indices)
}

pub fn plane() -> Mesh {
    let vertices = vec![
        Vertex::rigid([-0.5, 0.0, 0.5], [0.0, 1.0, 0.0], [0.0, 1.0]),
        Vertex::rigid([0.5, 0.0, 0.5], [0.0, 1.0, 0.0], [1.0, 1.0]),
        Vertex::rigid([0.5, 0.0, -0.5], [0.0, 1.0, 0.0], [1.0, 0.0]),
        Vertex::rigid([-0.5, 0.0, -0.5], [0.0, 1.0, 0.0], [0.0, 0.0]),
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    single_part("plane", vertices, indices)
}

/// Generates a unit sphere with up to 512 slices and stacks.
pub fn sphere(slices: u32, stacks: u32) -> Mesh {
    let slices = slices.clamp(3, 512);
    let stacks = stacks.clamp(2, 512);
    let mut vertices = Vec::with_capacity(((slices + 1) * (stacks + 1)) as usize);
    let mut indices = Vec::with_capacity((slices * stacks * 6) as usize);
    let radius = 0.5_f32;
    for stack in 0..=stacks {
        let v = stack as f32 / stacks as f32;
        let phi = v * std::f32::consts::PI;
        let (sin_p, cos_p) = phi.sin_cos();
        for slice in 0..=slices {
            let u = slice as f32 / slices as f32;
            let theta = u * std::f32::consts::TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let normal = Vec3::new(sin_p * cos_t, cos_p, sin_p * sin_t);
            vertices.push(Vertex::rigid(
                (normal * radius).to_array(),
                normal.to_array(),
                [u, v],
            ));
        }
    }
    let stride = slices + 1;
    for stack in 0..stacks {
        for slice in 0..slices {
            let a = stack * stride + slice;
            let b = a + stride;
            indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    single_part("sphere", vertices, indices)
}

/// Generates a unit cylinder with up to 512 segments.
pub fn cylinder(segments: u32) -> Mesh {
    let segments = segments.clamp(3, 512);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let r = 0.5_f32;
    let half_h = 0.5_f32;
    for i in 0..=segments {
        let u = i as f32 / segments as f32;
        let angle = u * std::f32::consts::TAU;
        let (s, c) = angle.sin_cos();
        let n = [c, 0.0, s];
        vertices.push(Vertex::rigid([c * r, -half_h, s * r], n, [u, 1.0]));
        vertices.push(Vertex::rigid([c * r, half_h, s * r], n, [u, 0.0]));
    }
    for i in 0..segments {
        let base = i * 2;
        indices.extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
    for (y, ny, flip) in [(half_h, 1.0_f32, false), (-half_h, -1.0_f32, true)] {
        let center = vertices.len() as u32;
        vertices.push(Vertex::rigid([0.0, y, 0.0], [0.0, ny, 0.0], [0.5, 0.5]));
        let ring = vertices.len() as u32;
        for i in 0..=segments {
            let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let (s, c) = angle.sin_cos();
            vertices.push(Vertex::rigid(
                [c * r, y, s * r],
                [0.0, ny, 0.0],
                [c * 0.5 + 0.5, s * 0.5 + 0.5],
            ));
        }
        for i in 0..segments {
            if flip {
                indices.extend([center, ring + i, ring + i + 1]);
            } else {
                indices.extend([center, ring + i + 1, ring + i]);
            }
        }
    }
    single_part("cylinder", vertices, indices)
}

/// Generates a unit capsule with up to 512 slices and 256 stacks per hemisphere.
pub fn capsule(slices: u32, hemi_stacks: u32) -> Mesh {
    let slices = slices.clamp(3, 512);
    let hemi_stacks = hemi_stacks.clamp(1, 256);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let r = 0.35_f32;
    let half_cyl = 0.35_f32;
    let total_rings = hemi_stacks * 2 + 1;
    for ring in 0..=total_rings {
        let (y, ring_r, ny, nr) = if ring <= hemi_stacks {
            let frac = ring as f32 / hemi_stacks as f32;
            let phi = frac * std::f32::consts::FRAC_PI_2;
            (
                half_cyl + r * phi.cos(),
                r * phi.sin(),
                phi.cos(),
                phi.sin(),
            )
        } else {
            let frac = (ring - hemi_stacks - 1) as f32 / hemi_stacks as f32;
            let phi = std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::FRAC_PI_2;
            (
                -half_cyl + r * phi.cos(),
                r * phi.sin(),
                phi.cos(),
                phi.sin(),
            )
        };
        let v = ring as f32 / total_rings as f32;
        for slice in 0..=slices {
            let u = slice as f32 / slices as f32;
            let theta = u * std::f32::consts::TAU;
            let (s, c) = theta.sin_cos();
            let normal = Vec3::new(nr * c, ny, nr * s).normalize_or_zero();
            vertices.push(Vertex::rigid(
                [ring_r * c, y, ring_r * s],
                normal.to_array(),
                [u, v],
            ));
        }
    }
    let stride = slices + 1;
    for ring in 0..total_rings {
        for slice in 0..slices {
            let a = ring * stride + slice;
            let b = a + stride;
            indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    single_part("capsule", vertices, indices)
}

pub fn wedge() -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut push_quad = |pts: [[f32; 3]; 4], normal: Vec3| {
        let base = vertices.len() as u32;
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (p, uv) in pts.into_iter().zip(uvs) {
            vertices.push(Vertex::rigid(p, normal.to_array(), uv));
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    push_quad(
        [
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.5, -0.5, 0.5],
            [-0.5, -0.5, 0.5],
        ],
        -Vec3::Y,
    );
    push_quad(
        [
            [0.5, -0.5, -0.5],
            [-0.5, -0.5, -0.5],
            [-0.5, 0.5, -0.5],
            [0.5, 0.5, -0.5],
        ],
        -Vec3::Z,
    );
    let slope_n = Vec3::new(0.0, 1.0, 1.0).normalize();
    push_quad(
        [
            [-0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [0.5, 0.5, -0.5],
            [-0.5, 0.5, -0.5],
        ],
        slope_n,
    );
    let mut push_tri = |pts: [[f32; 3]; 3], normal: Vec3| {
        let base = vertices.len() as u32;
        let uvs = [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0]];
        for (p, uv) in pts.into_iter().zip(uvs) {
            vertices.push(Vertex::rigid(p, normal.to_array(), uv));
        }
        indices.extend([base, base + 1, base + 2]);
    };
    push_tri(
        [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, -0.5]],
        -Vec3::X,
    );
    push_tri(
        [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5]],
        Vec3::X,
    );
    single_part("wedge", vertices, indices)
}

/// Generates a unit cone with up to 512 segments.
pub fn cone(segments: u32) -> Mesh {
    let segments = segments.clamp(3, 512);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let r = 0.5_f32;
    let half_h = 0.5_f32;
    let slope = Vec3::new(1.0, r / (half_h * 2.0), 0.0).normalize();
    for i in 0..=segments {
        let u = i as f32 / segments as f32;
        let angle = u * std::f32::consts::TAU;
        let (s, c) = angle.sin_cos();
        let n = [c * slope.x, slope.y, s * slope.x];
        vertices.push(Vertex::rigid([c * r, -half_h, s * r], n, [u, 1.0]));
        vertices.push(Vertex::rigid([0.0, half_h, 0.0], n, [u, 0.0]));
    }
    for i in 0..segments {
        let base = i * 2;
        indices.extend([base, base + 2, base + 1]);
    }
    let center = vertices.len() as u32;
    vertices.push(Vertex::rigid(
        [0.0, -half_h, 0.0],
        [0.0, -1.0, 0.0],
        [0.5, 0.5],
    ));
    let ring = vertices.len() as u32;
    for i in 0..=segments {
        let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let (s, c) = angle.sin_cos();
        vertices.push(Vertex::rigid(
            [c * r, -half_h, s * r],
            [0.0, -1.0, 0.0],
            [c * 0.5 + 0.5, s * 0.5 + 0.5],
        ));
    }
    for i in 0..segments {
        indices.extend([center, ring + i, ring + i + 1]);
    }
    single_part("cone", vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_primitives_are_valid_and_bounded() {
        for &name in PRIMITIVES {
            let mesh = primitive_mesh(name).unwrap();
            mesh.validate().unwrap();
            assert_eq!(mesh.parts.len(), 1);
            assert!(mesh.bounds.radius > 0.0);
        }
        assert!(primitive_mesh("unknown").is_none());
    }
}
