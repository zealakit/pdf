use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::{PdfDomain, PdfWasmError};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::decrypt::require_permission;
use crate::fonts::{
    check_glyph_coverage_and_subset, encode_text_as_hex_gids, resolve_font_bytes,
};
use crate::inspect::PdfRectPt;
use crate::manipulate::{serialize_pdf, strip_dangerous_actions};
use crate::parser::{decode_pdf_text_string, PdfDict, PdfObjId, PdfObject};
use crate::store::PdfDocContext;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcroFormFieldMeta {
    pub name: String,
    pub kind: &'static str,
    pub page_index: usize,
    pub rect_pt: PdfRectPt,
    pub required: bool,
    pub read_only: bool,
    pub value: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillFormOpts {
    pub values: BTreeMap<String, serde_json::Value>,
    pub flatten: Option<bool>,
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
    pub strip_dangerous_actions: Option<bool>,
}

fn parse_rect(arr: Option<&[PdfObject]>) -> PdfRectPt {
    let Some(a) = arr else {
        return PdfRectPt {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
        };
    };
    if a.len() < 4 {
        return PdfRectPt {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
        };
    }
    let x0 = a[0].as_f64().unwrap_or(0.0);
    let y0 = a[1].as_f64().unwrap_or(0.0);
    let x1 = a[2].as_f64().unwrap_or(100.0);
    let y1 = a[3].as_f64().unwrap_or(20.0);
    PdfRectPt {
        x: x0.min(x1),
        y: y0.min(y1),
        width: (x1 - x0).abs().max(1.0),
        height: (y1 - y0).abs().max(1.0),
    }
}

fn classify_field_kind(dict: &PdfDict) -> &'static str {
    let ft = dict.get("FT").and_then(PdfObject::as_name).unwrap_or("");
    let ff = dict.get("Ff").and_then(PdfObject::as_i64).unwrap_or(0) as u32;
    match ft {
        "Btn" => {
            if (ff & (1 << 15)) != 0 {
                "radio"
            } else {
                "checkbox"
            }
        }
        "Ch" => {
            if (ff & (1 << 17)) != 0 {
                "dropdown"
            } else {
                "listbox"
            }
        }
        _ => {
            if (ff & (1 << 12)) != 0 {
                "multilineText"
            } else {
                "text"
            }
        }
    }
}

fn extract_options(dict: &PdfDict) -> Option<Vec<String>> {
    let arr = dict.get("Opt").and_then(PdfObject::as_array)?;
    let mut opts = Vec::with_capacity(arr.len());
    for item in arr {
        match item {
            PdfObject::Str(b) => opts.push(decode_pdf_text_string(b)),
            PdfObject::Array(pair) => {
                if let Some(b) = pair.get(1).or_else(|| pair.first()).and_then(PdfObject::as_bytes) {
                    opts.push(decode_pdf_text_string(b));
                }
            }
            _ => {}
        }
    }
    Some(opts)
}

