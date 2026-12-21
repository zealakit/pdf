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
    if !clean.is_ascii() || !clean.len().is_multiple_of(2) {
        return Err(PdfWasmError::signature_invalid("cms", "Invalid hex encoding"));
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for chunk in clean.as_bytes().chunks_exact(2) {
        let pair = core::str::from_utf8(chunk)
            .map_err(|_| PdfWasmError::signature_invalid("cms", "Invalid hex byte"))?;
        let byte = u8::from_str_radix(pair, 16)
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

fn sig_alg_identifier(sig_alg: &str, hash_alg: &str) -> Vec<u8> {
    match sig_alg {
        "ECDSA" => {
            let oid = match hash_alg {
                "SHA-384" => der_oid(&[1, 2, 840, 10045, 4, 3, 3]),
                "SHA-512" => der_oid(&[1, 2, 840, 10045, 4, 3, 4]),
                _ => der_oid(&[1, 2, 840, 10045, 4, 3, 2]),
            };
            der_seq(&[oid])
        }
        "RSA-PSS" => {
            let h_oid = digest_alg_oid(hash_alg);
            let h_alg = der_seq(&[h_oid, der_null()]);
            let mgf_alg = der_seq(&[der_oid(&[1, 2, 840, 113549, 1, 1, 8]), h_alg.clone()]);
            let salt_len = match hash_alg {
                "SHA-512" => 64u64,
                "SHA-384" => 48u64,
                _ => 32u64,
            };
            let params = der_seq(&[
                der_tlv(0xA0, &h_alg),
                der_tlv(0xA1, &mgf_alg),
                der_tlv(0xA2, &der_int_u64(salt_len)),
            ]);
            der_seq(&[der_oid(&[1, 2, 840, 113549, 1, 1, 10]), params])
        }
        _ => {
            let oid = match hash_alg {
                "SHA-384" => der_oid(&[1, 2, 840, 113549, 1, 1, 12]),
                "SHA-512" => der_oid(&[1, 2, 840, 113549, 1, 1, 13]),
                _ => der_oid(&[1, 2, 840, 113549, 1, 1, 11]),
            };
            der_seq(&[oid, der_null()])
        }
    }
}

fn format_asn1_time_iso(node: &DerNode<'_>) -> String {
    let raw = String::from_utf8_lossy(node.content);
    let b = raw.as_bytes();
    if raw.is_ascii() && node.tag == 0x17 && b.len() >= 12 {
        // UTCTime: YYMMDDHHMMSSZ
        let yy: u16 = raw[0..2].parse().unwrap_or(0);
        let year = if yy < 50 { 2000 + yy } else { 1900 + yy };
        return format!(
            "{year:04}-{}-{}T{}:{}:{}Z",
            &raw[2..4],
            &raw[4..6],
            &raw[6..8],
            &raw[8..10],
            &raw[10..12]
        );
    }
    if raw.is_ascii() && node.tag == 0x18 && b.len() >= 14 {
        // GeneralizedTime: YYYYMMDDHHMMSSZ
        return format!(
            "{}-{}-{}T{}:{}:{}Z",
            &raw[0..4],
            &raw[4..6],
            &raw[6..8],
            &raw[8..10],
            &raw[10..12],
            &raw[12..14]
        );
    }
    raw.to_string()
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
        (
            times.first().map(format_asn1_time_iso),
            times.get(1).map(format_asn1_time_iso),
        )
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
    pub visible_label: Option<String>,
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
    if let Some(ref vr) = opts.visible_rect_pt {
        if vr.width > 0.0 && vr.height > 0.0 {
            max_id += 1;
            let ap_id: PdfObjId = (max_id, 0);
            let label = opts
                .visible_label
                .as_deref()
                .or(opts.reason.as_deref())
                .unwrap_or("Digitally Signed")
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)");
            let ap_stream_bytes = format!(
                "q 0.96 0.98 1.0 rg 0 0 {:.2} {:.2} re f 0.15 0.35 0.65 RG 1 w 0.5 0.5 {:.2} {:.2} re S BT /F1 9 Tf 0.1 0.1 0.1 rg 6 {:.2} Td ({}) Tj ET Q",
                vr.width,
                vr.height,
                (vr.width - 1.0).max(1.0),
                (vr.height - 1.0).max(1.0),
                (vr.height * 0.45).max(4.0),
                label
            )
            .into_bytes();
            let mut font_res = BTreeMap::new();
            let mut f1 = BTreeMap::new();
            f1.insert("Type".to_string(), PdfObject::Name("Font".to_string()));
            f1.insert("Subtype".to_string(), PdfObject::Name("Type1".to_string()));
            f1.insert("BaseFont".to_string(), PdfObject::Name("Helvetica".to_string()));
            font_res.insert("F1".to_string(), PdfObject::Dict(f1));
            let mut resources = BTreeMap::new();
            resources.insert("Font".to_string(), PdfObject::Dict(font_res));
            let mut ap_dict = BTreeMap::new();
            ap_dict.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
            ap_dict.insert("Subtype".to_string(), PdfObject::Name("Form".to_string()));
            ap_dict.insert(
                "BBox".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Int(0),
                    PdfObject::Int(0),
                    PdfObject::Real(vr.width),
                    PdfObject::Real(vr.height),
                ]),
            );
            ap_dict.insert("Resources".to_string(), PdfObject::Dict(resources));
            ap_dict.insert("Length".to_string(), PdfObject::Int(ap_stream_bytes.len() as i64));
            modified.insert(
                ap_id,
                PdfObject::Stream {
                    dict: ap_dict,
                    data: ap_stream_bytes,
                },
            );
            let mut ap_wrap = BTreeMap::new();
            ap_wrap.insert("N".to_string(), PdfObject::Ref(ap_id.0, ap_id.1));
            widget_dict.insert("AP".to_string(), PdfObject::Dict(ap_wrap));
        }
    }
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
    let sig_alg_id = sig_alg_identifier(sig_alg, hash_alg);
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
    let Some(min_end) = hex_start.checked_add(2) else {
        return Err(PdfWasmError::signature_invalid("finalize", "Invalid byteRange"));
    };
    if hex_end <= min_end || hex_end > pdf_bytes.len() {
        return Err(PdfWasmError::signature_invalid("finalize", "Invalid byteRange"));
    }
    let hex_str = hex_encode(&content_info);
    let target_slice = &mut pdf_bytes[hex_start + 1..hex_end - 1];
    if hex_str.len() > target_slice.len() {
        return Err(PdfWasmError::signature_size_exceeded(
            content_info.len(),
            target_slice.len() / 2,
        ));
    }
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
    pub has_validation_data: bool,
    pub has_document_timestamp: bool,
    pub signed_at_iso: Option<String>,
    pub hash_algorithm: String,
    pub signature_algorithm: String,
    pub signed_attrs_set_der_hex: String,
    pub signature_bytes_hex: String,
    pub signer: Option<ParsedX509Info>,
    pub certificate_chain_der_hex: Vec<String>,
    pub dss_crls_der_hex: Vec<String>,
    pub reason: Option<String>,
}

