use pdf_core_wasm::cms::{finalize_pades_sign, FinalizeSignOpts};
use pdf_core_wasm::decrypt::{set_pdf_encryption, SetEncryptionOpts};
use pdf_core_wasm::edits::{apply_edits_and_export, ApplyEditsOpts, SaveModeInput};
use pdf_core_wasm::inspect::PdfRectPt;
use pdf_core_wasm::parser::{decode_stream_bounded, parse_pdf_document, PdfObject};
use pdf_core_wasm::redact::RedactionInput;
use pdf_core_wasm::store::{remove_handle, with_handle};
use pdf_core_wasm::text::{extract_text, ExtractTextOpts};
use pdf_core_wasm::{open_document, OpenOptions, ResolvedLimits};

fn build_pdf(objects: &[(u32, Vec<u8>)], catalog_id: u32) -> Vec<u8> {
    let mut out = Vec::from(&b"%PDF-1.7\n"[..]);
    let mut offsets = vec![0usize; objects.iter().map(|(id, _)| *id as usize).max().unwrap_or(0) + 1];
    for (id, body) in objects {
        offsets[*id as usize] = out.len();
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_off = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        if *off == 0 {
            out.extend_from_slice(b"0000000000 65535 f \n");
        } else {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {catalog_id} 0 R >>\nstartxref\n{xref_off}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    out
}

#[test]
fn redaction_canary_gate_zero_occurrences_everywhere() {
    let canary = "CANARY_SECRET_9981";
    // Embed canary in:
    // 1. Main stream line 1 (Tj)
    // 2. Main stream TL/T* line 2 (T* + Tj)
    // 3. Rotated Tm (0 1 -1 0 100 500 Tm)
    // 4. Nested Form XObject (/Fm1 Do)
    // 5. Annotation (/Contents)
    // 6. XMP Metadata stream (/Metadata)
    let main_stream = format!(
        "BT /F1 12 Tf 14 TL 50 700 Td ({canary}_L1) Tj T* ({canary}_L2) Tj ET\n\
         BT /F1 12 Tf 0 1 -1 0 100 500 Tm ({canary}_ROT) Tj ET\n\
         q 1 0 0 1 50 600 cm /Fm1 Do Q\n"
    );
    let form_stream = format!("BT /F1 12 Tf 0 0 Td ({canary}_FORM) Tj ET\n");
    let xmp_stream = format!(
        "<?xpacket begin=''?><x:xmpmeta><dc:title>{canary}_XMP</dc:title></x:xmpmeta>"
    );

    let pdf = build_pdf(
        &[
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /Metadata 7 0 R /Outlines 9 0 R /StructTreeRoot 10 0 R >>".to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /Resources << /Font << /F1 8 0 R >> /XObject << /Fm1 5 0 R >> >> >>".to_vec(),
            ),
            (
                3,
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
                      /Contents 4 0 R \
                      /Annots [6 0 R << /Type /Annot /Subtype /Text /Rect [40 650 300 720] /Contents ({canary}_INLINE_ANNOT) >>] >>"
                )
                .into_bytes(),
            ),
            (
                4,
                format!(
                    "<< /Length {} >>\nstream\n{main_stream}\nendstream",
                    main_stream.len()
                )
                .into_bytes(),
            ),
            (
                5,
                format!(
                    "<< /Type /XObject /Subtype /Form /BBox [0 0 200 50] /Length {} >>\nstream\n{form_stream}\nendstream",
                    form_stream.len()
                )
                .into_bytes(),
            ),
            (
                6,
                format!(
                    "<< /Type /Annot /Subtype /Text /Rect [40 650 300 720] /Contents ({canary}_ANNOT) >>"
                )
                .into_bytes(),
            ),
            (
                7,
                format!(
                    "<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp_stream}\nendstream",
                    xmp_stream.len()
                )
                .into_bytes(),
            ),
            (
                8,
                b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            ),
            (
                9,
                "<< /Type /Outlines /First 11 0 R /Last 11 0 R /Count 1 >>".to_string().into_bytes(),
            ),
            (
                10,
                format!("<< /Type /StructTreeRoot /K ({canary}_STRUCT) >>").into_bytes(),
            ),
            (
                11,
                format!("<< /Title ({canary}_OUTLINE) /Parent 9 0 R >>").into_bytes(),
            ),
            (
                12,
                format!("<< /Title ({canary}_INFO) >>").into_bytes(),
            ),
        ],
        1,
    );
    // Also inject /Info 12 0 R into trailer
    let mut pdf_with_info = pdf;
    let trailer_pos = pdf_with_info
        .windows(b"/Root 1 0 R".len())
        .position(|w| w == b"/Root 1 0 R")
        .unwrap();
    pdf_with_info.splice(
        trailer_pos + b"/Root 1 0 R".len()..trailer_pos + b"/Root 1 0 R".len(),
        b" /Info 12 0 R".iter().copied(),
    );
    let pdf = pdf_with_info;

    let h = open_document(&pdf, &OpenOptions::default()).expect("open");
    let redacted = with_handle(h, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Rewrite),
                redactions: Some(vec![RedactionInput {
                    page_index: 0,
                    rects_pt: vec![PdfRectPt {
                        x: 0.0,
                        y: 450.0,
                        width: 595.0,
                        height: 350.0,
                    }],
                    fill_color: Some("#000000".to_string()),
                    overlay_text: Some("REDACTED".to_string()),
                }]),
                ..Default::default()
            },
        )
    })
    .expect("apply_redactions");

    // 1. 0 occurrences in raw output bytes
    assert!(
        !redacted.windows(canary.len()).any(|w| w == canary.as_bytes()),
        "Canary survived in raw output bytes!"
    );

    // 2. 0 occurrences in parse_pdf_document & inflated streams
    let limits = ResolvedLimits::from(&OpenOptions::default());
    let (model, sec) = parse_pdf_document(&redacted, None, &limits).expect("reparse");
    let mut total = 0usize;
    for (&oid, obj) in &model.objects {
        if let PdfObject::Stream { dict, data } = obj {
            let decoded = decode_stream_bounded(dict, data, oid, &sec, false, &limits, &mut total)
                .expect("decode stream");
            assert!(
                !decoded.windows(canary.len()).any(|w| w == canary.as_bytes()),
                "Canary survived in inflated stream {oid:?}!"
            );
        }
    }

    // 3. 0 occurrences in extract_text
    let h2 = open_document(&redacted, &OpenOptions::default()).expect("reopen");
    let pages = with_handle(h2, |ctx| extract_text(ctx, &ExtractTextOpts::default())).expect("text");
    for p in pages {
        assert!(
            !p.text.contains(canary),
            "Canary survived in extract_text!"
        );
    }
}

