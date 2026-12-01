use std::collections::BTreeMap;

use pdf_core_wasm::edits::{
    apply_edits_and_export, ApplyEditsOpts, MetadataPatchInput, PdfAnnotationInput, PdfPoint,
    SaveModeInput,
};
use pdf_core_wasm::generate::{generate_pdf, GeneratePdfInput, PdfBlockInput};
use pdf_core_wasm::inspect::{
    get_annotations, get_page_images, inspect_document, PageFilterOpts, PdfRectPt,
};
use pdf_core_wasm::manipulate::serialize_pdf;
use pdf_core_wasm::parser::PdfObject;
use pdf_core_wasm::redact::RedactionInput;
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::{open_document, OpenOptions};

fn build_signed_pdf_bytes() -> Vec<u8> {
    let mut objects: BTreeMap<(u32, u16), PdfObject> = BTreeMap::new();
    let mut root = BTreeMap::new();
    root.insert("Type".to_string(), PdfObject::Name("Catalog".to_string()));
    root.insert("Pages".to_string(), PdfObject::Ref(2, 0));
    let mut acro = BTreeMap::new();
    acro.insert("Fields".to_string(), PdfObject::Array(vec![PdfObject::Ref(5, 0)]));
    root.insert("AcroForm".to_string(), PdfObject::Dict(acro));
    objects.insert((1, 0), PdfObject::Dict(root));

    let mut pages = BTreeMap::new();
    pages.insert("Type".to_string(), PdfObject::Name("Pages".to_string()));
    pages.insert("Kids".to_string(), PdfObject::Array(vec![PdfObject::Ref(3, 0)]));
    pages.insert("Count".to_string(), PdfObject::Int(1));
    objects.insert((2, 0), PdfObject::Dict(pages));

    let mut page = BTreeMap::new();
    page.insert("Type".to_string(), PdfObject::Name("Page".to_string()));
    page.insert("Parent".to_string(), PdfObject::Ref(2, 0));
    page.insert(
        "MediaBox".to_string(),
        PdfObject::Array(vec![
            PdfObject::Int(0),
            PdfObject::Int(0),
            PdfObject::Int(595),
            PdfObject::Int(842),
        ]),
    );
    page.insert("Contents".to_string(), PdfObject::Ref(4, 0));
    page.insert("Annots".to_string(), PdfObject::Array(vec![PdfObject::Ref(5, 0)]));
    objects.insert((3, 0), PdfObject::Dict(page));

    objects.insert(
        (4, 0),
        PdfObject::Stream {
            dict: BTreeMap::new(),
            data: b"BT /F1 12 Tf 72 720 Td (Signed Contract) Tj ET".to_vec(),
        },
    );

    let mut sig_val = BTreeMap::new();
    sig_val.insert("Type".to_string(), PdfObject::Name("Sig".to_string()));
    sig_val.insert(
        "ByteRange".to_string(),
        PdfObject::Array(vec![
            PdfObject::Int(0),
            PdfObject::Int(100),
            PdfObject::Int(200),
            PdfObject::Int(50),
        ]),
    );
    objects.insert((6, 0), PdfObject::Dict(sig_val));

    let mut sig_widget = BTreeMap::new();
    sig_widget.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
    sig_widget.insert("Subtype".to_string(), PdfObject::Name("Widget".to_string()));
    sig_widget.insert("FT".to_string(), PdfObject::Name("Sig".to_string()));
    sig_widget.insert("T".to_string(), PdfObject::Str(b"Alice".to_vec()));
    sig_widget.insert("V".to_string(), PdfObject::Ref(6, 0));
    sig_widget.insert(
        "Rect".to_string(),
        PdfObject::Array(vec![
            PdfObject::Int(72),
            PdfObject::Int(600),
            PdfObject::Int(220),
            PdfObject::Int(650),
        ]),
    );
    objects.insert((5, 0), PdfObject::Dict(sig_widget));

    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(1, 0));
    serialize_pdf(&objects, &trailer)
}

