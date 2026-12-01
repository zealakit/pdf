use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};

use crate::manipulate::serialize_pdf;
use crate::parser::{parse_pdf_document, PdfObjId, PdfObject};
use crate::store::PdfDocContext;
use crate::ResolvedLimits;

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

    if let Some(root_id) = doc.trailer.get("Root").and_then(PdfObject::as_ref) {
        if let Some(PdfObject::Dict(cat)) = doc.get_obj(root_id) {
            let has_xmp = cat
                .get("Metadata")
                .map(|o| doc.resolve(o))
                .is_some_and(|o| matches!(o, PdfObject::Stream { .. }));
            if !has_xmp {
                violations.push(PdfArchivalViolation {
                    code: "missing-xmp-metadata".to_string(),
                    severity: "error".to_string(),
                    message: "Missing XMP /Metadata stream with pdfaid:part=2 conformance=B"
                        .to_string(),
                    page_index: None,
                    object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                    auto_fixable: true,
                });
            }

            let has_output_intent = cat
                .get("OutputIntents")
                .map(|o| doc.resolve(o))
                .is_some_and(|o| matches!(o, PdfObject::Array(arr) if !arr.is_empty()));
            if !has_output_intent {
                violations.push(PdfArchivalViolation {
                    code: "missing-output-intent".to_string(),
                    severity: "error".to_string(),
                    message: "Missing /OutputIntents (/GTS_PDFA1 sRGB ICC profile)".to_string(),
                    page_index: None,
                    object_ref: Some(format!("{} {} R", root_id.0, root_id.1)),
                    auto_fixable: true,
                });
            }

            if let Some(PdfObject::Dict(oa)) = cat.get("OpenAction").map(|o| doc.resolve(o)) {
                if let Some(PdfObject::Name(s)) = oa.get("S") {
                    if s == "JavaScript" || s == "Launch" {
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
            let is_font = matches!(d.get("Type"), Some(PdfObject::Name(t)) if t == "Font");
            if !is_font {
                continue;
            }
            let subtype = match d.get("Subtype") {
                Some(PdfObject::Name(s)) => s.as_str(),
                _ => "",
            };
            if subtype == "Type0" || subtype == "Type3" {
                continue;
            }
            let has_descriptor = d
                .get("FontDescriptor")
                .map(|o| doc.resolve(o))
                .is_some_and(|fd| {
                    if let PdfObject::Dict(fd_dict) = fd {
                        fd_dict.contains_key("FontFile")
                            || fd_dict.contains_key("FontFile2")
                            || fd_dict.contains_key("FontFile3")
                    } else {
                        false
                    }
                });
            if !has_descriptor {
                let base_font = match d.get("BaseFont") {
                    Some(PdfObject::Name(n)) => n.as_str(),
                    _ => "Unknown",
                };
                violations.push(PdfArchivalViolation {
                    code: "unembedded-font".to_string(),
                    severity: "error".to_string(),
                    message: format!("Font /{base_font} ({subtype}) is not embedded"),
                    page_index: None,
                    object_ref: Some(format!("{} {} R", obj_id.0, obj_id.1)),
                    auto_fixable: false,
                });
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

    let (has_meta, has_oi) = match doc.objects.get(&root_id) {
        Some(PdfObject::Dict(cat)) => (
            cat.contains_key("Metadata"),
            cat.contains_key("OutputIntents"),
        ),
        _ => (false, false),
    };

    if !has_meta {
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

    if srgb_profile && !has_oi {
        max_id += 1;
        let icc_id: PdfObjId = (max_id, 0);
        let mut icc = vec![0u8; 132];
        icc[0..4].copy_from_slice(&(132u32).to_be_bytes());
        icc[12..16].copy_from_slice(b"mntr");
        icc[16..20].copy_from_slice(b"RGB ");
        icc[20..24].copy_from_slice(b"XYZ ");
        icc[36..40].copy_from_slice(b"acsp");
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
            if let Some(names_id) = cat.get("Names").and_then(PdfObject::as_ref) {
                if let Some(PdfObject::Dict(names_dict)) = doc.objects.get_mut(&names_id) {
                    names_dict.remove("JavaScript");
                }
            }
        }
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
