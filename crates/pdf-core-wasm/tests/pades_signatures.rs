use pdf_core_wasm::cms::{
    extract_signatures_for_verify, finalize_pades_sign, prepare_pades_sign, FinalizeSignOpts,
    PrepareSignOpts,
};
use pdf_core_wasm::generate::{generate_pdf, GeneratePdfInput, PdfBlockInput};
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::{open_document, OpenOptions};

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    if content.len() < 0x80 {
        out.push(content.len() as u8);
    } else if content.len() <= 0xFF {
        out.push(0x81);
        out.push(content.len() as u8);
    } else {
        out.push(0x82);
        out.push((content.len() >> 8) as u8);
        out.push((content.len() & 0xFF) as u8);
    }
    out.extend_from_slice(content);
    out
}

fn minimal_test_x509_cert_der_hex() -> String {
    let serial = der_tlv(0x02, &[0x01, 0x02]);
    let sig_alg = der_tlv(0x30, &[0x06, 0x03, 0x55, 0x04, 0x03]);
    let cn_attr = der_tlv(
        0x30,
        &[
            0x06, 0x03, 0x55, 0x04, 0x03, 0x0C, 0x09, b'T', b'e', b's', b't', b' ', b'U', b's',
            b'e', b'r',
        ],
    );
    let rdn = der_tlv(0x31, &cn_attr);
    let name = der_tlv(0x30, &rdn);
    let t1 = der_tlv(0x17, b"260101000000Z");
    let t2 = der_tlv(0x17, b"300101000000Z");
    let validity = der_tlv(0x30, &[t1, t2].concat());
    let spki = der_tlv(0x30, &[0x30, 0x00, 0x03, 0x04, 0x00, 0x01, 0x02, 0x03]);
    let version = der_tlv(0xA0, &der_tlv(0x02, &[0x02]));
    let tbs = der_tlv(
        0x30,
        &[
            version,
            serial,
            sig_alg.clone(),
            name.clone(),
            validity,
            name,
            spki,
        ]
        .concat(),
    );
    let cert = der_tlv(0x30, &[tbs, sig_alg, der_tlv(0x03, &[0x00, 0x01])].concat());
    cert.iter().map(|b| format!("{b:02x}")).collect()
}

