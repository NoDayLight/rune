//! Embedded ICC colour-profile handling for decoded RGBA8 and RGB8 images.
//!
//! Display P3 profiles (detected via a 5×5×5 RGB identity probe against Display P3) are preserved
//! untouched as [`ColorGamut::DisplayP3`] for the wide-gamut render pipeline; other RGB ICC
//! profiles are converted to sRGB with relative colorimetric intent (clipping out-of-gamut colours
//! and preserving alpha). Untagged images, sRGB-equivalent profiles, non-RGB profiles (grey, CMYK,
//! Lab, XYZ), oversized profiles (> 16 MiB), and corrupt or unreadable profiles are safe no-ops
//! that leave pixels unchanged.

use std::sync::{Arc, LazyLock};

use moxcms::{
    ColorProfile, DataColorSpace, Layout, ParsingOptions, RenderingIntent, Transform8BitExecutor,
    TransformOptions,
};

/// Upper bound on an embedded ICC profile accepted for parsing (16 MiB).
pub(crate) const MAX_PROFILE_BYTES: usize = 16 * 1024 * 1024;

/// Scratch chunk size for in-place RGBA8 conversion (1024 pixels = 4 KiB on the stack),
/// avoiding a full-image copy even on 8192×8192 (256 MiB) images.
const CHUNK_BYTES: usize = 1024 * 4;

/// Scratch chunk size for in-place RGB8 conversion (1024 pixels = 3 KiB on the stack).
const RGB_CHUNK_BYTES: usize = 1024 * 3;

/// 5×5×5 RGB cube (125 colours) probed once per profile to detect sRGB identity profiles
/// without transforming the image.
const PROBE_LEVELS: [u8; 5] = [0, 32, 128, 192, 255];
const PROBE_RGBA: [u8; 125 * 4] = {
    let mut buf = [0u8; 125 * 4];
    let mut i = 0;
    let mut r = 0;
    while r < 5 {
        let mut g = 0;
        while g < 5 {
            let mut b = 0;
            while b < 5 {
                buf[i] = PROBE_LEVELS[r];
                buf[i + 1] = PROBE_LEVELS[g];
                buf[i + 2] = PROBE_LEVELS[b];
                buf[i + 3] = 255;
                i += 4;
                b += 1;
            }
            g += 1;
        }
        r += 1;
    }
    buf
};
const PROBE_RGB: [u8; 125 * 3] = {
    let mut buf = [0u8; 125 * 3];
    let mut i = 0;
    let mut r = 0;
    while r < 5 {
        let mut g = 0;
        while g < 5 {
            let mut b = 0;
            while b < 5 {
                buf[i] = PROBE_LEVELS[r];
                buf[i + 1] = PROBE_LEVELS[g];
                buf[i + 2] = PROBE_LEVELS[b];
                i += 3;
                b += 1;
            }
            g += 1;
        }
        r += 1;
    }
    buf
};

static SRGB_PROFILE: LazyLock<ColorProfile> = LazyLock::new(ColorProfile::new_srgb);
static DISPLAY_P3_PROFILE: LazyLock<ColorProfile> = LazyLock::new(ColorProfile::new_display_p3);

fn is_display_p3_profile(profile: &ColorProfile) -> bool {
    let Ok(executor) = profile.create_transform_8bit(Layout::Rgba, &DISPLAY_P3_PROFILE, Layout::Rgba, srgb_options()) else {
        return false;
    };
    let mut out = [0u8; PROBE_RGBA.len()];
    executor.transform(&PROBE_RGBA, &mut out).is_ok() && out == PROBE_RGBA
}

