use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfRectPt {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn page_css_size(crop_box: PdfRectPt, rotation: u16, zoom: f64) -> (f64, f64) {
    let scale = zoom * (96.0 / 72.0);
    let rotated = rotation == 90 || rotation == 270;
    if rotated {
        (crop_box.height * scale, crop_box.width * scale)
    } else {
        (crop_box.width * scale, crop_box.height * scale)
    }
}

pub fn pdf_pt_to_css_px(pt: PdfPoint, crop_box: PdfRectPt, rotation: u16, zoom: f64) -> (f64, f64) {
    let u = (pt.x - crop_box.x) / crop_box.width;
    let v = (pt.y - crop_box.y) / crop_box.height;
    let (nx, ny) = match rotation {
        90 => (1.0 - v, 1.0 - u),
        180 => (1.0 - u, v),
        270 => (v, u),
        _ => (u, 1.0 - v),
    };
    let (w_px, h_px) = page_css_size(crop_box, rotation, zoom);
    (nx * w_px, ny * h_px)
}

pub fn css_px_to_pdf_pt(px: (f64, f64), crop_box: PdfRectPt, rotation: u16, zoom: f64) -> PdfPoint {
    let (w_px, h_px) = page_css_size(crop_box, rotation, zoom);
    let nx = px.0 / w_px;
    let ny = px.1 / h_px;
    let (u, v) = match rotation {
        90 => (1.0 - ny, 1.0 - nx),
        180 => (1.0 - nx, ny),
        270 => (ny, nx),
        _ => (nx, 1.0 - ny),
    };
    PdfPoint {
        x: crop_box.x + u * crop_box.width,
        y: crop_box.y + v * crop_box.height,
    }
}
