//! Images: their format and size, scaling, and base64.

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};
use tokio::sync::Semaphore;

/// The longest side of an image that is decoded.
const MAX_SIDE: u32 = 4096;
/// The most memory the pixels of a decoded image may take.
const MAX_DECODED: u64 = 64 * 1024 * 1024;
/// The quality of a JPEG image the library makes.
const JPEG_QUALITY: u8 = 85;
/// The quality of a JPEG image made because the image is too long for base64.
const EMBEDDED_QUALITY: u8 = 80;
/// The longest data URI of an image sent as base64.
pub(crate) const MAX_EMBEDDED: usize = 128 * 1024;

/// Decoding and scaling take a lot of memory: one image at a time.
static DECODING: Semaphore = Semaphore::const_new(1);

/// Why an image cannot be loaded or used.
///
/// The texts name no user information, query or header of a source, and no image data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ArtworkError {
    /// The URL is not an http or https URL.
    #[error("not an http or https URL")]
    InvalidUrl,
    /// The image could not be downloaded. The text names the URL without its secrets.
    #[error("cannot download {0}")]
    Download(String),
    /// The server answered with this HTTP status instead of the image.
    #[error("the server answered with status {0}")]
    Status(u16),
    /// Loading took longer than 10 seconds.
    #[error("loading the image took too long")]
    Timeout,
    /// Other downloads took all the time this one had: nothing was requested.
    #[error("too many downloads are running")]
    Busy,
    /// The image is over 8 MiB, has a side over 4096 pixels, or needs over 64 MiB to decode.
    #[error("the image is too large")]
    TooLarge,
    /// The data is not a JPEG, PNG, WebP or GIF image.
    #[error("the format of the image is not supported")]
    UnsupportedFormat,
    /// The image is damaged. The text says what is wrong.
    #[error("the image cannot be decoded: {0}")]
    Decode(String),
    /// The cache cannot be used. The text says why.
    #[error("artwork storage: {0}")]
    Storage(String),
    /// A [`clear`](super::ArtworkStore::clear) or the stop of the driver ended the load.
    #[error("the load was ended by a clear or the stop of the driver")]
    Cleared,
}

impl From<image::ImageError> for ArtworkError {
    fn from(error: image::ImageError) -> Self {
        match error {
            image::ImageError::Limits(_) => Self::TooLarge,
            image::ImageError::Unsupported(_) => Self::UnsupportedFormat,
            other => Self::Decode(other.to_string()),
        }
    }
}

/// The format of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImageFormat {
    /// JPEG.
    Jpeg,
    /// PNG.
    Png,
    /// WebP.
    WebP,
    /// GIF.
    Gif,
}

impl ImageFormat {
    /// The media type, such as `image/jpeg`.
    pub(crate) fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::WebP => "image/webp",
            Self::Gif => "image/gif",
        }
    }

    fn of(format: image::ImageFormat) -> Option<Self> {
        match format {
            image::ImageFormat::Jpeg => Some(Self::Jpeg),
            image::ImageFormat::Png => Some(Self::Png),
            image::ImageFormat::WebP => Some(Self::WebP),
            image::ImageFormat::Gif => Some(Self::Gif),
            _ => None,
        }
    }

    fn to_image(self) -> image::ImageFormat {
        match self {
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::Png => image::ImageFormat::Png,
            Self::WebP => image::ImageFormat::WebP,
            Self::Gif => image::ImageFormat::Gif,
        }
    }
}

/// The width and height of an image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageSize {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

impl ImageSize {
    /// A size of `width` x `height` pixels.
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    fn contains(self, other: ImageSize) -> bool {
        other.width <= self.width && other.height <= self.height
    }
}

/// The sizes a Remote shows artwork in. See
/// [`ArtworkStore::preferred_sizes`](super::ArtworkStore::preferred_sizes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct PreferredSizes {
    /// The image of a media player, and the thumbnail of a media item: 480 x 480.
    pub normal: ImageSize,
    /// The small image of a media player: 60 x 60.
    pub small: ImageSize,
    /// The medium image of a media player: 100 x 100.
    pub medium: ImageSize,
    /// The large image of a media player: 480 x 480.
    pub large: ImageSize,
}

