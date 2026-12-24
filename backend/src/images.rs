use std::io::Cursor;

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};

pub const MAX_FILE_BYTES: usize = 10_000_000;
pub const MAX_IMAGES: usize = 4;
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES * MAX_IMAGES + 128_000;
const MAX_PIXELS: u64 = 24_000_000;
const MAX_DIMENSION: u32 = 12_000;

pub struct StoredImage {
    pub width: i32,
    pub height: i32,
    pub jpeg: Vec<u8>,
    pub thumbnail: Vec<u8>,
}

pub fn prepare(bytes: &[u8]) -> Result<StoredImage, &'static str> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "invalid_image")?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err("invalid_image");
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);

    let mut decoder = reader.into_decoder().map_err(|_| "invalid_image")?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("image_dimensions");
    }

    let orientation = decoder.orientation().map_err(|_| "invalid_image")?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "invalid_image")?;
    image.apply_orientation(orientation);
    if image.width().max(image.height()) > 4096 {
        image = image.resize(4096, 4096, FilterType::Lanczos3);
    }

    // Composite transparent screenshots on white before encoding without metadata.
    let image = if image.color().has_alpha() {
        let rgba = image.into_rgba8();
        RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let [r, g, b, alpha] = rgba.get_pixel(x, y).0;
            let composite = |channel: u8| {
                let alpha = u32::from(alpha);
                ((u32::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
            };
            image::Rgb([composite(r), composite(g), composite(b)])
        })
    } else {
        image.into_rgb8()
    };

    let thumbnail = DynamicImage::ImageRgb8(image.clone())
        .resize(768, 768, FilterType::Lanczos3)
        .into_rgb8();
    let encode = |pixels: &RgbImage, quality| -> Result<Vec<u8>, &'static str> {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, quality)
            .encode_image(pixels)
            .map_err(|_| "invalid_image")?;
        Ok(jpeg)
    };

    Ok(StoredImage {
        width: image.width() as i32,
        height: image.height() as i32,
        jpeg: encode(&image, 88)?,
        thumbnail: encode(&thumbnail, 82)?,
    })
}
