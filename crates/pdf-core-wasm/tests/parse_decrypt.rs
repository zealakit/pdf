use std::io::Write;

use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes256};
use cbc::cipher::{block_padding::Pkcs7, BlockModeEncrypt, KeyIvInit};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use md5::{Digest as Md5Digest, Md5};
use pdf_core_wasm::decrypt::{rc4_crypt, require_permission};
use pdf_core_wasm::inspect::{extract_outline, inspect_document};
use pdf_core_wasm::store::{remove_handle, with_handle};
use pdf_core_wasm::{open_document, OpenOptions, OpenSafetyLimits};
use sha2::{Sha256, Sha384, Sha512};

fn build_pdf_with_objects(objects: &[(u32, Vec<u8>)], trailer_extra: &str) -> Vec<u8> {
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
        format!("trailer\n<< /Size {} /Root 1 0 R {trailer_extra} >>\nstartxref\n{xref_pos}\n%%EOF\n", max_id + 1)
            .as_bytes(),
    );
    out
}

fn hex_literal(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2 + 2);
    s.push('<');
    for b in bytes {
        s.push_str(&format!("{b:02X}"));
    }
    s.push('>');
    s
}

#[test]
fn rejects_empty_and_invalid_header() {
    let err_empty = open_document(b"%PDF", &OpenOptions::default()).unwrap_err();
    assert_eq!(err_empty.code, "PDF1001_EMPTY_OR_TRUNCATED");

    let err_hdr = open_document(b"NOT_A_PDF_DOCUMENT_AT_ALL", &OpenOptions::default()).unwrap_err();
    assert_eq!(err_hdr.code, "PDF2005_INVALID_HEADER");
}

#[test]
fn repairs_broken_xref_table() {
    let mut pdf = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
        ],
        "",
    );
    // Corrupt startxref offset
    let sx = pdf.windows(9).rposition(|w| w == b"startxref").unwrap_or(0);
    pdf.truncate(sx);
    pdf.extend_from_slice(b"startxref\n999999\n%%EOF\n");

    let handle = open_document(&pdf, &OpenOptions::default()).expect("broken xref should repair");
    let insp = with_handle(handle, inspect_document).expect("inspect");
    assert!(insp.repaired);
    assert_eq!(insp.page_count, 1);
    remove_handle(handle).expect("close");
    let err = with_handle(handle, inspect_document).unwrap_err();
    assert_eq!(err.code, "PDF1008_HANDLE_DISPOSED");
}

#[test]
fn rejects_circular_pages_reference_ec_pdf_06() {
    let pdf = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [2 0 R] /Count 1 >>".to_vec()),
        ],
        "",
    );
    let err = open_document(&pdf, &OpenOptions::default()).unwrap_err();
    assert_eq!(err.code, "PDF2007_CIRCULAR_REFERENCE");
}

#[test]
fn rejects_flate_decompression_bomb_ec_pdf_16() {
    let big = vec![b'A'; 4096];
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    enc.write_all(&big).expect("write");
    let compressed = enc.finish().expect("finish");

    let mut stream_obj = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", compressed.len()).into_bytes();
    stream_obj.extend_from_slice(&compressed);
    stream_obj.extend_from_slice(b"\nendstream");

    let pdf = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_vec()),
            (4, stream_obj),
        ],
        "",
    );

    let opts = OpenOptions {
        password: None,
        allow_encrypted_inspect: None,
        limits: Some(OpenSafetyLimits {
            max_stream_bytes: Some(1024),
            ..Default::default()
        }),
    };
    let handle = open_document(&pdf, &opts).expect("open");
    let err = with_handle(handle, inspect_document).unwrap_err();
    assert_eq!(err.code, "PDF1007_DECOMPRESSION_BOMB");
    let _ = remove_handle(handle);
}

