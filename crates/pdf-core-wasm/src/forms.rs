use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::{PdfDomain, PdfWasmError};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::decrypt::require_permission;
use crate::fonts::{
    check_glyph_coverage_and_subset_with_mode, encode_text_as_hex_gids, resolve_font_bytes,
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFormWidgetPlacementSpec {
    pub page_index: usize,
    pub rect_pt: PdfRectPt,
    pub option_value: Option<String>,
    pub background_color: Option<String>,
    pub border_color: Option<String>,
    pub border_width_pt: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFormFieldCreateSpec {
    pub name: String,
    pub kind: String,
    pub page_index: Option<usize>,
    pub rect_pt: Option<PdfRectPt>,
    pub widgets: Option<Vec<PdfFormWidgetPlacementSpec>>,
    pub required: Option<bool>,
    pub read_only: Option<bool>,
    pub default_value: Option<serde_json::Value>,
    pub options: Option<Vec<String>>,
    pub max_length: Option<usize>,
    pub font_size_pt: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFormFieldsOpts {
    pub fields: Vec<PdfFormFieldCreateSpec>,
    pub flatten: Option<bool>,
    pub subset_fonts: Option<bool>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillFormOpts {
    pub values: BTreeMap<String, serde_json::Value>,
    pub flatten: Option<bool>,
    pub subset_fonts: Option<bool>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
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
        "Sig" => "signature",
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
    subset_fonts: bool,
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
    let subset_font = check_glyph_coverage_and_subset_with_mode(
        font_bytes,
        "default",
        &needed_chars,
        objects,
        next_id,
        subset_fonts,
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

pub fn create_form_fields(
    ctx: &PdfDocContext,
    opts: &CreateFormFieldsOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_fill_forms, "createFormFields")?;
    let model = &ctx.document;
    let mut objects = model.objects.clone();
    let trailer = model.trailer.clone();
    let mut next_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1) + 1;

    let root_id = trailer
        .get("Root")
        .and_then(PdfObject::as_ref)
        .ok_or_else(PdfWasmError::corrupt_xref)?;

    let existing_inline_acro = objects
        .get(&root_id)
        .and_then(PdfObject::as_dict)
        .and_then(|r| r.get("AcroForm"))
        .and_then(PdfObject::as_dict)
        .cloned();

    let mut acro_id = objects
        .get(&root_id)
        .and_then(PdfObject::as_dict)
        .and_then(|r| r.get("AcroForm"))
        .and_then(PdfObject::as_ref);

    if acro_id.is_none() {
        let new_acro_id = (next_id, 0);
        next_id += 1;
        let mut adict = existing_inline_acro.unwrap_or_default();
        adict
            .entry("Fields".to_string())
            .or_insert_with(|| PdfObject::Array(Vec::new()));
        adict.insert("NeedAppearances".to_string(), PdfObject::Bool(false));
        objects.insert(new_acro_id, PdfObject::Dict(adict));
        if let Some(PdfObject::Dict(ref mut rdict)) = objects.get_mut(&root_id) {
            rdict.insert("AcroForm".to_string(), PdfObject::Ref(new_acro_id.0, 0));
        }
        acro_id = Some(new_acro_id);
    }

    let acro_id = acro_id.ok_or_else(PdfWasmError::corrupt_xref)?;
    let mut new_field_refs: Vec<PdfObject> = Vec::new();
    let mut page_annots_to_add: BTreeMap<usize, Vec<PdfObject>> = BTreeMap::new();
    let mut flatten_draws: BTreeMap<usize, Vec<(PdfObjId, PdfRectPt)>> = BTreeMap::new();

    for spec in &opts.fields {
        let widgets: Vec<PdfFormWidgetPlacementSpec> = if let Some(ref ws) = spec.widgets {
            if ws.is_empty() {
                return Err(invalid_val_err(&spec.name, "widgets array cannot be empty"));
            }
            ws.clone()
        } else {
            let pidx = spec.page_index.unwrap_or(0);
            let rect = spec.rect_pt.clone().unwrap_or(PdfRectPt {
                x: 72.0,
                y: 700.0,
                width: 160.0,
                height: 22.0,
            });
            vec![PdfFormWidgetPlacementSpec {
                page_index: pidx,
                rect_pt: rect,
                option_value: None,
                background_color: None,
                border_color: None,
                border_width_pt: None,
            }]
        };

        for w in &widgets {
            if w.page_index >= model.pages.len() {
                return Err(PdfWasmError::new(
                    "PDF3001_PAGE_OUT_OF_RANGE",
                    PdfDomain::Manipulate,
                    true,
                    format!("Page index {} out of range", w.page_index),
                    json!({ "pageIndex": w.page_index, "pageCount": model.pages.len() }),
                ));
            }
        }

        let mut ff: i64 = 0;
        if spec.required.unwrap_or(false) {
            ff |= 1 << 1;
        }
        if spec.read_only.unwrap_or(false) {
            ff |= 1 << 0;
        }
        let ft = match spec.kind.as_str() {
            "text" => "Tx",
            "multilineText" => {
                ff |= 1 << 12;
                "Tx"
            }
            "checkbox" => "Btn",
            "radio" => {
                ff |= (1 << 14) | (1 << 15);
                "Btn"
            }
            "dropdown" => {
                ff |= 1 << 17;
                "Ch"
            }
            "listbox" => "Ch",
            "signature" => "Sig",
            other => {
                return Err(invalid_val_err(
                    &spec.name,
                    &format!("unsupported field kind '{other}'"),
                ));
            }
        };

        let is_multi_widget = widgets.len() > 1;
        let parent_id = (next_id, 0);
        next_id += 1;

        let mut parent_dict = BTreeMap::new();
        parent_dict.insert("FT".to_string(), PdfObject::Name(ft.to_string()));
        parent_dict.insert(
            "T".to_string(),
            PdfObject::Str(utf16be_pdf_str(&spec.name)),
        );
        if ff != 0 {
            parent_dict.insert("Ff".to_string(), PdfObject::Int(ff));
        }
        if let Some(ml) = spec.max_length {
            parent_dict.insert("MaxLen".to_string(), PdfObject::Int(ml as i64));
        }
        if let Some(ref opts_list) = spec.options {
            parent_dict.insert(
                "Opt".to_string(),
                PdfObject::Array(
                    opts_list
                        .iter()
                        .map(|o| PdfObject::Str(utf16be_pdf_str(o)))
                        .collect(),
                ),
            );
        }
        if let Some(ref dv) = spec.default_value {
            match dv {
                serde_json::Value::String(s) => {
                    if ft == "Btn" {
                        parent_dict.insert("V".to_string(), PdfObject::Name(s.clone()));
                    } else {
                        parent_dict.insert("V".to_string(), PdfObject::Str(utf16be_pdf_str(s)));
                    }
                }
                serde_json::Value::Bool(b) => {
                    parent_dict.insert(
                        "V".to_string(),
                        PdfObject::Name(if *b { "Yes" } else { "Off" }.to_string()),
                    );
                }
                _ => {}
            }
        }

        let mut kid_refs = Vec::new();
        for w in &widgets {
            let w_rect = &w.rect_pt;
            let rw = if w_rect.width.is_finite() { w_rect.width.max(1.0) } else { 100.0 };
            let rh = if w_rect.height.is_finite() { w_rect.height.max(1.0) } else { 20.0 };
            let rx = if w_rect.x.is_finite() { w_rect.x } else { 0.0 };
            let ry = if w_rect.y.is_finite() { w_rect.y } else { 0.0 };
            let ap_id = (next_id, 0);
            next_id += 1;
            let bw = w.border_width_pt.filter(|v| v.is_finite()).unwrap_or(1.0).max(0.0);
            let ap_ops = format!(
                "q\n0.96 0.97 0.99 rg\n0 0 {rw:.2} {rh:.2} re f\n0.45 0.50 0.58 RG\n{bw:.2} w\n0 0 {rw:.2} {rh:.2} re S\nQ\n"
            );
            let mut ap_dict = BTreeMap::new();
            ap_dict.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
            ap_dict.insert("Subtype".to_string(), PdfObject::Name("Form".to_string()));
            ap_dict.insert(
                "BBox".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Real(0.0),
                    PdfObject::Real(0.0),
                    PdfObject::Real(rw),
                    PdfObject::Real(rh),
                ]),
            );
            objects.insert(
                ap_id,
                PdfObject::Stream {
                    dict: ap_dict,
                    data: ap_ops.into_bytes(),
                },
            );

            let mut ap_map = BTreeMap::new();
            if let Some(ref opt_val) = w.option_value {
                let mut n_sub = BTreeMap::new();
                n_sub.insert(opt_val.clone(), PdfObject::Ref(ap_id.0, 0));
                n_sub.insert("Off".to_string(), PdfObject::Ref(ap_id.0, 0));
                ap_map.insert("N".to_string(), PdfObject::Dict(n_sub));
            } else {
                ap_map.insert("N".to_string(), PdfObject::Ref(ap_id.0, 0));
            }

            let widget_rect_arr = PdfObject::Array(vec![
                PdfObject::Real(rx),
                PdfObject::Real(ry),
                PdfObject::Real(rx + rw),
                PdfObject::Real(ry + rh),
            ]);
            let page_id = model.pages[w.page_index].obj_id;

            if is_multi_widget {
                let kid_id = (next_id, 0);
                next_id += 1;
                let mut kid_dict = BTreeMap::new();
                kid_dict.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
                kid_dict.insert("Subtype".to_string(), PdfObject::Name("Widget".to_string()));
                kid_dict.insert("Parent".to_string(), PdfObject::Ref(parent_id.0, 0));
                kid_dict.insert("Rect".to_string(), widget_rect_arr);
                kid_dict.insert("P".to_string(), PdfObject::Ref(page_id.0, 0));
                kid_dict.insert("F".to_string(), PdfObject::Int(4));
                kid_dict.insert("AP".to_string(), PdfObject::Dict(ap_map));
                if let Some(ref opt_val) = w.option_value {
                    kid_dict.insert("AS".to_string(), PdfObject::Name("Off".to_string()));
                    let mut mk = BTreeMap::new();
                    mk.insert("CA".to_string(), PdfObject::Str(opt_val.as_bytes().to_vec()));
                    kid_dict.insert("MK".to_string(), PdfObject::Dict(mk));
                }
                objects.insert(kid_id, PdfObject::Dict(kid_dict));
                kid_refs.push(PdfObject::Ref(kid_id.0, 0));
                page_annots_to_add
                    .entry(w.page_index)
                    .or_default()
                    .push(PdfObject::Ref(kid_id.0, 0));
            } else {
                parent_dict.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
                parent_dict.insert("Subtype".to_string(), PdfObject::Name("Widget".to_string()));
                parent_dict.insert("Rect".to_string(), widget_rect_arr);
                parent_dict.insert("P".to_string(), PdfObject::Ref(page_id.0, 0));
                parent_dict.insert("F".to_string(), PdfObject::Int(4));
                parent_dict.insert("AP".to_string(), PdfObject::Dict(ap_map));
                page_annots_to_add
                    .entry(w.page_index)
                    .or_default()
                    .push(PdfObject::Ref(parent_id.0, 0));
            }
            flatten_draws
                .entry(w.page_index)
                .or_default()
                .push((ap_id, w_rect.clone()));
        }

        if is_multi_widget {
            parent_dict.insert("Kids".to_string(), PdfObject::Array(kid_refs));
        }
        objects.insert(parent_id, PdfObject::Dict(parent_dict));
        new_field_refs.push(PdfObject::Ref(parent_id.0, 0));
    }

    if opts.flatten.unwrap_or(false) {
        for (pidx, draws) in flatten_draws {
            if let Some(page) = model.pages.get(pidx) {
                let mut append_ops = String::new();
                let mut xobj_entries = BTreeMap::new();
                for (i, (ap_id, rect)) in draws.iter().enumerate() {
                    let xname = format!("ACF{pidx}_{i}");
                    xobj_entries.insert(xname.clone(), PdfObject::Ref(ap_id.0, 0));
                    append_ops.push_str(&format!(
                        "\nq\n1 0 0 1 {:.2} {:.2} cm\n/{xname} Do\nQ\n",
                        rect.x, rect.y
                    ));
                }
                let extra_id = (next_id, 0);
                next_id += 1;
                objects.insert(
                    extra_id,
                    PdfObject::Stream {
                        dict: BTreeMap::new(),
                        data: append_ops.into_bytes(),
                    },
                );
                let mut res = objects
                    .get(&page.obj_id)
                    .and_then(PdfObject::as_dict)
                    .and_then(|pd| pd.get("Resources"))
                    .and_then(|r| match r {
                        PdfObject::Dict(d) => Some(d.clone()),
                        PdfObject::Ref(o, g) => objects.get(&(*o, *g)).and_then(PdfObject::as_dict).cloned(),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut xobjs = res
                    .get("XObject")
                    .and_then(|x| match x {
                        PdfObject::Dict(d) => Some(d.clone()),
                        PdfObject::Ref(o, g) => objects.get(&(*o, *g)).and_then(PdfObject::as_dict).cloned(),
                        _ => None,
                    })
                    .unwrap_or_default();
                for (k, v) in xobj_entries {
                    xobjs.insert(k, v);
                }
                res.insert("XObject".to_string(), PdfObject::Dict(xobjs));
                if let Some(PdfObject::Dict(ref mut pdict)) = objects.get_mut(&page.obj_id) {
                    let mut contents = match pdict.get("Contents").cloned() {
                        Some(PdfObject::Array(a)) => a,
                        Some(other) => vec![other],
                        None => Vec::new(),
                    };
                    contents.push(PdfObject::Ref(extra_id.0, 0));
                    pdict.insert("Contents".to_string(), PdfObject::Array(contents));
                    pdict.insert("Resources".to_string(), PdfObject::Dict(res));
                }
            }
        }
    } else {
        if let Some(PdfObject::Dict(ref mut adict)) = objects.get_mut(&acro_id) {
            let mut fields = adict
                .get("Fields")
                .and_then(PdfObject::as_array)
                .map(|a| a.to_vec())
                .unwrap_or_default();
            fields.extend(new_field_refs);
            adict.insert("Fields".to_string(), PdfObject::Array(fields));
        }
        for (pidx, annots) in page_annots_to_add {
            if let Some(page) = model.pages.get(pidx) {
                let mut existing = objects
                    .get(&page.obj_id)
                    .and_then(PdfObject::as_dict)
                    .and_then(|pd| pd.get("Annots"))
                    .and_then(|a| match a {
                        PdfObject::Array(arr) => Some(arr.clone()),
                        PdfObject::Ref(o, g) => objects
                            .get(&(*o, *g))
                            .and_then(PdfObject::as_array)
                            .map(|arr| arr.to_vec()),
                        _ => None,
                    })
                    .unwrap_or_default();
                existing.extend(annots);
                if let Some(PdfObject::Dict(ref mut pdict)) = objects.get_mut(&page.obj_id) {
                    pdict.insert("Annots".to_string(), PdfObject::Array(existing));
                }
            }
        }
    }

    strip_dangerous_actions(&mut objects, &trailer);
    Ok(serialize_pdf(&objects, &trailer))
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
        opts.subset_fonts.unwrap_or(true),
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