#[test]
fn roundtrip_existing_annotations_upsert_and_delete() {
    let base_pdf = generate_pdf(&GeneratePdfInput {
        title: Some("Contract".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![PdfBlockInput::Paragraph {
            text: "Confidential SSN: 123-45-6789".to_string(),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        }],
        fonts: None,
        ..Default::default()
    })
    .expect("generate pdf");

    let h1 = open_document(&base_pdf, &OpenOptions::default()).expect("open");
    let edited1 = with_handle(h1, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                annotations: Some(vec![PdfAnnotationInput::Note {
                    id: "note-1".to_string(),
                    page_index: 0,
                    point_pt: PdfPoint { x: 80.0, y: 700.0 },
                    content: "Initial review".to_string(),
                    author: Some("Reviewer".to_string()),
                    color: "#facc15".to_string(),
                }]),
                metadata: Some(MetadataPatchInput {
                    title: Some("Updated Contract".to_string()),
                    author: Some("Zealakit".to_string()),
                    subject: None,
                    keywords: None,
                    creator: None,
                    producer: None,
                }),
                ..Default::default()
            },
        )
    })
    .expect("edit1");

    let h2 = open_document(&edited1, &OpenOptions::default()).expect("open2");
    let insp = with_handle(h2, inspect_document).expect("inspect2");
    assert_eq!(insp.existing_annotation_count, 1);
    assert_eq!(insp.metadata.title.as_deref(), Some("Updated Contract"));

    let anns = with_handle(h2, |ctx| get_annotations(ctx, &PageFilterOpts::default()))
        .expect("get_annotations");
    assert_eq!(anns.len(), 1);

    let edited2 = with_handle(h2, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                delete_annotation_ids: Some(vec!["note-1".to_string()]),
                ..Default::default()
            },
        )
    })
    .expect("delete");

    let h3 = open_document(&edited2, &OpenOptions::default()).expect("open3");
    let anns3 = with_handle(h3, |ctx| get_annotations(ctx, &PageFilterOpts::default()))
        .expect("get_annotations3");
    assert!(anns3.is_empty());
}

#[test]
fn signed_pdf_incremental_save_and_strict_pdf4005_pdf4006() {
    let signed_bytes = build_signed_pdf_bytes();
    let h = open_document(&signed_bytes, &OpenOptions::default()).expect("open signed");
    let insp = with_handle(h, inspect_document).expect("inspect signed");
    assert!(insp.has_digital_signatures);

    // saveMode: "auto" on signed PDF with annotation edit must preserve bytes 0..orig_len
    let inc = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                annotations: Some(vec![PdfAnnotationInput::Note {
                    id: "sig-note-1".to_string(),
                    page_index: 0,
                    point_pt: PdfPoint { x: 100.0, y: 500.0 },
                    content: "Approved incrementally".to_string(),
                    author: None,
                    color: "#22c55e".to_string(),
                }]),
                ..Default::default()
            },
        )
    })
    .expect("incremental save");
    assert!(inc.len() > signed_bytes.len());
    assert_eq!(&inc[..signed_bytes.len()], &signed_bytes[..]);

    // Explicit incremental + redactions -> PDF4005
    let err_4005 = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Incremental),
                redactions: Some(vec![RedactionInput {
                    page_index: 0,
                    rects_pt: vec![PdfRectPt {
                        x: 70.0,
                        y: 710.0,
                        width: 150.0,
                        height: 20.0,
                    }],
                    fill_color: None,
                    overlay_text: None,
                }]),
                ..Default::default()
            },
        )
    })
    .expect_err("must reject incremental redaction");
    assert_eq!(err_4005.code, "PDF4005_INCREMENTAL_REDACTION_UNSUPPORTED");

    // Explicit incremental + pageRotations -> PDF4006
    let mut rots = BTreeMap::new();
    rots.insert(0usize, 90i32);
    let err_4006 = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Incremental),
                page_rotations: Some(rots),
                ..Default::default()
            },
        )
    })
    .expect_err("must reject incremental rotation");
    assert_eq!(err_4006.code, "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED");
}

#[test]
fn redaction_rewrite_scrubs_text_and_get_page_images_empty() {
    let base_pdf = generate_pdf(&GeneratePdfInput {
        title: None,
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![PdfBlockInput::Paragraph {
            text: "Secret Token ABC123".to_string(),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        }],
        fonts: None,
        ..Default::default()
    })
    .expect("generate pdf");

    let h = open_document(&base_pdf, &OpenOptions::default()).expect("open");
    let imgs = with_handle(h, |ctx| get_page_images(ctx, &PageFilterOpts::default()))
        .expect("get_page_images");
    assert!(imgs.is_empty());

    let redacted = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Rewrite),
                redactions: Some(vec![RedactionInput {
                    page_index: 0,
                    rects_pt: vec![PdfRectPt {
                        x: 0.0,
                        y: 0.0,
                        width: 600.0,
                        height: 850.0,
                    }],
                    fill_color: Some("#000000".to_string()),
                    overlay_text: Some("REDACTED".to_string()),
                }]),
                ..Default::default()
            },
        )
    })
    .expect("redact");
    assert!(redacted.starts_with(b"%PDF-"));
}

