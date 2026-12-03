// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::error::{Error, Result};
use image::{ImageDecoder, ImageReader, RgbaImage};
use std::{io::Cursor, path::Path};

pub const DEFAULT_MAX_TEXTURE_DIM: u32 = 4096;
pub const DEFAULT_MAX_TEXTURE_ALLOC: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PixelFormat {
    Rgba8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ColorSpace {
    #[default]
    Srgb,
    Linear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextureMeta {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub color_space: ColorSpace,
    pub has_alpha: bool,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub name: Option<String>,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub color_space: ColorSpace,
    pub pixels: Vec<u8>,
}

impl Texture {
    pub fn from_rgba_image(
        name: Option<String>,
        image: RgbaImage,
        color_space: ColorSpace,
    ) -> Self {
        let (width, height) = image.dimensions();
        Self {
            name,
            width,
            height,
            format: PixelFormat::Rgba8,
            color_space,
            pixels: image.into_raw(),
        }
    }

    pub fn to_rgba_image(&self) -> Result<RgbaImage> {
        RgbaImage::from_raw(self.width, self.height, self.pixels.clone()).ok_or_else(|| {
            Error::Image(format!(
                "pixel buffer length {} does not match {}x{} RGBA8",
                self.pixels.len(),
                self.width,
                self.height
            ))
        })
    }

    /// Moves the decoded pixels into an image without copying them.
    pub fn into_rgba_image(self) -> Result<RgbaImage> {
        RgbaImage::from_raw(self.width, self.height, self.pixels)
            .ok_or_else(|| Error::Image("invalid RGBA8 pixel buffer length".into()))
    }

    pub fn has_transparency(&self) -> bool {
        self.pixels.as_chunks::<4>().0.iter().any(|px| px[3] < 250)
    }

    pub fn metadata(&self) -> TextureMeta {
        TextureMeta {
            width: self.width,
            height: self.height,
            format: self.format,
            color_space: self.color_space,
            has_alpha: self.has_transparency(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureLimits {
    pub max_width: u32,
    pub max_height: u32,
    pub max_alloc: u64,
}

impl Default for TextureLimits {
    fn default() -> Self {
        Self {
            max_width: DEFAULT_MAX_TEXTURE_DIM,
            max_height: DEFAULT_MAX_TEXTURE_DIM,
            max_alloc: DEFAULT_MAX_TEXTURE_ALLOC,
        }
    }
}

impl TextureLimits {
    fn to_image_limits(self) -> image::Limits {
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(self.max_width);
        limits.max_image_height = Some(self.max_height);
        limits.max_alloc = Some(self.max_alloc);
        limits
    }
}

/// decodes a PNG or JPEG image from disk into an RGBA8 [`Texture`].
pub fn decode_texture_path(
    path: &Path,
    color_space: ColorSpace,
    limits: TextureLimits,
) -> Result<Texture> {
    let bytes = crate::import::read_file(path, crate::ResourceLimits::default().max_file_bytes)?;
    let name = path.file_name().and_then(|n| n.to_str()).map(str::to_owned);
    decode_texture_bytes(&bytes, name, color_space, limits)
}

/// decodes a PNG or JPEG image from memory into an RGBA8 [`Texture`].
pub fn decode_texture_bytes(
    bytes: &[u8],
    name: Option<String>,
    color_space: ColorSpace,
    limits: TextureLimits,
) -> Result<Texture> {
    decode_texture_bytes_with_budget(bytes, name, color_space, limits, limits.max_alloc)
}

pub(crate) fn decode_texture_bytes_with_budget(
    bytes: &[u8],
    name: Option<String>,
    color_space: ColorSpace,
    limits: TextureLimits,
    remaining: u64,
) -> Result<Texture> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(Error::from)?;
    decode(reader, name, color_space, limits, remaining)
}

fn decode(
    mut reader: ImageReader<impl std::io::BufRead + std::io::Seek>,
    name: Option<String>,
    color_space: ColorSpace,
    limits: TextureLimits,
    remaining: u64,
) -> Result<Texture> {
    reader.limits(limits.to_image_limits());
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    let rgba_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    let needed = rgba_bytes.max(decoder.total_bytes());
    if width == 0 || height == 0 {
        return Err(Error::Image("empty texture".into()));
    }
    crate::import::check_limit(
        "decoded texture bytes",
        usize::try_from(needed).unwrap_or(usize::MAX),
        limits.max_alloc.min(remaining).min(isize::MAX as u64) as usize,
    )?;
    let mut decoder_limits = limits.to_image_limits();
    decoder_limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(decoder_limits)?;
    let img = image::DynamicImage::from_decoder(decoder)?.into_rgba8();
    Ok(Texture::from_rgba_image(name, img, color_space))
}

/// resizes an RGBA8 image into a thumbnail fitting within `max_dim x max_dim`.
pub fn thumbnail_rgba(image: &RgbaImage, max_dim: u32) -> (u32, u32, Vec<u8>) {
    let max_dim = max_dim.max(1);
    let thumb = image::imageops::thumbnail(image, max_dim, max_dim);
    let (w, h) = thumb.dimensions();
    (w, h, thumb.into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_png_bytes_and_enforces_dimension_limits() {
        let img = RgbaImage::from_pixel(4, 2, image::Rgba([10, 20, 30, 200]));
        let mut buf = Vec::new();
        img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();

        let tex = decode_texture_bytes(
            &buf,
            Some("test.png".into()),
            ColorSpace::Srgb,
            TextureLimits::default(),
        )
        .unwrap();
        let meta = tex.metadata();
        assert_eq!(meta.width, 4);
        assert_eq!(meta.height, 2);
        assert_eq!(meta.color_space, ColorSpace::Srgb);
        assert!(meta.has_alpha);

        let tight = TextureLimits {
            max_width: 2,
            max_height: 2,
            max_alloc: DEFAULT_MAX_TEXTURE_ALLOC,
        };
        assert!(decode_texture_bytes(&buf, None, ColorSpace::Srgb, tight).is_err());
    }

    #[test]
    fn builds_thumbnail() {
        let img = RgbaImage::from_pixel(64, 32, image::Rgba([255, 0, 0, 255]));
        let (w, h, raw) = thumbnail_rgba(&img, 16);
        assert!(w <= 16 && h <= 16);
        assert_eq!(raw.len(), (w * h * 4) as usize);
    }
}
