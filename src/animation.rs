// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Interpolation {
    Step,
    #[default]
    Linear,
    CubicSpline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ChannelProperty {
    Translation,
    Rotation,
    Scale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum KeyframeValue {
    Vec3([f32; 3]),
    Quat([f32; 4]),
}

impl KeyframeValue {
    pub fn is_finite(self) -> bool {
        match self {
            Self::Vec3(v) => v.iter().all(|x| x.is_finite()),
            Self::Quat(v) => v.iter().all(|x| x.is_finite()),
        }
    }

    pub fn matches_property(self, prop: ChannelProperty) -> bool {
        match prop {
            ChannelProperty::Translation | ChannelProperty::Scale => matches!(self, Self::Vec3(_)),
            ChannelProperty::Rotation => matches!(self, Self::Quat(_)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Keyframe {
    pub time: f32,
    pub value: KeyframeValue,
    /// The incoming and outgoing derivatives of a cubic spline keyframe.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub tangents: Option<[KeyframeValue; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnimationChannel {
    pub joint_name: String,
    pub joint_index: Option<usize>,
    pub property: ChannelProperty,
    pub interpolation: Interpolation,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub channels: Vec<AnimationChannel>,
}

impl AnimationClip {
    pub fn validate(&self) -> Result<()> {
        if !self.duration.is_finite() || self.duration <= 0.0 {
            return Err(Error::InvalidAnimation(format!(
                "clip '{}' has invalid duration {}",
                self.name, self.duration
            )));
        }
        for ch in &self.channels {
            if ch.keyframes.is_empty() {
                return Err(Error::InvalidAnimation(format!(
                    "channel for joint '{}' has no keyframes",
                    ch.joint_name
                )));
            }
            let mut prev_t = -1.0_f32;
            for kf in &ch.keyframes {
                if !kf.time.is_finite()
                    || kf.time < 0.0
                    || kf.time <= prev_t
                    || kf.time > self.duration
                {
                    return Err(Error::InvalidAnimation(format!(
                        "non-monotonic or invalid keyframe time {} on joint '{}'",
                        kf.time, ch.joint_name
                    )));
                }
                if !kf.value.is_finite() || !kf.value.matches_property(ch.property) {
                    return Err(Error::InvalidAnimation(format!(
                        "invalid keyframe value on joint '{}'",
                        ch.joint_name
                    )));
                }
                let cubic = ch.interpolation == Interpolation::CubicSpline;
                if kf.tangents.is_some() != cubic
                    || kf.tangents.is_some_and(|values| {
                        values
                            .into_iter()
                            .any(|v| !v.is_finite() || !v.matches_property(ch.property))
                    })
                {
                    return Err(Error::InvalidAnimation(format!(
                        "invalid spline tangents on joint '{}'",
                        ch.joint_name
                    )));
                }
                prev_t = kf.time;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_monotonic_channels() {
        let ok = AnimationClip {
            name: "walk".into(),
            duration: 1.0,
            channels: vec![AnimationChannel {
                joint_name: "Root".into(),
                joint_index: Some(0),
                property: ChannelProperty::Translation,
                interpolation: Interpolation::Linear,
                keyframes: vec![
                    Keyframe {
                        time: 0.0,
                        tangents: None,
                        value: KeyframeValue::Vec3([0.0, 0.0, 0.0]),
                    },
                    Keyframe {
                        time: 1.0,
                        tangents: None,
                        value: KeyframeValue::Vec3([1.0, 0.0, 0.0]),
                    },
                ],
            }],
        };
        ok.validate().unwrap();

        let mut bad = ok.clone();
        bad.channels[0].keyframes[1].time = 0.0;
        assert!(matches!(bad.validate(), Err(Error::InvalidAnimation(_))));
    }
}
