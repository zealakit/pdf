use std::collections::BTreeMap;

use pdf_core_wasm::archival::{convert_to_pdf_a, validate_pdf_archival, ConvertPdfAOpts};
use pdf_core_wasm::generate::{generate_pdf, GeneratePdfInput, PdfBlockInput};
use pdf_core_wasm::inspect::PdfRectPt;
use pdf_core_wasm::manipulate::serialize_pdf;
use pdf_core_wasm::ocg::get_layers;
use pdf_core_wasm::ocr::{embed_ocr_text_layer, EmbedOcrOpts, OcrPageOverlay, OcrWordBox};
use pdf_core_wasm::parser::{parse_pdf_document, PdfObjId, PdfObject};
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::text::{extract_text, ExtractTextOpts};
use pdf_core_wasm::{open_document, OpenOptions, ResolvedLimits};

#[test]
fn ec_pdf_36_ocr_text_layer_searchable_and_bounds_checked() {
    let base_pdf = generate_pdf(&GeneratePdfInput {
        title: Some("Scanned Stub".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![PdfBlockInput::Paragraph {
            text: " ".to_string(),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        }],
        fonts: None,
        ..Default::default()
    })
    .expect("generate stub pdf");

    let handle = open_document(&base_pdf, &OpenOptions::default()).expect("open");

    let err = with_handle(handle, |ctx| {
        embed_ocr_text_layer(
            ctx,
            &EmbedOcrOpts {
                pages: vec![OcrPageOverlay {
                    page_index: 0,
                    words: vec![OcrWordBox {
                        text: "OutOfBounds".to_string(),
                        rect_pt: PdfRectPt {
                            x: 9999.0,
                            y: 9999.0,
                            width: 40.0,
                            height: 12.0,
                        },
                        confidence: Some(0.99),
                    }],
                    source_image_width_px: None,
                    source_image_height_px: None,
                }],
                overwrite_existing: Some(true),
                preserve_signatures: None,
                font_family: None,
            },
        )
    })
    .expect_err("expected PDF4011");
    assert_eq!(err.code, "PDF4011_OCR_ALIGNMENT_INVALID");

    let ocr_pdf = with_handle(handle, |ctx| {
        embed_ocr_text_layer(
            ctx,
            &EmbedOcrOpts {
                pages: vec![OcrPageOverlay {
                    page_index: 0,
                    words: vec![OcrWordBox {
                        text: "Hợp đồng kinh tế".to_string(),
                        rect_pt: PdfRectPt {
                            x: 72.0,
                            y: 700.0,
                            width: 140.0,
                            height: 16.0,
                        },
                        confidence: Some(0.98),
                    }],
                    source_image_width_px: Some(1654),
                    source_image_height_px: Some(2339),
                }],
                overwrite_existing: Some(true),
                preserve_signatures: None,
                font_family: None,
            },
        )
    })
    .expect("embed_ocr_text_layer");

    let ocr_handle = open_document(&ocr_pdf, &OpenOptions::default()).expect("open ocr pdf");
    let extracted =
        with_handle(ocr_handle, |ctx| extract_text(ctx, &ExtractTextOpts::default()))
            .expect("extract");
    let joined: String = extracted
        .iter()
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("Hợp đồng kinh tế"));
}

#[test]
fn ec_pdf_37_ocg_layers_detection_and_pdfa_2b_validation() {
    let base_pdf = generate_pdf(&GeneratePdfInput {
        title: Some("Layer & PDF/A".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![PdfBlockInput::Paragraph {
            text: "Archival content".to_string(),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        }],
        fonts: None,
        ..Default::default()
    })
    .expect("generate pdf");

    let (mut doc, _) =
        parse_pdf_document(&base_pdf, None, &ResolvedLimits::default()).expect("parse");
    let mut next_id = doc.objects.keys().map(|k| k.0).max().unwrap_or(0) + 1;
    let ocg1_id: PdfObjId = (next_id, 0);
    next_id += 1;
    let mut ocg1 = BTreeMap::new();
    ocg1.insert("Type".to_string(), PdfObject::Name("OCG".to_string()));
    ocg1.insert("Name".to_string(), PdfObject::Str(b"Electrical".to_vec()));
    doc.objects.insert(ocg1_id, PdfObject::Dict(ocg1));

    let ocg2_id: PdfObjId = (next_id, 0);
    let mut ocg2 = BTreeMap::new();
    ocg2.insert("Type".to_string(), PdfObject::Name("OCG".to_string()));
    ocg2.insert("Name".to_string(), PdfObject::Str(b"Dimensions".to_vec()));
    doc.objects.insert(ocg2_id, PdfObject::Dict(ocg2));

    let mut d_dict = BTreeMap::new();
    d_dict.insert("BaseState".to_string(), PdfObject::Name("ON".to_string()));
    d_dict.insert(
        "OFF".to_string(),
        PdfObject::Array(vec![PdfObject::Ref(ocg2_id.0, ocg2_id.1)]),
    );
    let mut oc_props = BTreeMap::new();
    oc_props.insert(
        "OCGs".to_string(),
        PdfObject::Array(vec![
            PdfObject::Ref(ocg1_id.0, ocg1_id.1),
            PdfObject::Ref(ocg2_id.0, ocg2_id.1),
        ]),
    );
    oc_props.insert("D".to_string(), PdfObject::Dict(d_dict));

    let root_id = doc
        .trailer
        .get("Root")
        .and_then(PdfObject::as_ref)
        .expect("root");
    if let Some(PdfObject::Dict(cat)) = doc.objects.get_mut(&root_id) {
        cat.insert("OCProperties".to_string(), PdfObject::Dict(oc_props));
    }
    let page_id = doc.pages[0].obj_id;
    if let Some(PdfObject::Dict(pd)) = doc.objects.get_mut(&page_id) {
        let mut res = match pd.get("Resources").cloned() {
            Some(PdfObject::Dict(d)) => d,
            _ => BTreeMap::new(),
        };
        let mut props = BTreeMap::new();
        props.insert("L1".to_string(), PdfObject::Ref(ocg1_id.0, ocg1_id.1));
        props.insert("L2".to_string(), PdfObject::Ref(ocg2_id.0, ocg2_id.1));
        res.insert("Properties".to_string(), PdfObject::Dict(props));
        pd.insert("Resources".to_string(), PdfObject::Dict(res));
    }

    let ocg_pdf = serialize_pdf(&doc.objects, &doc.trailer);
    let handle = open_document(&ocg_pdf, &OpenOptions::default()).expect("open ocg");

    let layers = with_handle(handle, |ctx| Ok(get_layers(ctx))).expect("get_layers");
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].name, "Electrical");
    assert!(layers[0].visible);
    assert_eq!(layers[0].page_indices, vec![0]);
    assert_eq!(layers[1].name, "Dimensions");
    assert!(!layers[1].visible);

    let pre_report = with_handle(handle, |ctx| Ok(validate_pdf_archival(ctx, None))).expect("val");
    assert!(!pre_report.compliant);
    assert!(pre_report
        .violations
        .iter()
        .any(|v| v.code == "missing-xmp-metadata"));

    let (pdfa_bytes, post_report) =
        with_handle(handle, |ctx| convert_to_pdf_a(ctx, &ConvertPdfAOpts::default()))
            .expect("convert_to_pdf_a");
    assert!(post_report.compliant);
    assert!(post_report.violations.is_empty());
    assert!(!pdfa_bytes.is_empty());
}
