use image::{DynamicImage, imageops::FilterType};
use overglot_core::{Frame, OcrEngine, OcrError, OcrOutcome, SourceLanguage};
use pure_onnx_ocr::OcrEngineBuilder;
use tracing::debug;

use crate::models::ModelPaths;
use crate::text::{TextLine, TextOptions, assemble};

/// PP-OCRv6 small running on tract with configurable filtering and upscale.
#[derive(Clone, Copy, Debug)]
pub struct PpOcrV6Config {
    pub inference_threads: usize,
    pub confidence_threshold: f32,
    pub min_chars: usize,
    pub source_language: SourceLanguage,
    pub upscale: f32,
    /// Long-side limit for the detector input. Lower values cut OCR CPU but
    /// can lose small text.
    pub det_limit_side_len: u32,
    /// Detection probability-map threshold. `None` keeps the model config.
    pub det_threshold: Option<f32>,
    /// Detection box-score threshold. `None` keeps the model config.
    pub det_box_threshold: Option<f32>,
}

impl Default for PpOcrV6Config {
    fn default() -> Self {
        Self {
            inference_threads: 2,
            confidence_threshold: 0.5,
            min_chars: 2,
            source_language: SourceLanguage::Auto,
            upscale: 1.0,
            det_limit_side_len: 960,
            det_threshold: None,
            det_box_threshold: Some(0.7),
        }
    }
}

impl PpOcrV6Config {
    fn validate(&self) -> Result<(), OcrError> {
        if !self.confidence_threshold.is_finite()
            || !(0.0..=1.0).contains(&self.confidence_threshold)
        {
            return Err(OcrError::Config(
                "confidence threshold is outside 0..=1".into(),
            ));
        }
        if self.min_chars == 0 {
            return Err(OcrError::Config(
                "minimum characters must be positive".into(),
            ));
        }
        if !self.upscale.is_finite() || !(1.0..=4.0).contains(&self.upscale) {
            return Err(OcrError::Config("upscale must be in 1..=4".into()));
        }
        if !(480..=1280).contains(&self.det_limit_side_len) {
            return Err(OcrError::Config(
                "detector input limit must be in 480..=1280".into(),
            ));
        }
        for (name, value) in [
            ("detection threshold", self.det_threshold),
            ("detection box threshold", self.det_box_threshold),
        ] {
            if let Some(value) = value
                && (!value.is_finite() || !(0.0..=1.0).contains(&value))
            {
                return Err(OcrError::Config(format!("{name} is outside 0..=1")));
            }
        }
        Ok(())
    }
}

/// PP-OCRv6 small running on tract.
pub struct PpOcrV6Engine {
    engine: pure_onnx_ocr::OcrEngine,
    config: PpOcrV6Config,
}

impl PpOcrV6Engine {
    pub fn new(paths: &ModelPaths, config: PpOcrV6Config) -> Result<Self, OcrError> {
        config.validate()?;
        let mut builder = OcrEngineBuilder::new()
            .det_model_dir(&paths.det_dir)
            .rec_model_dir(&paths.rec_dir)
            .inference_threads(config.inference_threads.max(1))
            .det_limit_side_len(config.det_limit_side_len);
        if let Some(threshold) = config.det_threshold {
            builder = builder.det_threshold(threshold);
        }
        if let Some(threshold) = config.det_box_threshold {
            builder = builder.det_box_threshold(threshold);
        }
        let engine = builder
            .build()
            .map_err(|error| OcrError::ModelUnavailable(error.to_string()))?;
        Ok(Self { engine, config })
    }

    pub fn config(&self) -> &PpOcrV6Config {
        &self.config
    }
}

impl OcrEngine for PpOcrV6Engine {
    fn name(&self) -> &str {
        "ppocr-v6"
    }