#[test]
fn inspects_scanned_heuristics_utf16be_metadata_and_outlines() {
    // UTF-16BE BOM title: "Tiếng Việt"
    let mut title_bytes = vec![0xFE, 0xFF];
    for unit in "Tiếng Việt".encode_utf16() {
        title_bytes.extend_from_slice(&unit.to_be_bytes());
    }
    let info_body = format!("<< /Title {} >>", hex_literal(&title_bytes)).into_bytes();

    // Page 1: scanned (1 image XObject, < 20 chars)
    let page1_content = b"q /Im1 Do Q";
    let page1_stream = format!("<< /Length {} >>\nstream\n", page1_content.len())
        .into_bytes()
        .into_iter()
        .chain(page1_content.iter().copied())
        .chain(b"\nendstream".iter().copied())
        .collect::<Vec<u8>>();

    // Page 2: text + 40 vector ops
    let mut page2_content = b"BT (Hello world from PDF page 2!) Tj ET ".to_vec();
    for _ in 0..40 {
        page2_content.extend_from_slice(b"0 0 m 10 10 l S ");
    }
    let page2_stream = format!("<< /Length {} >>\nstream\n", page2_content.len())
        .into_bytes()
        .into_iter()
        .chain(page2_content.iter().copied())
        .chain(b"\nendstream".iter().copied())
        .collect::<Vec<u8>>();

    let pdf = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /Outlines 8 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 6 0 R >>".to_vec()),
            (4, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 7 0 R >>".to_vec()),
            (5, b"<< /Type /XObject /Subtype /Image /Width 10 /Height 10 /Length 1 >>\nstream\n0\nendstream".to_vec()),
            (6, page1_stream),
            (7, page2_stream),
            (8, b"<< /Type /Outlines /First 9 0 R /Last 9 0 R >>".to_vec()),
            (9, b"<< /Title (Chapter 1) /Parent 8 0 R /First 10 0 R /Dest [3 0 R /XYZ 72 720 1.5] >>".to_vec()),
            (10, b"<< /Title (Section 1.1) /Parent 9 0 R /Dest [4 0 R /XYZ 36 600 1.0] >>".to_vec()),
            (11, info_body),
        ],
        "/Info 11 0 R",
    );

    let handle = open_document(&pdf, &OpenOptions::default()).expect("open");
    let insp = with_handle(handle, inspect_document).expect("inspect");
    assert_eq!(insp.metadata.title.as_deref(), Some("Tiếng Việt"));
    assert!(insp.has_outline);
    assert!(insp.pages[0].is_likely_scanned);
    assert!(insp.pages[0].has_visual_graphics);
    assert!(!insp.pages[1].is_likely_scanned);
    assert!(insp.pages[1].has_visual_graphics);

    let outline = with_handle(handle, extract_outline).expect("outline");
    assert_eq!(outline.len(), 1);
    assert_eq!(outline[0].title, "Chapter 1");
    assert_eq!(outline[0].page_index, Some(0));
    assert_eq!(outline[0].dest_left_pt, Some(72.0));
    assert_eq!(outline[0].dest_top_pt, Some(720.0));
    assert_eq!(outline[0].zoom, Some(1.5));
    assert_eq!(outline[0].children.len(), 1);
    assert_eq!(outline[0].children[0].page_index, Some(1));
    let _ = remove_handle(handle);
}

