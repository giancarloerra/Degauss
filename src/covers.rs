//! Cover art: decode once, scale once, keep the result.
//!
//! Scroll has to stay smooth, so no PNG is decoded while the list is
//! moving. Art is decoded on demand, immediately reduced to the size it
//! will actually be drawn at, and cached. What the cache
//! cannot hold is reported rather than silently re-decoded every frame.
//!
//! The original point-sampling path remains available for the quickest
//! first pass. Low-line screens can area-filter the smaller final image.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::error::{DegaussError, Result};

/// Decoded, scaled artwork: 8-bit RGB, tightly packed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl RgbImage {
    pub fn new(width: u32, height: u32, rgb: Vec<u8>) -> Result<Self> {
        let expected = width as usize * height as usize * 3;
        if rgb.len() != expected {
            return Err(DegaussError::unsupported(
                "image buffer",
                format!(
                    "{}x{} needs {expected} bytes, got {}",
                    width,
                    height,
                    rgb.len()
                ),
            ));
        }
        Ok(RgbImage { width, height, rgb })
    }

    #[cfg(test)]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 3) as usize;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoverStats {
    pub decoded: u64,
    pub cache_hits: u64,
    pub evictions: u64,
    pub failures: u64,
    pub decode_us_total: u64,
    pub scale_us_total: u64,
    pub worst_decode_us: u64,
    pub bytes_held: usize,
}

impl CoverStats {
    pub fn avg_decode_us(&self) -> u64 {
        self.decode_us_total.checked_div(self.decoded).unwrap_or(0)
    }
}

/// Decode artwork and reduce it so its longest edge is at most `max_edge`.
///
/// `ground` is the colour transparent pixels are composited onto, which is
/// whatever the picture is about to be drawn on.
/// The largest artwork file worth opening. Scraped screenshots and covers
/// run to a few hundred kilobytes; this is far above that and far below what
/// would exhaust the board.
const MAX_COVER_BYTES: u64 = 32 * 1024 * 1024;

/// Read a picture, decode it and shrink it to fit.
pub fn load_scaled(
    path: &Path,
    max_edge: u32,
    ground: [u8; 3],
    stats: &mut CoverStats,
) -> Result<RgbImage> {
    load_scaled_with(path, max_edge, None, ground, stats)
}

fn load_scaled_with(
    path: &Path,
    max_edge: u32,
    area_box: Option<AreaBox>,
    ground: [u8; 3],
    stats: &mut CoverStats,
) -> Result<RgbImage> {
    // Scraped artwork is tens of kilobytes. A file orders of magnitude
    // larger is a mistake or a stray download, and decoding it would take
    // memory this board does not have to spare. Refusing it costs one
    // missing picture; running out of memory costs the whole menu.
    let size = std::fs::metadata(path)
        .map_err(|e| DegaussError::io("reading cover", path, e))?
        .len();
    if size > MAX_COVER_BYTES {
        return Err(DegaussError::unsupported(
            "cover",
            format!(
                "{} is {size} bytes, past the {MAX_COVER_BYTES} limit",
                path.display()
            ),
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| DegaussError::io("reading cover", path, e))?;

    let started = Instant::now();
    let full = decode(&bytes, path, ground)?;
    let decode_us = started.elapsed().as_micros() as u64;

    let started = Instant::now();
    let scaled = match area_box {
        None => scale_to_fit(&full, max_edge),
        Some(box_size) => {
            // Keep two source samples per final pixel without retaining a
            // large decoded image in the cache. Gallery thumbnails and the
            // screensaver then get the same box filter as Details.
            let sampled = scale_to_fit(&full, max_edge.saturating_mul(2));
            scale_to_box_area_fit(&sampled, box_size.width, box_size.height, box_size.fit)
        }
    };
    let scale_us = started.elapsed().as_micros() as u64;

    stats.decoded += 1;
    stats.decode_us_total += decode_us;
    stats.scale_us_total += scale_us;
    stats.worst_decode_us = stats.worst_decode_us.max(decode_us);
    Ok(scaled)
}

/// Decode artwork into 8-bit RGB.
///
/// Scraped libraries are not all PNG: a real card holds hundreds of JPEGs
/// alongside them, and a frontend that only reads one format shows gaps
/// wherever the other one is used. The format is decided by what the file
/// actually starts with, not by its name, because a mislabelled extension
/// is common in scraped art.
pub fn decode(bytes: &[u8], origin: &Path, ground: [u8; 3]) -> Result<RgbImage> {
    decode_with_limit(bytes, origin, ground, None)
}

/// Decode an externally downloaded image while limiting each dimension.
/// Existing local artwork keeps the established decoder limits through
/// [`decode`]; the scraper uses this narrower boundary before persisting an
/// untrusted response on a memory-constrained MiSTer.
pub fn decode_bounded(
    bytes: &[u8],
    origin: &Path,
    ground: [u8; 3],
    max_dimension: usize,
) -> Result<RgbImage> {
    decode_with_limit(bytes, origin, ground, Some(max_dimension))
}

fn decode_with_limit(
    bytes: &[u8],
    origin: &Path,
    ground: [u8; 3],
    max_dimension: Option<usize>,
) -> Result<RgbImage> {
    const JPEG_MAGIC: [u8; 2] = [0xff, 0xd8];
    if bytes.starts_with(&JPEG_MAGIC) {
        // JPEG has no transparency, so there is nothing to composite.
        return decode_jpeg(bytes, origin, max_dimension);
    }
    decode_png(bytes, origin, ground, max_dimension)
}

/// Decode a JPEG into 8-bit RGB.
fn decode_jpeg(bytes: &[u8], origin: &Path, max_dimension: Option<usize>) -> Result<RgbImage> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    // Same reader trait as the PNG side: a plain slice cannot seek.
    let source = zune_jpeg::zune_core::bytestream::ZCursor::new(bytes);
    let mut options = DecoderOptions::default();
    if let Some(maximum) = max_dimension {
        options = options.set_max_width(maximum).set_max_height(maximum);
    }
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(source, options);
    let pixels = decoder
        .decode()
        .map_err(|e| DegaussError::malformed("cover JPEG", origin, e.to_string()))?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| DegaussError::malformed("cover JPEG", origin, "no dimensions"))?;

    let rgb = match decoder.output_colorspace() {
        Some(ColorSpace::RGB) => pixels,
        Some(ColorSpace::Luma) => {
            let mut out = Vec::with_capacity(pixels.len() * 3);
            for &v in &pixels {
                out.extend_from_slice(&[v, v, v]);
            }
            out
        }
        other => {
            return Err(DegaussError::unsupported(
                "cover JPEG colourspace",
                format!("{other:?} in {}", origin.display()),
            ))
        }
    };

    RgbImage::new(width as u32, height as u32, rgb)
}

/// Source-over compositing of one pixel, in 8-bit integers.
///
/// Rounded rather than truncated: a fully opaque pixel must come out exactly
/// as it went in, or artwork drawn edge to edge loses a level of every
/// channel and photographic covers pick up a visible cast.
fn over(rgb: &[u8], alpha: u8, ground: [u8; 3]) -> [u8; 3] {
    match alpha {
        255 => [rgb[0], rgb[1], rgb[2]],
        0 => ground,
        a => {
            let a = a as u32;
            let inverse = 255 - a;
            let mix = |top: u8, bottom: u8| -> u8 {
                ((top as u32 * a + bottom as u32 * inverse + 127) / 255) as u8
            };
            [
                mix(rgb[0], ground[0]),
                mix(rgb[1], ground[1]),
                mix(rgb[2], ground[2]),
            ]
        }
    }
}

