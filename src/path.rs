// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::error::{Error, Result};
use std::path::{Component, Path, PathBuf};

/// returns true when `path` is a clean relative path with no traversal,
/// drive prefixes, backslashes, or null bytes.
pub fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':', '\0'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// resolves a relative asset path inside `root`, rejecting traversal and symlinks
/// that point outside `root` or to non-files.
pub fn asset_path(root: &Path, relative: &str) -> Result<PathBuf> {
    if !safe_relative(relative) {
        return Err(Error::InvalidPath(relative.to_owned()));
    }
    let root_canon = root.canonicalize().map_err(|e| Error::io(root, e))?;
    let joined = root.join(relative);
    let canon = joined.canonicalize().map_err(|e| Error::io(&joined, e))?;
    if !canon.starts_with(&root_canon) || !canon.is_file() {
        return Err(Error::PathOutsideRoot {
            path: relative.to_owned(),
        });
    }
    Ok(canon)
}

/// validates an external glTF URI and resolves it relative to `base_dir` while
/// keeping the canonical target inside `root`.
///
/// rejects remote schemes (`http:`, `https:`, `file:`, etc.), percent-encoded
/// traversal attempts, absolute paths, and symlinks escaping `root`.
pub fn resolve_external_uri(base_dir: &Path, root: &Path, uri: &str) -> Result<PathBuf> {
    let (path, _, _) = external_target(base_dir, root, uri)?;
    Ok(path)
}

pub(crate) fn external_target(
    base_dir: &Path,
    root: &Path,
    uri: &str,
) -> Result<(PathBuf, PathBuf, PathBuf)> {
    if !safe_relative(uri) || uri.contains(['%', '?', '#']) {
        return Err(Error::UnsupportedUri(uri.to_owned()));
    }
    let root = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    let root_canon = root.canonicalize().map_err(|e| Error::io(root, e))?;
    let path = base_dir.join(uri);
    let resolved = path.canonicalize().map_err(|e| Error::io(&path, e))?;
    if !resolved.starts_with(&root_canon) || !resolved.is_file() {
        return Err(Error::PathOutsideRoot {
            path: uri.to_owned(),
        });
    }
    // preserve the joined path so gltf uri references stay aligned with the model folder
    Ok((path, resolved, root_canon))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn safe_relative_rejects_traversal_and_schemes() {
        assert!(safe_relative("models/crate.glb"));
        assert!(safe_relative("crate.glb"));
        assert!(!safe_relative(""));
        assert!(!safe_relative("../secret.glb"));
        assert!(!safe_relative("models/../../secret.glb"));
        assert!(!safe_relative("/etc/passwd"));
        assert!(!safe_relative("C:\\windows\\system32"));
        assert!(!safe_relative("https://example.com/a.glb"));
        assert!(!safe_relative("file:///tmp/a.glb"));
        assert!(!safe_relative("a\0b.glb"));
    }

    #[test]
    fn asset_path_enforces_root_containment() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ok.bin");
        fs::write(&file, b"ok").unwrap();

        let resolved = asset_path(dir.path(), "ok.bin").unwrap();
        assert_eq!(resolved, file.canonicalize().unwrap());

        assert!(matches!(
            asset_path(dir.path(), "../ok.bin"),
            Err(Error::InvalidPath(_))
        ));
    }

    #[test]
    fn resolve_external_uri_rejects_percent_encoding() {
        let dir = tempfile::tempdir().unwrap();
        let err = resolve_external_uri(dir.path(), dir.path(), "%2e%2e/secret.bin").unwrap_err();
        assert!(matches!(err, Error::UnsupportedUri(_)));
    }
}