/// Resolves an embedded ICC profile for animated/streaming RGBA8 frames:
/// - Display P3 profiles skip CPU `moxcms` conversion and return `(ColorGamut::DisplayP3, None)`.
/// - sRGB/untagged/invalid profiles return `(ColorGamut::Srgb, None)`.
/// - Other RGB ICC profiles return `(ColorGamut::Srgb, Some(transform_to_srgb))`.
pub(crate) fn resolve_transform(icc: Option<&[u8]>) -> (crate::ColorGamut, Option<Transform>) {
    let Some(icc) = icc else {
        return (crate::ColorGamut::Srgb, None);
    };
    let Some(profile) = parse_rgb_profile(icc) else {
        return (crate::ColorGamut::Srgb, None);
    };
    if is_display_p3_profile(&profile) {
        return (crate::ColorGamut::DisplayP3, None);
    }
    let Ok(executor) = profile.create_transform_8bit(Layout::Rgba, &SRGB_PROFILE, Layout::Rgba, srgb_options()) else {
        return (crate::ColorGamut::Srgb, None);
    };
    let mut out = [0u8; PROBE_RGBA.len()];
    if executor.transform(&PROBE_RGBA, &mut out).is_ok() && out != PROBE_RGBA {
        return (crate::ColorGamut::Srgb, Some(Transform(executor)));
    }
    (crate::ColorGamut::Srgb, None)
}

/// Preserves Display P3 images natively without CPU `moxcms` conversion; converts other non-sRGB
/// RGB ICC profiles to sRGB in place.
pub(crate) fn resolve_rgba(icc: Option<&[u8]>, rgba: &mut [u8]) -> crate::ColorGamut {
    let (gamut, transform) = resolve_transform(icc);
    if let Some(t) = transform {
        t.apply_rgba(rgba);
    }
    gamut
}

/// Resolves an embedded ICC profile for streaming RGB8 rows:
/// - Display P3 profiles skip CPU `moxcms` conversion and return `(ColorGamut::DisplayP3, None)`.
/// - sRGB/untagged/invalid profiles return `(ColorGamut::Srgb, None)`.
/// - Other RGB ICC profiles return `(ColorGamut::Srgb, Some(transform_to_srgb))`.
pub(crate) fn resolve_rgb_transform(icc: Option<&[u8]>) -> (crate::ColorGamut, Option<RgbTransform>) {
    let Some(icc) = icc else {
        return (crate::ColorGamut::Srgb, None);
    };
    let Some(profile) = parse_rgb_profile(icc) else {
        return (crate::ColorGamut::Srgb, None);
    };
    if is_display_p3_profile(&profile) {
        return (crate::ColorGamut::DisplayP3, None);
    }
    let Ok(executor) = profile.create_transform_8bit(Layout::Rgb, &SRGB_PROFILE, Layout::Rgb, srgb_options()) else {
        return (crate::ColorGamut::Srgb, None);
    };
    let mut out = [0u8; PROBE_RGB.len()];
    if executor.transform(&PROBE_RGB, &mut out).is_ok() && out != PROBE_RGB {
        return (crate::ColorGamut::Srgb, Some(RgbTransform(executor)));
    }
    (crate::ColorGamut::Srgb, None)
}

/// Preserves Display P3 RGB8 images natively without CPU `moxcms` conversion; converts other
/// non-sRGB RGB ICC profiles to sRGB in place.
pub(crate) fn resolve_rgb(icc: Option<&[u8]>, rgb: &mut [u8]) -> crate::ColorGamut {
    let (gamut, transform) = resolve_rgb_transform(icc);
    if let Some(t) = transform {
        t.apply_rgb(rgb);
    }
    gamut
}

fn parse_rgb_profile(icc: &[u8]) -> Option<ColorProfile> {
    if icc.is_empty() || icc.len() > MAX_PROFILE_BYTES {
        return None;
    }
    let parse_opts = ParsingOptions {
        max_profile_size: MAX_PROFILE_BYTES + 1,
        ..ParsingOptions::default()
    };
    let profile = ColorProfile::new_from_slice_with_options(icc, parse_opts).ok()?;
    if profile.color_space != DataColorSpace::Rgb {
        return None;
    }
    Some(profile)
}

fn srgb_options() -> TransformOptions {
    TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        ..TransformOptions::default()
    }
}