/// Decode a PNG into 8-bit RGB, whatever colour type it uses, compositing
/// any transparency onto `ground`.
///
/// Dropping alpha instead is a trap that looks harmless and is not. A
/// platform logo is typically drawn as one flat colour with the entire shape
/// carried in the alpha channel: every palette entry white, the letters and
/// the background separated only by opacity. Discard alpha there and every
/// logo on the screen becomes an identical solid white rectangle.
pub fn decode_png(
    bytes: &[u8],
    origin: &Path,
    ground: [u8; 3],
    max_dimension: Option<usize>,
) -> Result<RgbImage> {
    use zune_png::zune_core::colorspace::ColorSpace;
    use zune_png::zune_core::options::DecoderOptions;

    // 8-bit output keeps 16-bit PNGs from doubling every buffer.
    let mut options = DecoderOptions::default().png_set_strip_to_8bit(true);
    if let Some(maximum) = max_dimension {
        options = options.set_max_width(maximum).set_max_height(maximum);
    }
    // ZCursor is zune's own no-std reader; a plain &[u8] does not satisfy
    // the reader trait because it cannot seek.
    let source = zune_png::zune_core::bytestream::ZCursor::new(bytes);
    let mut decoder = zune_png::PngDecoder::new_with_options(source, options);
    let pixels = decoder
        .decode()
        .map_err(|e| DegaussError::malformed("cover PNG", origin, e.to_string()))?;

    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| DegaussError::malformed("cover PNG", origin, "no dimensions"))?;
    let colorspace = decoder
        .colorspace()
        .ok_or_else(|| DegaussError::malformed("cover PNG", origin, "no colourspace"))?;

    let flat = match pixels {
        zune_png::zune_core::result::DecodingResult::U8(v) => v,
        _ => {
            return Err(DegaussError::unsupported(
                "cover PNG depth",
                format!("{} did not decode as 8-bit", origin.display()),
            ))
        }
    };

    let pixel_count = width * height;
    let rgb = match colorspace {
        ColorSpace::RGB => flat,
        ColorSpace::RGBA => {
            let mut out = Vec::with_capacity(pixel_count * 3);
            for px in flat.as_chunks::<4>().0 {
                out.extend_from_slice(&over(&px[..3], px[3], ground));
            }
            out
        }
        ColorSpace::Luma => {
            let mut out = Vec::with_capacity(pixel_count * 3);
            for &v in &flat {
                out.extend_from_slice(&[v, v, v]);
            }
            out
        }
        ColorSpace::LumaA => {
            let mut out = Vec::with_capacity(pixel_count * 3);
            for px in flat.as_chunks::<2>().0 {
                out.extend_from_slice(&over(&[px[0]; 3], px[1], ground));
            }
            out
        }
        other => {
            return Err(DegaussError::unsupported(
                "cover PNG colourspace",
                format!("{other:?} in {}", origin.display()),
            ))
        }
    };

    RgbImage::new(width as u32, height as u32, rgb)
}

/// Shrink to fit, taking one source pixel per destination pixel. Returns the
/// input untouched when it already fits, because upscaling art on a 240-line
/// display only wastes memory.
///
/// Point sampling remains the fast original path and the first stage of
/// optional area filtering. It keeps large decoded files out of the cache.
pub fn scale_to_fit(source: &RgbImage, max_edge: u32) -> RgbImage {
    let longest = source.width.max(source.height);
    if longest <= max_edge || max_edge == 0 {
        return source.clone();
    }

    let scale = max_edge as f32 / longest as f32;
    let width = ((source.width as f32 * scale).round() as u32).max(1);
    let height = ((source.height as f32 * scale).round() as u32).max(1);

    let mut out = vec![0u8; (width * height * 3) as usize];
    // MiSTer's ARMv7 has no cheap 64-bit divide. Each destination column
    // picks the same source column on every row, so divide once per column
    // rather than once per pixel. The sample coordinates are unchanged.
    let source_columns: Vec<usize> = (0..width)
        .map(|x| {
            let sx = ((u64::from(x) * u64::from(source.width) / u64::from(width)) as u32)
                .min(source.width - 1);
            sx as usize * 3
        })
        .collect();
    for y in 0..height {
        let sy = ((u64::from(y) * u64::from(source.height) / u64::from(height)) as u32)
            .min(source.height - 1);
        let source_row = sy as usize * source.width as usize * 3;
        let target_row = y as usize * width as usize * 3;
        for (x, column) in source_columns.iter().copied().enumerate() {
            let source_at = source_row + column;
            let target_at = target_row + x * 3;
            out[target_at..target_at + 3].copy_from_slice(&source.rgb[source_at..source_at + 3]);
        }
    }

    RgbImage {
        width,
        height,
        rgb: out,
    }
}