impl PreferredSizes {
    /// The sizes of the library.
    pub(crate) const STANDARD: Self = Self {
        normal: ImageSize::new(480, 480),
        small: ImageSize::new(60, 60),
        medium: ImageSize::new(100, 100),
        large: ImageSize::new(480, 480),
    };
}

/// An image in one of the supported formats, with its size read from its header.
///
/// ```
/// use ucr_integration::artwork::{Image, ImageFormat, ImageSize};
///
/// # async fn example(bytes: Vec<u8>) -> Result<(), ucr_integration::artwork::ArtworkError> {
/// let image = Image::from_bytes(bytes)?;
/// if image.format() == ImageFormat::Png {
///     let icon = image.fit(ImageSize::new(100, 100)).await?;
///     let uri = icon.to_data_uri();
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    bytes: Bytes,
    format: ImageFormat,
    size: ImageSize,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not the bytes.
        f.debug_struct("Image")
            .field("format", &self.format)
            .field("size", &self.size)
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl Image {
    /// Reads the format and size of an image. Nothing is decoded yet.
    ///
    /// # Errors
    ///
    /// [`ArtworkError::UnsupportedFormat`] for data that is not a JPEG, PNG, WebP or GIF image,
    /// [`ArtworkError::TooLarge`] for an image with a side over 4096 pixels,
    /// [`ArtworkError::Decode`] for a damaged header.
    pub fn from_bytes(bytes: impl Into<Bytes>) -> Result<Self, ArtworkError> {
        let bytes = bytes.into();
        let format = image::guess_format(&bytes).map_err(|_| ArtworkError::UnsupportedFormat)?;
        let format = ImageFormat::of(format).ok_or(ArtworkError::UnsupportedFormat)?;
        let (width, height) = reader(&bytes, format).into_dimensions()?;
        let size = ImageSize::new(width, height);
        Ok(Self {
            bytes,
            format,
            size,
        })
    }

    /// The format.
    pub fn format(&self) -> ImageFormat {
        self.format
    }

    /// The size, in pixels.
    pub fn size(&self) -> ImageSize {
        self.size
    }

    /// The bytes of the image file.
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    /// The image within `size`, with its aspect ratio kept and the orientation of a photo
    /// applied. It is never enlarged. A JPEG or PNG image that fits is returned unchanged, and
    /// keeps its format when it is scaled; any other is converted, to PNG if it has transparent
    /// pixels and to JPEG otherwise.
    ///
    /// The work runs on a thread for blocking work, one image at a time.
    ///
    /// # Errors
    ///
    /// [`ArtworkError::TooLarge`] for an image that needs over 64 MiB to decode,
    /// [`ArtworkError::Decode`] for a damaged image.
    pub async fn fit(&self, size: ImageSize) -> Result<Self, ArtworkError> {
        let image = self.clone();
        blocking(move || image.fit_now(size)).await
    }

    /// The bytes as base64 text.
    pub fn to_base64(&self) -> String {
        STANDARD.encode(&self.bytes)
    }

    /// A data URI with the type of the format, such as `data:image/png;base64,...`.
    pub fn to_data_uri(&self) -> String {
        format!("data:{};base64,{}", self.format.mime(), self.to_base64())
    }

    /// The image as a data URI, as artwork sent as base64 is. If it is longer than 128 KiB, it
    /// is made a smaller JPEG image; `None` if that is too long as well.
    pub(crate) async fn to_embedded(&self) -> Result<Option<String>, ArtworkError> {
        if self.data_uri_len() <= MAX_EMBEDDED {
            return Ok(Some(self.to_data_uri()));
        }
        let image = self.clone();
        let jpeg = blocking(move || {
            let decoded = image.decode()?;
            encode(&decoded, ImageFormat::Jpeg, EMBEDDED_QUALITY)
        })
        .await?;
        Ok((jpeg.data_uri_len() <= MAX_EMBEDDED).then(|| jpeg.to_data_uri()))
    }

    /// The length of [`to_data_uri`](Self::to_data_uri), without making it.
    fn data_uri_len(&self) -> usize {
        let prefix = "data:".len() + self.format.mime().len() + ";base64,".len();
        prefix + self.bytes.len().div_ceil(3) * 4
    }

    fn fit_now(&self, size: ImageSize) -> Result<Self, ArtworkError> {
        let kept = matches!(self.format, ImageFormat::Jpeg | ImageFormat::Png);
        if kept && size.contains(self.size) && self.orientation()? == Orientation::NoTransforms {
            // Damaged data is found now, so that a fallback is used. Of a JPEG that was cut off,
            // the decoder shows what is there, as a Remote does.
            self.decode()?;
            return Ok(self.clone());
        }
        // Scaled before it is turned: turning copies the image, at its scaled size it is small.
        let orientation = self.orientation()?;
        let mut decoded = self.decode_pixels()?;
        let turned = matches!(
            orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        );
        let stored = if turned {
            ImageSize::new(size.height, size.width)
        } else {
            size
        };
        if !stored.contains(ImageSize::new(decoded.width(), decoded.height())) {
            decoded = scale(decoded, stored);
        }
        decoded.apply_orientation(orientation);
        let format = match self.format {
            ImageFormat::Jpeg | ImageFormat::Png => self.format,
            _ if transparent(&decoded) => ImageFormat::Png,
            _ => ImageFormat::Jpeg,
        };
        encode(&decoded, format, JPEG_QUALITY)
    }

    fn orientation(&self) -> Result<Orientation, ArtworkError> {
        Ok(reader(&self.bytes, self.format)
            .into_decoder()?
            .orientation()?)
    }

    /// Decodes the pixels, within the limits, and applies the orientation.
    fn decode(&self) -> Result<DynamicImage, ArtworkError> {
        let mut decoded = self.decode_pixels()?;
        decoded.apply_orientation(self.orientation()?);
        Ok(decoded)
    }

    /// Decodes the pixels, within the limits, as they are stored.
    fn decode_pixels(&self) -> Result<DynamicImage, ArtworkError> {
        let decoder = reader(&self.bytes, self.format).into_decoder()?;
        if decoder.total_bytes() > MAX_DECODED {
            return Err(ArtworkError::TooLarge);
        }
        Ok(DynamicImage::from_decoder(decoder)?)
    }
}