pub fn get_form_fields(ctx: &PdfDocContext) -> Result<Vec<AcroFormFieldMeta>, PdfWasmError> {
    let model = &ctx.document;
    let Some(root_dict) = model.trailer.get("Root").and_then(|o| model.resolve_dict(o)) else {
        return Ok(Vec::new());
    };
    let Some(acro) = root_dict.get("AcroForm").and_then(|o| model.resolve_dict(o)) else {
        return Ok(Vec::new());
    };
    let Some(fields_arr) = acro.get("Fields").and_then(|o| model.resolve(o).as_array()) else {
        return Ok(Vec::new());
    };

    let mut page_by_annot: BTreeMap<PdfObjId, usize> = BTreeMap::new();
    for (pidx, p) in model.pages.iter().enumerate() {
        if let Some(pdict) = model.get_obj(p.obj_id).and_then(|o| model.resolve_dict(o)) {
            if let Some(annots) = pdict.get("Annots").and_then(|o| model.resolve(o).as_array()) {
                for a in annots {
                    if let Some(aid) = a.as_ref() {
                        page_by_annot.insert(aid, pidx);
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for fref in fields_arr {
        let Some(fid) = fref.as_ref() else { continue };
        let Some(fdict) = model.get_obj(fid).and_then(|o| model.resolve_dict(o)) else {
            continue;
        };
        let name = fdict
            .get("T")
            .and_then(|o| model.resolve(o).as_bytes())
            .map(decode_pdf_text_string)
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let kind = classify_field_kind(fdict);
        let ff = fdict.get("Ff").and_then(PdfObject::as_i64).unwrap_or(0) as u32;
        let required = (ff & 2) != 0;
        let read_only = (ff & 1) != 0;
        let rect_pt = parse_rect(fdict.get("Rect").and_then(|o| model.resolve(o).as_array()));
        let page_index = page_by_annot.get(&fid).copied().unwrap_or(0);
        let max_length = fdict
            .get("MaxLen")
            .and_then(PdfObject::as_i64)
            .and_then(|v| usize::try_from(v).ok());
        let options = extract_options(fdict);

        let value = match kind {
            "checkbox" => {
                let on = fdict.get("V").and_then(PdfObject::as_name).is_some_and(|n| n != "Off");
                serde_json::Value::Bool(on)
            }
            "listbox" => match fdict.get("V") {
                Some(PdfObject::Array(arr)) => serde_json::Value::Array(
                    arr.iter()
                        .filter_map(|x| x.as_bytes().map(|b| serde_json::Value::String(decode_pdf_text_string(b))))
                        .collect(),
                ),
                Some(PdfObject::Str(b)) => {
                    serde_json::Value::Array(vec![serde_json::Value::String(decode_pdf_text_string(b))])
                }
                _ => serde_json::Value::Array(Vec::new()),
            },
            _ => match fdict.get("V") {
                Some(PdfObject::Str(b)) => serde_json::Value::String(decode_pdf_text_string(b)),
                Some(PdfObject::Name(n)) => serde_json::Value::String(n.clone()),
                _ => serde_json::Value::String(String::new()),
            },
        };

        out.push(AcroFormFieldMeta {
            name,
            kind,
            page_index,
            rect_pt,
            required,
            read_only,
            value,
            options,
            max_length,
        });
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn apply_form_values_into(
    ctx: &PdfDocContext,
    values: &BTreeMap<String, serde_json::Value>,
    flatten: bool,
    custom_fonts: &BTreeMap<String, Vec<u8>>,
    objects: &mut BTreeMap<PdfObjId, PdfObject>,
    next_id: &mut u32,
    modified_ids: &mut BTreeSet<PdfObjId>,
) -> Result<(), PdfWasmError> {
    let model = &ctx.document;
    let root_dict = model
        .trailer
        .get("Root")
        .and_then(|o| model.resolve_dict(o))
        .ok_or_else(PdfWasmError::corrupt_xref)?;
    let acro = root_dict
        .get("AcroForm")
        .and_then(|o| model.resolve_dict(o))
        .ok_or_else(|| {
            PdfWasmError::new(
                "PDF4001_FORM_FIELD_NOT_FOUND",
                PdfDomain::Manipulate,
                true,
                "Document contains no AcroForm.",
                json!({}),
            )
        })?;

    let fields_empty = acro
        .get("Fields")
        .and_then(|o| model.resolve(o).as_array())
        .is_none_or(|a| a.is_empty());
    if acro.contains_key("XFA") && fields_empty {
        return Err(PdfWasmError::new(
            "PDF2006_XFA_UNSUPPORTED",
            PdfDomain::Parse,
            false,
            "Dynamic XFA forms without standard AcroForm widget fields are not supported.",
            json!({}),
        ));
    }

    require_permission(&ctx.security, |p| p.can_fill_forms, "fillForm")?;

    let metas = get_form_fields(ctx)?;
    let mut meta_by_name: BTreeMap<String, AcroFormFieldMeta> = BTreeMap::new();
    for m in metas {
        meta_by_name.insert(m.name.clone(), m);
    }

    let mut needed_chars = BTreeSet::new();
    needed_chars.insert(' ');
    needed_chars.insert('X');

    for (fname, val) in values {
        let Some(meta) = meta_by_name.get(fname) else {
            return Err(PdfWasmError::new(
                "PDF4001_FORM_FIELD_NOT_FOUND",
                PdfDomain::Manipulate,
                true,
                format!("AcroForm field '{fname}' not found."),
                json!({ "fieldName": fname }),
            ));
        };
        match meta.kind {
            "text" | "multilineText" => {
                let Some(s) = val.as_str() else {
                    return Err(invalid_val_err(fname, "expected string"));
                };
                if let Some(max) = meta.max_length {
                    if s.chars().count() > max {
                        return Err(invalid_val_err(fname, "exceeds maxLength"));
                    }
                }
                for ch in s.chars() {
                    needed_chars.insert(ch);
                }
            }
            "checkbox" => {
                if !val.is_boolean() {
                    return Err(invalid_val_err(fname, "expected boolean"));
                }
            }
            "radio" | "dropdown" => {
                let Some(s) = val.as_str() else {
                    return Err(invalid_val_err(fname, "expected string"));
                };
                if let Some(ref allowed) = meta.options {
                    if !allowed.iter().any(|o| o == s) {
                        return Err(invalid_val_err(fname, "value not in options"));
                    }
                }
                for ch in s.chars() {
                    needed_chars.insert(ch);
                }
            }
            "listbox" => {
                let Some(arr) = val.as_array() else {
                    return Err(invalid_val_err(fname, "expected string[]"));
                };
                for item in arr {
                    let Some(s) = item.as_str() else {
                        return Err(invalid_val_err(fname, "expected string[]"));
                    };
                    for ch in s.chars() {
                        needed_chars.insert(ch);
                    }
                }
            }
            _ => {}
        }
    }

    let font_bytes = resolve_font_bytes(custom_fonts, "default");
    let subset_font = check_glyph_coverage_and_subset(
        font_bytes,
        "default",
        &needed_chars,
        objects,
        next_id,
    )?;
    modified_ids.insert(subset_font.font_obj_id);

    if let Some(acro_ref) = root_dict.get("AcroForm").and_then(PdfObject::as_ref) {
        if let Some(PdfObject::Dict(ref mut adict)) = objects.get_mut(&acro_ref) {
            adict.insert("NeedAppearances".to_string(), PdfObject::Bool(false));
            modified_ids.insert(acro_ref);
        }
    }

    let mut flattened_draws: BTreeMap<usize, Vec<(PdfObjId, PdfRectPt)>> = BTreeMap::new();

    let field_ids: Vec<PdfObjId> = acro
        .get("Fields")
        .and_then(|o| model.resolve(o).as_array())
        .map(|arr| arr.iter().filter_map(PdfObject::as_ref).collect())
        .unwrap_or_default();

    for fid in field_ids {
        let Some(fdict_orig) = objects.get(&fid).and_then(PdfObject::as_dict).cloned() else {
            continue;
        };
        let fname = fdict_orig
            .get("T")
            .and_then(PdfObject::as_bytes)
            .map(decode_pdf_text_string)
            .unwrap_or_default();
        let Some(new_val) = values.get(&fname) else {
            continue;
        };
        let Some(meta) = meta_by_name.get(&fname) else {
            continue;
        };

        let w = meta.rect_pt.width;
        let h = meta.rect_pt.height;
        let ap_stream_text = match meta.kind {
            "checkbox" => {
                let checked = new_val.as_bool().unwrap_or(false);
                if checked {
                    format!(
                        "/Tx BMC\nq\n0 0 {w} {h} re W n\nBT\n/F1 11 Tf\n2 2 Td\n{} Tj\nET\nQ\nEMC",
                        encode_text_as_hex_gids("X", &subset_font.char_to_gid)
                    )
                } else {
                    format!("/Tx BMC\nq\n0 0 {w} {h} re W n\nQ\nEMC")
                }
            }
            "listbox" => {
                let lines: Vec<String> = new_val
                    .as_array()
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                let joined = lines.join(", ");
                format!(
                    "/Tx BMC\nq\n0 0 {w} {h} re W n\nBT\n/F1 11 Tf\n2 4 Td\n{} Tj\nET\nQ\nEMC",
                    encode_text_as_hex_gids(&joined, &subset_font.char_to_gid)
                )
            }
            _ => {
                let s = new_val.as_str().unwrap_or("");
                let y_base = (h - 11.0).max(2.0) * 0.5;
                format!(
                    "/Tx BMC\nq\n0 0 {w} {h} re W n\nBT\n/F1 11 Tf\n2 {y_base:.2} Td\n{} Tj\nET\nQ\nEMC",
                    encode_text_as_hex_gids(s, &subset_font.char_to_gid)
                )
            }
        };

        let ap_id = (*next_id, 0);
        *next_id += 1;
        let mut ap_dict = BTreeMap::new();
        ap_dict.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
        ap_dict.insert("Subtype".to_string(), PdfObject::Name("Form".to_string()));
        ap_dict.insert(
            "BBox".to_string(),
            PdfObject::Array(vec![
                PdfObject::Int(0),
                PdfObject::Int(0),
                PdfObject::Real(w),
                PdfObject::Real(h),
            ]),
        );
        ap_dict.insert(
            "Matrix".to_string(),
            PdfObject::Array(vec![
                PdfObject::Int(1),
                PdfObject::Int(0),
                PdfObject::Int(0),
                PdfObject::Int(1),
                PdfObject::Int(0),
                PdfObject::Int(0),
            ]),
        );
        let mut font_res = BTreeMap::new();
        font_res.insert(
            "F1".to_string(),
            PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
        );
        let mut res_dict = BTreeMap::new();
        res_dict.insert("Font".to_string(), PdfObject::Dict(font_res));
        ap_dict.insert("Resources".to_string(), PdfObject::Dict(res_dict));
        objects.insert(
            ap_id,
            PdfObject::Stream {
                dict: ap_dict,
                data: ap_stream_text.into_bytes(),
            },
        );
        modified_ids.insert(ap_id);

        if flatten {
            flattened_draws
                .entry(meta.page_index)
                .or_default()
                .push((ap_id, meta.rect_pt.clone()));
        } else if let Some(PdfObject::Dict(ref mut fdict)) = objects.get_mut(&fid) {
            match meta.kind {
                "checkbox" => {
                    let state = if new_val.as_bool().unwrap_or(false) {
                        "On"
                    } else {
                        "Off"
                    };
                    fdict.insert("V".to_string(), PdfObject::Name(state.to_string()));
                    fdict.insert("AS".to_string(), PdfObject::Name(state.to_string()));
                }
                "listbox" => {
                    let arr = new_val
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str().map(|s| PdfObject::Str(utf16be_pdf_str(s))))
                                .collect()
                        })
                        .unwrap_or_default();
                    fdict.insert("V".to_string(), PdfObject::Array(arr));
                }
                _ => {
                    let s = new_val.as_str().unwrap_or("");
                    fdict.insert("V".to_string(), PdfObject::Str(utf16be_pdf_str(s)));
                }
            }
            let mut ap_map = BTreeMap::new();
            ap_map.insert("N".to_string(), PdfObject::Ref(ap_id.0, 0));
            fdict.insert("AP".to_string(), PdfObject::Dict(ap_map));
            modified_ids.insert(fid);
        }
    }

    if flatten {
        for (pidx, draws) in flattened_draws {
            if let Some(page) = model.pages.get(pidx) {
                let mut append_ops = String::new();
                let mut xobj_entries = BTreeMap::new();
                for (i, (ap_id, rect)) in draws.iter().enumerate() {
                    let xname = format!("APF{pidx}_{i}");
                    xobj_entries.insert(xname.clone(), PdfObject::Ref(ap_id.0, 0));
                    append_ops.push_str(&format!(
                        "\nq\n1 0 0 1 {:.2} {:.2} cm\n/{xname} Do\nQ\n",
                        rect.x, rect.y
                    ));
                }
                let extra_stream_id = (*next_id, 0);
                *next_id += 1;
                objects.insert(
                    extra_stream_id,
                    PdfObject::Stream {
                        dict: BTreeMap::new(),
                        data: append_ops.into_bytes(),
                    },
                );
                if let Some(PdfObject::Dict(ref mut pdict)) = objects.get_mut(&page.obj_id) {
                    pdict.remove("Annots");
                    let mut existing_contents = match pdict.get("Contents").cloned() {
                        Some(PdfObject::Array(a)) => a,
                        Some(other) => vec![other],
                        None => Vec::new(),
                    };
                    existing_contents.push(PdfObject::Ref(extra_stream_id.0, 0));
                    pdict.insert("Contents".to_string(), PdfObject::Array(existing_contents));
                    let mut res = pdict
                        .get("Resources")
                        .and_then(PdfObject::as_dict)
                        .cloned()
                        .unwrap_or_default();
                    let mut xobjs = res
                        .get("XObject")
                        .and_then(PdfObject::as_dict)
                        .cloned()
                        .unwrap_or_default();
                    for (k, v) in xobj_entries {
                        xobjs.insert(k, v);
                    }
                    res.insert("XObject".to_string(), PdfObject::Dict(xobjs));
                    pdict.insert("Resources".to_string(), PdfObject::Dict(res));
                }
            }
        }
    }

    Ok(())
}

pub fn fill_form(ctx: &PdfDocContext, opts: &FillFormOpts) -> Result<Vec<u8>, PdfWasmError> {
    let model = &ctx.document;
    let mut objects = model.objects.clone();
    let trailer = model.trailer.clone();
    let mut next_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1) + 1;
    let mut modified_ids = BTreeSet::new();
    let empty_fonts = BTreeMap::new();
    let custom_fonts = opts.fonts.as_ref().unwrap_or(&empty_fonts);
    apply_form_values_into(
        ctx,
        &opts.values,
        opts.flatten.unwrap_or(false),
        custom_fonts,
        &mut objects,
        &mut next_id,
        &mut modified_ids,
    )?;
    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut objects, &trailer);
    }
    Ok(serialize_pdf(&objects, &trailer))
}

fn utf16be_pdf_str(s: &str) -> Vec<u8> {
    let mut out = vec![0xFE, 0xFF];
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

fn invalid_val_err(field: &str, reason: &str) -> PdfWasmError {
    PdfWasmError::new(
        "PDF4002_INVALID_FIELD_VALUE",
        PdfDomain::Manipulate,
        true,
        format!("Invalid value for field '{field}': {reason}"),
        json!({ "fieldName": field, "reason": reason }),
    )
}
