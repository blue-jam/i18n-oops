use std::io::Cursor;

use crate::api_policy;

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};

pub const MAX_REQUEST_BYTES: usize = api_policy::MAX_UPLOAD_REQUEST_BYTES;
const MAX_DIMENSION: u32 = api_policy::MAX_IMAGE_DIMENSION;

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
    if !api_policy::image_dimensions_allowed(width, height) {
        return Err("image_dimensions");
    }

    let orientation = decoder.orientation().map_err(|_| "invalid_image")?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "invalid_image")?;
    image.apply_orientation(orientation);
    if api_policy::image_needs_downscale(image.width(), image.height()) {
        image = image.resize(
            api_policy::MAX_STORED_IMAGE_EDGE,
            api_policy::MAX_STORED_IMAGE_EDGE,
            FilterType::Lanczos3,
        );
    }

    // Composite transparent screenshots on white before encoding without metadata.
    let image = if image.color().has_alpha() {
        let rgba = image.into_rgba8();
        RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let [r, g, b, alpha] = rgba.get_pixel(x, y).0;
            image::Rgb([
                api_policy::composite_on_white(r, alpha),
                api_policy::composite_on_white(g, alpha),
                api_policy::composite_on_white(b, alpha),
            ])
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