/// The image within `size`. The Lanczos filter needs a buffer of 16 bytes per pixel of the
/// width times the new height, 31 MiB for an image 4096 pixels wide. A larger image is first
/// reduced to twice the size by averaging, which needs no buffer but its result.
fn scale(image: DynamicImage, size: ImageSize) -> DynamicImage {
    let twice = ImageSize::new(size.width.saturating_mul(2), size.height.saturating_mul(2));
    let image = if twice.contains(ImageSize::new(image.width(), image.height())) {
        image
    } else {
        let reduced = image.thumbnail(twice.width, twice.height);
        // Now, not at the end of the function: the large image is not kept while it is filtered.
        drop(image);
        reduced
    };
    image.resize(size.width, size.height, FilterType::Lanczos3)
}

/// A reader of the image with the limits of the library.
fn reader(bytes: &[u8], format: ImageFormat) -> ImageReader<Cursor<&[u8]>> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format.to_image());
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED);
    reader.limits(limits);
    reader
}

/// Whether a pixel of the image is not opaque.
fn transparent(image: &DynamicImage) -> bool {
    match image.as_rgba8() {
        Some(pixels) => pixels.pixels().any(|pixel| pixel[3] < u8::MAX),
        None => image.has_alpha(),
    }
}

/// The pixels on the black background of the Remote, without transparency.
fn opaque(image: &DynamicImage) -> RgbImage {
    if !image.has_alpha() {
        return image.to_rgb8();
    }
    let pixels = image.to_rgba8();
    RgbImage::from_fn(pixels.width(), pixels.height(), |x, y| {
        let [r, g, b, alpha] = pixels.get_pixel(x, y).0;
        // At most 255.
        let blend = |value: u8| (u16::from(value) * u16::from(alpha) / 255) as u8;
        Rgb([blend(r), blend(g), blend(b)])
    })
}