    fn warmup(&self, width: u32, height: u32) -> Result<(), OcrError> {
        let width = ((width as f32) * self.config.upscale).round().max(1.0) as u32;
        let height = ((height as f32) * self.config.upscale).round().max(1.0) as u32;
        self.engine
            .warmup(width, height)
            .map_err(|error| OcrError::Inference(error.to_string()))
    }

    fn recognize(&self, frame: &Frame) -> Result<OcrOutcome, OcrError> {
        let image = preprocess(frame, self.config.upscale)?;
        let run = self
            .engine
            .run_with_metrics_from_image(&image)
            .map_err(|error| OcrError::Inference(error.to_string()))?;
        let lines = run
            .results
            .into_iter()
            .map(|result| {
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                let mut has_point = false;
                for point in result.bounding_box.exterior().points() {
                    has_point = true;
                    min_x = min_x.min(point.x());
                    min_y = min_y.min(point.y());
                    max_x = max_x.max(point.x());
                    max_y = max_y.max(point.y());
                }
                let (x, y, width, height) = if has_point {
                    normalize_detection_box(
                        min_x,
                        min_y,
                        (max_x - min_x).max(0.0),
                        (max_y - min_y).max(0.0),
                        self.config.upscale,
                    )
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                };
                TextLine::new(result.text, result.confidence, x, y).with_box(width, height)
            })
            .collect::<Vec<_>>();
        debug!(count = lines.len(), "ocr detections");
        for line in &lines {
            debug!(
                text = %line.text,
                confidence = line.confidence,
                x = line.x,
                y = line.y,
                width = line.width,
                height = line.height,
                "ocr line"
            );
        }
        assemble(
            lines,
            &TextOptions {
                confidence_threshold: self.config.confidence_threshold,
                min_chars: self.config.min_chars,
                source_language: self.config.source_language,
            },
        )
    }
}

fn normalize_detection_box(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    upscale: f32,
) -> (f64, f64, f64, f64) {
    let scale = f64::from(upscale);
    (x / scale, y / scale, width / scale, height / scale)
}

/// Converts an RGBA frame to grayscale and stretches its luminance range to
/// `0..=255`. Preserves dimensions, generation, and sequence so detection
/// rectangles still refer to the original frame.
pub fn enhance_contrast(frame: &Frame) -> Result<Frame, OcrError> {
    let (width, height) = (frame.width(), frame.height());
    let expected = width as usize * height as usize * 4;
    if frame.rgba().len() != expected {
        return Err(OcrError::InvalidFrame(
            "RGBA buffer does not match dimensions".into(),
        ));
    }
    let mut luma = Vec::with_capacity(width as usize * height as usize);
    let (mut min, mut max) = (u8::MAX, u8::MIN);
    for pixel in frame.rgba().chunks_exact(4) {
        // BT.601 luma with integer weights.
        let value = ((77 * u32::from(pixel[0])
            + 150 * u32::from(pixel[1])
            + 29 * u32::from(pixel[2])
            + 128)
            >> 8) as u8;
        min = min.min(value);
        max = max.max(value);
        luma.push(value);
    }
    let range = max.saturating_sub(min);
    let mut rgba = Vec::with_capacity(expected);
    for value in luma {
        let stretched = if range == 0 {
            value
        } else {
            ((u16::from(value) - u16::from(min)) * 255 / u16::from(range)) as u8
        };
        rgba.extend_from_slice(&[stretched, stretched, stretched, 255]);
    }
    Frame::new(frame.generation(), frame.seq(), width, height, rgba)
        .map_err(|error| OcrError::InvalidFrame(error.to_string()))
}