/// A validated RGB-to-sRGB 8-bit RGBA transform that differs from identity.
#[derive(Clone)]
pub(crate) struct Transform(Arc<Transform8BitExecutor>);

impl Transform {
    /// Parses `icc` and builds a relative-colorimetric RGB-to-sRGB RGBA8 transform.
    ///
    /// Returns `None` when `icc` is empty, exceeds [`MAX_PROFILE_BYTES`], cannot be parsed, is
    /// not an RGB profile, or maps the 125-colour probe identically to sRGB.
    pub(crate) fn to_srgb(icc: &[u8]) -> Option<Self> {
        let profile = parse_rgb_profile(icc)?;
        let executor = profile
            .create_transform_8bit(Layout::Rgba, &SRGB_PROFILE, Layout::Rgba, srgb_options())
            .ok()?;
        let mut out = [0u8; PROBE_RGBA.len()];
        executor.transform(&PROBE_RGBA, &mut out).ok()?;
        if out == PROBE_RGBA {
            return None;
        }
        Some(Self(executor))
    }

    /// Converts straight-alpha RGBA8 pixels in place to sRGB, preserving alpha.
    pub(crate) fn apply_rgba(&self, rgba: &mut [u8]) {
        let valid_len = rgba.len() - (rgba.len() % 4);
        let mut scratch = [0u8; CHUNK_BYTES];
        for chunk in rgba[..valid_len].chunks_mut(CHUNK_BYTES) {
            let dst = &mut scratch[..chunk.len()];
            if self.0.transform(chunk, dst).is_ok() {
                chunk.copy_from_slice(dst);
            }
        }
    }
}

/// A validated RGB-to-sRGB 8-bit RGB transform that differs from identity.
pub(crate) struct RgbTransform(Arc<Transform8BitExecutor>);

impl RgbTransform {
    /// Parses `icc` and builds a relative-colorimetric RGB-to-sRGB RGB8 transform.
    ///
    /// Returns `None` when `icc` is empty, exceeds [`MAX_PROFILE_BYTES`], cannot be parsed, is
    /// not an RGB profile, or maps the 125-colour probe identically to sRGB.
    #[cfg(test)]
    pub(crate) fn to_srgb(icc: &[u8]) -> Option<Self> {
        let profile = parse_rgb_profile(icc)?;
        let executor = profile
            .create_transform_8bit(Layout::Rgb, &SRGB_PROFILE, Layout::Rgb, srgb_options())
            .ok()?;
        let mut out = [0u8; PROBE_RGB.len()];
        executor.transform(&PROBE_RGB, &mut out).ok()?;
        if out == PROBE_RGB {
            return None;
        }
        Some(Self(executor))
    }

    /// Converts opaque RGB8 pixels in place to sRGB using a 3 KiB stack chunk.
    pub(crate) fn apply_rgb(&self, rgb: &mut [u8]) {
        let valid_len = rgb.len() - (rgb.len() % 3);
        let mut scratch = [0u8; RGB_CHUNK_BYTES];
        for chunk in rgb[..valid_len].chunks_mut(RGB_CHUNK_BYTES) {
            let dst = &mut scratch[..chunk.len()];
            if self.0.transform(chunk, dst).is_ok() {
                chunk.copy_from_slice(dst);
            }
        }
    }
}

/// Converts `rgba` in place to sRGB when `icc` carries a non-identity RGB ICC profile.
pub(crate) fn convert_rgba_to_srgb(icc: Option<&[u8]>, rgba: &mut [u8]) {
    if let Some(transform) = icc.and_then(Transform::to_srgb) {
        transform.apply_rgba(rgba);
    }
}

/// Converts `rgb` in place to sRGB when `icc` carries a non-identity RGB ICC profile.
#[cfg(test)]
pub(crate) fn convert_rgb_to_srgb(icc: Option<&[u8]>, rgb: &mut [u8]) {
    if let Some(transform) = icc.and_then(RgbTransform::to_srgb) {
        transform.apply_rgb(rgb);
    }
}
