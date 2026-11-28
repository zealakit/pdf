use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::incremental::write_incremental_update;
use crate::inspect::PdfRectPt;
use crate::parser::{PdfObjId, PdfObject};
use crate::store::PdfDocContext;

// ASN.1 DER helpers
fn der_len(len: usize) -> Vec<u8> {
    if len < 0x80 {
        vec![len as u8]
    } else if len <= 0xFF {
        vec![0x81, len as u8]
    } else if len <= 0xFFFF {
        vec![0x82, (len >> 8) as u8, (len & 0xFF) as u8]
    } else {
        vec![
            0x83,
            (len >> 16) as u8,
            ((len >> 8) & 0xFF) as u8,
            (len & 0xFF) as u8,
        ]
    }
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + 4 + content.len());
    out.push(tag);
    out.extend_from_slice(&der_len(content.len()));
    out.extend_from_slice(content);
    out
}

fn der_seq(items: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for it in items {
        body.extend_from_slice(it);
    }
    der_tlv(0x30, &body)
}

fn der_set(items: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for it in items {
        body.extend_from_slice(it);
    }
    der_tlv(0x31, &body)
}

fn der_int_u64(v: u64) -> Vec<u8> {
    let mut bytes = v.to_be_bytes().to_vec();
    while bytes.len() > 1 && bytes[0] == 0 {
        bytes.remove(0);
    }
    if bytes[0] & 0x80 != 0 {
        bytes.insert(0, 0);
    }
    der_tlv(0x02, &bytes)
}

fn der_null() -> Vec<u8> {
    vec![0x05, 0x00]
}

fn der_oid(arcs: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    if arcs.len() >= 2 {
        body.push((arcs[0] * 40 + arcs[1]) as u8);
        for &arc in &arcs[2..] {
            if arc < 0x80 {
                body.push(arc as u8);
            } else {
                let mut tmp = Vec::new();
                let mut val = arc;
                tmp.push((val & 0x7F) as u8);
                val >>= 7;
                while val > 0 {
                    tmp.push(((val & 0x7F) as u8) | 0x80);
                    val >>= 7;
                }
                tmp.reverse();
                body.extend_from_slice(&tmp);
            }
        }
    }
    der_tlv(0x06, &body)
}

struct DerNode<'a> {
    tag: u8,
    _header_len: usize,
    content: &'a [u8],
    raw: &'a [u8],
}

fn der_read(data: &[u8]) -> Option<DerNode<'_>> {
    if data.len() < 2 {
        return None;
    }
    let tag = data[0];
    let first_len = data[1];
    let (len, header_len) = if first_len < 0x80 {
        (first_len as usize, 2usize)
    } else {
        let count = (first_len & 0x7F) as usize;
        if count == 0 || count > 4 || data.len() < 2 + count {
            return None;
        }
        let mut l = 0usize;
        for i in 0..count {
            l = (l << 8) | (data[2 + i] as usize);
        }
        (l, 2 + count)
    };
    let end = header_len.checked_add(len)?;
    if end > data.len() {
        return None;
    }
    Some(DerNode {
        tag,
        _header_len: header_len,
        content: &data[header_len..end],
        raw: &data[..end],
    })
}

fn der_children(mut data: &[u8]) -> Vec<DerNode<'_>> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let Some(node) = der_read(data) else {
            break;
        };
        let step = node.raw.len();
        out.push(node);
        data = &data[step..];
    }
    out
}

fn format_oid_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let first = bytes[0] / 40;
    let second = bytes[0] % 40;
    let mut parts = vec![first.to_string(), second.to_string()];
    let mut val = 0u64;
    for &b in &bytes[1..] {
        val = (val << 7) | u64::from(b & 0x7F);
        if b & 0x80 == 0 {
            parts.push(val.to_string());
            val = 0;
        }
    }
    parts.join(".")
}