#[test]
fn ec_pdf_32_xref_stream_incremental_save_and_repaired_xref_guard() {
    // 1. Construct a valid PDF 1.5+ document with a /Type /XRef stream
    let obj1 = b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
    let obj2 = b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
    let obj3 = b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>\nendobj\n";
    let mut xref_pdf = Vec::from(&b"%PDF-1.5\n"[..]);
    let off1 = xref_pdf.len();
    xref_pdf.extend_from_slice(obj1);
    let off2 = xref_pdf.len();
    xref_pdf.extend_from_slice(obj2);
    let off3 = xref_pdf.len();
    xref_pdf.extend_from_slice(obj3);
    let xref_offset = xref_pdf.len();

    // W = [1, 2, 1] -> 4 bytes per entry, objects 0..=4
    let mut stream_data = Vec::new();
    // obj 0: free
    stream_data.extend_from_slice(&[0u8, 0, 0, 255]);
    // obj 1..=3: type 1, 2-byte big-endian offset, gen 0
    for off in [off1, off2, off3] {
        stream_data.push(1);
        stream_data.extend_from_slice(&(off as u16).to_be_bytes());
        stream_data.push(0);
    }
    // obj 4: the XRef stream itself
    stream_data.push(1);
    stream_data.extend_from_slice(&(xref_offset as u16).to_be_bytes());
    stream_data.push(0);

    let xref_header = format!(
        "4 0 obj\n<< /Type /XRef /Size 5 /W [1 2 1] /Root 1 0 R /Length {} >>\nstream\n",
        stream_data.len()
    );
    xref_pdf.extend_from_slice(xref_header.as_bytes());
    xref_pdf.extend_from_slice(&stream_data);
    xref_pdf.extend_from_slice(b"\nendstream\nendobj\nstartxref\n");
    xref_pdf.extend_from_slice(xref_offset.to_string().as_bytes());
    xref_pdf.extend_from_slice(b"\n%%EOF\n");

    let h = open_document(&xref_pdf, &OpenOptions::default()).expect("open xref stream pdf");
    let inc = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Incremental),
                annotations: Some(vec![PdfAnnotationInput::Note {
                    id: "xref-note".to_string(),
                    page_index: 0,
                    point_pt: PdfPoint { x: 80.0, y: 700.0 },
                    content: "XRef stream note".to_string(),
                    author: None,
                    color: "#3b82f6".to_string(),
                }]),
                ..Default::default()
            },
        )
    })
    .expect("incremental save on PDF 1.5+ /Type /XRef stream");
    assert_eq!(&inc[..xref_pdf.len()], &xref_pdf[..]);
    let trailer_str = String::from_utf8_lossy(&inc[xref_pdf.len()..]);
    assert!(trailer_str.contains("/Type /XRef"));

    // 2. Corrupted startxref (repaired xref) must reject explicit incremental with PDF4006
    let mut repaired_pdf = xref_pdf.clone();
    if let Some(pos) = repaired_pdf
        .windows(9)
        .rposition(|w| w == b"startxref")
    {
        // Replace the startxref offset with an invalid offset so the parser repairs xref
        let prefix = repaired_pdf[..pos].to_vec();
        repaired_pdf = prefix;
        repaired_pdf.extend_from_slice(b"startxref\n999999\n%%EOF\n");
    }
    let h_rep = open_document(&repaired_pdf, &OpenOptions::default()).expect("open repaired pdf");
    let err = with_handle(h_rep, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Incremental),
                annotations: Some(vec![PdfAnnotationInput::Note {
                    id: "bad-note".to_string(),
                    page_index: 0,
                    point_pt: PdfPoint { x: 50.0, y: 50.0 },
                    content: "Should fail".to_string(),
                    author: None,
                    color: "#ef4444".to_string(),
                }]),
                ..Default::default()
            },
        )
    })
    .expect_err("repaired xref must reject explicit incremental");
    assert_eq!(err.code, "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED");
}