/// Area-filter an already decoded picture to the rectangle where it will be
/// drawn. The source cache keeps its existing size and point-sampling path.
pub fn scale_to_box_area(source: &RgbImage, max_width: u32, max_height: u32) -> RgbImage {
    scale_to_box_area_fit(source, max_width, max_height, AreaFit::Contain)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaFit {
    Contain,
    Cover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaBox {
    pub width: u32,
    pub height: u32,
    pub fit: AreaFit,
}

/// The width of one destination pixel over source pixels, in units of the
/// destination axis. Computing this once per column/row avoids division in
/// the inner pixel loop on MiSTer's ARM CPU.
#[derive(Clone, Copy)]
struct AreaSpan {
    first: u32,
    last: u32,
    first_weight: u32,
    last_weight: u32,
    middle_weight: u32,
}

impl AreaSpan {
    fn new(index: u32, source: u32, target: u32) -> Self {
        let start = u64::from(index) * u64::from(source);
        let end = u64::from(index + 1) * u64::from(source);
        let target = u64::from(target);
        let first = start / target;
        let last = (end - 1) / target;
        Self {
            first: first as u32,
            last: last as u32,
            first_weight: (end.min((first + 1) * target) - start) as u32,
            last_weight: (end - start.max(last * target)) as u32,
            middle_weight: target as u32,
        }
    }

    #[inline]
    fn weight(self, at: u32) -> u64 {
        if at == self.first {
            u64::from(self.first_weight)
        } else if at == self.last {
            u64::from(self.last_weight)
        } else {
            u64::from(self.middle_weight)
        }
    }
}

fn scale_to_box_area_fit(
    source: &RgbImage,
    max_width: u32,
    max_height: u32,
    fit: AreaFit,
) -> RgbImage {
    if max_width == 0
        || max_height == 0
        || (source.width <= max_width && source.height <= max_height)
    {
        return source.clone();
    }

    let x_scale = max_width as f64 / source.width as f64;
    let y_scale = max_height as f64 / source.height as f64;
    let scale = match fit {
        AreaFit::Contain => x_scale.min(y_scale),
        AreaFit::Cover => x_scale.max(y_scale),
    };
    if scale >= 1.0 {
        return source.clone();
    }
    let (width, height) = match fit {
        AreaFit::Contain => (
            ((source.width as f64 * scale).round() as u32).clamp(1, max_width),
            ((source.height as f64 * scale).round() as u32).clamp(1, max_height),
        ),
        AreaFit::Cover => (
            ((source.width as f64 * scale).ceil() as u32).max(max_width),
            ((source.height as f64 * scale).ceil() as u32).max(max_height),
        ),
    };
    scale_area_exact(source, width, height)
}

/// The same area filter, with caller-selected integer output dimensions.
/// A 32-bit accumulator covers ordinary artwork, including the rounding
/// offset. Keep the wide implementation for exceptionally large sources.
fn scale_area_exact(source: &RgbImage, width: u32, height: u32) -> RgbImage {
    let denominator = u64::from(source.width) * u64::from(source.height);
    if denominator == 0
        || denominator > u64::from(u32::MAX / 256)
        || width > source.width
        || height > source.height
    {
        return scale_area_exact_wide(source, width, height);
    }
    let denominator = denominator as u32;
    let reciprocal = (1u64 << 32) / u64::from(denominator);
    let columns: Vec<AreaSpan> = (0..width)
        .map(|x| AreaSpan::new(x, source.width, width))
        .collect();
    let mut horizontal = vec![[0u32; 3]; width as usize];
    let mut sums = vec![[0u32; 3]; width as usize];
    let mut rgb = vec![0u8; width as usize * height as usize * 3];
    let mut last_source_row = None;
    let stride = source.width as usize * 3;

    for y in 0..height {
        let row = AreaSpan::new(y, source.height, height);
        sums.fill([0; 3]);
        for sy in row.first..=row.last {
            // Adjacent destination rows can share their boundary source
            // row. Filter it horizontally just once, without rounding.
            if last_source_row != Some(sy) {
                let pixels = &source.rgb[sy as usize * stride..(sy as usize + 1) * stride];
                for (column, sum) in columns.iter().zip(horizontal.iter_mut()) {
                    let first = column.first as usize * 3;
                    let last = column.last as usize * 3;
                    let mut r = u32::from(pixels[first]) * column.first_weight;
                    let mut g = u32::from(pixels[first + 1]) * column.first_weight;
                    let mut b = u32::from(pixels[first + 2]) * column.first_weight;
                    if first != last {
                        r += u32::from(pixels[last]) * column.last_weight;
                        g += u32::from(pixels[last + 1]) * column.last_weight;
                        b += u32::from(pixels[last + 2]) * column.last_weight;
                        let interior = &pixels[first + 3..last];
                        let mut middle = [0u32; 3];
                        for pixel in interior.as_chunks::<3>().0 {
                            middle[0] += u32::from(pixel[0]);
                            middle[1] += u32::from(pixel[1]);
                            middle[2] += u32::from(pixel[2]);
                        }
                        r += middle[0] * column.middle_weight;
                        g += middle[1] * column.middle_weight;
                        b += middle[2] * column.middle_weight;
                    }
                    *sum = [r, g, b];
                }
                last_source_row = Some(sy);
            }
            let weight = row.weight(sy) as u32;
            for (sum, filtered) in sums.iter_mut().zip(horizontal.iter()) {
                sum[0] += filtered[0] * weight;
                sum[1] += filtered[1] * weight;
                sum[2] += filtered[2] * weight;
            }
        }
        let start = y as usize * width as usize * 3;
        let dest = &mut rgb[start..start + width as usize * 3];
        for (pixel, sum) in dest.as_chunks_mut::<3>().0.iter_mut().zip(&sums) {
            for channel in 0..3 {
                let rounded = sum[channel] + denominator / 2;
                // ARMv7 has no cheap integer divide. The reciprocal is
                // rounded down, so the estimate can be at most one low.
                let q = ((u64::from(rounded) * reciprocal) >> 32) as u32;
                pixel[channel] = (q + u32::from(rounded - q * denominator >= denominator)) as u8;
            }
        }
    }
    RgbImage { width, height, rgb }
}

fn scale_area_exact_wide(source: &RgbImage, width: u32, height: u32) -> RgbImage {
    let mut out = vec![0u8; (width * height * 3) as usize];
    let denominator = u64::from(source.width) * u64::from(source.height);
    let columns: Vec<AreaSpan> = (0..width)
        .map(|x| AreaSpan::new(x, source.width, width))
        .collect();
    let mut prefixes = vec![[0u64; 3]; source.width as usize + 1];
    let mut sums = vec![[0u64; 3]; width as usize];

    for y in 0..height {
        let row = AreaSpan::new(y, source.height, height);
        sums.fill([0; 3]);
        for sy in row.first..=row.last {
            let weight_y = row.weight(sy);
            let source_row = sy as usize * source.width as usize * 3;
            for sx in 0..source.width as usize {
                let at = source_row + sx * 3;
                let previous = prefixes[sx];
                for (channel, sum) in prefixes[sx + 1].iter_mut().enumerate() {
                    *sum = previous[channel] + u64::from(source.rgb[at + channel]);
                }
            }

            for (x, column) in columns.iter().copied().enumerate() {
                let first = source_row + column.first as usize * 3;
                let last = source_row + column.last as usize * 3;
                for (channel, sum) in sums[x].iter_mut().enumerate() {
                    let mut horizontal =
                        u64::from(source.rgb[first + channel]) * u64::from(column.first_weight);
                    if column.first != column.last {
                        horizontal +=
                            u64::from(source.rgb[last + channel]) * u64::from(column.last_weight);
                        horizontal += (prefixes[column.last as usize][channel]
                            - prefixes[column.first as usize + 1][channel])
                            * u64::from(column.middle_weight);
                    }
                    *sum += horizontal * weight_y;
                }
            }
        }

        for (x, channels) in sums.iter().enumerate() {
            let index = ((y as usize * width as usize) + x) * 3;
            for (channel, sum) in channels.iter().copied().enumerate() {
                out[index + channel] = ((sum + denominator / 2) / denominator) as u8;
            }
        }
    }

    RgbImage {
        width,
        height,
        rgb: out,
    }
}

/// Fixed-capacity cover cache with least-recently-used eviction.
pub struct CoverCache {
    max_edge: u32,
    area_box: Option<AreaBox>,
    capacity: usize,
    /// What transparent artwork is composited onto: the colour it is drawn
    /// on. Changing this colour discards decoded pixels.
    ground: [u8; 3],
    images: HashMap<PathBuf, RgbImage>,
    /// One final CRT-sized preview per decoded image. The source cache's
    /// eviction order bounds these previews as well.
    previews: HashMap<PathBuf, ((u32, u32), RgbImage)>,
    /// Most recently used last.
    order: Vec<PathBuf>,
    /// Paths that failed to load, so a broken file is attempted once and
    /// then reported, never retried every frame.
    failed: HashMap<PathBuf, String>,
    pub stats: CoverStats,
}

/// The decode parameters that must still match when background work returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverSpec {
    max_edge: u32,
    area_box: Option<AreaBox>,
    ground: [u8; 3],
}

pub enum PreparedCover {
    Image {
        image: RgbImage,
        preview: Option<((u32, u32), RgbImage)>,
        stats: CoverStats,
    },
    Failed(String),
}

/// A cache lookup that may defer first-time decoding to a later frame.
///
/// Gallery asks for many images at once. Distinguishing a cached result from
/// a new decode keeps its frame budget exact without making callers inspect
/// the cache's internal maps.
pub enum BudgetedCover<'a> {
    Image(&'a RgbImage),
    Unavailable,
    Deferred,
}

impl CoverCache {
    pub fn spec(&self) -> CoverSpec {
        CoverSpec {
            max_edge: self.max_edge,
            area_box: self.area_box,
            ground: self.ground,
        }
    }

    /// Decode one future picture without touching the cache or UI thread.
    pub fn prepare(path: &Path, spec: CoverSpec, preview_box: Option<(u32, u32)>) -> PreparedCover {
        let mut stats = CoverStats::default();
        match load_scaled_with(path, spec.max_edge, spec.area_box, spec.ground, &mut stats) {
            Ok(image) => {
                let preview = preview_box.and_then(|(width, height)| {
                    (width > 0 && height > 0 && (image.width > width || image.height > height))
                        .then(|| ((width, height), scale_to_box_area(&image, width, height)))
                });
                PreparedCover::Image {
                    image,
                    preview,
                    stats,
                }
            }
            Err(error) => PreparedCover::Failed(error.to_string()),
        }
    }

    /// Accept a prepared picture only for the same cache configuration.
    /// A foreground lookup may already have loaded it while the worker ran.
    pub fn accept_prepared(&mut self, path: PathBuf, spec: CoverSpec, prepared: PreparedCover) {
        if self.spec() != spec || self.knows(&path) {
            return;
        }
        match prepared {
            PreparedCover::Image {
                image,
                preview,
                stats,
            } => {
                self.stats.decoded += stats.decoded;
                self.stats.decode_us_total += stats.decode_us_total;
                self.stats.scale_us_total += stats.scale_us_total;
                self.stats.worst_decode_us = self.stats.worst_decode_us.max(stats.worst_decode_us);
                self.insert(path.clone(), image);
                if let Some((bounds, preview)) = preview {
                    self.stats.bytes_held += preview.rgb.len();
                    self.previews.insert(path, (bounds, preview));
                }
            }
            PreparedCover::Failed(error) => {
                self.stats.failures += 1;
                self.failed.insert(path, error);
            }
        }
    }

    pub fn new(max_edge: u32, capacity: usize, ground: [u8; 3]) -> Self {
        CoverCache {
            max_edge,
            area_box: None,
            capacity: capacity.max(1),
            ground,
            images: HashMap::new(),
            previews: HashMap::new(),
            order: Vec::new(),
            failed: HashMap::new(),
            stats: CoverStats::default(),
        }
    }

    pub fn new_area(box_size: AreaBox, capacity: usize, ground: [u8; 3]) -> Self {
        let mut cache = Self::new(box_size.width.max(box_size.height), capacity, ground);
        cache.area_box = Some(box_size);
        cache
    }

    /// Art for a path, decoding it the first time. `None` means it already
    /// failed once; the reason is kept in [`CoverCache::failure`].
    pub fn get(&mut self, path: &Path) -> Option<&RgbImage> {
        if self.failed.contains_key(path) {
            return None;
        }
        if self.images.contains_key(path) {
            self.stats.cache_hits += 1;
            self.touch(path);
            return self.images.get(path);
        }

        let mut stats = self.stats;
        match load_scaled_with(path, self.max_edge, self.area_box, self.ground, &mut stats) {
            Ok(image) => {
                self.stats = stats;
                self.insert(path.to_path_buf(), image);
                self.images.get(path)
            }
            Err(e) => {
                self.stats.failures += 1;
                self.failed.insert(path.to_path_buf(), e.to_string());
                None
            }
        }
    }

    /// The area-filtered Details preview, reused when the same picture is
    /// selected again at the same framebuffer size.
    pub fn get_preview(&mut self, path: &Path, width: u32, height: u32) -> Option<&RgbImage> {
        self.get(path)?;
        let source = self.images.get(path)?;
        if width == 0 || height == 0 || (source.width <= width && source.height <= height) {
            return Some(source);
        }
        let bounds = (width, height);
        if self
            .previews
            .get(path)
            .is_some_and(|(size, _)| *size == bounds)
        {
            return self.previews.get(path).map(|(_, image)| image);
        }

        let preview = scale_to_box_area(source, width, height);
        if let Some((_, old)) = self.previews.insert(path.to_path_buf(), (bounds, preview)) {
            self.stats.bytes_held = self.stats.bytes_held.saturating_sub(old.rgb.len());
        }
        let image = &self.previews.get(path)?.1;
        self.stats.bytes_held += image.rgb.len();
        Some(image)
    }

    /// Art for a path, spending one unit only when the path has never been
    /// decoded or failed before. A zero budget leaves new work for a later
    /// frame; cached images and remembered failures never consume it.
    pub fn get_budgeted<'a>(&'a mut self, path: &Path, remaining: &mut usize) -> BudgetedCover<'a> {
        let known = self.images.contains_key(path) || self.failed.contains_key(path);
        if !known {
            if *remaining == 0 {
                return BudgetedCover::Deferred;
            }
            *remaining -= 1;
        }
        match self.get(path) {
            Some(image) => BudgetedCover::Image(image),
            None => BudgetedCover::Unavailable,
        }
    }

    /// Whether a path has already produced either an image or a remembered
    /// failure. Used to put Gallery's selected first-time decode ahead of
    /// the rest without recording a synthetic cache hit every frame.
    pub fn knows(&self, path: &Path) -> bool {
        self.images.contains_key(path) || self.failed.contains_key(path)
    }

    pub fn max_edge(&self) -> u32 {
        self.max_edge
    }

    pub fn area_box(&self) -> Option<AreaBox> {
        self.area_box
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn set_ground(&mut self, ground: [u8; 3]) {
        if self.ground != ground {
            self.ground = ground;
            self.images.clear();
            self.previews.clear();
            self.order.clear();
            self.stats.bytes_held = 0;
        }
    }

    /// Forget only artwork beneath one provider-owned directory. A Pack
    /// style update can replace bytes at unchanged paths; unrelated gamelist,
    /// logo and other Pack entries remain warm.
    pub fn invalidate_under(&mut self, root: &Path) {
        let mut removed_bytes = 0usize;
        self.images.retain(|path, image| {
            if path.starts_with(root) {
                removed_bytes = removed_bytes.saturating_add(image.rgb.len());
                false
            } else {
                true
            }
        });
        self.order.retain(|path| !path.starts_with(root));
        self.previews.retain(|path, (_, image)| {
            if path.starts_with(root) {
                removed_bytes = removed_bytes.saturating_add(image.rgb.len());
                false
            } else {
                true
            }
        });
        self.failed.retain(|path, _| !path.starts_with(root));
        self.stats.bytes_held = self.stats.bytes_held.saturating_sub(removed_bytes);
    }

    /// Every cover that could not be loaded, with the reason. Reported at
    /// the end of a run: a card with broken art should say so by name
    /// rather than just showing gaps.
    pub fn failures(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.failed
            .iter()
            .map(|(path, reason)| (path.as_path(), reason.as_str()))
    }

    /// Keep an already cached picture recent without decoding it or counting
    /// a speculative prefetch as a visible cache hit.
    pub(crate) fn touch(&mut self, path: &Path) {
        if let Some(pos) = self.order.iter().position(|p| p == path) {
            let owned = self.order.remove(pos);
            self.order.push(owned);
        }
    }

    fn insert(&mut self, path: PathBuf, image: RgbImage) {
        while self.images.len() >= self.capacity {
            if self.order.is_empty() {
                break;
            }
            let oldest = self.order.remove(0);
            if let Some(dropped) = self.images.remove(&oldest) {
                self.stats.bytes_held = self.stats.bytes_held.saturating_sub(dropped.rgb.len());
                if let Some((_, preview)) = self.previews.remove(&oldest) {
                    self.stats.bytes_held = self.stats.bytes_held.saturating_sub(preview.rgb.len());
                }
                self.stats.evictions += 1;
            }
        }
        self.stats.bytes_held += image.rgb.len();
        self.images.insert(path.clone(), image);
        self.order.push(path);
    }

    /// How many covers are currently held. Reported at the end of a run,
    /// alongside the eviction count, so the cache size can be judged.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn len(&self) -> usize {
        self.images.len()
    }
}

