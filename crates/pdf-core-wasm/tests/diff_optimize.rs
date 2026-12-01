use std::collections::BTreeMap;

use pdf_core_wasm::diff::{diff_pdfs, DiffPdfOpts};
use pdf_core_wasm::generate::{generate_pdf, GeneratePdfInput, PdfBlockInput};
use pdf_core_wasm::manipulate::serialize_pdf;
use pdf_core_wasm::optimize::{optimize_pdf, OptimizePdfOpts};
use pdf_core_wasm::parser::PdfObject;
use pdf_core_wasm::store::with_two_handles;
use pdf_core_wasm::{open_document, OpenOptions};

#[test]
fn ec_pdf_33_page_shift_alignment_and_numeric_delta() {
    let base_bytes = generate_pdf(&GeneratePdfInput {
        title: Some("Contract v1".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![
            PdfBlockInput::Paragraph {
                text: "Section one liability cap is 500000 USD for vendor obligations and standard delivery.".to_string(),
                runs: None,
                font_size_pt: Some(12.0),
                align: None,
                pagination: None,
            },
            PdfBlockInput::PageBreak,
            PdfBlockInput::Paragraph {
                text: "Section two confidentiality remains unchanged across both contract revisions.".to_string(),
                runs: None,
                font_size_pt: Some(12.0),
                align: None,
                pagination: None,
            },
        ],
        fonts: None,
        ..Default::default()
    })
    .expect("base pdf");

    // Insert a cover page at index 0 and change 500000 -> 1000000 on shifted page 1
    let rev_bytes = generate_pdf(&GeneratePdfInput {
        title: Some("Contract v2".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![
            PdfBlockInput::Paragraph {
                text: "Cover Sheet Revision Two Executive Summary.".to_string(),
                runs: None,
                font_size_pt: Some(14.0),
                align: None,
                pagination: None,
            },
            PdfBlockInput::PageBreak,
            PdfBlockInput::Paragraph {
                text: "Section one liability cap is 1000000 USD for vendor obligations and standard delivery.".to_string(),
                runs: None,
                font_size_pt: Some(12.0),
                align: None,
                pagination: None,
            },
            PdfBlockInput::PageBreak,
            PdfBlockInput::Paragraph {
                text: "Section two confidentiality remains unchanged across both contract revisions.".to_string(),
                runs: None,
                font_size_pt: Some(12.0),
                align: None,
                pagination: None,
            },
        ],
        fonts: None,
        ..Default::default()
    })
    .expect("rev pdf");

    let bh = open_document(&base_bytes, &OpenOptions::default()).expect("open base");
    let rh = open_document(&rev_bytes, &OpenOptions::default()).expect("open rev");

    let res = with_two_handles(bh, rh, |b, r| diff_pdfs(b, r, &DiffPdfOpts::default()))
        .expect("diff_pdfs");
    assert!(!res.identical);
    assert_eq!(res.page_summaries[0].status, "inserted");
    assert_eq!(res.page_summaries[0].page_index_revised, Some(0));
    assert_eq!(res.page_summaries[1].status, "modified");
    assert_eq!(res.page_summaries[1].page_index_base, Some(0));
    assert_eq!(res.page_summaries[1].page_index_revised, Some(1));
    assert_eq!(res.page_summaries[2].status, "moved");
    assert_eq!(res.page_summaries[2].page_index_base, Some(1));
    assert_eq!(res.page_summaries[2].page_index_revised, Some(2));
    assert!(res.changes.iter().any(|c| {
        c.numeric_delta
            .as_ref()
            .is_some_and(|d| (d.from - 500_000.0).abs() < 1e-6 && (d.to - 1_000_000.0).abs() < 1e-6)
    }));
}

#[test]
fn ec_pdf_35_optimize_dedup_and_signed_pdf_guard() {
    // Build a PDF with duplicate image streams and a 1-bit fax stream
    let mut objects: BTreeMap<(u32, u16), PdfObject> = BTreeMap::new();
    let mut root = BTreeMap::new();
    root.insert("Type".to_string(), PdfObject::Name("Catalog".to_string()));
    root.insert("Pages".to_string(), PdfObject::Ref(2, 0));
    objects.insert((1, 0), PdfObject::Dict(root));

    let mut pages = BTreeMap::new();
    pages.insert("Type".to_string(), PdfObject::Name("Pages".to_string()));
    pages.insert("Kids".to_string(), PdfObject::Array(vec![PdfObject::Ref(3, 0)]));
    pages.insert("Count".to_string(), PdfObject::Int(1));
    objects.insert((2, 0), PdfObject::Dict(pages));

    let mut xobj = BTreeMap::new();
    xobj.insert("Im1".to_string(), PdfObject::Ref(5, 0));
    xobj.insert("Im2".to_string(), PdfObject::Ref(6, 0));
    xobj.insert("Fax".to_string(), PdfObject::Ref(7, 0));
    let mut res = BTreeMap::new();
    res.insert("XObject".to_string(), PdfObject::Dict(xobj));

    let mut page = BTreeMap::new();
    page.insert("Type".to_string(), PdfObject::Name("Page".to_string()));
    page.insert("Parent".to_string(), PdfObject::Ref(2, 0));
    page.insert(
        "MediaBox".to_string(),
        PdfObject::Array(vec![PdfObject::Int(0), PdfObject::Int(0), PdfObject::Int(595), PdfObject::Int(842)]),
    );
    page.insert("Resources".to_string(), PdfObject::Dict(res));
    page.insert("Contents".to_string(), PdfObject::Ref(4, 0));
    objects.insert((3, 0), PdfObject::Dict(page));

    objects.insert(
        (4, 0),
        PdfObject::Stream {
            dict: BTreeMap::new(),
            data: b"q 100 0 0 100 0 0 cm /Im1 Do Q".to_vec(),
        },
    );

    let mut img_dict = BTreeMap::new();
    img_dict.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
    img_dict.insert("Subtype".to_string(), PdfObject::Name("Image".to_string()));
    img_dict.insert("Width".to_string(), PdfObject::Int(10));
    img_dict.insert("Height".to_string(), PdfObject::Int(10));
    img_dict.insert("BitsPerComponent".to_string(), PdfObject::Int(8));
    let payload = vec![0xABu8; 400];
    objects.insert((5, 0), PdfObject::Stream { dict: img_dict.clone(), data: payload.clone() });
    objects.insert((6, 0), PdfObject::Stream { dict: img_dict, data: payload });

    let mut fax_dict = BTreeMap::new();
    fax_dict.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
    fax_dict.insert("Subtype".to_string(), PdfObject::Name("Image".to_string()));
    fax_dict.insert("Width".to_string(), PdfObject::Int(2000));
    fax_dict.insert("Height".to_string(), PdfObject::Int(2000));
    fax_dict.insert("BitsPerComponent".to_string(), PdfObject::Int(1));
    fax_dict.insert("Filter".to_string(), PdfObject::Name("CCITTFaxDecode".to_string()));
    objects.insert((7, 0), PdfObject::Stream { dict: fax_dict, data: vec![0xFFu8; 32] });

    // Unreferenced orphan object
    objects.insert((8, 0), PdfObject::Dict(BTreeMap::new()));

    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(1, 0));
    let bytes = serialize_pdf(&objects, &trailer);
    let h = open_document(&bytes, &OpenOptions::default()).expect("open");

    let (opt_bytes, meta) = pdf_core_wasm::store::with_handle(h, |ctx| {
        optimize_pdf(ctx, &OptimizePdfOpts::default())
    })
    .expect("optimize");
    assert_eq!(meta.deduplicated_streams, 1);
    assert_eq!(meta.pruned_objects, 1);
    assert_eq!(meta.downsampled_images, 0); // 1-bit fax untouched
    assert!(opt_bytes.starts_with(b"%PDF-"));

    // Signed PDF guard -> PDF4006 unless allowInvalidateSignatures: true
    let mut signed_objs = objects.clone();
    let mut sig_val = BTreeMap::new();
    sig_val.insert("Type".to_string(), PdfObject::Name("Sig".to_string()));
    sig_val.insert(
        "ByteRange".to_string(),
        PdfObject::Array(vec![PdfObject::Int(0), PdfObject::Int(10), PdfObject::Int(20), PdfObject::Int(5)]),
    );
    signed_objs.insert((10, 0), PdfObject::Dict(sig_val));
    let mut sig_w = BTreeMap::new();
    sig_w.insert("FT".to_string(), PdfObject::Name("Sig".to_string()));
    sig_w.insert("V".to_string(), PdfObject::Ref(10, 0));
    signed_objs.insert((9, 0), PdfObject::Dict(sig_w));
    if let Some(PdfObject::Dict(cat)) = signed_objs.get_mut(&(1, 0)) {
        let mut acro = BTreeMap::new();
        acro.insert("Fields".to_string(), PdfObject::Array(vec![PdfObject::Ref(9, 0)]));
        cat.insert("AcroForm".to_string(), PdfObject::Dict(acro));
    }
    let signed_bytes = serialize_pdf(&signed_objs, &trailer);
    let sh = open_document(&signed_bytes, &OpenOptions::default()).expect("open signed");
    let err = pdf_core_wasm::store::with_handle(sh, |ctx| {
        optimize_pdf(ctx, &OptimizePdfOpts::default())
    })
    .expect_err("must reject signed optimize");
    assert_eq!(err.code, "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED");
}