/// Encodes an image as JPEG, without transparency, or as PNG.
fn encode(image: &DynamicImage, format: ImageFormat, quality: u8) -> Result<Image, ArtworkError> {
    let mut bytes = Vec::new();
    match format {
        ImageFormat::Png => DynamicImage::ImageRgba8(image.to_rgba8())
            .write_with_encoder(PngEncoder::new(&mut bytes))?,
        _ => DynamicImage::ImageRgb8(opaque(image))
            .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, quality))?,
    }
    Ok(Image {
        bytes: bytes.into(),
        format: if format == ImageFormat::Png {
            ImageFormat::Png
        } else {
            ImageFormat::Jpeg
        },
        size: ImageSize::new(image.width(), image.height()),
    })
}

/// Runs image work on a thread for blocking work, one at a time.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ArtworkError> + Send + 'static,
) -> Result<T, ArtworkError> {
    let permit = DECODING
        .acquire()
        .await
        .map_err(|_| ArtworkError::Decode("the decoder is closed".into()))?;
    // The permit ends with the work, not with this future: a load that is dropped leaves its
    // thread decoding, and the next image waits for it.
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .unwrap_or_else(|_| Err(ArtworkError::Decode("the decoder failed".into())))
}

/// Holds the decoding of images, so that a load waits in a test.
#[cfg(test)]
pub(crate) async fn hold_decoding() -> tokio::sync::SemaphorePermit<'static> {
    DECODING.acquire().await.unwrap()
}

#[cfg(test)]
pub(crate) mod tests {
    use image::codecs::gif::GifEncoder;
    use image::codecs::webp::WebPEncoder;
    use image::{ImageEncoder, Rgba, RgbaImage};

    use super::*;

