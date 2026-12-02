// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssetFormat {
    Gltf,
    Glb,
    Png,
    Jpeg,
}

impl AssetFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gltf => "gltf",
            Self::Glb => "glb",
            Self::Png => "png",
            Self::Jpeg => "jpeg",
        }
    }
}

/// detects an asset format from leading magic bytes.
pub fn detect_format_from_bytes(bytes: &[u8]) -> Option<AssetFormat> {
    if bytes.len() >= 4 && &bytes[..4] == b"glTF" {
        return Some(AssetFormat::Glb);
    }
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        return Some(AssetFormat::Png);
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(AssetFormat::Jpeg);
    }
    let trimmed = bytes
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(64)
        .collect::<Vec<_>>();
    if trimmed.first() == Some(&b'{') {
        return Some(AssetFormat::Gltf);
    }
    None
}

/// detects an asset format from a file extension.
pub fn detect_format_from_path(path: &Path) -> Option<AssetFormat> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "glb" => Some(AssetFormat::Glb),
        "gltf" => Some(AssetFormat::Gltf),
        "png" => Some(AssetFormat::Png),
        "jpg" | "jpeg" => Some(AssetFormat::Jpeg),
        _ => None,
    }
}

/// detects an asset format, preferring magic bytes and falling back to file extension.
pub fn detect_format(path: Option<&Path>, bytes: &[u8]) -> Option<AssetFormat> {
    detect_format_from_bytes(bytes).or_else(|| path.and_then(detect_format_from_path))
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ImportWarning {
    pub code: &'static str,
    pub message: String,
}

impl ImportWarning {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ImportMetadata {
    pub generator: Option<String>,
    pub copyright: Option<String>,
    pub version: Option<String>,
    pub source_bytes: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_magic_bytes_and_extensions() {
        assert_eq!(
            detect_format_from_bytes(b"glTF\x02\0\0\0"),
            Some(AssetFormat::Glb)
        );
        assert_eq!(
            detect_format_from_bytes(b"\x89PNG\r\n\x1a\nrest"),
            Some(AssetFormat::Png)
        );
        assert_eq!(
            detect_format_from_bytes(b"\xFF\xD8\xFF\xE0"),
            Some(AssetFormat::Jpeg)
        );
        assert_eq!(
            detect_format_from_bytes(b"  {\"asset\":{\"version\":\"2.0\"}}"),
            Some(AssetFormat::Gltf)
        );
        assert_eq!(detect_format_from_bytes(b"unknown"), None);

        assert_eq!(
            detect_format_from_path(Path::new("model.GLB")),
            Some(AssetFormat::Glb)
        );
        assert_eq!(
            detect_format_from_path(Path::new("albedo.jpg")),
            Some(AssetFormat::Jpeg)
        );
        assert_eq!(detect_format_from_path(Path::new("notes.txt")), None);
    }
}