fn extract_cn_or_summary(name_der: &[u8]) -> String {
    let rdns = der_children(name_der);
    let mut fallback = String::new();
    for rdn in rdns {
        for atv in der_children(rdn.content) {
            let fields = der_children(atv.content);
            if fields.len() >= 2 && fields[0].tag == 0x06 {
                let oid = format_oid_bytes(fields[0].content);
                let val = String::from_utf8_lossy(fields[1].content).to_string();
                if oid == "2.5.4.3" {
                    return val;
                }
                if fallback.is_empty() {
                    fallback = val;
                }
            }
        }
    }
    if fallback.is_empty() {
        "Unknown".to_string()
    } else {
        fallback
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn hex_decode(raw: &str) -> Result<Vec<u8>, PdfWasmError> {
    let clean: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err(PdfWasmError::signature_invalid("cms", "Odd hex length"));
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        let byte = u8::from_str_radix(&clean[i..i + 2], 16)
            .map_err(|_| PdfWasmError::signature_invalid("cms", "Invalid hex byte"))?;
        out.push(byte);
    }
    Ok(out)
}

fn hash_bytes(alg: &str, a: &[u8], b: &[u8]) -> Vec<u8> {
    match alg {
        "SHA-384" => {
            let mut h = Sha384::new();
            h.update(a);
            h.update(b);
            h.finalize().to_vec()
        }
        "SHA-512" => {
            let mut h = Sha512::new();
            h.update(a);
            h.update(b);
            h.finalize().to_vec()
        }
        _ => {
            let mut h = Sha256::new();
            h.update(a);
            h.update(b);
            h.finalize().to_vec()
        }
    }
}

fn digest_alg_oid(alg: &str) -> Vec<u8> {
    match alg {
        "SHA-384" => der_oid(&[2, 16, 840, 1, 101, 3, 4, 2, 2]),
        "SHA-512" => der_oid(&[2, 16, 840, 1, 101, 3, 4, 2, 3]),
        _ => der_oid(&[2, 16, 840, 1, 101, 3, 4, 2, 1]),
    }
}

fn sig_alg_oid(sig_alg: &str, hash_alg: &str) -> Vec<u8> {
    match sig_alg {
        "ECDSA" => match hash_alg {
            "SHA-384" => der_oid(&[1, 2, 840, 10045, 4, 3, 3]),
            "SHA-512" => der_oid(&[1, 2, 840, 10045, 4, 3, 4]),
            _ => der_oid(&[1, 2, 840, 10045, 4, 3, 2]),
        },
        "RSA-PSS" => der_oid(&[1, 2, 840, 113549, 1, 1, 10]),
        _ => match hash_alg {
            "SHA-384" => der_oid(&[1, 2, 840, 113549, 1, 1, 12]),
            "SHA-512" => der_oid(&[1, 2, 840, 113549, 1, 1, 13]),
            _ => der_oid(&[1, 2, 840, 113549, 1, 1, 11]),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedX509Info {
    pub subject: String,
    pub issuer: String,
    pub serial_hex: String,
    pub valid_from_iso: Option<String>,
    pub valid_to_iso: Option<String>,
    pub sha256_fingerprint: String,
    pub issuer_der_hex: String,
    pub serial_der_hex: String,
    pub spki_der_hex: String,
}

fn parse_x509_cert_der(cert_der: &[u8]) -> Result<ParsedX509Info, PdfWasmError> {
    let cert = der_read(cert_der)
        .ok_or_else(|| PdfWasmError::signature_invalid("x509", "Invalid Certificate DER"))?;
    let cert_parts = der_children(cert.content);
    let tbs = cert_parts
        .first()
        .ok_or_else(|| PdfWasmError::signature_invalid("x509", "Missing TBSCertificate"))?;
    let tbs_parts = der_children(tbs.content);
    let mut idx = 0usize;
    if tbs_parts.first().is_some_and(|n| n.tag == 0xA0) {
        idx += 1;
    }
    let serial = tbs_parts
        .get(idx)
        .ok_or_else(|| PdfWasmError::signature_invalid("x509", "Missing serialNumber"))?;
    let issuer_node = tbs_parts
        .get(idx + 2)
        .ok_or_else(|| PdfWasmError::signature_invalid("x509", "Missing issuer"))?;
    let validity_node = tbs_parts.get(idx + 3);
    let subject_node = tbs_parts
        .get(idx + 4)
        .ok_or_else(|| PdfWasmError::signature_invalid("x509", "Missing subject"))?;
    let spki_node = tbs_parts
        .get(idx + 5)
        .ok_or_else(|| PdfWasmError::signature_invalid("x509", "Missing SPKI"))?;

    let (valid_from_iso, valid_to_iso) = if let Some(val) = validity_node {
        let times = der_children(val.content);
        let fmt_time = |n: &DerNode<'_>| -> String {
            String::from_utf8_lossy(n.content).to_string()
        };
        (times.first().map(fmt_time), times.get(1).map(fmt_time))
    } else {
        (None, None)
    };

    let mut fp_hash = Sha256::new();
    fp_hash.update(cert_der);
    let fp: [u8; 32] = fp_hash.finalize().into();

    Ok(ParsedX509Info {
        subject: extract_cn_or_summary(subject_node.content),
        issuer: extract_cn_or_summary(issuer_node.content),
        serial_hex: hex_encode(serial.content),
        valid_from_iso,
        valid_to_iso,
        sha256_fingerprint: hex_encode(&fp),
        issuer_der_hex: hex_encode(issuer_node.raw),
        serial_der_hex: hex_encode(serial.raw),
        spki_der_hex: hex_encode(spki_node.raw),
    })
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareSignOpts {
    pub leaf_cert_der_hex: String,
    pub hash_algorithm: Option<String>,
    pub field_name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact_info: Option<String>,
    pub placeholder_bytes: Option<usize>,
    pub visible_page_index: Option<usize>,
    pub visible_rect_pt: Option<PdfRectPt>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedSignMeta {
    pub byte_range: [usize; 4],
    pub digest_hex: String,
    pub signed_attrs_der_hex: String,
    pub placeholder_bytes: usize,
}

fn build_signed_attrs_set(
    digest_bytes: &[u8],
    leaf_cert_der: &[u8],
    hash_alg: &str,
) -> Vec<u8> {
    // 1. contentType = id-data
    let attr_ct = der_seq(&[
        der_oid(&[1, 2, 840, 113549, 1, 9, 3]),
        der_set(&[der_oid(&[1, 2, 840, 113549, 1, 7, 1])]),
    ]);
    // 2. messageDigest
    let attr_md = der_seq(&[
        der_oid(&[1, 2, 840, 113549, 1, 9, 4]),
        der_set(&[der_tlv(0x04, digest_bytes)]),
    ]);
    // 3. signingCertificateV2 (PAdES-B-B ESSCertIDv2 with SHA-256)
    let mut cert_h = Sha256::new();
    cert_h.update(leaf_cert_der);
    let cert_hash: [u8; 32] = cert_h.finalize().into();
    let ess_cert_v2 = der_seq(&[der_tlv(0x04, &cert_hash)]);
    let signing_cert_v2 = der_seq(&[der_seq(&[ess_cert_v2])]);
    let attr_sc = der_seq(&[
        der_oid(&[1, 2, 840, 113549, 1, 9, 16, 2, 47]),
        der_set(&[signing_cert_v2]),
    ]);
    let _ = hash_alg;
    // Sort attributes in DER SET order
    let mut attrs = vec![attr_ct, attr_md, attr_sc];
    attrs.sort();
    der_set(&attrs)
}

pub fn prepare_pades_sign(
    ctx: &PdfDocContext,
    opts: &PrepareSignOpts,
) -> Result<(Vec<u8>, PreparedSignMeta), PdfWasmError> {
    let leaf_cert = hex_decode(&opts.leaf_cert_der_hex)?;
    let _ = parse_x509_cert_der(&leaf_cert)?;
    let hash_alg = opts.hash_algorithm.as_deref().unwrap_or("SHA-256");
    let placeholder_bytes = opts.placeholder_bytes.unwrap_or(16_384).max(2_048);

    if ctx.document.pages.is_empty() {
        return Err(PdfWasmError::generate_spec_invalid("pages"));
    }
    let page_idx = opts.visible_page_index.unwrap_or(0);
    let target_page = ctx
        .document
        .pages
        .get(page_idx)
        .ok_or_else(|| PdfWasmError::page_out_of_range(page_idx, ctx.document.pages.len()))?;

    let mut max_id = ctx
        .document
        .objects
        .keys()
        .map(|k| k.0)
        .max()
        .unwrap_or(0);
    max_id += 1;
    let sig_val_id: PdfObjId = (max_id, 0);
    max_id += 1;
    let widget_id: PdfObjId = (max_id, 0);

    let mut modified: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();

    // Build /Type /Sig with exact fixed-width /ByteRange and /Contents placeholder
    let mut sig_dict = BTreeMap::new();
    sig_dict.insert("Type".to_string(), PdfObject::Name("Sig".to_string()));
    sig_dict.insert("Filter".to_string(), PdfObject::Name("Adobe.PPKLite".to_string()));
    sig_dict.insert(
        "SubFilter".to_string(),
        PdfObject::Name("ETSI.CAdES.detached".to_string()),
    );
    sig_dict.insert(
        "ByteRange".to_string(),
        PdfObject::Array(vec![
            PdfObject::Int(1_000_000_000),
            PdfObject::Int(1_000_000_000),
            PdfObject::Int(1_000_000_000),
            PdfObject::Int(1_000_000_000),
        ]),
    );
    sig_dict.insert("Contents".to_string(), PdfObject::Str(vec![0u8; placeholder_bytes]));
    if let Some(ref r) = opts.reason {
        sig_dict.insert("Reason".to_string(), PdfObject::Str(r.as_bytes().to_vec()));
    }
    if let Some(ref l) = opts.location {
        sig_dict.insert("Location".to_string(), PdfObject::Str(l.as_bytes().to_vec()));
    }
    if let Some(ref c) = opts.contact_info {
        sig_dict.insert("ContactInfo".to_string(), PdfObject::Str(c.as_bytes().to_vec()));
    }
    modified.insert(sig_val_id, PdfObject::Dict(sig_dict));

    let rect = opts.visible_rect_pt.as_ref().map_or_else(
        || vec![PdfObject::Int(0), PdfObject::Int(0), PdfObject::Int(0), PdfObject::Int(0)],
        |r| {
            vec![
                PdfObject::Real(r.x),
                PdfObject::Real(r.y),
                PdfObject::Real(r.x + r.width),
                PdfObject::Real(r.y + r.height),
            ]
        },
    );
    let field_name = opts
        .field_name
        .clone()
        .unwrap_or_else(|| format!("Sig_{}", sig_val_id.0));
    let mut widget_dict = BTreeMap::new();
    widget_dict.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
    widget_dict.insert("Subtype".to_string(), PdfObject::Name("Widget".to_string()));
    widget_dict.insert("FT".to_string(), PdfObject::Name("Sig".to_string()));
    widget_dict.insert("T".to_string(), PdfObject::Str(field_name.into_bytes()));
    widget_dict.insert("V".to_string(), PdfObject::Ref(sig_val_id.0, sig_val_id.1));
    widget_dict.insert("P".to_string(), PdfObject::Ref(target_page.obj_id.0, target_page.obj_id.1));
    widget_dict.insert("Rect".to_string(), PdfObject::Array(rect));
    widget_dict.insert("F".to_string(), PdfObject::Int(132));
    modified.insert(widget_id, PdfObject::Dict(widget_dict));

    // Update target page /Annots
    if let Some(PdfObject::Dict(page_dict)) = ctx.document.objects.get(&target_page.obj_id) {
        let mut p2 = page_dict.clone();
        let mut annots = match p2.get("Annots") {
            Some(PdfObject::Array(arr)) => arr.clone(),
            _ => Vec::new(),
        };
        annots.push(PdfObject::Ref(widget_id.0, widget_id.1));
        p2.insert("Annots".to_string(), PdfObject::Array(annots));
        modified.insert(target_page.obj_id, PdfObject::Dict(p2));
    }

    // Update /Catalog/AcroForm
    if let Some(PdfObject::Ref(ro, rg)) = ctx.document.trailer.get("Root") {
        let cat_id = (*ro, *rg);
        if let Some(PdfObject::Dict(cat_dict)) = ctx.document.objects.get(&cat_id) {
            let mut c2 = cat_dict.clone();
            let mut acro = match c2.get("AcroForm") {
                Some(PdfObject::Dict(d)) => d.clone(),
                Some(PdfObject::Ref(ao, ag)) => match ctx.document.objects.get(&(*ao, *ag)) {
                    Some(PdfObject::Dict(d)) => d.clone(),
                    _ => BTreeMap::new(),
                },
                _ => BTreeMap::new(),
            };
            let mut fields = match acro.get("Fields") {
                Some(PdfObject::Array(arr)) => arr.clone(),
                _ => Vec::new(),
            };
            fields.push(PdfObject::Ref(widget_id.0, widget_id.1));
            acro.insert("Fields".to_string(), PdfObject::Array(fields));
            acro.insert("SigFlags".to_string(), PdfObject::Int(3));
            c2.insert("AcroForm".to_string(), PdfObject::Dict(acro));
            modified.insert(cat_id, PdfObject::Dict(c2));
        }
    }

    let mut pdf_bytes = write_incremental_update(
        &ctx.raw_bytes,
        ctx.document.startxref_offset.unwrap_or(0),
        ctx.document.xref_format,
        &modified,
        &ctx.document.trailer,
        max_id,
    );

    // Locate placeholder /Contents <0000...> and /ByteRange [1000000000 ...] in the appended tail
    let tail_start = ctx.raw_bytes.len();
    let needle_contents = b"/Contents <";
    let rel_c = pdf_bytes[tail_start..]
        .windows(needle_contents.len())
        .rposition(|w| w == needle_contents)
        .ok_or_else(|| PdfWasmError::signature_invalid("prepare", "Missing /Contents placeholder"))?;
    let hex_start = tail_start + rel_c + needle_contents.len() - 1; // '<'
    let hex_end = hex_start + 1 + placeholder_bytes * 2 + 1; // after '>'
    let br_needle = b"/ByteRange [1000000000 1000000000 1000000000 1000000000]";
    let rel_br = pdf_bytes[tail_start..]
        .windows(br_needle.len())
        .rposition(|w| w == br_needle)
        .ok_or_else(|| PdfWasmError::signature_invalid("prepare", "Missing /ByteRange placeholder"))?;
    let br_start = tail_start + rel_br;

    let br0 = 0usize;
    let br1 = hex_start;
    let br2 = hex_end;
    let br3 = pdf_bytes.len() - hex_end;
    let br_formatted = format!("/ByteRange [{br0} {br1} {br2} {br3}]");
    let padded = format!("{br_formatted:<width$}", width = br_needle.len());
    pdf_bytes[br_start..br_start + br_needle.len()].copy_from_slice(padded.as_bytes());

    let digest = hash_bytes(hash_alg, &pdf_bytes[br0..br1], &pdf_bytes[br2..]);
    let signed_attrs = build_signed_attrs_set(&digest, &leaf_cert, hash_alg);

    Ok((
        pdf_bytes,
        PreparedSignMeta {
            byte_range: [br0, br1, br2, br3],
            digest_hex: hex_encode(&digest),
            signed_attrs_der_hex: hex_encode(&signed_attrs),
            placeholder_bytes,
        },
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizeSignOpts {
    pub byte_range: [usize; 4],
    pub placeholder_bytes: usize,
    pub hash_algorithm: Option<String>,
    pub signature_algorithm: Option<String>,
    pub signature_der_hex: String,
    pub signed_attrs_der_hex: String,
    pub certificate_chain_der_hex: Vec<String>,
    pub timestamp_token_der_hex: Option<String>,
}

pub fn finalize_pades_sign(
    mut pdf_bytes: Vec<u8>,
    opts: &FinalizeSignOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    let sig_bytes = hex_decode(&opts.signature_der_hex)?;
    let signed_attrs_set = hex_decode(&opts.signed_attrs_der_hex)?;
    let mut certs = Vec::new();
    for ch in &opts.certificate_chain_der_hex {
        certs.push(hex_decode(ch)?);
    }
    let leaf_cert = certs
        .first()
        .ok_or_else(|| PdfWasmError::signature_invalid("cms", "Empty certificate chain"))?;
    let cert_info = parse_x509_cert_der(leaf_cert)?;
    let issuer_der = hex_decode(&cert_info.issuer_der_hex)?;
    let serial_der = hex_decode(&cert_info.serial_der_hex)?;

    let hash_alg = opts.hash_algorithm.as_deref().unwrap_or("SHA-256");
    let sig_alg = opts.signature_algorithm.as_deref().unwrap_or("ECDSA");

    // Re-tag signed_attrs SET (0x31) -> [0] IMPLICIT (0xA0) for SignerInfo
    let attrs_node = der_read(&signed_attrs_set)
        .ok_or_else(|| PdfWasmError::signature_invalid("cms", "Invalid signedAttrs"))?;
    let signed_attrs_implicit = der_tlv(0xA0, attrs_node.content);

    let digest_alg_id = der_seq(&[digest_alg_oid(hash_alg), der_null()]);
    let sig_alg_id = der_seq(&[sig_alg_oid(sig_alg, hash_alg), der_null()]);
    let issuer_and_serial = der_seq(&[issuer_der, serial_der]);

    let mut signer_info_items = vec![
        der_int_u64(1),
        issuer_and_serial,
        digest_alg_id.clone(),
        signed_attrs_implicit,
        sig_alg_id,
        der_tlv(0x04, &sig_bytes),
    ];

    if let Some(ref ts_hex) = opts.timestamp_token_der_hex {
        let ts_der = hex_decode(ts_hex)?;
        let ts_attr = der_seq(&[
            der_oid(&[1, 2, 840, 113549, 1, 9, 16, 2, 14]),
            der_set(&[ts_der]),
        ]);
        signer_info_items.push(der_tlv(0xA1, &ts_attr));
    }

    let signer_info = der_seq(&signer_info_items);
    let encap_content = der_seq(&[der_oid(&[1, 2, 840, 113549, 1, 7, 1])]);
    let mut raw_certs = Vec::new();
    for c in &certs {
        raw_certs.extend_from_slice(c);
    }

    let signed_data = der_seq(&[
        der_int_u64(1),
        der_set(&[digest_alg_id]),
        encap_content,
        der_tlv(0xA0, &raw_certs),
        der_set(&[signer_info]),
    ]);

    let content_info = der_seq(&[
        der_oid(&[1, 2, 840, 113549, 1, 7, 2]),
        der_tlv(0xA0, &signed_data),
    ]);

    if content_info.len() > opts.placeholder_bytes {
        return Err(PdfWasmError::signature_size_exceeded(
            content_info.len(),
            opts.placeholder_bytes,
        ));
    }

    let hex_start = opts.byte_range[1];
    let hex_end = opts.byte_range[2];
    if hex_end <= hex_start + 2 || hex_end > pdf_bytes.len() {
        return Err(PdfWasmError::signature_invalid("finalize", "Invalid byteRange"));
    }
    let hex_str = hex_encode(&content_info);
    let target_slice = &mut pdf_bytes[hex_start + 1..hex_end - 1];
    target_slice[..hex_str.len()].copy_from_slice(hex_str.as_bytes());
    Ok(pdf_bytes)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedSignatureForVerify {
    pub field_name: String,
    pub sub_filter: String,
    pub byte_range: [usize; 4],
    pub digest_valid: bool,
    pub covers_whole_document: bool,
    pub modified_after_signing: bool,
    pub has_timestamp_token: bool,
    pub signed_at_iso: Option<String>,
    pub hash_algorithm: String,
    pub signature_algorithm: String,
    pub signed_attrs_set_der_hex: String,
    pub signature_bytes_hex: String,
    pub signer: Option<ParsedX509Info>,
    pub reason: Option<String>,
}

pub fn extract_signatures_for_verify(
    ctx: &PdfDocContext,
) -> Vec<ExtractedSignatureForVerify> {
    let mut out = Vec::new();
    let total_len = ctx.raw_bytes.len();

    // Map Sig object ID -> field name from widgets
    let mut field_names: BTreeMap<PdfObjId, String> = BTreeMap::new();
    for obj in ctx.document.objects.values() {
        if let PdfObject::Dict(d) = obj {
            let is_sig_ft = matches!(d.get("FT"), Some(PdfObject::Name(n)) if n == "Sig");
            if is_sig_ft {
                if let Some(PdfObject::Ref(vo, vg)) = d.get("V") {
                    let name = match d.get("T") {
                        Some(PdfObject::Str(b)) => String::from_utf8_lossy(b).to_string(),
                        _ => format!("Sig_{vo}"),
                    };
                    field_names.insert((*vo, *vg), name);
                }
            }
        }
    }

    for (&id, obj) in &ctx.document.objects {
        let PdfObject::Dict(d) = obj else { continue };
        let is_sig = matches!(d.get("Type"), Some(PdfObject::Name(n)) if n == "Sig")
            || field_names.contains_key(&id);
        if !is_sig {
            continue;
        }
        let Some(PdfObject::Array(br_arr)) = d.get("ByteRange") else {
            continue;
        };
        if br_arr.len() != 4 {
            continue;
        }
        let br = [
            br_arr[0].as_i64().unwrap_or(0).max(0) as usize,
            br_arr[1].as_i64().unwrap_or(0).max(0) as usize,
            br_arr[2].as_i64().unwrap_or(0).max(0) as usize,
            br_arr[3].as_i64().unwrap_or(0).max(0) as usize,
        ];
        let sub_filter = match d.get("SubFilter") {
            Some(PdfObject::Name(n)) => n.clone(),
            _ => "adbe.pkcs7.detached".to_string(),
        };
        let field_name = field_names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("Sig_{}", id.0));

        let covers_whole = br[0] == 0
            && br[2] > br[1]
            && br[2].saturating_add(br[3]) == total_len;
        let modified_after = !covers_whole;

        let contents_bytes = match d.get("Contents") {
            Some(PdfObject::Str(b)) => b.clone(),
            _ => Vec::new(),
        };

        let mut digest_valid = false;
        let mut has_timestamp = false;
        let mut hash_alg = "SHA-256".to_string();
        let mut sig_alg = "RSASSA-PKCS1-v1_5".to_string();
        let mut signed_attrs_hex = String::new();
        let mut sig_hex = String::new();
        let mut signer_info: Option<ParsedX509Info> = None;
        let mut parse_reason: Option<String> = None;

        if let Some(ci) = der_read(&contents_bytes) {
            let ci_parts = der_children(ci.content);
            if let Some(sd_wrap) = ci_parts.get(1) {
                if let Some(sd) = der_read(sd_wrap.content) {
                    let sd_parts = der_children(sd.content);
                    // Certificates [0] EXPLICIT at index 3 (if present)
                    for part in &sd_parts {
                        if part.tag == 0xA0 {
                            let certs = der_children(part.content);
                            if let Some(first_c) = certs.first() {
                                if let Ok(parsed) = parse_x509_cert_der(first_c.raw) {
                                    signer_info = Some(parsed);
                                }
                            }
                        } else if part.tag == 0x31 {
                            let sis = der_children(part.content);
                            if let Some(si_node) = sis.first() {
                                if si_node.tag == 0x30 {
                                    let si_fields = der_children(si_node.content);
                                    if let Some(d_alg) = si_fields.get(2) {
                                        if let Some(oid_n) = der_children(d_alg.content).first() {
                                            let oid = format_oid_bytes(oid_n.content);
                                            hash_alg = match oid.as_str() {
                                                "2.16.840.1.101.3.4.2.2" => "SHA-384".to_string(),
                                                "2.16.840.1.101.3.4.2.3" => "SHA-512".to_string(),
                                                _ => "SHA-256".to_string(),
                                            };
                                        }
                                    }
                                    // Find signedAttrs (0xA0), sigAlgId (0x30), signature (0x04), unsignedAttrs (0xA1)
                                    let mut sig_alg_idx = 3usize;
                                    if si_fields.get(3).is_some_and(|n| n.tag == 0xA0) {
                                        let sa = &si_fields[3];
                                        let retagged = der_tlv(0x31, sa.content);
                                        signed_attrs_hex = hex_encode(&retagged);
                                        // Check messageDigest inside signedAttrs
                                        for attr in der_children(sa.content) {
                                            let af = der_children(attr.content);
                                            if af.len() >= 2 && af[0].tag == 0x06 {
                                                let oid = format_oid_bytes(af[0].content);
                                                if oid == "1.2.840.113549.1.9.4" {
                                                    if let Some(md_oct) = der_children(af[1].content).first() {
                                                        if br[1] <= total_len
                                                            && br[2].saturating_add(br[3]) <= total_len
                                                        {
                                                            let calc = hash_bytes(
                                                                &hash_alg,
                                                                &ctx.raw_bytes[br[0]..br[0] + br[1]],
                                                                &ctx.raw_bytes[br[2]..br[2] + br[3]],
                                                            );
                                                            digest_valid = calc == md_oct.content;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        sig_alg_idx = 4;
                                    }
                                    if let Some(sa_alg) = si_fields.get(sig_alg_idx) {
                                        if let Some(oid_n) = der_children(sa_alg.content).first() {
                                            let oid = format_oid_bytes(oid_n.content);
                                            sig_alg = if oid.starts_with("1.2.840.10045.4.3") {
                                                "ECDSA".to_string()
                                            } else if oid == "1.2.840.113549.1.1.10" {
                                                "RSA-PSS".to_string()
                                            } else {
                                                "RSASSA-PKCS1-v1_5".to_string()
                                            };
                                        }
                                    }
                                    if let Some(sig_oct) = si_fields.get(sig_alg_idx + 1) {
                                        sig_hex = hex_encode(sig_oct.content);
                                    }
                                    if let Some(ua) = si_fields.get(sig_alg_idx + 2) {
                                        if ua.tag == 0xA1 {
                                            for attr in der_children(ua.content) {
                                                let af = der_children(attr.content);
                                                if af.first().is_some_and(|n| {
                                                    format_oid_bytes(n.content)
                                                        == "1.2.840.113549.1.9.16.2.14"
                                                }) {
                                                    has_timestamp = true;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            parse_reason = Some("Invalid DER CMS SignedData".to_string());
        }

        out.push(ExtractedSignatureForVerify {
            field_name,
            sub_filter,
            byte_range: br,
            digest_valid,
            covers_whole_document: covers_whole,
            modified_after_signing: modified_after,
            has_timestamp_token: has_timestamp,
            signed_at_iso: None,
            hash_algorithm: hash_alg,
            signature_algorithm: sig_alg,
            signed_attrs_set_der_hex: signed_attrs_hex,
            signature_bytes_hex: sig_hex,
            signer: signer_info,
            reason: parse_reason,
        });
    }
    out
}