    /// A JPEG image of the size, in one color.
    pub(crate) fn jpeg(width: u32, height: u32) -> Bytes {
        let pixels = RgbImage::from_pixel(width, height, Rgb([200, 30, 30]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(pixels)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
            .unwrap();
        bytes.into()
    }

    /// A JPEG image of noise, which does not compress well.
    pub(crate) fn noise(width: u32, height: u32) -> Bytes {
        let mut seed = 1_u32;
        let pixels = RgbImage::from_fn(width, height, |_, _| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let [r, g, b, _] = seed.to_le_bytes();
            Rgb([r, g, b])
        });
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(pixels)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 100))
            .unwrap();
        bytes.into()
    }

    /// A PNG image of the size, opaque.
    pub(crate) fn png(width: u32, height: u32) -> Bytes {
        let pixels = RgbaImage::from_pixel(width, height, Rgba([10, 20, 30, 255]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(pixels)
            .write_with_encoder(PngEncoder::new(&mut bytes))
            .unwrap();
        bytes.into()
    }

    fn webp(alpha: u8) -> Bytes {
        let pixels = RgbaImage::from_pixel(40, 20, Rgba([10, 20, 30, alpha]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(pixels)
            .write_with_encoder(WebPEncoder::new_lossless(&mut bytes))
            .unwrap();
        bytes.into()
    }

    fn gif() -> Bytes {
        let pixels = RgbaImage::from_pixel(30, 30, Rgba([0, 0, 255, 255]));
        let mut bytes = Vec::new();
        GifEncoder::new(&mut bytes)
            .encode(pixels.as_raw(), 30, 30, image::ExtendedColorType::Rgba8)
            .unwrap();
        bytes.into()
    }

    #[test]
    fn the_format_and_size_are_read() {
        let cases = [
            (jpeg(30, 20), ImageFormat::Jpeg, ImageSize::new(30, 20)),
            (png(5, 7), ImageFormat::Png, ImageSize::new(5, 7)),
            (webp(255), ImageFormat::WebP, ImageSize::new(40, 20)),
            (gif(), ImageFormat::Gif, ImageSize::new(30, 30)),
        ];
        for (bytes, format, size) in cases {
            let image = Image::from_bytes(bytes.clone()).unwrap();
            assert_eq!((image.format(), image.size()), (format, size));
            assert_eq!(image.bytes(), &bytes);
        }
        let html = Image::from_bytes(&b"<!DOCTYPE html><html></html>"[..]);
        assert_eq!(html, Err(ArtworkError::UnsupportedFormat));
        assert_eq!(
            Image::from_bytes(Bytes::new()),
            Err(ArtworkError::UnsupportedFormat)
        );
    }

    #[test]
    fn huge_dimensions_are_refused_before_decoding() {
        // A GIF header that claims 50000 x 50000 pixels, without pixels.
        let mut bytes = b"GIF89a".to_vec();
        bytes.extend(50_000_u16.to_le_bytes());
        bytes.extend(50_000_u16.to_le_bytes());
        bytes.extend([0, 0, 0]);
        bytes.extend(b",\0\0\0\0");
        bytes.extend(50_000_u16.to_le_bytes());
        bytes.extend(50_000_u16.to_le_bytes());
        bytes.extend([0, 2, 0, b';']);
        assert_eq!(Image::from_bytes(bytes), Err(ArtworkError::TooLarge));
    }

    #[tokio::test]
    async fn truncated_data_is_an_error() {
        let full = jpeg(64, 64);
        let image = Image::from_bytes(full.slice(..full.len() / 2));
        // The header may be complete: then decoding fails.
        match image {
            Ok(image) => {
                let fitted = image.fit(ImageSize::new(32, 32)).await;
                assert!(matches!(fitted, Err(ArtworkError::Decode(_))), "{fitted:?}");
            }
            Err(error) => assert!(matches!(error, ArtworkError::Decode(_)), "{error:?}"),
        }
        assert!(Image::from_bytes(full.slice(..10)).is_err());
    }

    #[tokio::test]
    async fn damaged_data_that_fits_is_an_error() {
        let full = png(64, 64);
        // The header is complete.
        let image = Image::from_bytes(full.slice(..full.len() - full.len() / 3)).unwrap();
        let fitted = image.fit(ImageSize::new(480, 480)).await;
        assert!(matches!(fitted, Err(ArtworkError::Decode(_))), "{fitted:?}");
    }

    #[tokio::test]
    async fn a_long_image_is_made_smaller_for_base64() {
        // White noise with a transparent half, whose hidden color is white.
        let mut seed = 1_u32;
        let pixels = RgbaImage::from_fn(300, 300, |x, _| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let gray = 200 + (seed >> 16) as u8 % 50;
            if x < 150 {
                Rgba([255, 255, 255, 0])
            } else {
                Rgba([gray, gray ^ 7, (seed >> 24) as u8, 255])
            }
        });
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(pixels)
            .write_with_encoder(PngEncoder::new(&mut bytes))
            .unwrap();
        let image = Image::from_bytes(bytes).unwrap();
        assert!(image.to_data_uri().len() > MAX_EMBEDDED);
        let uri = image.to_embedded().await.unwrap().unwrap();
        let data = uri.strip_prefix("data:image/jpeg;base64,").unwrap();
        let jpeg = Image::from_bytes(STANDARD.decode(data).unwrap()).unwrap();
        // The transparent half is black.
        let corner = jpeg.decode().unwrap().to_rgb8().get_pixel(10, 10).0;
        assert!(corner.iter().all(|value| *value < 10), "{corner:?}");
    }

    #[tokio::test]
    async fn fit_keeps_the_aspect_ratio_and_never_enlarges() {
        let image = Image::from_bytes(jpeg(3000, 2000)).unwrap();
        let fitted = image.fit(ImageSize::new(480, 480)).await.unwrap();
        assert_eq!(fitted.format(), ImageFormat::Jpeg);
        assert_eq!(fitted.size(), ImageSize::new(480, 320));
        assert_eq!(Image::from_bytes(fitted.bytes().clone()).unwrap(), fitted);

        // A JPEG or PNG that fits is kept byte for byte.
        for bytes in [png(200, 200), jpeg(200, 100)] {
            let image = Image::from_bytes(bytes.clone()).unwrap();
            let fitted = image.fit(ImageSize::new(480, 480)).await.unwrap();
            assert_eq!(fitted.bytes(), &bytes);
        }
    }

    #[test]
    fn the_length_of_a_data_uri_is_known_before_it_is_made() {
        for len in 0..8 {
            let image = Image {
                bytes: vec![7; len].into(),
                format: ImageFormat::Png,
                size: ImageSize::new(1, 1),
            };
            assert_eq!(image.data_uri_len(), image.to_data_uri().len());
        }
    }

    /// One image at a time also when the future of a load is dropped: its thread still decodes.
    #[tokio::test]
    async fn a_dropped_load_decodes_to_its_end_before_the_next() {
        let (started, wait_started) = std::sync::mpsc::channel();
        let (release, wait_release) = std::sync::mpsc::channel::<()>();
        let load = tokio::spawn(blocking(move || {
            started.send(()).unwrap();
            let _ = wait_release.recv();
            Ok(())
        }));
        tokio::task::spawn_blocking(move || wait_started.recv())
            .await
            .unwrap()
            .unwrap();
        load.abort();
        assert!(load.await.unwrap_err().is_cancelled());
        assert!(DECODING.try_acquire().is_err(), "the thread still decodes");
        release.send(()).unwrap();
        let next = tokio::time::timeout(std::time::Duration::from_secs(5), DECODING.acquire());
        assert!(next.await.is_ok());
    }

    #[tokio::test]
    async fn the_orientation_of_a_photo_is_applied() {
        // Orientation 6: rotate by 90 degrees clockwise.
        let exif = [
            b"II*\0".as_slice(),
            &8_u32.to_le_bytes(),
            &1_u16.to_le_bytes(),
            &0x0112_u16.to_le_bytes(),
            &3_u16.to_le_bytes(),
            &1_u32.to_le_bytes(),
            &6_u16.to_le_bytes(),
            &[0, 0],
            &0_u32.to_le_bytes(),
        ]
        .concat();
        let pixels = RgbImage::from_pixel(40, 20, Rgb([200, 30, 30]));
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new(&mut bytes);
        encoder.set_exif_metadata(exif).unwrap();
        encoder
            .write_image(pixels.as_raw(), 40, 20, image::ExtendedColorType::Rgb8)
            .unwrap();
        let image = Image::from_bytes(bytes).unwrap();
        assert_eq!(image.size(), ImageSize::new(40, 20));

        // It fits, but is turned.
        let fitted = image.fit(ImageSize::new(480, 480)).await.unwrap();
        assert_eq!(fitted.size(), ImageSize::new(20, 40));
    }

    #[tokio::test]
    async fn other_formats_are_converted() {
        let opaque = Image::from_bytes(webp(255)).unwrap();
        let converted = opaque.fit(ImageSize::new(480, 480)).await.unwrap();
        assert_eq!(converted.format(), ImageFormat::Jpeg);
        assert_eq!(converted.size(), ImageSize::new(40, 20));

        let transparent = Image::from_bytes(webp(0)).unwrap();
        let converted = transparent.fit(ImageSize::new(20, 20)).await.unwrap();
        assert_eq!(converted.format(), ImageFormat::Png);
        assert_eq!(converted.size(), ImageSize::new(20, 10));

        let gif = Image::from_bytes(gif()).unwrap();
        let converted = gif.fit(ImageSize::new(480, 480)).await.unwrap();
        assert_eq!(converted.format(), ImageFormat::Jpeg);
        assert_eq!(converted.size(), ImageSize::new(30, 30));
    }

    #[tokio::test]
    async fn base64_and_data_uri() {
        let image = Image::from_bytes(png(1, 1)).unwrap();
        let base64 = image.to_base64();
        assert_eq!(STANDARD.decode(&base64).unwrap(), image.bytes().as_ref());
        assert_eq!(
            image.to_data_uri(),
            format!("data:image/png;base64,{base64}")
        );

        // An image that is short enough is sent as it is.
        let embedded = image.to_embedded().await.unwrap().unwrap();
        assert_eq!(embedded, image.to_data_uri());
    }
}