#[test]
fn fail_closed_crypto_and_crash_suite() {
    // 1. Fail-closed CSPRNG: missing or invalid seed -> Err
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>".to_vec()),
        ],
        1,
    );
    let h = open_document(&pdf, &OpenOptions::default()).expect("open");
    let err_missing = with_handle(h, |ctx| {
        set_pdf_encryption(
            ctx,
            &SetEncryptionOpts {
                owner_password: "owner".to_string(),
                user_password: Some("user".to_string()),
                algorithm: "AES-256".to_string(),
                random_seed_hex: None,
                ..Default::default()
            },
        )
    })
    .unwrap_err();
    assert_eq!(err_missing.code, "PDF1005_ENTROPY_UNAVAILABLE");

    let err_short = with_handle(h, |ctx| {
        set_pdf_encryption(
            ctx,
            &SetEncryptionOpts {
                owner_password: "owner".to_string(),
                user_password: Some("user".to_string()),
                algorithm: "AES-256".to_string(),
                random_seed_hex: Some("deadbeef".to_string()),
                ..Default::default()
            },
        )
    })
    .unwrap_err();
    assert_eq!(err_short.code, "PDF1005_ENTROPY_UNAVAILABLE");

    // 2. Generational handleId prevents aliasing after close
    remove_handle(h).expect("close");
    let h_new = open_document(&pdf, &OpenOptions::default()).expect("reopen");
    assert_ne!(h, h_new, "handleId must not alias after close+open");
    let stale = with_handle(h, |_| Ok(()));
    assert!(stale.is_err(), "stale handleId must return Err");

    // 3. /N u32::MAX in ObjStm -> clean Err or safe bounded parse (no OOM panic)
    let objstm_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>".to_vec()),
            (
                4,
                b"<< /Type /ObjStm /N 4294967295 /First 4 /Length 8 >>\nstream\n1 0 \nendstream"
                    .to_vec(),
            ),
        ],
        1,
    );
    let _ = open_document(&objstm_pdf, &OpenOptions::default());

    // 4. /W [0 0 0] in XRef stream -> no infinite loop / panic
    let mut xref_w0 = Vec::from(&b"%PDF-1.5\n1 0 obj\n<< /Type /XRef /Size 4294967295 /W [0 0 0] /Length 4 >>\nstream\n\x00\x00\x00\x00\nendstream\nendobj\nstartxref\n9\n%%EOF\n"[..]);
    let _ = parse_pdf_document(&xref_w0, None, &ResolvedLimits::from(&OpenOptions::default()));
    xref_w0.clear();

    // 5. Staggered-Y text spans (non-transitive tolerance trap) + depth-2000 xy_cut
    let mut staggered_stream = String::from("BT /F1 12 Tf ");
    for i in 0..2000 {
        let x = (i as f64) * 20.0;
        let y = 700.0 - (i as f64) * 2.0;
        staggered_stream.push_str(&format!("1 0 0 1 {x:.1} {y:.1} Tm (A) Tj "));
    }
    staggered_stream.push_str("ET\n");
    let staggered_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50000 842] /Contents 4 0 R >>"
                    .to_vec(),
            ),
            (
                4,
                format!(
                    "<< /Length {} >>\nstream\n{staggered_stream}\nendstream",
                    staggered_stream.len()
                )
                .into_bytes(),
            ),
        ],
        1,
    );
    let h_stag = open_document(&staggered_pdf, &OpenOptions::default()).expect("open staggered");
    let extracted = with_handle(h_stag, |ctx| extract_text(ctx, &ExtractTextOpts::default()))
        .expect("extract staggered without panic/stack overflow");
    assert_eq!(extracted.len(), 1);

    // 6. "#€" non-ASCII hex color in redaction -> no UTF-8 slice panic
    let h_hex = open_document(&pdf, &OpenOptions::default()).expect("open hex");
    let _ = with_handle(h_hex, |ctx| {
        apply_edits_and_export(
            ctx,
            &ApplyEditsOpts {
                save_mode: Some(SaveModeInput::Rewrite),
                redactions: Some(vec![RedactionInput {
                    page_index: 0,
                    rects_pt: vec![PdfRectPt {
                        x: 0.0,
                        y: 0.0,
                        width: 10.0,
                        height: 10.0,
                    }],
                    fill_color: Some("#€€".to_string()),
                    overlay_text: None,
                }]),
                ..Default::default()
            },
        )
    })
    .expect("non-ascii hex color does not panic");

    // 7. OOB PAdES slice -> clean Err
    let pades_err = finalize_pades_sign(
        pdf,
        &FinalizeSignOpts {
            byte_range: [0, usize::MAX - 1, usize::MAX, 0],
            placeholder_bytes: 8192,
            hash_algorithm: None,
            signature_algorithm: None,
            signature_der_hex: String::new(),
            signed_attrs_der_hex: String::new(),
            certificate_chain_der_hex: Vec::new(),
            timestamp_token_der_hex: None,
        },
    )
    .unwrap_err();
    assert_eq!(pades_err.code, "PDF4010_SIGNATURE_INVALID");
}
