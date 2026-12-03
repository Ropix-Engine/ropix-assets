// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::error::{Error, Result};
use glam::{Mat4, Quat, Vec3};

/// Legacy Ropix runtime palette size. The importer uses `ResourceLimits::max_skin_joints`.
pub const MAX_JOINTS_PER_RIG: usize = 64;
pub const MAX_SKELETON_JOINTS: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JointPose {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for JointPose {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl JointPose {
    pub fn matrix(&self) -> Mat4 {
        let rot = if self.rotation.length_squared() > 1.0e-12 {
            self.rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        Mat4::from_scale_rotation_translation(self.scale, rot, self.translation)
    }

    pub fn from_matrix(m: Mat4) -> Self {
        let (scale, rotation, translation) = m.to_scale_rotation_translation();
        let rot = if rotation.is_finite() && rotation.length_squared() > 1.0e-12 {
            rotation.normalize()
        } else {
            Quat::IDENTITY
        };
        Self {
            translation,
            rotation: rot,
            scale,
        }
    }

    pub fn is_finite(&self) -> bool {
        self.translation.is_finite() && self.rotation.is_finite() && self.scale.is_finite()
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub bind_pose: JointPose,
    pub inverse_bind: Mat4,
    pub source_node: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Skeleton {
    pub joints: Vec<Joint>,
}

impl Skeleton {
    pub fn new(joints: Vec<Joint>) -> Self {
        Self { joints }
    }

    pub fn validate(&self) -> Result<()> {
        self.validate_with_limit(MAX_SKELETON_JOINTS)
    }

    pub fn validate_with_limit(&self, max_joints: usize) -> Result<()> {
        if self.joints.is_empty() {
            return Err(Error::InvalidSkeleton("skeleton has no joints".into()));
        }
        if self.joints.len() > max_joints {
            return Err(Error::LimitExceeded {
                what: "skeleton joints",
                actual: self.joints.len(),
                limit: max_joints,
            });
        }
        let mut state = vec![0u8; self.joints.len()];
        let mut chain = Vec::new();
        for idx in 0..self.joints.len() {
            let mut node = Some(idx);
            while let Some(i) = node {
                let joint = self
                    .joints
                    .get(i)
                    .ok_or_else(|| Error::InvalidSkeleton(format!("out-of-range parent {i}")))?;
                match state[i] {
                    1 => {
                        return Err(Error::InvalidSkeleton(format!(
                            "cycle at joint '{}'",
                            joint.name
                        )));
                    }
                    2 => break,
                    _ => {}
                }
                if !joint.inverse_bind.is_finite() || !joint.bind_pose.is_finite() {
                    return Err(Error::InvalidSkeleton(format!(
                        "joint '{}' has non-finite transform",
                        joint.name
                    )));
                }
                state[i] = 1;
                chain.push(i);
                node = joint.parent;
            }
            // mark each traversed chain as complete so shared ancestors are checked once
            for i in chain.drain(..) {
                state[i] = 2;
            }
        }
        Ok(())
    }

    pub fn joint_index(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }

    /// evaluates global joint transforms and returns skinning matrices (`global * inverse_bind`).
    pub fn evaluate_skin(&self, overrides: &[Option<JointPose>]) -> Vec<Mat4> {
        let mut out = Vec::with_capacity(self.joints.len());
        let mut globals = Vec::with_capacity(self.joints.len());
        let mut stack = Vec::new();
        self.evaluate_skin_into(overrides, &mut out, &mut globals, &mut stack);
        out
    }

    /// buffer-reusing variant of [`Skeleton::evaluate_skin`] for hot loops.
    pub fn evaluate_skin_into(
        &self,
        overrides: &[Option<JointPose>],
        out: &mut Vec<Mat4>,
        globals: &mut Vec<Option<Mat4>>,
        stack: &mut Vec<usize>,
    ) {
        let count = self.joints.len();
        globals.clear();
        globals.resize(count, None);
        for i in 0..count {
            if globals[i].is_some() {
                continue;
            }
            stack.clear();
            let mut cur = i;
            let mut base = Mat4::IDENTITY;
            loop {
                if let Some(m) = globals[cur] {
                    base = m;
                    break;
                }
                stack.push(cur);
                let Some(parent) = self.joints[cur].parent else {
                    break;
                };
                if parent >= count || stack.len() >= count {
                    break;
                }
                cur = parent;
            }
            for &idx in stack.iter().rev() {
                let pose = overrides
                    .get(idx)
                    .and_then(|o| o.as_ref())
                    .unwrap_or(&self.joints[idx].bind_pose);
                base *= pose.matrix();
                globals[idx] = Some(base);
            }
        }
        out.clear();
        out.extend(
            globals
                .iter()
                .zip(&self.joints)
                .map(|(g, joint)| g.unwrap_or(Mat4::IDENTITY) * joint.inverse_bind),
        );
    }
}

/// sanitizes and normalizes up to four joint weights per vertex.
///
/// non-finite weights, negative weights, and out-of-range joint indices are zeroed.
/// if all weights sum to near zero and `joint_count > 0`, falls back to joint 0 with weight 1.
pub fn normalize_skin_weights(
    weights: [f32; 4],
    joints: [u32; 4],
    joint_count: usize,
) -> ([u32; 4], [f32; 4]) {
    let mut j = joints;
    let mut w = weights;
    for i in 0..4 {
        if !w[i].is_finite() || w[i] < 0.0 || (j[i] as usize) >= joint_count {
            w[i] = 0.0;
            j[i] = 0;
        }
    }
    let sum: f32 = w.iter().sum();
    if sum > 1.0e-6 {
        for v in &mut w {
            *v /= sum;
        }
    } else if joint_count > 0 {
        j = [0, 0, 0, 0];
        w = [1.0, 0.0, 0.0, 0.0];
    }
    (j, w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_joint_hierarchy_and_skin_matrices() {
        let root_bind = JointPose::default();
        let child_bind = JointPose {
            translation: Vec3::new(0.0, 1.0, 0.0),
            ..JointPose::default()
        };
        let root_inv = root_bind.matrix().inverse();
        let child_inv = (root_bind.matrix() * child_bind.matrix()).inverse();
        let skel = Skeleton::new(vec![
            Joint {
                name: "Root".into(),
                parent: None,
                bind_pose: root_bind,
                inverse_bind: root_inv,
                source_node: None,
            },
            Joint {
                name: "Tip".into(),
                parent: Some(0),
                bind_pose: child_bind,
                inverse_bind: child_inv,
                source_node: None,
            },
        ]);
        skel.validate().unwrap();

        let bind_skin = skel.evaluate_skin(&[]);
        assert!(bind_skin[0].abs_diff_eq(Mat4::IDENTITY, 1.0e-5));
        assert!(bind_skin[1].abs_diff_eq(Mat4::IDENTITY, 1.0e-5));

        let rotated = JointPose {
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            ..JointPose::default()
        };
        let skin = skel.evaluate_skin(&[Some(rotated), None]);
        let moved = skin[1].transform_point3(Vec3::new(0.0, 1.0, 0.0));
        assert!(moved.abs_diff_eq(Vec3::new(-1.0, 0.0, 0.0), 1.0e-4));
    }

    #[test]
    fn rejects_cycles_and_normalizes_weights() {
        let bad = Skeleton::new(vec![
            Joint {
                name: "A".into(),
                parent: Some(1),
                bind_pose: JointPose::default(),
                inverse_bind: Mat4::IDENTITY,
                source_node: None,
            },
            Joint {
                name: "B".into(),
                parent: Some(0),
                bind_pose: JointPose::default(),
                inverse_bind: Mat4::IDENTITY,
                source_node: None,
            },
        ]);
        assert!(matches!(bad.validate(), Err(Error::InvalidSkeleton(_))));

        let (j, w) = normalize_skin_weights([2.0, 2.0, -1.0, f32::NAN], [0, 1, 99, 1], 2);
        assert_eq!(j[2], 0);
        assert_eq!(w[2], 0.0);
        assert_eq!(w[3], 0.0);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1.0e-5);
    }
}
