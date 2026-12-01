use std::collections::BTreeMap;

use pdf_core_wasm::edits::{apply_edits_and_export, ApplyEditsOpts, PdfAnnotationInput};
use pdf_core_wasm::forms::{fill_form, FillFormOpts};
use pdf_core_wasm::generate::{generate_pdf, GeneratePdfInput, MarginsPt, PdfBlockInput};
use pdf_core_wasm::inspect::PdfRectPt;
use pdf_core_wasm::store::{remove_handle, with_handle};
use pdf_core_wasm::text::{extract_text, ExtractTextOpts};
use pdf_core_wasm::{open_document, OpenOptions};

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
fn rejects_dynamic_xfa_without_fields_ec_pdf_05() {
    let pdf = build_pdf(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /XFA 4 0 R >> >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
        (4, b"<< /Length 4 >>\nstream\n<xdp/>\nendstream".to_vec()),
    ]);
    let h = open_document(&pdf, &OpenOptions::default()).expect("open");
    let err = with_handle(h, |ctx| fill_form(ctx, &FillFormOpts::default())).unwrap_err();
    assert_eq!(err.code, "PDF2006_XFA_UNSUPPORTED");
    let _ = remove_handle(h);
}

#[test]
fn rejects_missing_form_field_and_fills_vietnamese_with_tounicode_ap() {
    let pdf = build_pdf(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>".to_vec()),
        (4, b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (fullName) /Rect [50 700 300 725] >>".to_vec()),
    ]);

    let h = open_document(&pdf, &OpenOptions::default()).expect("open");
    let mut bad = BTreeMap::new();
    bad.insert("nonExistent".to_string(), serde_json::json!("abc"));
    let err = with_handle(h, |ctx| {
        fill_form(
            ctx,
            &FillFormOpts {
                values: bad,
                ..Default::default()
            },
        )
    })
    .unwrap_err();
    assert_eq!(err.code, "PDF4001_FORM_FIELD_NOT_FOUND");

    let mut values = BTreeMap::new();
    let target_name = "Cộng hòa Xã hội Chủ nghĩa Việt Nam — Nguyễn Văn Ánh";
    values.insert("fullName".to_string(), serde_json::json!(target_name));
    let filled_flat = with_handle(h, |ctx| {
        fill_form(
            ctx,
            &FillFormOpts {
                values,
                flatten: Some(true),
                ..Default::default()
            },
        )
    })
    .expect("fillForm");

    let hf = open_document(&filled_flat, &OpenOptions::default()).expect("open filled");
    let text = with_handle(hf, |ctx| extract_text(ctx, &ExtractTextOpts::default()))
        .expect("extract");
    assert!(!text[0].text.is_empty());
    let _ = remove_handle(h);
    let _ = remove_handle(hf);
}

#[test]
fn applies_edits_writable_annots_vs_flattened_signature() {
    let pdf = build_pdf(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
    ]);
    let h = open_document(&pdf, &OpenOptions::default()).expect("open");

    let writable = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                annotations: Some(vec![PdfAnnotationInput::Highlight {
                    id: "h1".to_string(),
                    page_index: 0,
                    rects_pt: vec![PdfRectPt {
                        x: 50.0,
                        y: 700.0,
                        width: 100.0,
                        height: 14.0,
                    }],
                    color: "#FFFF00".to_string(),
                    opacity: 0.5,
                }]),
                flatten: Some(false),
                ..Default::default()
            },
        )
    })
    .expect("writable");
    assert!(String::from_utf8_lossy(&writable).contains("/Highlight"));

    let flattened = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                annotations: Some(vec![PdfAnnotationInput::Signature {
                    id: "sig1".to_string(),
                    page_index: 0,
                    rect_pt: PdfRectPt {
                        x: 100.0,
                        y: 100.0,
                        width: 120.0,
                        height: 40.0,
                    },
                    image_bytes: None,
                    strokes: None,
                    signer_name: Some("Nguyễn Văn Ánh".to_string()),
                    signed_at_iso: Some("2026-11-28T10:00:00Z".to_string()),
                }]),
                flatten: Some(true),
                ..Default::default()
            },
        )
    })
    .expect("flattened");
    assert!(!String::from_utf8_lossy(&flattened).contains("/Annots"));
    let _ = remove_handle(h);
}

#[test]
fn generates_multipage_table_report_with_repeating_header_and_page_numbers() {
    let mut rows = Vec::new();
    for i in 1..=45 {
        rows.push(vec![format!("Row {i}"), format!("Value {i}")]);
    }
    let bytes = generate_pdf(&GeneratePdfInput {
        title: Some("Báo cáo".to_string()),
        metadata: None,
        page_size: Some(serde_json::json!("A4")),
        orientation: Some("portrait".to_string()),
        margins_pt: Some(MarginsPt {
            top: 48.0,
            right: 48.0,
            bottom: 48.0,
            left: 48.0,
        }),
        header_text: Some("Zealakit Report".to_string()),
        footer_text: Some("Page {{page}} of {{totalPages}}".to_string()),
        pagination: None,
        blocks: vec![
            PdfBlockInput::Heading {
                level: 1,
                text: "Summary".to_string(),
                runs: None,
                align: None,
                keep_with_next: None,
                pagination: None,
            },
            PdfBlockInput::Table {
                headers: vec!["Item".to_string(), "Amount".to_string()],
                rows,
                columns: None,
                rich_rows: None,
                repeat_header: Some(true),
                wide_table_strategy: None,
                pinned_column_count: None,
                pagination: None,
            },
        ],
        fonts: None,
        ..Default::default()
    })
    .expect("generate");

    let h = open_document(&bytes, &OpenOptions::default()).expect("open generated");
    let pages = with_handle(h, |ctx| extract_text(ctx, &ExtractTextOpts::default()))
        .expect("extract");
    assert!(pages.len() >= 2, "expected multi-page report, got {}", pages.len());
    assert!(pages[0].text.contains("Page 1 of"));
    assert!(pages[1].text.contains("Item"));
    let _ = remove_handle(h);
}
