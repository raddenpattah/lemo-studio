//! Native (in-process) background removal for product photos.
//!
//! This replaces the IMG.LY ONNX/WASM pipeline that used to run inside
//! the webview. WebKitGTK — the webview of the desktop app on Linux —
//! does not support the SIMD instructions the current onnxruntime-web
//! build requires, so "Lepas latar" always failed in the real desktop
//! app even though it worked in Chrome. Running the same class of model
//! (ISNet general-use) natively through ONNX Runtime sidesteps the
//! webview entirely: the photo never leaves the device, and the result
//! is returned to the frontend as a base64 PNG that flows through the
//! existing staged-upload path unchanged.
//!
//! The model (~176 MB) is downloaded once from the rembg release — the
//! reference distribution of `isnet-general-use.onnx` — verified
//! against its published MD5, and cached under `models/` in the app
//! data directory. It is never bundled into the repository.
//!
//! Pre- and post-processing mirror rembg's ISNet session exactly:
//! resize to 1024x1024 with Lanczos3, scale pixels by the image-wide
//! maximum, subtract the per-channel mean (0.5, 0.5, 0.5) with unit
//! standard deviation, then min-max normalize the predicted mask back
//! to 0-255 and resize it to the original photo size.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, GrayImage, ImageFormat, RgbImage, imageops::FilterType};
use ort::environment::Environment;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::Tensor;

const MODEL_URL: &str =
    "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-general-use.onnx";
const MODEL_FILE_NAME: &str = "isnet-general-use.onnx";
/// MD5 published by rembg for `isnet-general-use.onnx`.
const MODEL_MD5: &str = "fc16ebd8b0c10d971d3513d564d01e29";
const INPUT_WIDTH: u32 = 1024;
const INPUT_HEIGHT: u32 = 1024;
const CHANNEL_MEAN: [f32; 3] = [0.5, 0.5, 0.5];

static RUNTIME: OnceLock<Mutex<Option<(Environment, Session)>>> = OnceLock::new();

fn runtime_slot() -> &'static Mutex<Option<(Environment, Session)>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

/// Where the model lives inside the app data directory.
pub fn model_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("models").join(MODEL_FILE_NAME)
}

fn model_is_intact(path: &Path) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => format!("{:x}", md5::compute(&bytes)) == MODEL_MD5,
        Err(_) => false,
    }
}

/// Returns the cached model path, downloading and verifying the model
/// first when the cache is missing or damaged.
fn ensure_model(app_data_dir: &Path) -> Result<PathBuf, String> {
    let path = model_path(app_data_dir);
    if path.is_file() && model_is_intact(&path) {
        return Ok(path);
    }
    let directory = path
        .parent()
        .ok_or_else(|| "Lokasi penyimpanan model tidak valid.".to_string())?;
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Tidak bisa menyiapkan folder model: {error}"))?;

    let response = reqwest::blocking::get(MODEL_URL)
        .and_then(|response| response.error_for_status())
        .map_err(|error| {
            format!("Gagal mengunduh model pelepas latar (butuh internet sekali saja): {error}")
        })?;
    let bytes = response
        .bytes()
        .map_err(|error| format!("Unduhan model terputus: {error}"))?;
    if format!("{:x}", md5::compute(&bytes)) != MODEL_MD5 {
        return Err(
            "Unduhan model pelepas latar rusak (checksum tidak cocok). Coba lagi.".to_string(),
        );
    }
    // Write to a scratch file first so an interrupted download can
    // never leave a truncated model in the cache.
    let partial_path = directory.join(format!("{MODEL_FILE_NAME}.partial"));
    std::fs::write(&partial_path, &bytes)
        .map_err(|error| format!("Tidak bisa menyimpan model: {error}"))?;
    std::fs::rename(&partial_path, &path)
        .map_err(|error| format!("Tidak bisa menyimpan model: {error}"))?;
    Ok(path)
}

