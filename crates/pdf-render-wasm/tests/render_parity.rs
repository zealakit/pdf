use pdf_core_wasm::inspect::PdfRectPt;
use pdf_render_wasm::rasterizer::{render_pdf_page, RenderOpts};

fn build_pdf(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (id, body) in objects {
        offsets.push((*id, out.len()));
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = out.len();
    let max_id = objects.iter().map(|(id, _)| *id).max().unwrap_or(0);
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max_id + 1).as_bytes());
    for i in 1..=max_id {
        if let Some((_, off)) = offsets.iter().find(|(id, _)| *id == i) {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        } else {
            out.extend_from_slice(b"0000000000 65535 f \n");
        }
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            max_id + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn renders_cropbox_intersect_mediabox_and_rotate_90_180_270() {
    let stream = b"1 0 0 rg 10 10 80 80 re f";
    let pdf = build_pdf(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /CropBox [0 0 150 250] /Rotate 90 /Contents 4 0 R >>".to_vec()),
        (4, format!("<< /Length {} >>\nstream\n{}\nendstream", stream.len(), core::str::from_utf8(stream).unwrap_or("")).into_bytes()),
    ]);

    let (png_bytes, meta) = render_pdf_page(
        &pdf,
        0,
        &RenderOpts {
            format: Some("png".to_string()),
            ..Default::default()
        },
    )
    .expect("render png");
    assert_eq!(meta.width_px, 250);
    assert_eq!(meta.height_px, 150);
    assert!(png_bytes.starts_with(b"\x89PNG"));

    let (webp_bytes, wmeta) = render_pdf_page(
        &pdf,
        0,
        &RenderOpts {
            format: Some("webp".to_string()),
            ..Default::default()
        },
    )
    .expect("render webp");
    assert_eq!(wmeta.format, "webp");
    assert!(webp_bytes.starts_with(b"RIFF"));
}

#[test]
fn rejects_canvas_area_exceeding_12m_unless_tiled_with_clip_rect_ec_pdf_08() {
    let pdf = build_pdf(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 4210 5950] >>".to_vec()),
    ]);

    let err = render_pdf_page(
        &pdf,
        0,
        &RenderOpts {
            scale: Some(4.0),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "PDF5002_CANVAS_AREA_EXCEEDED");

    let (_, tile_meta) = render_pdf_page(
        &pdf,
        0,
        &RenderOpts {
            scale: Some(1.0),
            clip_rect_pt: Some(PdfRectPt {
                x: 0.0,
                y: 0.0,
                width: 500.0,
                height: 500.0,
            }),
            ..Default::default()
        },
    )
    .expect("tile render");
    assert_eq!(tile_meta.width_px, 500);
    assert_eq!(tile_meta.height_px, 500);
}

#[test]
fn rejects_50x_4096x4096_gray_image_allocation_bombs() {
    let mut xobj_entries = String::new();
    let mut do_ops = String::new();
    let mut objs = vec![
        (1u32, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2u32, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
    ];
    for i in 0..50u32 {
        let oid = 5 + i;
        xobj_entries.push_str(&format!("/Im{i} {oid} 0 R "));
        do_ops.push_str(&format!("/Im{i} Do\n"));
        objs.push((
            oid,
            b"<< /Type /XObject /Subtype /Image /Width 4096 /Height 4096 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >>\nstream\n\x00\nendstream".to_vec(),
        ));
    }
    objs.push((
        3,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /XObject << {xobj_entries} >> >> >>"
        )
        .into_bytes(),
    ));
    objs.push((
        4,
        format!(
            "<< /Length {} >>\nstream\n{do_ops}\nendstream",
            do_ops.len()
        )
        .into_bytes(),
    ));
    let pdf = build_pdf(&objs);
    let err = render_pdf_page(&pdf, 0, &RenderOpts::default()).unwrap_err();
    assert_eq!(err.code, "PDF1007_DECOMPRESSION_BOMB");
}