/// Converts an RGBA frame to RGB and optionally upscales it for small crops.
pub fn preprocess(frame: &Frame, upscale: f32) -> Result<DynamicImage, OcrError> {
    let (width, height) = (frame.width(), frame.height());
    if frame.rgba().len() != width as usize * height as usize * 4 {
        return Err(OcrError::InvalidFrame(
            "RGBA buffer does not match dimensions".into(),
        ));
    }
    let mut rgb = image::RgbImage::new(width, height);
    for (pixel, rgba) in rgb.pixels_mut().zip(frame.rgba().chunks_exact(4)) {
        pixel.0 = [rgba[0], rgba[1], rgba[2]];
    }
    if (upscale - 1.0).abs() < f32::EPSILON {
        return Ok(DynamicImage::ImageRgb8(rgb));
    }
    let width = ((width as f32) * upscale).round().max(1.0) as u32;
    let height = ((height as f32) * upscale).round().max(1.0) as u32;
    Ok(DynamicImage::ImageRgb8(image::imageops::resize(
        &rgb,
        width,
        height,
        FilterType::Lanczos3,
    )))
}

pub use crate::text::infer_language;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn fake_paths() -> ModelPaths {
        ModelPaths {
            det_dir: PathBuf::from("/nonexistent/det"),
            rec_dir: PathBuf::from("/nonexistent/rec"),
        }
    }

    #[test]
    fn detection_boxes_are_scaled_back_to_frame_coordinates() {
        assert_eq!(
            normalize_detection_box(10.0, 20.0, 100.0, 40.0, 2.0),
            (5.0, 10.0, 50.0, 20.0)
        );
        assert_eq!(
            normalize_detection_box(10.0, 20.0, 100.0, 40.0, 1.0),
            (10.0, 20.0, 100.0, 40.0)
        );
    }

    #[test]
    fn invalid_detection_thresholds_are_rejected() {
        for (det_threshold, det_box_threshold) in [
            (Some(-0.1), None),
            (Some(1.1), None),
            (None, Some(-0.1)),
            (None, Some(1.1)),
        ] {
            let config = PpOcrV6Config {
                det_threshold,
                det_box_threshold,
                ..PpOcrV6Config::default()
            };
            assert!(matches!(
                PpOcrV6Engine::new(&fake_paths(), config),
                Err(OcrError::Config(_))
            ));
        }
    }

    #[test]
    fn detector_input_limit_is_validated() {
        for limit in [479, 1281] {
            let config = PpOcrV6Config {
                det_limit_side_len: limit,
                ..PpOcrV6Config::default()
            };
            assert!(matches!(
                PpOcrV6Engine::new(&fake_paths(), config),
                Err(OcrError::Config(_))
            ));
        }
    }

    #[test]
    fn direct_rgb_conversion_matches_the_old_image_pipeline() {
        let mut bytes = Vec::new();
        for i in 0..3u8 {
            bytes.extend_from_slice(&[i * 10, i * 20, i * 30, 255 - i]);
        }
        let frame = Frame::new(1, 1, 3, 1, bytes.clone()).unwrap();
        let direct = preprocess(&frame, 1.0).unwrap().to_rgb8();
        let old = image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(3, 1, bytes).unwrap())
            .to_rgb8();
        assert_eq!(direct, old);
    }

    #[test]
    fn contrast_enhancement_stretches_luma_and_preserves_identity() {
        let frame = Frame::new(7, 9, 2, 1, vec![100, 100, 100, 255, 150, 150, 150, 255]).unwrap();
        let enhanced = enhance_contrast(&frame).unwrap();
        assert_eq!(enhanced.generation(), 7);
        assert_eq!(enhanced.seq(), 9);
        assert_eq!((enhanced.width(), enhanced.height()), (2, 1));
        assert_eq!(&enhanced.rgba()[..4], &[0, 0, 0, 255]);
        assert_eq!(&enhanced.rgba()[4..], &[255, 255, 255, 255]);
    }

    #[test]
    fn contrast_enhancement_keeps_a_flat_frame() {
        let frame = Frame::new(1, 1, 2, 1, [120, 120, 120, 255].repeat(2)).unwrap();
        let enhanced = enhance_contrast(&frame).unwrap();
        assert_eq!(&enhanced.rgba()[..4], &[120, 120, 120, 255]);
        assert_eq!(&enhanced.rgba()[4..], &[120, 120, 120, 255]);
    }
}