fn load_session(environment: &Environment, model_path: &Path) -> Result<Session, String> {
    Session::builder(environment)
        .map_err(|error| format!("ONNX Runtime tidak bisa disiapkan: {error}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|error| format!("ONNX Runtime tidak bisa disiapkan: {error}"))?
        .with_intra_threads(4)
        .map_err(|error| format!("ONNX Runtime tidak bisa disiapkan: {error}"))?
        .commit_from_file(model_path)
        .map_err(|error| format!("Model pelepas latar tidak bisa dimuat: {error}"))
}

/// Builds the ISNet input tensor (NCHW, 1x3x1024x1024) from a photo,
/// following rembg's normalization: pixels are scaled by the maximum
/// value found anywhere in the resized image, then the per-channel
/// mean is subtracted (standard deviation is 1.0).
pub fn preprocess_tensor(rgb: &RgbImage) -> Vec<f32> {
    let resized = image::imageops::resize(rgb, INPUT_WIDTH, INPUT_HEIGHT, FilterType::Lanczos3);
    let max_value = resized
        .pixels()
        .flat_map(|pixel| pixel.0)
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let plane_size = (INPUT_WIDTH * INPUT_HEIGHT) as usize;
    let mut tensor = vec![0.0f32; 3 * plane_size];
    for (index, pixel) in resized.pixels().enumerate() {
        for (channel, mean) in CHANNEL_MEAN.iter().enumerate() {
            tensor[channel * plane_size + index] = pixel.0[channel] as f32 / max_value - mean;
        }
    }
    tensor
}

/// Min-max normalizes raw model output into an 8-bit mask, exactly as
/// rembg does with the ISNet prediction.
pub fn mask_from_output(data: &[f32], width: u32, height: u32) -> Result<GrayImage, String> {
    if data.len() != (width * height) as usize {
        return Err(format!(
            "Ukuran keluaran model tidak cocok ({} nilai untuk {width}x{height}).",
            data.len()
        ));
    }
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    for value in data {
        min = min.min(*value);
        max = max.max(*value);
    }
    let range = (max - min).max(f32::EPSILON);
    let mut mask = GrayImage::new(width, height);
    for (index, value) in data.iter().enumerate() {
        mask.as_mut()[index] = (((value - min) / range) * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    Ok(mask)
}

/// Applies the mask as the alpha channel of the original photo. The
/// mask is resized back to the photo's own dimensions first.
pub fn compose_cutout(rgb: &RgbImage, mask: &GrayImage) -> image::RgbaImage {
    let fitted_mask = if mask.dimensions() == rgb.dimensions() {
        mask.clone()
    } else {
        image::imageops::resize(mask, rgb.width(), rgb.height(), FilterType::Lanczos3)
    };
    let mut cutout = image::RgbaImage::new(rgb.width(), rgb.height());
    for (x, y, pixel) in rgb.enumerate_pixels() {
        let alpha = fitted_mask.get_pixel(x, y).0[0];
        cutout.put_pixel(x, y, image::Rgba([pixel.0[0], pixel.0[1], pixel.0[2], alpha]));
    }
    cutout
}

fn run_model(tensor_data: Vec<f32>, model_path: &Path) -> Result<Vec<f32>, String> {
    let mut slot = runtime_slot()
        .lock()
        .map_err(|error| format!("Sesi model tidak tersedia: {error}"))?;
    if slot.is_none() {
        let environment = ort::init()
            .build()
            .map_err(|error| format!("ONNX Runtime tidak bisa disiapkan: {error}"))?;
        let session = load_session(&environment, model_path)?;
        *slot = Some((environment, session));
    }
    let session = &mut slot
        .as_mut()
        .ok_or_else(|| "Sesi model tidak tersedia.".to_string())?
        .1;
    let input = Tensor::from_array((
        [1usize, 3, INPUT_HEIGHT as usize, INPUT_WIDTH as usize],
        tensor_data,
    ))
    .map_err(|error| format!("Foto tidak bisa disiapkan untuk model: {error}"))?;
    let outputs = session
        .run(ort::inputs![input])
        .map_err(|error| format!("Model gagal memproses foto: {error}"))?;
    let (_shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|error| format!("Keluaran model tidak bisa dibaca: {error}"))?;
    Ok(data.to_vec())
}

/// Removes the background from an encoded photo (JPEG/PNG/WebP) and
/// returns the cut-out as PNG bytes with a transparent background.
pub fn remove_background(app_data_dir: &Path, source_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let model = ensure_model(app_data_dir)?;
    let decoded = image::load_from_memory(source_bytes)
        .map_err(|error| format!("Foto sumber tidak bisa dibaca: {error}"))?;
    let rgb = decoded.to_rgb8();
    let tensor = preprocess_tensor(&rgb);
    let prediction = run_model(tensor, &model)?;
    let mask = mask_from_output(&prediction, INPUT_WIDTH, INPUT_HEIGHT)?;
    let cutout = compose_cutout(&rgb, &mask);
    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(cutout)
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|error| format!("Hasil potongan tidak bisa disimpan: {error}"))?;
    Ok(png_bytes)
}

#[cfg(test)]
mod tests {
    use super::{
        INPUT_HEIGHT, INPUT_WIDTH, compose_cutout, mask_from_output, preprocess_tensor,
        remove_background,
    };
    use image::{GrayImage, RgbImage};

    #[test]
    fn preprocess_tensor_matches_isnet_shape_and_scaling() {
        // A solid white photo: every pixel equals the image maximum, so
        // each normalized value is 1.0 - 0.5 = 0.5 in every channel.
        let image = RgbImage::from_pixel(4, 2, image::Rgb([255, 255, 255]));
        let tensor = preprocess_tensor(&image);
        assert_eq!(
            tensor.len(),
            3 * (INPUT_WIDTH * INPUT_HEIGHT) as usize
        );
        assert!(tensor.iter().all(|value| (*value - 0.5).abs() < 1e-6));
    }

    #[test]
    fn preprocess_tensor_handles_black_photo() {
        // Maximum is 0, guarded to 1: values become 0/1 - 0.5 = -0.5
        // instead of NaN.
        let image = RgbImage::from_pixel(2, 2, image::Rgb([0, 0, 0]));
        let tensor = preprocess_tensor(&image);
        assert!(tensor.iter().all(|value| (*value + 0.5).abs() < 1e-6));
    }

    #[test]
    fn mask_from_output_normalizes_min_max() {
        let mask = mask_from_output(&[-1.0, 0.0, 1.0, 3.0], 2, 2).expect("mask");
        assert_eq!(mask.as_raw(), &vec![0, 64, 128, 255]);
    }

    #[test]
    fn mask_from_output_rejects_wrong_size() {
        assert!(mask_from_output(&[0.0; 3], 2, 2).is_err());
    }

    #[test]
    fn compose_cutout_uses_mask_as_alpha() {
        let mut rgb = RgbImage::new(2, 1);
        rgb.put_pixel(0, 0, image::Rgb([200, 30, 40]));
        rgb.put_pixel(1, 0, image::Rgb([10, 220, 60]));
        let mask = GrayImage::from_raw(2, 1, vec![0, 255]).expect("mask");
        let cutout = compose_cutout(&rgb, &mask);
        assert_eq!(cutout.get_pixel(0, 0).0, [200, 30, 40, 0]);
        assert_eq!(cutout.get_pixel(1, 0).0, [10, 220, 60, 255]);
    }

    /// Full pipeline against the real ISNet model. Ignored by default:
    /// needs `LEMO_TEST_APP_DATA` (a directory whose `models/` cache
    /// may be empty — the model then downloads) and `LEMO_TEST_PHOTO`.
    /// Writes the cut-out to /tmp/lemo-cutout-e2e.png for eyeballing.
    #[test]
    #[ignore = "needs the real ISNet model and a sample photo via env vars"]
    fn end_to_end_with_real_model() {
        let app_data = std::env::var("LEMO_TEST_APP_DATA").expect("LEMO_TEST_APP_DATA");
        let photo = std::env::var("LEMO_TEST_PHOTO").expect("LEMO_TEST_PHOTO");
        let bytes = std::fs::read(&photo).expect("read sample photo");
        let png = remove_background(std::path::Path::new(&app_data), &bytes)
            .expect("remove background");
        std::fs::write("/tmp/lemo-cutout-e2e.png", &png).expect("write result");
        let decoded = image::load_from_memory(&png)
            .expect("decode result")
            .to_rgba8();
        let transparent = decoded.pixels().filter(|pixel| pixel.0[3] < 16).count();
        let opaque = decoded.pixels().filter(|pixel| pixel.0[3] > 240).count();
        assert!(
            transparent > 0 && opaque > 0,
            "cut-out should mix transparent background and opaque subject: \
             {transparent} transparent, {opaque} opaque"
        );
    }

    #[test]
    fn cutout_png_keeps_transparency() {
        let rgb = RgbImage::from_pixel(1, 1, image::Rgb([90, 80, 70]));
        let mask = GrayImage::from_raw(1, 1, vec![0]).expect("mask");
        let cutout = compose_cutout(&rgb, &mask);
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(cutout)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("encode");
        let reloaded = image::load_from_memory(&bytes).expect("decode");
        assert_eq!(reloaded.to_rgba8().get_pixel(0, 0).0, [90, 80, 70, 0]);
    }
}