fn make_sample_pdf() -> Vec<u8> {
    generate_pdf(&GeneratePdfInput {
        title: Some("PAdES Test".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![PdfBlockInput::Paragraph {
            text: "Signed document body".to_string(),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        }],
        fonts: None,
        ..Default::default()
    })
    .expect("generate sample pdf")
}

#[test]
fn pades_bb_and_bt_and_sequential_countersign() {
    let base_pdf = make_sample_pdf();
    let cert_hex = minimal_test_x509_cert_der_hex();
    let handle1 = open_document(&base_pdf, &OpenOptions::default()).expect("open pdf");

    let (prepared_pdf, meta1) = with_handle(handle1, |ctx| {
        prepare_pades_sign(
            ctx,
            &PrepareSignOpts {
                leaf_cert_der_hex: cert_hex.clone(),
                hash_algorithm: Some("SHA-256".to_string()),
                field_name: Some("Sig1".to_string()),
                reason: Some("Approval".to_string()),
                location: Some("Hanoi".to_string()),
                contact_info: None,
                placeholder_bytes: Some(8192),
                visible_page_index: None,
                visible_rect_pt: None,
                visible_label: None,
            },
        )
    })
    .expect("prepare_pades_sign");

    let signed_pdf_1 = finalize_pades_sign(
        prepared_pdf,
        &FinalizeSignOpts {
            byte_range: meta1.byte_range,
            placeholder_bytes: meta1.placeholder_bytes,
            hash_algorithm: Some("SHA-256".to_string()),
            signature_algorithm: Some("ECDSA".to_string()),
            signature_der_hex: "aa".repeat(2500),
            signed_attrs_der_hex: meta1.signed_attrs_der_hex,
            certificate_chain_der_hex: vec![cert_hex.clone()],
            timestamp_token_der_hex: None,
        },
    )
    .expect("finalize_pades_sign B-B");

    let handle_signed_1 =
        open_document(&signed_pdf_1, &OpenOptions::default()).expect("open signed 1");
    let sigs1 =
        with_handle(handle_signed_1, |ctx| Ok(extract_signatures_for_verify(ctx))).expect("extract 1");
    assert_eq!(sigs1.len(), 1);
    assert_eq!(sigs1[0].sub_filter, "ETSI.CAdES.detached");
    assert!(sigs1[0].digest_valid);
    assert!(sigs1[0].covers_whole_document);
    assert!(!sigs1[0].modified_after_signing);
    assert!(!sigs1[0].has_timestamp_token);
    assert_eq!(sigs1[0].signer.as_ref().expect("signer").subject, "Test User");

    // Countersign with PAdES-B-T (timestamp token)
    let (prepared_pdf_2, meta2) = with_handle(handle_signed_1, |ctx| {
        prepare_pades_sign(
            ctx,
            &PrepareSignOpts {
                leaf_cert_der_hex: cert_hex.clone(),
                hash_algorithm: Some("SHA-256".to_string()),
                field_name: Some("Sig2".to_string()),
                reason: Some("Countersign".to_string()),
                location: None,
                contact_info: None,
                placeholder_bytes: Some(8192),
                visible_page_index: None,
                visible_rect_pt: None,
                visible_label: None,
            },
        )
    })
    .expect("prepare_pades_sign 2");

    // Minimal valid DER ContentInfo-like wrapper for timestamp token
    let tst_der = der_tlv(
        0x30,
        &[
            0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x02,
        ],
    );
    let tst_hex: String = tst_der.iter().map(|b| format!("{b:02x}")).collect();

    let signed_pdf_2 = finalize_pades_sign(
        prepared_pdf_2,
        &FinalizeSignOpts {
            byte_range: meta2.byte_range,
            placeholder_bytes: meta2.placeholder_bytes,
            hash_algorithm: Some("SHA-256".to_string()),
            signature_algorithm: Some("ECDSA".to_string()),
            signature_der_hex: "3006020102020102".to_string(),
            signed_attrs_der_hex: meta2.signed_attrs_der_hex,
            certificate_chain_der_hex: vec![cert_hex],
            timestamp_token_der_hex: Some(tst_hex),
        },
    )
    .expect("finalize_pades_sign B-T");

    let handle_signed_2 =
        open_document(&signed_pdf_2, &OpenOptions::default()).expect("open signed 2");
    let sigs2 =
        with_handle(handle_signed_2, |ctx| Ok(extract_signatures_for_verify(ctx))).expect("extract 2");
    assert_eq!(sigs2.len(), 2);
    assert!(sigs2.iter().all(|s| s.digest_valid));
    assert!(sigs2.iter().any(|s| s.has_timestamp_token));
    assert!(sigs2.iter().any(|s| s.covers_whole_document));
}

#[test]
fn pades_placeholder_too_small_returns_pdf4009() {
    let base_pdf = make_sample_pdf();
    let cert_hex = minimal_test_x509_cert_der_hex();
    let handle = open_document(&base_pdf, &OpenOptions::default()).expect("open pdf");

    let (prepared_pdf, meta) = with_handle(handle, |ctx| {
        prepare_pades_sign(
            ctx,
            &PrepareSignOpts {
                leaf_cert_der_hex: cert_hex.clone(),
                hash_algorithm: None,
                field_name: None,
                reason: None,
                location: None,
                contact_info: None,
                placeholder_bytes: Some(64),
                visible_page_index: None,
                visible_rect_pt: None,
                visible_label: None,
            },
        )
    })
    .expect("prepare");

    let err = finalize_pades_sign(
        prepared_pdf,
        &FinalizeSignOpts {
            byte_range: meta.byte_range,
            placeholder_bytes: meta.placeholder_bytes,
            hash_algorithm: Some("SHA-256".to_string()),
            signature_algorithm: Some("ECDSA".to_string()),
            signature_der_hex: "aa".repeat(2500),
            signed_attrs_der_hex: meta.signed_attrs_der_hex,
            certificate_chain_der_hex: vec![cert_hex],
            timestamp_token_der_hex: None,
        },
    )
    .expect_err("expected PDF4009_SIGNATURE_SIZE_EXCEEDED");

    assert!(err.message.contains("PDF4009") || err.code == "PDF4009_SIGNATURE_SIZE_EXCEEDED");
}
