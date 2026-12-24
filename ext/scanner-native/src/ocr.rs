//! On-device text recognition with PP-OCRv6 through oar-ocr (ONNX Runtime, CPU).

use oar_ocr::core::ModelSource;
use oar_ocr::prelude::*;
use oar_ocr::predictors::DocumentOrientationPredictor;
use oar_ocr::processors::BoundingBox;
use oar_ocr::utils::load_image_from_memory;

use crate::assemble::{Bbox, Line};

/// Recognises the lines of a page image.
pub struct Recognizer {
    ocr: OAROCR,
}

impl Recognizer {
    /// Builds the pipeline from ONNX model bytes and the dictionary text, so the
    /// models can be embedded in the app. Model arguments accept paths, bytes or
    /// `Arc<[u8]>`.
    pub fn new(det: impl Into<ModelSource>, rec: impl Into<ModelSource>, dict: &str) -> Result<Self, String> {
        let ocr = OAROCRBuilder::new(det, rec, "")
            .character_dict_content(dict)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { ocr })
    }

    /// Recognises the lines of one image and reports the image's pixel size.
    pub fn recognize_sized(&self, image_bytes: &[u8]) -> Result<(Vec<Line>, u32, u32), String> {
        let image = load_image_from_memory(image_bytes).map_err(|e| e.to_string())?;
        let (width, height) = image.dimensions();
        let pages = self.ocr.predict(&[image]).map_err(|e| e.to_string())?;
        let mut lines = Vec::new();
        for region in &pages[0].text_regions {
            let Some(text) = &region.text else { continue };
            lines.push(Line {
                text: text.to_string(),
                bbox: bbox_of(&region.bounding_box),
                chars: None,
            });
        }
        Ok((lines, width, height))
    }
}

fn bbox_of(b: &BoundingBox) -> Bbox {
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for p in &b.points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Bbox { x0, y0, x1, y1 }
}

/// Detects which quarter turn a document is rotated by.
pub struct Orient {
    predictor: DocumentOrientationPredictor,
}

impl Orient {
    pub fn new(model: impl Into<ModelSource>) -> Result<Self, String> {
        let predictor = DocumentOrientationPredictor::builder()
            .build(model)
            .map_err(|e| e.to_string())?;
        Ok(Self { predictor })
    }

    /// The detected rotation in degrees (0, 90, 180 or 270): the angle the
    /// image is turned clockwise from upright.
    pub fn angle(&self, image: &image::RgbImage) -> Result<u32, String> {
        let result = self.predictor.predict(std::slice::from_ref(image)).map_err(|e| e.to_string())?;
        let top = result.orientations[0].first().ok_or("no orientation result")?;
        top.label.parse::<u32>().map_err(|e| e.to_string())
    }
}