#[cfg(test)]
pub(crate) use tests::JPEG_16;

#[cfg(test)]
mod tests {
    use super::*;

    /// A ground colour no fixture uses, so any pixel that comes back as
    /// this one arrived through the transparent path.
    const OPAQUE: [u8; 3] = [0x6c, 0x6c, 0x6c];

    #[test]
    fn prepared_art_reuses_the_normal_cache_and_rejects_stale_or_duplicate_results() {
        let path =
            std::env::temp_dir().join(format!("degauss-prefetch-{}.png", std::process::id()));
        std::fs::write(&path, PNG_LOGO).unwrap();
        let mut cache = CoverCache::new(64, 2, OPAQUE);
        let spec = cache.spec();
        let prepared = CoverCache::prepare(&path, spec, Some((1, 1)));
        cache.accept_prepared(path.clone(), spec, prepared);
        assert!(cache.knows(&path));
        assert_eq!(cache.stats.decoded, 1);
        let pixels = cache.get_preview(&path, 1, 1).unwrap().clone();
        assert_eq!(
            cache.stats.decoded, 1,
            "a foreground hit does not decode again"
        );
        assert_eq!(pixels.width, 1);

        let duplicate = CoverCache::prepare(&path, spec, None);
        cache.accept_prepared(path.clone(), spec, duplicate);
        assert_eq!(cache.stats.decoded, 1, "late duplicate work is discarded");

        let stale = CoverCache::prepare(&path, spec, None);
        cache.set_ground([0, 0, 0]);
        cache.accept_prepared(path.clone(), spec, stale);
        assert!(
            !cache.knows(&path),
            "old palette must not enter the new cache"
        );
        std::fs::remove_file(path).unwrap();
    }

