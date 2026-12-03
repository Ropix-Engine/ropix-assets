// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::error::{Error, Result};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::collections::BTreeMap;

/// interleaved 64-byte vertex matching standard rigid and 4-bone skinned meshes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub joints: [u32; 4],
    pub weights: [f32; 4],
}

impl Vertex {
    pub fn rigid(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Self {
        Self {
            position,
            normal,
            uv,
            joints: [0; 4],
            weights: [0.0; 4],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Topology {
    #[default]
    Triangles,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
    pub center: Vec3,
    pub radius: f32,
}

impl Bounds {
    pub fn from_min_max(min: Vec3, max: Vec3) -> Result<Self> {
        if !min.is_finite() || !max.is_finite() {
            return Err(Error::InvalidMesh("mesh bounds are not finite".into()));
        }
        let center = min * 0.5 + max * 0.5;
        let radius = (max.as_dvec3() - min.as_dvec3()).length() * 0.5;
        if !min.cmple(max).all() || radius > f64::from(f32::MAX) {
            return Err(Error::InvalidMesh("invalid mesh bounds".into()));
        }
        let radius = (radius as f32).max(0.01);
        Ok(Self {
            min,
            max,
            center,
            radius,
        })
    }

    pub fn from_vertices(vertices: &[Vertex]) -> Result<Self> {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for v in vertices {
            let p = Vec3::from_array(v.position);
            if !p.is_finite() {
                return Err(Error::InvalidMesh("vertex position is not finite".into()));
            }
            min = min.min(p);
            max = max.max(p);
        }
        Self::from_min_max(min, max)
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MeshPart {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub topology: Topology,
    pub material: Option<usize>,
    pub tangents: Option<Vec<[f32; 4]>>,
    pub colors: Option<Vec<[f32; 4]>>,
    /// The glTF UV set stored in each vertex's `uv` field.
    #[cfg_attr(feature = "serde", serde(default))]
    pub uv_set: u32,
    /// Additional UV sets used by this part's material.
    #[cfg_attr(feature = "serde", serde(default))]
    pub tex_coords: BTreeMap<u32, Vec<[f32; 2]>>,
}

impl MeshPart {
    pub fn validate(&self) -> Result<()> {
        if self.vertices.is_empty() {
            return Err(Error::InvalidMesh("mesh part has no vertices".into()));
        }
        if self.indices.is_empty() || !self.indices.len().is_multiple_of(3) {
            return Err(Error::InvalidMesh(
                "triangle index buffer must be non-empty and a multiple of 3".into(),
            ));
        }
        let vcount = self.vertices.len();
        for &idx in &self.indices {
            if (idx as usize) >= vcount {
                return Err(Error::InvalidMesh(format!(
                    "index {idx} out of bounds for {vcount} vertices"
                )));
            }
        }
        for v in &self.vertices {
            if !v.position.iter().all(|x| x.is_finite())
                || !v.normal.iter().all(|x| x.is_finite())
                || !v.uv.iter().all(|x| x.is_finite())
                || !v.weights.iter().all(|x| x.is_finite())
            {
                return Err(Error::InvalidMesh(
                    "vertex contains non-finite attribute".into(),
                ));
            }
        }
        if self
            .tex_coords
            .values()
            .any(|uv| uv.len() != vcount || !uv.iter().flatten().all(|v| v.is_finite()))
        {
            return Err(Error::InvalidMesh(
                "invalid extra texture coordinates".into(),
            ));
        }
        if let Some(tangents) = &self.tangents
            && (tangents.len() != vcount
                || !tangents.iter().all(|t| t.iter().all(|x| x.is_finite())))
        {
            return Err(Error::InvalidMesh(
                "tangent array length mismatch or non-finite value".into(),
            ));
        }
        if let Some(colors) = &self.colors
            && (colors.len() != vcount || !colors.iter().all(|c| c.iter().all(|x| x.is_finite())))
        {
            return Err(Error::InvalidMesh(
                "vertex color array length mismatch or non-finite value".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mesh {
    pub name: Option<String>,
    pub parts: Vec<MeshPart>,
    pub bounds: Bounds,
}

impl Mesh {
    pub fn validate(&self) -> Result<()> {
        if self.parts.is_empty() {
            return Err(Error::InvalidMesh("mesh has no parts".into()));
        }
        if !self.bounds.min.is_finite()
            || !self.bounds.max.is_finite()
            || !self.bounds.center.is_finite()
            || !self.bounds.radius.is_finite()
        {
            return Err(Error::InvalidMesh("mesh bounds are not finite".into()));
        }
        for part in &self.parts {
            part.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertex_layout_matches_interleaved_buffers() {
        assert_eq!(size_of::<Vertex>(), 64);
        assert_eq!(std::mem::offset_of!(Vertex, uv), 24);
        assert_eq!(std::mem::offset_of!(Vertex, joints), 32);
        assert_eq!(std::mem::offset_of!(Vertex, weights), 48);
    }

    #[test]
    fn validates_mesh_part_indices_and_finiteness() {
        let mut part = MeshPart {
            vertices: vec![
                Vertex::rigid([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0]),
                Vertex::rigid([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0]),
                Vertex::rigid([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [0.0, 1.0]),
            ],
            indices: vec![0, 1, 2],
            topology: Topology::Triangles,
            material: None,
            tangents: None,
            colors: None,
            uv_set: 0,
            tex_coords: BTreeMap::new(),
        };
        part.validate().unwrap();

        part.indices = vec![0, 1, 5];
        assert!(matches!(part.validate(), Err(Error::InvalidMesh(_))));

        part.indices = vec![0, 1, 2];
        part.vertices[0].position[0] = f32::NAN;
        assert!(matches!(part.validate(), Err(Error::InvalidMesh(_))));
    }
}