fn extract_tst_gen_time_iso(ts_content_info_der: &[u8]) -> Option<String> {
    let ci = der_read(ts_content_info_der)?;
    let ci_parts = der_children(ci.content);
    let sd = der_read(ci_parts.get(1)?.content)?;
    let sd_parts = der_children(sd.content);
    // encapContentInfo is at index 2: SEQUENCE { oid, [0] EXPLICIT OCTET STRING }
    let eci = sd_parts.get(2)?;
    let eci_parts = der_children(eci.content);
    let e_content_wrap = eci_parts.get(1)?;
    let oct = der_read(e_content_wrap.content)?;
    if oct.tag != 0x04 {
        return None;
    }
    let tst_info = der_read(oct.content)?;
    for field in der_children(tst_info.content) {
        if field.tag == 0x18 {
            return Some(format_asn1_time_iso(&field));
        }
    }
    None
}

pub fn extract_signatures_for_verify(
    ctx: &PdfDocContext,
) -> Vec<ExtractedSignatureForVerify> {
    let mut out = Vec::new();
    let total_len = ctx.raw_bytes.len();
    let dss_dict = ctx
        .document
        .trailer
        .get("Root")
        .and_then(|o| ctx.document.resolve_dict(o))
        .and_then(|r| r.get("DSS"))
        .and_then(|o| ctx.document.resolve_dict(o));
    let has_dss = dss_dict.is_some();
    let mut dss_crls_der_hex: Vec<String> = Vec::new();
    if let Some(dss) = dss_dict {
        if let Some(PdfObject::Array(crl_refs)) = dss.get("CRLs") {
            for r in crl_refs {
                if let PdfObject::Stream { data, .. } = ctx.document.resolve(r) {
                    dss_crls_der_hex.push(hex_encode(data));
                }
            }
        }
    }
    let has_doc_ts = ctx.document.objects.values().any(|o| {
        if let PdfObject::Dict(d) = o {
            let is_dts = d.get("Type").and_then(PdfObject::as_name) == Some("DocTimeStamp")
                || d.get("SubFilter").and_then(PdfObject::as_name) == Some("ETSI.RFC3161");
            if !is_dts {
                return false;
            }
            let has_nonempty_contents = d
                .get("Contents")
                .and_then(PdfObject::as_bytes)
                .is_some_and(|b| b.iter().any(|&x| x != 0));
            let valid_br = d
                .get("ByteRange")
                .and_then(PdfObject::as_array)
                .is_some_and(|a| {
                    if a.len() != 4 {
                        return false;
                    }
                    let vals: Option<Vec<usize>> = a
                        .iter()
                        .map(|x| x.as_i64().and_then(|v| usize::try_from(v).ok()))
                        .collect();
                    if let Some(v) = vals {
                        v[0] == 0
                            && v[1] > 0
                            && v[2] > v[1]
                            && v[2].saturating_add(v[3]) <= total_len
                            && v[2].saturating_add(v[3]) + 64 >= total_len
                    } else {
                        false
                    }
                });
            has_nonempty_contents && valid_br
        } else {
            false
        }
    });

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
        let mut signed_at_iso: Option<String> = None;
        let mut hash_alg = "SHA-256".to_string();
        let mut sig_alg = "RSASSA-PKCS1-v1_5".to_string();
        let mut signed_attrs_hex = String::new();
        let mut sig_hex = String::new();
        let mut signer_info: Option<ParsedX509Info> = None;
        let mut parsed_certs: Vec<(Vec<u8>, ParsedX509Info)> = Vec::new();
        let mut cert_chain_hex: Vec<String> = Vec::new();
        let mut parse_reason: Option<String> = None;

        if let Some(ci) = der_read(&contents_bytes) {
            let ci_parts = der_children(ci.content);
            if let Some(sd_wrap) = ci_parts.get(1) {
                if let Some(sd) = der_read(sd_wrap.content) {
                    let sd_parts = der_children(sd.content);
                    for part in &sd_parts {
                        if part.tag == 0xA0 {
                            for c in der_children(part.content) {
                                cert_chain_hex.push(hex_encode(c.raw));
                                if let Ok(parsed) = parse_x509_cert_der(c.raw) {
                                    parsed_certs.push((c.raw.to_vec(), parsed));
                                }
                            }
                        } else if part.tag == 0x31 {
                            let sis = der_children(part.content);
                            if let Some(si_node) = sis.first() {
                                if si_node.tag == 0x30 {
                                    let si_fields = der_children(si_node.content);
                                    if let Some(sid_node) = si_fields.get(1) {
                                        if sid_node.tag == 0x30 {
                                            let sid_parts = der_children(sid_node.content);
                                            if let (Some(iss), Some(ser)) = (sid_parts.first(), sid_parts.get(1)) {
                                                let iss_h = hex_encode(iss.raw);
                                                let ser_h = hex_encode(ser.raw);
                                                if let Some((_, matched)) = parsed_certs.iter().find(|(_, p)| {
                                                    p.issuer_der_hex == iss_h && p.serial_der_hex == ser_h
                                                }) {
                                                    signer_info = Some(matched.clone());
                                                }
                                            }
                                        } else if (sid_node.tag == 0xA0 || sid_node.tag == 0x80)
                                            && !sid_node.content.is_empty()
                                        {
                                            for (raw_cert, parsed) in &parsed_certs {
                                                if raw_cert
                                                    .windows(sid_node.content.len())
                                                    .any(|w| w == sid_node.content)
                                                {
                                                    signer_info = Some(parsed.clone());
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    if signer_info.is_none() {
                                        signer_info = parsed_certs.first().map(|(_, p)| p.clone());
                                    }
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
                                                        if br[0] == 0
                                                            && br[1] <= br[2]
                                                            && br[0]
                                                                .checked_add(br[1])
                                                                .is_some_and(|e| e <= total_len)
                                                            && br[2]
                                                                .checked_add(br[3])
                                                                .is_some_and(|e| e <= total_len)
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
                                                    if let Some(set_n) = af.get(1) {
                                                        if let Some(ts_tok) = der_children(set_n.content).first() {
                                                            if let Some(iso) = extract_tst_gen_time_iso(ts_tok.raw) {
                                                                signed_at_iso = Some(iso);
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
            has_validation_data: has_dss,
            has_document_timestamp: has_doc_ts,
            signed_at_iso,
            hash_algorithm: hash_alg,
            signature_algorithm: sig_alg,
            signed_attrs_set_der_hex: signed_attrs_hex,
            signature_bytes_hex: sig_hex,
            signer: signer_info,
            certificate_chain_der_hex: cert_chain_hex,
            dss_crls_der_hex: dss_crls_der_hex.clone(),
            reason: parse_reason,
        });
    }
    out
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendDssOpts {
    pub certificates_der_hex: Vec<String>,
    pub ocsp_responses_der_hex: Vec<String>,
    pub crls_der_hex: Vec<String>,
    pub update_vri: Option<bool>,
}

pub fn append_dss_incremental(
    ctx: &PdfDocContext,
    opts: &AppendDssOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    if ctx.document.repaired {
        return Err(PdfWasmError::new(
            "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
            pdf_common::error::PdfDomain::Manipulate,
            true,
            "Incremental DSS update is unsupported on repaired xref tables.",
            serde_json::json!({ "reason": "repaired-xref" }),
        ));
    }
    let mut max_id = ctx
        .document
        .objects
        .keys()
        .map(|(o, _)| *o)
        .max()
        .unwrap_or(1)
        + 1;
    let mut modified: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();

    let mut make_streams = |hexes: &[String]| -> Result<Vec<PdfObject>, PdfWasmError> {
        let mut refs = Vec::new();
        for h in hexes {
            let bytes = hex_decode(h)?;
            let id = (max_id, 0);
            max_id += 1;
            modified.insert(
                id,
                PdfObject::Stream {
                    dict: BTreeMap::new(),
                    data: bytes,
                },
            );
            refs.push(PdfObject::Ref(id.0, id.1));
        }
        Ok(refs)
    };

    let cert_refs = make_streams(&opts.certificates_der_hex)?;
    let ocsp_refs = make_streams(&opts.ocsp_responses_der_hex)?;
    let crl_refs = make_streams(&opts.crls_der_hex)?;

    let existing_dss = ctx
        .document
        .trailer
        .get("Root")
        .and_then(|o| ctx.document.resolve_dict(o))
        .and_then(|r| r.get("DSS"))
        .and_then(|o| ctx.document.resolve_dict(o));

    let mut dss_dict = existing_dss.cloned().unwrap_or_default();
    dss_dict.insert("Type".to_string(), PdfObject::Name("DSS".to_string()));
    let merge_arr = |dict: &mut BTreeMap<String, PdfObject>, key: &str, add: &[PdfObject]| {
        if add.is_empty() {
            return;
        }
        let mut arr = dict
            .get(key)
            .and_then(|o| ctx.document.resolve(o).as_array())
            .map(|a| a.to_vec())
            .unwrap_or_default();
        arr.extend(add.iter().cloned());
        dict.insert(key.to_string(), PdfObject::Array(arr));
    };
    merge_arr(&mut dss_dict, "Certs", &cert_refs);
    merge_arr(&mut dss_dict, "OCSPs", &ocsp_refs);
    merge_arr(&mut dss_dict, "CRLs", &crl_refs);

    if opts.update_vri.unwrap_or(true) {
        let mut vri_dict = dss_dict
            .get("VRI")
            .and_then(|o| ctx.document.resolve_dict(o))
            .cloned()
            .unwrap_or_default();
        for obj in ctx.document.objects.values() {
            if let PdfObject::Dict(d) = obj {
                let is_sig = matches!(
                    d.get("Type").and_then(PdfObject::as_name),
                    Some("Sig" | "DocTimeStamp")
                ) || d.contains_key("SubFilter");
                if !is_sig {
                    continue;
                }
                if let Some(PdfObject::Str(contents)) = d.get("Contents") {
                    let h = sha1_upper_hex(contents);
                    let mut entry = vri_dict
                        .get(&h)
                        .and_then(PdfObject::as_dict)
                        .cloned()
                        .unwrap_or_default();
                    merge_arr(&mut entry, "Cert", &cert_refs);
                    merge_arr(&mut entry, "OCSP", &ocsp_refs);
                    merge_arr(&mut entry, "CRL", &crl_refs);
                    vri_dict.insert(h, PdfObject::Dict(entry));
                }
            }
        }
        if !vri_dict.is_empty() {
            dss_dict.insert("VRI".to_string(), PdfObject::Dict(vri_dict));
        }
    }

    let dss_id = (max_id, 0);
    max_id += 1;
    modified.insert(dss_id, PdfObject::Dict(dss_dict));

    let cat_id = ctx
        .document
        .trailer
        .get("Root")
        .and_then(PdfObject::as_ref)
        .ok_or_else(PdfWasmError::corrupt_xref)?;
    if let Some(PdfObject::Dict(cat_dict)) = ctx.document.objects.get(&cat_id) {
        let mut c2 = cat_dict.clone();
        c2.insert("DSS".to_string(), PdfObject::Ref(dss_id.0, dss_id.1));
        modified.insert(cat_id, PdfObject::Dict(c2));
    }

    Ok(write_incremental_update(
        &ctx.raw_bytes,
        ctx.document.startxref_offset.unwrap_or(0),
        ctx.document.xref_format,
        &modified,
        &ctx.document.trailer,
        max_id,
    ))
}

fn sha1_upper_hex(data: &[u8]) -> String {
    // Standard RFC 3174 SHA-1 for ISO 32000-2 / PAdES /DSS/VRI dictionary keys
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC_u32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = String::with_capacity(40);
    for word in h {
        out.push_str(&format!("{word:08X}"));
    }
    out
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareDocTimestampOpts {
    pub hash_algorithm: Option<String>,
    pub placeholder_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedDocTimestampMeta {
    pub byte_range: [usize; 4],
    pub digest_hex: String,
    pub placeholder_bytes: usize,
}

pub fn prepare_doc_timestamp_incremental(
    ctx: &PdfDocContext,
    opts: &PrepareDocTimestampOpts,
) -> Result<(Vec<u8>, PreparedDocTimestampMeta), PdfWasmError> {
    if ctx.document.repaired {
        return Err(PdfWasmError::new(
            "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
            pdf_common::error::PdfDomain::Manipulate,
            true,
            "Incremental DocTimeStamp is unsupported on repaired xref tables.",
            serde_json::json!({ "reason": "repaired-xref" }),
        ));
    }
    let hash_alg = opts.hash_algorithm.as_deref().unwrap_or("SHA-256");
    let placeholder_bytes = opts.placeholder_bytes.unwrap_or(16_384).max(4_096);
    let mut max_id = ctx
        .document
        .objects
        .keys()
        .map(|(o, _)| *o)
        .max()
        .unwrap_or(1)
        + 1;
    let mut modified: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();

    let sig_id = (max_id, 0);
    max_id += 1;
    let mut sig_dict = BTreeMap::new();
    sig_dict.insert(
        "Type".to_string(),
        PdfObject::Name("DocTimeStamp".to_string()),
    );
    sig_dict.insert(
        "Filter".to_string(),
        PdfObject::Name("Adobe.PPKLite".to_string()),
    );
    sig_dict.insert(
        "SubFilter".to_string(),
        PdfObject::Name("ETSI.RFC3161".to_string()),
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
    sig_dict.insert(
        "Contents".to_string(),
        PdfObject::Str(vec![0u8; placeholder_bytes]),
    );
    modified.insert(sig_id, PdfObject::Dict(sig_dict));

    let widget_id = (max_id, 0);
    max_id += 1;
    let mut widget_dict = BTreeMap::new();
    widget_dict.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
    widget_dict.insert("Subtype".to_string(), PdfObject::Name("Widget".to_string()));
    widget_dict.insert("FT".to_string(), PdfObject::Name("Sig".to_string()));
    widget_dict.insert("T".to_string(), PdfObject::Str(b"DocTimeStamp".to_vec()));
    widget_dict.insert("V".to_string(), PdfObject::Ref(sig_id.0, sig_id.1));
    widget_dict.insert(
        "Rect".to_string(),
        PdfObject::Array(vec![
            PdfObject::Int(0),
            PdfObject::Int(0),
            PdfObject::Int(0),
            PdfObject::Int(0),
        ]),
    );
    widget_dict.insert("F".to_string(), PdfObject::Int(132));
    modified.insert(widget_id, PdfObject::Dict(widget_dict));

    if let Some(cat_id) = ctx.document.trailer.get("Root").and_then(PdfObject::as_ref) {
        if let Some(PdfObject::Dict(cat_dict)) = ctx.document.objects.get(&cat_id) {
            let mut c2 = cat_dict.clone();
            let mut acro = c2
                .get("AcroForm")
                .and_then(|o| ctx.document.resolve_dict(o))
                .cloned()
                .unwrap_or_default();
            let mut fields = acro
                .get("Fields")
                .and_then(PdfObject::as_array)
                .map(|a| a.to_vec())
                .unwrap_or_default();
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

    let tail_start = ctx.raw_bytes.len();
    let needle_contents = b"/Contents <";
    let rel_c = pdf_bytes[tail_start..]
        .windows(needle_contents.len())
        .rposition(|w| w == needle_contents)
        .ok_or_else(|| {
            PdfWasmError::signature_invalid("timestamp", "Missing /Contents placeholder")
        })?;
    let hex_start = tail_start + rel_c + needle_contents.len() - 1;
    let hex_end = hex_start + 1 + placeholder_bytes * 2 + 1;
    let br_needle = b"/ByteRange [1000000000 1000000000 1000000000 1000000000]";
    let rel_br = pdf_bytes[tail_start..]
        .windows(br_needle.len())
        .rposition(|w| w == br_needle)
        .ok_or_else(|| {
            PdfWasmError::signature_invalid("timestamp", "Missing /ByteRange placeholder")
        })?;
    let br_start = tail_start + rel_br;

    let br0 = 0usize;
    let br1 = hex_start;
    let br2 = hex_end;
    let br3 = pdf_bytes.len() - hex_end;
    let br_formatted = format!("/ByteRange [{br0} {br1} {br2} {br3}]");
    let padded = format!("{br_formatted:<width$}", width = br_needle.len());
    pdf_bytes[br_start..br_start + br_needle.len()].copy_from_slice(padded.as_bytes());

    let digest = hash_bytes(hash_alg, &pdf_bytes[br0..br1], &pdf_bytes[br2..]);
    Ok((
        pdf_bytes,
        PreparedDocTimestampMeta {
            byte_range: [br0, br1, br2, br3],
            digest_hex: hex_encode(&digest),
            placeholder_bytes,
        },
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizeDocTimestampOpts {
    pub byte_range: [usize; 4],
    pub placeholder_bytes: usize,
    pub timestamp_token_der_hex: String,
}

pub fn finalize_doc_timestamp(
    mut pdf_bytes: Vec<u8>,
    opts: &FinalizeDocTimestampOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    let token = hex_decode(&opts.timestamp_token_der_hex)?;
    if token.len() > opts.placeholder_bytes {
        return Err(PdfWasmError::signature_size_exceeded(
            token.len(),
            opts.placeholder_bytes,
        ));
    }
    let hex_start = opts.byte_range[1];
    let hex_end = opts.byte_range[2];
    if hex_end <= hex_start + 2 || hex_end > pdf_bytes.len() {
        return Err(PdfWasmError::signature_invalid(
            "timestamp",
            "Invalid byteRange",
        ));
    }
    let hex_str = hex_encode(&token);
    let target_slice = &mut pdf_bytes[hex_start + 1..hex_end - 1];
    if hex_str.len() > target_slice.len() {
        return Err(PdfWasmError::signature_size_exceeded(
            token.len(),
            target_slice.len() / 2,
        ));
    }
    target_slice[..hex_str.len()].copy_from_slice(hex_str.as_bytes());
    Ok(pdf_bytes)
}