#[test]
fn authenticates_rc4_aes128_and_aes256_r6_and_enforces_permissions() {
    const PADDING: [u8; 32] = [
        0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01,
        0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53,
        0x69, 0x7A,
    ];
    let id0 = b"1234567890123456";
    let p_val: i32 = -60; // print allowed (bit 2=1), modify/copy/etc denied

    // 1) RC4-128 with empty user password
    let o_bytes = vec![0xAAu8; 32];
    let mut h = Md5::new();
    h.update(PADDING);
    h.update(&o_bytes);
    h.update(p_val.to_le_bytes());
    h.update(id0);
    let mut fk = h.finalize().to_vec();
    for _ in 0..50 {
        fk = Md5::digest(&fk[..16]).to_vec();
    }
    let mut u_hash = {
        let mut uh = Md5::new();
        uh.update(PADDING);
        uh.update(id0);
        uh.finalize().to_vec()
    };
    u_hash = rc4_crypt(&fk[..16], &u_hash);
    for i in 1u8..=19 {
        let ik: Vec<u8> = fk[..16].iter().map(|&b| b ^ i).collect();
        u_hash = rc4_crypt(&ik, &u_hash);
    }
    let mut u_bytes = [0u8; 32];
    u_bytes[..16].copy_from_slice(&u_hash[..16]);

    let enc_rc4 = format!(
        "<< /Filter /Standard /V 2 /R 3 /Length 128 /P {p_val} /O {} /U {} >>",
        hex_literal(&o_bytes),
        hex_literal(&u_bytes)
    )
    .into_bytes();
    let pdf_rc4 = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
            (4, enc_rc4),
        ],
        &format!("/Encrypt 4 0 R /ID [{} {}]", hex_literal(id0), hex_literal(id0)),
    );
    let h_rc4 = open_document(&pdf_rc4, &OpenOptions::default()).expect("empty user pw rc4");
    let insp_rc4 = with_handle(h_rc4, |ctx| {
        assert!(ctx.security.is_encrypted);
        assert!(!ctx.security.requires_password);
        assert!(ctx.security.permissions.can_print);
        assert!(!ctx.security.permissions.can_copy);
        let perm_err = require_permission(&ctx.security, |p| p.can_copy, "copy").unwrap_err();
        assert_eq!(perm_err.code, "PDF2003_PERMISSION_DENIED");
        inspect_document(ctx)
    })
    .expect("inspect rc4");
    assert!(insp_rc4.is_encrypted);
    let _ = remove_handle(h_rc4);

    // 2) AES-128 (V=4, R=4) with user password "secret"
    let mut padded = [0u8; 32];
    padded[..6].copy_from_slice(b"secret");
    padded[6..].copy_from_slice(&PADDING[..26]);
    let mut h4 = Md5::new();
    h4.update(padded);
    h4.update(&o_bytes);
    h4.update(p_val.to_le_bytes());
    h4.update(id0);
    let mut fk4 = h4.finalize().to_vec();
    for _ in 0..50 {
        fk4 = Md5::digest(&fk4[..16]).to_vec();
    }
    let mut u4 = {
        let mut uh = Md5::new();
        uh.update(PADDING);
        uh.update(id0);
        uh.finalize().to_vec()
    };
    u4 = rc4_crypt(&fk4[..16], &u4);
    for i in 1u8..=19 {
        let ik: Vec<u8> = fk4[..16].iter().map(|&b| b ^ i).collect();
        u4 = rc4_crypt(&ik, &u4);
    }
    let mut u4_bytes = [0u8; 32];
    u4_bytes[..16].copy_from_slice(&u4[..16]);

    // Encrypt a string in /Info with AES-128-CBC (obj 5 gen 0)
    let mut obj_h = Md5::new();
    obj_h.update(&fk4[..16]);
    obj_h.update(&5u32.to_le_bytes()[..3]);
    obj_h.update(&0u16.to_le_bytes()[..2]);
    obj_h.update(b"sAlT");
    let obj_key = obj_h.finalize();
    let iv = [0x11u8; 16];
    let pt = b"AES128Title";
    let mut buf = [0u8; 32];
    buf[..pt.len()].copy_from_slice(pt);
    let enc = cbc::Encryptor::<Aes128>::new_from_slices(&obj_key[..16], &iv)
        .expect("aes128")
        .encrypt_padded::<Pkcs7>(&mut buf, pt.len())
        .expect("pad");
    let mut enc_title = iv.to_vec();
    enc_title.extend_from_slice(enc);

    let enc_aes128 = format!(
        "<< /Filter /Standard /V 4 /R 4 /Length 128 /P {p_val} /CF << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF /O {} /U {} >>",
        hex_literal(&o_bytes),
        hex_literal(&u4_bytes)
    )
    .into_bytes();
    let pdf_aes128 = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
            (4, enc_aes128),
            (5, format!("<< /Title {} >>", hex_literal(&enc_title)).into_bytes()),
        ],
        &format!("/Encrypt 4 0 R /Info 5 0 R /ID [{} {}]", hex_literal(id0), hex_literal(id0)),
    );
    let err_missing = open_document(&pdf_aes128, &OpenOptions::default()).unwrap_err();
    assert_eq!(err_missing.code, "PDF2001_PASSWORD_REQUIRED");
    let err_wrong = open_document(
        &pdf_aes128,
        &OpenOptions {
            password: Some("wrong".to_string()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(err_wrong.code, "PDF2002_INVALID_PASSWORD");
    let h_aes128 = open_document(
        &pdf_aes128,
        &OpenOptions {
            password: Some("secret".to_string()),
            ..Default::default()
        },
    )
    .expect("aes128 open");
    let insp_aes128 = with_handle(h_aes128, inspect_document).expect("inspect aes128");
    assert_eq!(insp_aes128.metadata.title.as_deref(), Some("AES128Title"));
    let _ = remove_handle(h_aes128);

    // 3) AES-256 (V=5, R=6)
    fn test_r6_kdf(pw: &[u8], salt: &[u8]) -> [u8; 32] {
        let mut k = {
            let mut sh = Sha256::new();
            sh.update(pw);
            sh.update(salt);
            sh.finalize().to_vec()
        };
        let mut round = 0usize;
        loop {
            let mut k1_block = Vec::with_capacity(pw.len() + k.len());
            k1_block.extend_from_slice(pw);
            k1_block.extend_from_slice(&k);
            let mut k1 = Vec::with_capacity(k1_block.len() * 64);
            for _ in 0..64 {
                k1.extend_from_slice(&k1_block);
            }
            let c = Aes128::new_from_slice(&k[..16]).expect("aes128");
            let mut prev: [u8; 16] = k[16..32].try_into().expect("iv");
            let mut encrypted = Vec::with_capacity(k1.len());
            for chunk in k1.as_chunks::<16>().0 {
                let mut block = [0u8; 16];
                for i in 0..16 {
                    block[i] = chunk[i] ^ prev[i];
                }
                let mut ga = aes::Block::from(block);
                c.encrypt_block(&mut ga);
                let eb: [u8; 16] = ga.into();
                prev = eb;
                encrypted.extend_from_slice(&eb);
            }
            let sum: u32 = encrypted[..16].iter().fold(0u32, |a, &b| a.wrapping_add(u32::from(b)));
            k = match sum % 3 {
                0 => Sha256::digest(&encrypted).to_vec(),
                1 => Sha384::digest(&encrypted).to_vec(),
                _ => Sha512::digest(&encrypted).to_vec(),
            };
            round += 1;
            let last_byte = encrypted.last().copied().unwrap_or(0) as usize;
            if round >= 64 && last_byte <= round.saturating_sub(32) {
                break;
            }
        }
        k[..32].try_into().expect("k32")
    }

    let val_salt = [1u8; 8];
    let key_salt = [2u8; 8];
    let u_hash_r6 = test_r6_kdf(b"r6pass", &val_salt);
    let mut u_r6 = Vec::with_capacity(48);
    u_r6.extend_from_slice(&u_hash_r6);
    u_r6.extend_from_slice(&val_salt);
    u_r6.extend_from_slice(&key_salt);

    let wrap_key = test_r6_kdf(b"r6pass", &key_salt);
    let file_key_r6 = [0x42u8; 32];
    let mut ue_buf = file_key_r6;
    let mut ue_iv = [0u8; 16];
    let aes256 = Aes256::new_from_slice(&wrap_key).expect("aes256");
    let mut ue_r6 = Vec::with_capacity(32);
    for chunk in ue_buf.as_chunks_mut::<16>().0 {
        let mut b = [0u8; 16];
        for i in 0..16 {
            b[i] = chunk[i] ^ ue_iv[i];
        }
        let mut ga = aes::Block::from(b);
        aes256.encrypt_block(&mut ga);
        let eb: [u8; 16] = ga.into();
        ue_iv = eb;
        ue_r6.extend_from_slice(&eb);
    }

    let enc_r6 = format!(
        "<< /Filter /Standard /V 5 /R 6 /Length 256 /P {p_val} /O {} /U {} /OE {} /UE {} >>",
        hex_literal(&[0u8; 48]),
        hex_literal(&u_r6),
        hex_literal(&[0u8; 32]),
        hex_literal(&ue_r6)
    )
    .into_bytes();
    let pdf_r6 = build_pdf_with_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
            (4, enc_r6),
        ],
        "/Encrypt 4 0 R",
    );
    let h_r6 = open_document(
        &pdf_r6,
        &OpenOptions {
            password: Some("r6pass".to_string()),
            ..Default::default()
        },
    )
    .expect("aes256 r6 open");
    let insp_r6 = with_handle(h_r6, inspect_document).expect("inspect r6");
    assert!(insp_r6.is_encrypted);
    assert!(insp_r6.requires_password);
    let _ = remove_handle(h_r6);
}
