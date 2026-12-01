use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::manipulate::serialize_pdf;
use crate::parser::{parse_pdf_document, PdfObjId, PdfObject};
use crate::store::PdfDocContext;
use crate::ResolvedLimits;

const SRGB_V2_ICC: &[u8] = include_bytes!("../assets/srgb-v2.icc");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfArchivalViolation {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub page_index: Option<usize>,
    pub object_ref: Option<String>,
    pub auto_fixable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfArchivalReport {
    pub profile: String,
    pub compliant: bool,
    pub violations: Vec<PdfArchivalViolation>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertPdfAOpts {
    pub profile: Option<String>,
    pub srgb_profile: Option<bool>,
    pub strip_disallowed_actions: Option<bool>,
}

fn is_disallowed_action_name(s: &str) -> bool {
    matches!(
        s,
        "JavaScript" | "Launch" | "Sound" | "Movie" | "ResetForm" | "ImportData" | "SubmitForm"
    )
}

fn has_valid_pdfa_xmp(stream_data: &[u8]) -> bool {
    let Ok(xml) = std::str::from_utf8(stream_data) else {
        return false;
    };
    let has_part = xml.contains("<pdfaid:part>2</pdfaid:part>")
        || xml.contains("pdfaid:part=\"2\"")
        || xml.contains("pdfaid:part='2'");
    let has_conf = xml.contains("<pdfaid:conformance>B</pdfaid:conformance>")
        || xml.contains("<pdfaid:conformance>A</pdfaid:conformance>")
        || xml.contains("<pdfaid:conformance>U</pdfaid:conformance>")
        || xml.contains("pdfaid:conformance=\"B\"")
        || xml.contains("pdfaid:conformance=\"A\"")
        || xml.contains("pdfaid:conformance=\"U\"");
    has_part && has_conf
}

fn has_valid_output_intent(doc: &crate::parser::PdfDocumentModel, cat: &BTreeMap<String, PdfObject>) -> bool {
    let Some(PdfObject::Array(arr)) = cat.get("OutputIntents").map(|o| doc.resolve(o)) else {
        return false;
    };
    arr.iter().any(|item| {
        let PdfObject::Dict(oi) = doc.resolve(item) else {
            return false;
        };
        if oi.get("S").and_then(PdfObject::as_name) != Some("GTS_PDFA1") {
            return false;
        }
        let Some(PdfObject::Stream { dict, data }) = oi.get("DestOutputProfile").map(|o| doc.resolve(o))
        else {
            return false;
        };
        let n_ok = dict
            .get("N")
            .and_then(PdfObject::as_i64)
            .is_some_and(|n| matches!(n, 1 | 3 | 4));
        let icc_ok = data.len() >= 128 && &data[36..40] == b"acsp";
        n_ok && icc_ok
    })
}

fn font_has_embedded_program(
    doc: &crate::parser::PdfDocumentModel,
    font_dict: &BTreeMap<String, PdfObject>,
) -> bool {
    let subtype = font_dict.get("Subtype").and_then(PdfObject::as_name).unwrap_or("");
    if subtype == "Type3" {
        return true;
    }
    if subtype == "Type0" {
        let Some(PdfObject::Array(descendants)) =
            font_dict.get("DescendantFonts").map(|o| doc.resolve(o))
        else {
            return false;
        };
        return !descendants.is_empty()
            && descendants.iter().all(|d| {
                let PdfObject::Dict(cid_dict) = doc.resolve(d) else {
                    return false;
                };
                cid_dict
                    .get("FontDescriptor")
                    .map(|o| doc.resolve(o))
                    .is_some_and(|fd| {
                        matches!(
                            fd,
                            PdfObject::Dict(fd_dict)
                                if fd_dict.contains_key("FontFile")
                                    || fd_dict.contains_key("FontFile2")
                                    || fd_dict.contains_key("FontFile3")
                        )
                    })
            });
    }
    font_dict
        .get("FontDescriptor")
        .map(|o| doc.resolve(o))
        .is_some_and(|fd| {
            matches!(
                fd,
                PdfObject::Dict(fd_dict)
                    if fd_dict.contains_key("FontFile")
                        || fd_dict.contains_key("FontFile2")
                        || fd_dict.contains_key("FontFile3")
            )
        })
}

pub fn validate_pdf_archival(ctx: &PdfDocContext, profile: Option<&str>) -> PdfArchivalReport {
    let prof = profile.unwrap_or("PDF/A-2b").to_string();
    let doc = &ctx.document;
    let mut violations = Vec::new();

    if doc.trailer.contains_key("Encrypt") {
        violations.push(PdfArchivalViolation {
            code: "encryption-prohibited".to_string(),
            severity: "error".to_string(),
            message: "PDF/A prohibits document encryption (/Encrypt)".to_string(),
            page_index: None,
            object_ref: None,
            auto_fixable: false,
        });
    }

    let has_trailer_id = doc
        .trailer
        .get("ID")
        .and_then(PdfObject::as_array)
        .is_some_and(|arr| arr.len() >= 2);
    if !has_trailer_id {
        violations.push(PdfArchivalViolation {
            code: "missing-trailer-id".to_string(),
            severity: "error".to_string(),
            message: "Trailer /ID array with two file identifiers is required by PDF/A".to_string(),
            page_index: None,
            object_ref: None,
            auto_fixable: true,
        });
    }

    if let Some(root_id) = doc.trailer.get("Root").and_then(PdfObject::as_ref) {
        if let Some(PdfObject::Dict(cat)) = doc.get_obj(root_id) {
            let xmp_ok = cat
                .get("Metadata")
                .map(|o| doc.resolve(o))
                .is_some_and(|o| match o {
                    PdfObject::Stream { data, .. } => has_valid_pdfa_xmp(data),
                    _ => false,
                });
            if !xmp_ok {
                violations.push(PdfArchivalViolation {
                    code: "missing-xmp-metadata".to_string(),
                    severity: "error".to_string(),
                    message: "Missing or invalid XMP /Metadata stream with pdfaid:part=2 conformance=B"
                        .to_string(),
                    page_index: None,
                    object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                    auto_fixable: true,
                });
            }

            if !has_valid_output_intent(doc, cat) {
                violations.push(PdfArchivalViolation {
                    code: "missing-output-intent".to_string(),
                    severity: "error".to_string(),
                    message: "Missing or invalid /OutputIntents (/GTS_PDFA1 with embedded ICC profile)"
                        .to_string(),
                    page_index: None,
                    object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                    auto_fixable: true,
                });
            }

            if let Some(PdfObject::Dict(oa)) = cat.get("OpenAction").map(|o| doc.resolve(o)) {
                if let Some(PdfObject::Name(s)) = oa.get("S") {
                    if is_disallowed_action_name(s) {
                        violations.push(PdfArchivalViolation {
                            code: "disallowed-action".to_string(),
                            severity: "error".to_string(),
                            message: format!("Catalog OpenAction /{s} is prohibited in PDF/A"),
                            page_index: None,
                            object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                            auto_fixable: true,
                        });
                    }
                }
            }
            if cat.contains_key("AA") {
                violations.push(PdfArchivalViolation {
                    code: "disallowed-action".to_string(),
                    severity: "error".to_string(),
                    message: "Catalog additional-actions (/AA) are prohibited in PDF/A".to_string(),
                    page_index: None,
                    object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                    auto_fixable: true,
                });
            }
            if let Some(PdfObject::Dict(names)) = cat.get("Names").map(|o| doc.resolve(o)) {
                if names.contains_key("JavaScript") {
                    violations.push(PdfArchivalViolation {
                        code: "disallowed-javascript".to_string(),
                        severity: "error".to_string(),
                        message: "Catalog /Names /JavaScript is prohibited in PDF/A".to_string(),
                        page_index: None,
                        object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                        auto_fixable: true,
                    });
                }
            }
        }
    }

    for (obj_id, obj) in &doc.objects {
        if let PdfObject::Dict(d) = obj {
            let obj_type = d.get("Type").and_then(PdfObject::as_name);
            if obj_type == Some("Font") {
                if !font_has_embedded_program(doc, d) {
                    let subtype = d.get("Subtype").and_then(PdfObject::as_name).unwrap_or("");
                    let base_font = d.get("BaseFont").and_then(PdfObject::as_name).unwrap_or("Unknown");
                    violations.push(PdfArchivalViolation {
                        code: "unembedded-font".to_string(),
                        severity: "error".to_string(),
                        message: format!("Font /{base_font} ({subtype}) is not embedded"),
                        page_index: None,
                        object_ref: Some(format!("{} {} R", obj_id.0, obj_id.1)),
                        auto_fixable: false,
                    });
                }
            } else {
                if d.contains_key("AA") && (obj_type == Some("Page") || obj_type == Some("Annot")) {
                    violations.push(PdfArchivalViolation {
                        code: "disallowed-action".to_string(),
                        severity: "error".to_string(),
                        message: "Page or annotation additional-actions (/AA) prohibited in PDF/A".to_string(),
                        page_index: None,
                        object_ref: Some(format!("{} {} R", obj_id.0, obj_id.1)),
                        auto_fixable: true,
                    });
                }
                if let Some(PdfObject::Dict(act)) = d.get("A").map(|o| doc.resolve(o)) {
                    if let Some(PdfObject::Name(s)) = act.get("S") {
                        if is_disallowed_action_name(s) {
                            violations.push(PdfArchivalViolation {
                                code: "disallowed-action".to_string(),
                                severity: "error".to_string(),
                                message: format!("Annotation action /{s} is prohibited in PDF/A"),
                                page_index: None,
                                object_ref: Some(format!("{} {} R", obj_id.0, obj_id.1)),
                                auto_fixable: true,
                            });
                        }
                    }
                }
            }
        }
    }

    PdfArchivalReport {
        profile: prof,
        compliant: violations.iter().all(|v| v.severity != "error"),
        violations,
    }
}

fn build_pdfa_2b_xmp_bytes() -> Vec<u8> {
    let xmp = concat!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
        "  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
        "    <rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\">\n",
        "      <pdfaid:part>2</pdfaid:part>\n",
        "      <pdfaid:conformance>B</pdfaid:conformance>\n",
        "    </rdf:Description>\n",
        "  </rdf:RDF>\n",
        "</x:xmpmeta>\n",
        "<?xpacket end=\"w\"?>\n"
    );
    xmp.as_bytes().to_vec()
}

pub fn convert_to_pdf_a(
    ctx: &PdfDocContext,
    opts: &ConvertPdfAOpts,
) -> Result<(Vec<u8>, PdfArchivalReport), PdfWasmError> {
    let initial = validate_pdf_archival(ctx, opts.profile.as_deref());
    let non_fixable: Vec<&PdfArchivalViolation> = initial
        .violations
        .iter()
        .filter(|v| v.severity == "error" && !v.auto_fixable)
        .collect();
    if let Some(first) = non_fixable.first() {
        return Err(PdfWasmError::archival_violation(
            &first.code,
            non_fixable.len(),
            &first.message,
        ));
    }

    let mut doc = ctx.document.clone();
    let mut max_id = doc.objects.keys().map(|k| k.0).max().unwrap_or(0);
    let root_id = doc
        .trailer
        .get("Root")
        .and_then(PdfObject::as_ref)
        .ok_or_else(|| PdfWasmError::archival_violation("missing-catalog", 1, "Missing /Root catalog"))?;

    let strip_actions = opts.strip_disallowed_actions.unwrap_or(true);
    let srgb_profile = opts.srgb_profile.unwrap_or(true);

    let mut xmp_id_opt: Option<PdfObjId> = None;
    let mut oi_id_opt: Option<PdfObjId> = None;

    let (has_valid_meta, has_valid_oi) = match doc.objects.get(&root_id) {
        Some(PdfObject::Dict(cat)) => (
            cat.get("Metadata")
                .map(|o| doc.resolve(o))
                .is_some_and(|o| matches!(o, PdfObject::Stream { data, .. } if has_valid_pdfa_xmp(data))),
            has_valid_output_intent(&doc, cat),
        ),
        _ => (false, false),
    };

    if !has_valid_meta {
        max_id += 1;
        let xmp_id: PdfObjId = (max_id, 0);
        let mut xmp_dict = BTreeMap::new();
        xmp_dict.insert("Type".to_string(), PdfObject::Name("Metadata".to_string()));
        xmp_dict.insert("Subtype".to_string(), PdfObject::Name("XML".to_string()));
        let xmp_bytes = build_pdfa_2b_xmp_bytes();
        xmp_dict.insert("Length".to_string(), PdfObject::Int(xmp_bytes.len() as i64));
        doc.objects.insert(
            xmp_id,
            PdfObject::Stream {
                dict: xmp_dict,
                data: xmp_bytes,
            },
        );
        xmp_id_opt = Some(xmp_id);
    }

    if srgb_profile && !has_valid_oi {
        max_id += 1;
        let icc_id: PdfObjId = (max_id, 0);
        let icc = SRGB_V2_ICC.to_vec();
        let mut icc_dict = BTreeMap::new();
        icc_dict.insert("N".to_string(), PdfObject::Int(3));
        icc_dict.insert("Length".to_string(), PdfObject::Int(icc.len() as i64));
        doc.objects.insert(
            icc_id,
            PdfObject::Stream {
                dict: icc_dict,
                data: icc,
            },
        );

        max_id += 1;
        let oi_id: PdfObjId = (max_id, 0);
        let mut oi_dict = BTreeMap::new();
        oi_dict.insert("Type".to_string(), PdfObject::Name("OutputIntent".to_string()));
        oi_dict.insert("S".to_string(), PdfObject::Name("GTS_PDFA1".to_string()));
        oi_dict.insert(
            "OutputConditionIdentifier".to_string(),
            PdfObject::Str(b"sRGB IEC61966-2.1".to_vec()),
        );
        oi_dict.insert(
            "RegistryName".to_string(),
            PdfObject::Str(b"http://www.color.org".to_vec()),
        );
        oi_dict.insert(
            "DestOutputProfile".to_string(),
            PdfObject::Ref(icc_id.0, icc_id.1),
        );
        doc.objects.insert(oi_id, PdfObject::Dict(oi_dict));
        oi_id_opt = Some(oi_id);
    }

    let mut names_ref_id: Option<PdfObjId> = None;
    if let Some(PdfObject::Dict(cat)) = doc.objects.get_mut(&root_id) {
        if let Some(xmp_id) = xmp_id_opt {
            cat.insert(
                "Metadata".to_string(),
                PdfObject::Ref(xmp_id.0, xmp_id.1),
            );
        }
        if let Some(oi_id) = oi_id_opt {
            cat.insert(
                "OutputIntents".to_string(),
                PdfObject::Array(vec![PdfObject::Ref(oi_id.0, oi_id.1)]),
            );
        }
        if strip_actions {
            cat.remove("OpenAction");
            cat.remove("AA");
            if let Some(PdfObject::Dict(inline_names)) = cat.get_mut("Names") {
                inline_names.remove("JavaScript");
            } else if let Some(nid) = cat.get("Names").and_then(PdfObject::as_ref) {
                names_ref_id = Some(nid);
            }
        }
    }
    if let Some(nid) = names_ref_id {
        if let Some(PdfObject::Dict(names_dict)) = doc.objects.get_mut(&nid) {
            names_dict.remove("JavaScript");
        }
    }
    if strip_actions {
        let disallowed_act_ids: Vec<PdfObjId> = doc
            .objects
            .iter()
            .filter_map(|(&oid, obj)| {
                if let PdfObject::Dict(d) = obj {
                    if let Some(PdfObject::Dict(act)) = d.get("A").map(|o| doc.resolve(o)) {
                        if act
                            .get("S")
                            .and_then(PdfObject::as_name)
                            .is_some_and(is_disallowed_action_name)
                        {
                            return Some(oid);
                        }
                    }
                }
                None
            })
            .collect();
        for oid in &disallowed_act_ids {
            if let Some(PdfObject::Dict(d)) = doc.objects.get_mut(oid) {
                d.remove("A");
            }
        }
        for obj in doc.objects.values_mut() {
            if let PdfObject::Dict(d) = obj {
                let obj_type = d.get("Type").and_then(PdfObject::as_name);
                if obj_type == Some("Page") || obj_type == Some("Annot") {
                    d.remove("AA");
                }
            }
        }
    }

    let has_trailer_id = doc
        .trailer
        .get("ID")
        .and_then(PdfObject::as_array)
        .is_some_and(|arr| arr.len() >= 2);
    if !has_trailer_id {
        let mut h = Sha256::new();
        h.update(b"PDFA-2B-ID:");
        h.update((doc.objects.len() as u64).to_be_bytes());
        h.update((root_id.0 as u64).to_be_bytes());
        let id_digest: Vec<u8> = h.finalize()[..16].to_vec();
        doc.trailer.insert(
            "ID".to_string(),
            PdfObject::Array(vec![
                PdfObject::Str(id_digest.clone()),
                PdfObject::Str(id_digest),
            ]),
        );
    }

    let serialized = serialize_pdf(&doc.objects, &doc.trailer);
    let (reparsed, reparsed_sec) = parse_pdf_document(&serialized, None, &ResolvedLimits::default())?;
    let reparsed_ctx = PdfDocContext {
        raw_bytes: serialized.clone(),
        document: reparsed,
        security: reparsed_sec,
    };
    let final_report = validate_pdf_archival(&reparsed_ctx, opts.profile.as_deref());
    Ok((serialized, final_report))
}
