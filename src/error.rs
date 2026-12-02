// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::{fmt, io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Io {
        path: Option<PathBuf>,
        source: io::Error,
    },
    UnsupportedFormat(String),
    InvalidPath(String),
    PathOutsideRoot {
        path: String,
    },
    UnsupportedUri(String),
    ExternalResourceDenied(String),
    Gltf(String),
    Image(String),
    InvalidMesh(String),
    InvalidSkeleton(String),
    InvalidAnimation(String),
    LimitExceeded {
        what: &'static str,
        actual: usize,
        limit: usize,
    },
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: Some(path.into()),
            source,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                path: Some(path),
                source,
            } => write!(f, "io error for {}: {source}", path.display()),
            Self::Io { path: None, source } => write!(f, "io error: {source}"),
            Self::UnsupportedFormat(msg) => write!(f, "unsupported asset format: {msg}"),
            Self::InvalidPath(path) => write!(f, "invalid relative asset path: {path}"),
            Self::PathOutsideRoot { path } => {
                write!(
                    f,
                    "asset path escapes root directory or is not a file: {path}"
                )
            }
            Self::UnsupportedUri(uri) => write!(f, "unsupported external URI: {uri}"),
            Self::ExternalResourceDenied(uri) => {
                write!(f, "external resource loading is disabled: {uri}")
            }
            Self::Gltf(msg) => write!(f, "glTF import error: {msg}"),
            Self::Image(msg) => write!(f, "image decoding error: {msg}"),
            Self::InvalidMesh(msg) => write!(f, "invalid mesh data: {msg}"),
            Self::InvalidSkeleton(msg) => write!(f, "invalid skeleton data: {msg}"),
            Self::InvalidAnimation(msg) => write!(f, "invalid animation data: {msg}"),
            Self::LimitExceeded {
                what,
                actual,
                limit,
            } => write!(f, "{what} limit exceeded: {actual} > {limit}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(source: io::Error) -> Self {
        Self::Io { path: None, source }
    }
}

impl From<gltf::Error> for Error {
    fn from(err: gltf::Error) -> Self {
        Self::Gltf(err.to_string())
    }
}

impl From<image::ImageError> for Error {
    fn from(err: image::ImageError) -> Self {
        Self::Image(err.to_string())
    }
}
