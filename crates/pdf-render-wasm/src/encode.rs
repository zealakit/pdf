use image_webp::WebPEncoder;
use jpeg_encoder::{ColorType as JpegColorType, Encoder as JpegEncoder};
use pdf_common::error::PdfWasmError;
use pdf_common::limits::MAX_CANVAS_AREA_PX;

pub fn check_canvas_area(width_px: u32, height_px: u32) -> Result<(), PdfWasmError> {
    let area = u64::from(width_px) * u64::from(height_px);
    if width_px == 0 || height_px == 0 || area > MAX_CANVAS_AREA_PX {
        return Err(PdfWasmError::canvas_area_exceeded(
            u64::from(width_px),
            u64::from(height_px),
        ));
    }
    Ok(())
}

pub fn encode_rgba_output(
    rgba: &[u8],
    width_px: u32,
    height_px: u32,
    format: &str,
    quality: u8,
    page_index: usize,
) -> Result<(Vec<u8>, &'static str, &'static str), PdfWasmError> {
    match format {
        "png" => {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, width_px, height_px);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| PdfWasmError::render_failed(page_index, &e.to_string()))?;
            writer
                .write_image_data(rgba)
                .map_err(|e| PdfWasmError::render_failed(page_index, &e.to_string()))?;
            drop(writer);
            Ok((out, "png", "image/png"))
        }
        "jpeg" => {
            if width_px > 65_535 || height_px > 65_535 {
                return Err(PdfWasmError::canvas_area_exceeded(
                    u64::from(width_px),
                    u64::from(height_px),
                ));
            }
            let mut rgb = Vec::with_capacity((width_px as usize) * (height_px as usize) * 3);
            for px in rgba.as_chunks::<4>().0 {
                rgb.push(px[0]);
                rgb.push(px[1]);
                rgb.push(px[2]);
            }
            let mut out = Vec::new();
            let enc = JpegEncoder::new(&mut out, quality.clamp(1, 100));
            enc.encode(&rgb, width_px as u16, height_px as u16, JpegColorType::Rgb)
                .map_err(|e| PdfWasmError::render_failed(page_index, &e.to_string()))?;
            Ok((out, "jpeg", "image/jpeg"))
        }
        "webp" => {
            let mut out = Vec::new();
            let enc = WebPEncoder::new(&mut out);
            enc.encode(rgba, width_px, height_px, image_webp::ColorType::Rgba8)
                .map_err(|e| PdfWasmError::render_failed(page_index, &e.to_string()))?;
            Ok((out, "webp", "image/webp"))
        }
        _ => Ok((rgba.to_vec(), "raw-rgba", "application/octet-stream")),
    }
}