    // 2x2 indexed PNG shaped exactly like a real platform logo: every
    // palette entry is white and the shape is carried entirely by tRNS.
    // Diagonal: transparent, opaque, opaque, transparent.
    const PNG_LOGO: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x03, 0x00, 0x00, 0x00, 0x45,
        0x68, 0xfd, 0x16, 0x00, 0x00, 0x00, 0x06, 0x50, 0x4c, 0x54, 0x45, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0x55, 0x7c, 0xf5, 0x6c, 0x00, 0x00, 0x00, 0x02, 0x74, 0x52, 0x4e, 0x53, 0x00,
        0xff, 0x5b, 0x91, 0x22, 0xb5, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c,
        0x63, 0x60, 0x60, 0x04, 0x42, 0x00, 0x00, 0x0c, 0x00, 0x03, 0x2b, 0x63, 0xcb, 0x50, 0x00,
        0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn a_logo_whose_shape_is_only_in_its_transparency_is_not_a_white_square() {
        // This is what every platform logo on the card looks like: one flat
        // colour, all of it white, with the artwork existing only as alpha.
        // Discarding alpha turns the entire set into identical white
        // rectangles, which is exactly what it did.
        let image = decode(PNG_LOGO, Path::new("logo.png"), OPAQUE).expect("decodes");

        assert_eq!(
            image.pixel(0, 0),
            OPAQUE,
            "transparent corner takes the ground"
        );
        assert_eq!(
            image.pixel(1, 0),
            [0xff, 0xff, 0xff],
            "opaque corner is white"
        );
        assert_eq!(image.pixel(0, 1), [0xff, 0xff, 0xff]);
        assert_eq!(image.pixel(1, 1), OPAQUE);

        let corners = [
            image.pixel(0, 0),
            image.pixel(1, 0),
            image.pixel(0, 1),
            image.pixel(1, 1),
        ];
        assert!(
            corners.iter().any(|px| px != &[0xff, 0xff, 0xff]),
            "a logo that comes back all white is the bug this guards"
        );
    }

    #[test]
    fn group_logo_matte_changes_only_transparent_pixels_not_opaque_art() {
        let background = [97, 102, 101];
        let surface = [31, 42, 53];
        let group = decode(PNG_LOGO, Path::new("logo.png"), background).unwrap();
        let game = decode(PNG_LOGO, Path::new("logo.png"), surface).unwrap();
        assert_eq!(group.pixel(0, 0), background);
        assert_eq!(game.pixel(0, 0), surface);
        assert_eq!(group.pixel(1, 0), game.pixel(1, 0));
        assert_eq!(over(&[200, 100, 50], 255, background), [200, 100, 50]);
        assert_eq!(over(&[200, 100, 50], 0, background), background);
        assert_ne!(
            over(&[200, 100, 50], 128, background),
            over(&[200, 100, 50], 128, surface)
        );
    }

    #[test]
    fn separate_group_cache_keeps_game_matte_and_redecodes_on_theme_change() {
        let directory =
            std::env::temp_dir().join(format!("degauss-group-matte-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("logo.png");
        std::fs::write(&path, PNG_LOGO).unwrap();
        let mut games = CoverCache::new(8, 8, [20, 30, 40]);
        let mut groups = CoverCache::new(8, 8, [90, 100, 110]);
        assert_eq!(games.get(&path).unwrap().pixel(0, 0), [20, 30, 40]);
        assert_eq!(groups.get(&path).unwrap().pixel(0, 0), [90, 100, 110]);
        assert_eq!(groups.get(&path).unwrap().pixel(1, 0), [255, 255, 255]);
        assert_eq!(
            groups.stats.decoded, 1,
            "repeat rendering uses the decoded cache"
        );
        groups = CoverCache::new(8, 8, [120, 80, 60]);
        assert_eq!(groups.get(&path).unwrap().pixel(0, 0), [120, 80, 60]);
        assert_eq!(games.get(&path).unwrap().pixel(0, 0), [20, 30, 40]);
        assert_eq!(
            games.stats.decoded, 1,
            "group theme changes do not redecode game art"
        );
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn invalidating_one_provider_directory_keeps_unrelated_cached_artwork() {
        let root =
            std::env::temp_dir().join(format!("degauss-cover-invalidate-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let first = root.join("docs/NES/Artwork/First.jpg");
        let second = root.join("media/Second.jpg");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        std::fs::create_dir_all(second.parent().unwrap()).unwrap();
        std::fs::write(&first, JPEG_16).unwrap();
        std::fs::write(&second, JPEG_16).unwrap();
        let mut cache = CoverCache::new(32, 4, OPAQUE);
        assert!(cache.get(&first).is_some());
        assert!(cache.get(&second).is_some());
        let bytes_before = cache.stats.bytes_held;

        cache.invalidate_under(&root.join("docs/NES/Artwork"));

        assert!(!cache.knows(&first));
        assert!(cache.knows(&second));
        assert!(cache.stats.bytes_held < bytes_before);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn crt_preview_is_reused_and_bounded_by_the_source_cache() {
        let mut cache = CoverCache::new(4, 2, OPAQUE);
        let first = PathBuf::from("first.png");
        let second = PathBuf::from("second.png");
        let third = PathBuf::from("third.png");
        let source = RgbImage::new(4, 4, vec![100; 4 * 4 * 3]).unwrap();
        cache.insert(first.clone(), source.clone());

        let preview = cache.get_preview(&first, 2, 2).unwrap();
        assert_eq!((preview.width, preview.height), (2, 2));
        let address = preview as *const RgbImage;
        let held = cache.stats.bytes_held;
        assert_eq!(
            cache.get_preview(&first, 2, 2).unwrap() as *const RgbImage,
            address
        );
        assert_eq!(
            cache.stats.bytes_held, held,
            "repeat selection does not scale again"
        );

        assert_eq!(cache.get_preview(&first, 1, 1).unwrap().width, 1);
        assert_eq!(
            cache.previews.len(),
            1,
            "a new box replaces the old preview"
        );
        assert_eq!(cache.stats.bytes_held, source.rgb.len() + 3);
        cache.insert(second, source.clone());
        cache.insert(third, source);
        assert!(!cache.images.contains_key(&first));
        assert!(!cache.previews.contains_key(&first));
        assert_eq!(cache.stats.bytes_held, 2 * 4 * 4 * 3);
    }

    #[test]
    fn crt_preview_is_invalidated_with_source_and_matte() {
        let mut cache = CoverCache::new(4, 2, OPAQUE);
        let first = PathBuf::from("art/first.png");
        let second = PathBuf::from("other/second.png");
        let source = RgbImage::new(4, 4, vec![100; 4 * 4 * 3]).unwrap();
        cache.insert(first.clone(), source.clone());
        cache.insert(second.clone(), source);
        cache.get_preview(&first, 2, 2).unwrap();
        cache.get_preview(&second, 2, 2).unwrap();

        cache.invalidate_under(Path::new("art"));
        assert!(!cache.previews.contains_key(&first));
        assert!(cache.previews.contains_key(&second));
        assert_eq!(cache.stats.bytes_held, 4 * 4 * 3 + 2 * 2 * 3);

        cache.set_ground([1, 2, 3]);
        assert!(cache.previews.is_empty());
        assert!(cache.images.is_empty());
        assert_eq!(cache.stats.bytes_held, 0);
    }

    #[test]
    fn compositing_leaves_opaque_artwork_untouched() {
        // Rounding matters: photographic covers are opaque edge to edge, and
        // a compositing path that loses a level per channel tints all of it.
        let plain = decode(PNG_2X2, Path::new("fixture.png"), OPAQUE).expect("decodes");
        let other = decode(PNG_2X2, Path::new("fixture.png"), [0, 0, 0]).expect("decodes");
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(
                    plain.pixel(x, y),
                    other.pixel(x, y),
                    "opaque art must not depend on what is behind it"
                );
            }
        }
    }

    // 2x2 RGB PNG: red, green / blue, white.
    const PNG_2X2: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00, 0x00, 0xfd,
        0xd4, 0x9a, 0x73, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8,
        0xcf, 0xc0, 0xc0, 0x00, 0xc2, 0x0c, 0xff, 0x81, 0x00, 0x00, 0x1f, 0xee, 0x05, 0xfb, 0xf1,
        0xab, 0xba, 0x77, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    /// A 16x16 JPEG: red top-left, blue bottom-right, green elsewhere.
    /// Big enough that chroma subsampling does not average the colour
    /// away, which a 2x2 fixture does.
    pub(crate) const JPEG_16: &[u8] = &[
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00, 0xff, 0xe1, 0x00, 0x4c, 0x45, 0x78, 0x69, 0x66, 0x00, 0x00,
        0x4d, 0x4d, 0x00, 0x2a, 0x00, 0x00, 0x00, 0x08, 0x00, 0x01, 0x87, 0x69, 0x00, 0x04, 0x00,
        0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x1a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xa0, 0x01,
        0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xa0, 0x02, 0x00, 0x04, 0x00,
        0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x10, 0xa0, 0x03, 0x00, 0x04, 0x00, 0x00, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0xff, 0xed, 0x00, 0x38, 0x50, 0x68, 0x6f,
        0x74, 0x6f, 0x73, 0x68, 0x6f, 0x70, 0x20, 0x33, 0x2e, 0x30, 0x00, 0x38, 0x42, 0x49, 0x4d,
        0x04, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x38, 0x42, 0x49, 0x4d, 0x04, 0x25, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x10, 0xd4, 0x1d, 0x8c, 0xd9, 0x8f, 0x00, 0xb2, 0x04, 0xe9, 0x80,
        0x09, 0x98, 0xec, 0xf8, 0x42, 0x7e, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x10, 0x00, 0x10,
        0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xc4, 0x00, 0x1f, 0x00,
        0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0xff, 0xc4,
        0x00, 0xb5, 0x10, 0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05, 0x05, 0x04, 0x04,
        0x00, 0x00, 0x01, 0x7d, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41,
        0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42,
        0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17,
        0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
        0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
        0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77,
        0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95,
        0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2,
        0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8,
        0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4,
        0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9,
        0xfa, 0xff, 0xc4, 0x00, 0x1f, 0x01, 0x00, 0x03, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
        0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
        0x08, 0x09, 0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5, 0x11, 0x00, 0x02, 0x01, 0x02, 0x04, 0x04,
        0x03, 0x04, 0x07, 0x05, 0x04, 0x04, 0x00, 0x01, 0x02, 0x77, 0x00, 0x01, 0x02, 0x03, 0x11,
        0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81,
        0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72,
        0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28,
        0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
        0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
        0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86,
        0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3,
        0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9,
        0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6,
        0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3,
        0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x02, 0x02, 0x02,
        0x02, 0x02, 0x02, 0x03, 0x02, 0x02, 0x03, 0x05, 0x03, 0x03, 0x03, 0x05, 0x06, 0x05, 0x05,
        0x05, 0x05, 0x06, 0x08, 0x06, 0x06, 0x06, 0x06, 0x06, 0x08, 0x0a, 0x08, 0x08, 0x08, 0x08,
        0x08, 0x08, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c,
        0x0c, 0x0e, 0x0e, 0x0e, 0x0e, 0x0e, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f,
        0x0f, 0xff, 0xdb, 0x00, 0x43, 0x01, 0x02, 0x02, 0x02, 0x04, 0x04, 0x04, 0x07, 0x04, 0x04,
        0x07, 0x10, 0x0b, 0x09, 0x0b, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
        0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
        0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
        0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0xff, 0xdd, 0x00, 0x04, 0x00,
        0x01, 0xff, 0xda, 0x00, 0x0c, 0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3f, 0x00,
        0xf8, 0xbe, 0xbd, 0x22, 0x8a, 0xfc, 0xfb, 0xaf, 0x27, 0xe8, 0xcb, 0xf4, 0x65, 0xff, 0x00,
        0x88, 0x9d, 0xf5, 0xff, 0x00, 0xf6, 0xff, 0x00, 0xaa, 0xfd, 0x57, 0xd9, 0xff, 0x00, 0xcb,
        0xbf, 0x6b, 0xcd, 0xed, 0x7d, 0xa7, 0xfd, 0x3c, 0xa7, 0xcb, 0xcb, 0xec, 0xfc, 0xef, 0x7e,
        0x96, 0xd7, 0xc3, 0xfa, 0x43, 0x7d, 0x21, 0xbf, 0xe2, 0x31, 0x7d, 0x4b, 0xfd, 0x8b, 0xea,
        0x5f, 0x52, 0xf6, 0x9f, 0xf2, 0xf3, 0xdb, 0x73, 0xfb, 0x6e, 0x4f, 0xee, 0x52, 0xe5, 0xe5,
        0xf6, 0x5f, 0xde, 0xbf, 0x37, 0x4b, 0x6b, 0xff, 0xd9,
    ];

    fn solid(width: u32, height: u32, colour: [u8; 3]) -> RgbImage {
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..width * height {
            rgb.extend_from_slice(&colour);
        }
        RgbImage::new(width, height, rgb).unwrap()
    }

    #[test]
    fn a_real_png_decodes_to_the_expected_pixels() {
        let image = decode(PNG_2X2, Path::new("fixture.png"), OPAQUE).expect("decodes");
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(image.pixel(0, 0), [255, 0, 0]);
        assert_eq!(image.pixel(1, 0), [0, 255, 0]);
        assert_eq!(image.pixel(0, 1), [0, 0, 255]);
        assert_eq!(image.pixel(1, 1), [255, 255, 255]);
    }

    #[test]
    fn a_truncated_png_is_an_error_carrying_the_file_name() {
        let err = decode(&PNG_2X2[..40], Path::new("broken.png"), OPAQUE)
            .expect_err("truncated data must not decode");
        assert!(err.to_string().contains("broken.png"), "got: {err}");
    }

    #[test]
    fn a_real_jpeg_decodes_too() {
        // A scraped library holds hundreds of JPEGs alongside its PNGs;
        // reading only one format leaves gaps wherever the other is used.
        let image = decode(JPEG_16, Path::new("fixture.jpg"), OPAQUE).expect("decodes");
        assert_eq!((image.width, image.height), (16, 16));
        // JPEG is lossy, so colours are approximate rather than exact.
        let red = image.pixel(3, 3);
        assert!(
            red[0] > 150 && red[2] < 110,
            "top left should read as red: {red:?}"
        );
        let blue = image.pixel(12, 12);
        assert!(
            blue[2] > 150 && blue[0] < 110,
            "bottom right should read as blue: {blue:?}"
        );
    }

    #[test]
    fn the_format_comes_from_the_bytes_not_the_extension() {
        // Scraped art is routinely mislabelled.
        let image = decode(JPEG_16, Path::new("actually-a-jpeg.png"), OPAQUE).expect("decodes");
        assert_eq!((image.width, image.height), (16, 16));
    }

    #[test]
    fn downscaling_keeps_every_quadrant_of_the_picture() {
        // Four quadrants of solid colour reduced to 2x2: one pixel per
        // quadrant, so no part of the picture is dropped altogether.
        let mut rgb = Vec::new();
        for y in 0..4u32 {
            for x in 0..4u32 {
                let colour = match (x / 2, y / 2) {
                    (0, 0) => [200, 0, 0],
                    (1, 0) => [0, 200, 0],
                    (0, 1) => [0, 0, 200],
                    _ => [100, 100, 100],
                };
                rgb.extend_from_slice(&colour);
            }
        }
        let source = RgbImage::new(4, 4, rgb).unwrap();
        let small = scale_to_fit(&source, 2);

        assert_eq!((small.width, small.height), (2, 2));
        assert_eq!(small.pixel(0, 0), [200, 0, 0]);
        assert_eq!(small.pixel(1, 0), [0, 200, 0]);
        assert_eq!(small.pixel(0, 1), [0, 0, 200]);
        assert_eq!(small.pixel(1, 1), [100, 100, 100]);
    }

    #[test]
    fn a_mixed_block_takes_a_pixel_rather_than_the_mean() {
        // Deliberate, and measured: averaging cost a millisecond and a
        // third per screenshot and 22 ms on the worst frame of a scroll.
        // If this ever reads 150 again, that decision was undone by
        // accident.
        let mut rgb = vec![0u8; 6];
        rgb[0] = 100;
        rgb[3] = 200;
        let source = RgbImage::new(2, 1, rgb).unwrap();
        let small = scale_to_fit(&source, 1);
        assert_eq!(small.pixel(0, 0)[0], 100, "sampled, not averaged");
    }

    #[test]
    fn art_smaller_than_the_target_is_left_alone() {
        let source = solid(8, 8, [1, 2, 3]);
        let out = scale_to_fit(&source, 64);
        assert_eq!(out, source, "upscaling would only waste memory");
    }

    #[test]
    fn area_preview_filters_the_actual_destination_footprint() {
        let source = RgbImage::new(3, 1, vec![0, 0, 0, 0, 0, 0, 255, 0, 0]).unwrap();
        let filtered = scale_to_box_area(&source, 2, 1);
        assert_eq!((filtered.width, filtered.height), (2, 1));
        assert_eq!(filtered.pixel(0, 0), [0, 0, 0]);
        assert_eq!(filtered.pixel(1, 0), [170, 0, 0]);

        let blocks = RgbImage::new(2, 2, vec![0, 0, 0, 200, 0, 0, 0, 200, 0, 200, 200, 0]).unwrap();
        assert_eq!(scale_to_box_area(&blocks, 1, 1).pixel(0, 0), [100, 100, 0]);
        assert_eq!(scale_to_box_area(&blocks, 2, 2), blocks);
    }

    #[test]
    fn area_preview_fits_both_dimensions_without_enlarging_small_art() {
        let source = solid(320, 240, [7, 8, 9]);
        let filtered = scale_to_box_area(&source, 126, 90);
        assert_eq!((filtered.width, filtered.height), (120, 90));
        assert_eq!(filtered.pixel(119, 89), [7, 8, 9]);
        assert_eq!(scale_to_box_area(&source, 400, 400), source);
    }

    #[test]
    fn precomputed_area_spans_match_the_original_pixel_footprints() {
        // A regression in edge weights makes real screenshots look striped.
        // Compare against the direct overlap calculation used before the
        // MiSTer first-pass optimisation, including uneven ratios.
        for (source_width, source_height, target_width, target_height) in [
            (3, 1, 2, 1),
            (7, 5, 4, 3),
            (13, 11, 3, 7),
            (320, 240, 126, 90),
        ] {
            let mut rgb = Vec::with_capacity((source_width * source_height * 3) as usize);
            for y in 0..source_height {
                for x in 0..source_width {
                    rgb.extend_from_slice(&[
                        (x * 17 + y * 3) as u8,
                        (x * 5 + y * 11) as u8,
                        (x * 7 + y * 13) as u8,
                    ]);
                }
            }
            let source = RgbImage::new(source_width, source_height, rgb).unwrap();
            let actual = scale_to_box_area(&source, target_width, target_height);
            let denominator = u64::from(source_width) * u64::from(source_height);
            for y in 0..actual.height {
                for x in 0..actual.width {
                    let left = u64::from(x) * u64::from(source_width);
                    let right = u64::from(x + 1) * u64::from(source_width);
                    let top = u64::from(y) * u64::from(source_height);
                    let bottom = u64::from(y + 1) * u64::from(source_height);
                    let mut sums = [0u64; 3];
                    for sy in
                        top / u64::from(actual.height)..bottom.div_ceil(u64::from(actual.height))
                    {
                        let overlap_y = bottom.min((sy + 1) * u64::from(actual.height))
                            - top.max(sy * u64::from(actual.height));
                        for sx in
                            left / u64::from(actual.width)..right.div_ceil(u64::from(actual.width))
                        {
                            let overlap_x = right.min((sx + 1) * u64::from(actual.width))
                                - left.max(sx * u64::from(actual.width));
                            let pixel = source.pixel(sx as u32, sy as u32);
                            for channel in 0..3 {
                                sums[channel] += overlap_x * overlap_y * u64::from(pixel[channel]);
                            }
                        }
                    }
                    let expected = sums.map(|sum| ((sum + denominator / 2) / denominator) as u8);
                    assert_eq!(actual.pixel(x, y), expected, "at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn screensaver_area_cover_fills_its_cell_without_changing_the_original_cache() {
        let source = solid(640, 640, [12, 34, 56]);
        let covered = scale_to_box_area_fit(&source, 320, 240, AreaFit::Cover);
        assert_eq!((covered.width, covered.height), (320, 320));
        assert_eq!(covered.pixel(319, 319), [12, 34, 56]);
        let original = scale_to_fit(&source, 320);
        assert_eq!((original.width, original.height), (320, 320));
        assert_eq!(source.width, 640);
    }

    #[test]
    fn fast_area_scaling_matches_wide_accumulators() {
        for (sw, sh, dw, dh) in [
            (1, 1, 1, 1),
            (3, 5, 2, 3),
            (17, 7, 1, 1),
            (17, 7, 16, 6),
            (19, 13, 19, 7),
            (19, 13, 7, 13),
            (257, 191, 97, 71),
            (1280, 960, 960, 720),
        ] {
            let rgb = (0..sw * sh * 3)
                .map(|i| (i * 13 + i / 7 * 19) as u8)
                .collect();
            let source = RgbImage::new(sw, sh, rgb).unwrap();
            assert_eq!(
                scale_area_exact(&source, dw, dh),
                scale_area_exact_wide(&source, dw, dh),
                "{sw}x{sh} -> {dw}x{dh}"
            );
        }
    }

    #[test]
    fn non_square_art_keeps_its_aspect_ratio() {
        let source = solid(400, 100, [9, 9, 9]);
        let out = scale_to_fit(&source, 100);
        assert_eq!((out.width, out.height), (100, 25));
    }

    #[test]
    fn precomputed_nearest_columns_keep_the_original_pixel_choices() {
        let (width, height) = (257u32, 191u32);
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for y in 0..height {
            for x in 0..width {
                rgb.extend_from_slice(&[(x * 37) as u8, (y * 17) as u8, (x + y) as u8]);
            }
        }
        let source = RgbImage::new(width, height, rgb).unwrap();
        let result = scale_to_fit(&source, 97);
        for y in 0..result.height {
            for x in 0..result.width {
                let sx = ((u64::from(x) * u64::from(width) / u64::from(result.width)) as u32)
                    .min(width - 1);
                let sy = ((u64::from(y) * u64::from(height) / u64::from(result.height)) as u32)
                    .min(height - 1);
                assert_eq!(result.pixel(x, y), source.pixel(sx, sy));
            }
        }
    }

    #[test]
    fn the_cache_evicts_least_recently_used_and_counts_it() {
        let dir = std::env::temp_dir().join(format!("degauss-covers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths: Vec<PathBuf> = (0..3)
            .map(|i| {
                let p = dir.join(format!("c{i}.png"));
                std::fs::write(&p, PNG_2X2).unwrap();
                p
            })
            .collect();

        let mut cache = CoverCache::new(64, 2, OPAQUE);
        assert!(cache.get(&paths[0]).is_some());
        assert!(cache.get(&paths[1]).is_some());
        // Touch 0 so 1 becomes the oldest.
        assert!(cache.get(&paths[0]).is_some());
        assert_eq!(cache.stats.cache_hits, 1);
        assert!(cache.get(&paths[2]).is_some());

        assert_eq!(cache.len(), 2);
        assert_eq!(cache.stats.evictions, 1);
        assert_eq!(cache.stats.decoded, 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_broken_cover_is_attempted_once_and_then_reported() {
        // Retrying a broken file on every frame would look like a scrolling
        // performance problem instead of a data problem.
        let dir = std::env::temp_dir().join(format!("degauss-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("broken.png");
        std::fs::write(&path, b"not a png").unwrap();

        let mut cache = CoverCache::new(64, 4, OPAQUE);
        assert!(cache.get(&path).is_none());
        assert!(cache.get(&path).is_none());
        assert_eq!(cache.stats.failures, 1, "one attempt, then remembered");
        let reported: Vec<_> = cache.failures().collect();
        assert_eq!(reported.len(), 1);
        assert_eq!(
            reported[0].0,
            path.as_path(),
            "the failing file must be named"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_frame_budget_is_spent_only_on_previously_unseen_files() {
        // A dense page can contain dozens of thumbnails. New files must be
        // bounded per frame, while a cached page must remain immediately
        // drawable even when no decode budget remains.
        let dir = std::env::temp_dir().join(format!("degauss-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("first.png");
        let second = dir.join("second.png");
        std::fs::write(&first, PNG_2X2).unwrap();
        std::fs::write(&second, PNG_2X2).unwrap();

        let mut cache = CoverCache::new(64, 4, OPAQUE);
        let mut budget = 1;
        assert!(matches!(
            cache.get_budgeted(&first, &mut budget),
            BudgetedCover::Image(_)
        ));
        assert_eq!(budget, 0);
        assert_eq!(cache.stats.decoded, 1);

        assert!(matches!(
            cache.get_budgeted(&second, &mut budget),
            BudgetedCover::Deferred
        ));
        assert_eq!(cache.stats.decoded, 1, "no work past the frame budget");

        assert!(matches!(
            cache.get_budgeted(&first, &mut budget),
            BudgetedCover::Image(_)
        ));
        assert_eq!(budget, 0, "a cache hit spends no decode budget");

        budget = 1;
        assert!(matches!(
            cache.get_budgeted(&second, &mut budget),
            BudgetedCover::Image(_)
        ));
        assert_eq!(cache.stats.decoded, 2);

        let missing = dir.join("missing.png");
        budget = 1;
        assert!(matches!(
            cache.get_budgeted(&missing, &mut budget),
            BudgetedCover::Unavailable
        ));
        assert_eq!(budget, 0, "the first failed attempt is still bounded work");
        assert!(cache.knows(&missing));
        assert!(matches!(
            cache.get_budgeted(&missing, &mut budget),
            BudgetedCover::Unavailable
        ));
        assert_eq!(budget, 0, "a remembered failure spends no later budget");
        std::fs::remove_dir_all(&dir).ok();
    }
}
