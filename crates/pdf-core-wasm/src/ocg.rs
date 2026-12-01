use std::collections::BTreeSet;

use serde::Serialize;

use crate::parser::{PdfDocumentModel, PdfObjId, PdfObject};
use crate::store::PdfDocContext;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfLayerInfo {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub intent: String,
    pub page_indices: Vec<usize>,
    pub locked: bool,
}

fn decode_pdf_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let mut units = Vec::with_capacity((bytes.len() - 2) / 2);
        let mut i = 2;
        while i + 1 < bytes.len() {
            units.push(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            i += 2;
        }
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).to_string()
}

fn collect_ref_ids(doc: &PdfDocumentModel, obj: &PdfObject) -> Vec<PdfObjId> {
    let mut ids = Vec::new();
    match doc.resolve(obj) {
        PdfObject::Array(arr) => {
            for item in arr {
                if let Some(id) = item.as_ref() {
                    ids.push(id);
                }
            }
        }
        PdfObject::Ref(a, b) => ids.push((*a, *b)),
        _ => {}
    }
    ids
}

pub fn get_layers(ctx: &PdfDocContext) -> Vec<PdfLayerInfo> {
    let doc = &ctx.document;
    let Some(root_ref) = doc.trailer.get("Root").and_then(PdfObject::as_ref) else {
        return Vec::new();
    };
    let Some(PdfObject::Dict(catalog)) = doc.get_obj(root_ref) else {
        return Vec::new();
    };
    let Some(oc_props) = catalog.get("OCProperties").map(|o| doc.resolve(o)) else {
        return Vec::new();
    };
    let PdfObject::Dict(oc_props_dict) = oc_props else {
        return Vec::new();
    };

    let ocgs = oc_props_dict
        .get("OCGs")
        .map(|o| collect_ref_ids(doc, o))
        .unwrap_or_default();
    if ocgs.is_empty() {
        return Vec::new();
    }

    let mut off_set = BTreeSet::new();
    let mut locked_set = BTreeSet::new();
    let mut base_visible = true;
    if let Some(PdfObject::Dict(d_dict)) = oc_props_dict.get("D").map(|o| doc.resolve(o)) {
        if let Some(PdfObject::Name(bs)) = d_dict.get("BaseState").map(|o| doc.resolve(o)) {
            if bs == "OFF" {
                base_visible = false;
            }
        }
        if let Some(off_arr) = d_dict.get("OFF") {
            for id in collect_ref_ids(doc, off_arr) {
                off_set.insert(id);
            }
        }
        if let Some(on_arr) = d_dict.get("ON") {
            for id in collect_ref_ids(doc, on_arr) {
                off_set.remove(&id);
            }
        }
        if let Some(locked_arr) = d_dict.get("Locked") {
            for id in collect_ref_ids(doc, locked_arr) {
                locked_set.insert(id);
            }
        }
    }

    let mut out = Vec::with_capacity(ocgs.len());
    for ocg_id in ocgs {
        let Some(PdfObject::Dict(ocg_dict)) = doc.get_obj(ocg_id) else {
            continue;
        };
        let name = match ocg_dict.get("Name").map(|o| doc.resolve(o)) {
            Some(PdfObject::Str(s)) => decode_pdf_text(s),
            Some(PdfObject::Name(n)) => n.clone(),
            _ => format!("Layer {}", ocg_id.0),
        };
        let intent = match ocg_dict.get("Intent").map(|o| doc.resolve(o)) {
            Some(PdfObject::Name(n)) => n.clone(),
            Some(PdfObject::Array(arr)) => arr
                .first()
                .and_then(|o| match doc.resolve(o) {
                    PdfObject::Name(n) => Some(n.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| "View".to_string()),
            _ => "View".to_string(),
        };
        let mut page_indices = Vec::new();
        for (p_idx, page) in doc.pages.iter().enumerate() {
            if let Some(PdfObject::Dict(p_dict)) = doc.get_obj(page.obj_id) {
                if let Some(PdfObject::Dict(res)) = p_dict.get("Resources").map(|o| doc.resolve(o)) {
                    if let Some(PdfObject::Dict(props)) = res.get("Properties").map(|o| doc.resolve(o)) {
                        let referenced = props.values().any(|v| v.as_ref() == Some(ocg_id));
                        if referenced {
                            page_indices.push(p_idx);
                        }
                    }
                }
            }
        }

        let id = format!("ocg_{}_{}", ocg_id.0, ocg_id.1);
        let visible = base_visible && !off_set.contains(&ocg_id);
        let locked = locked_set.contains(&ocg_id);
        out.push(PdfLayerInfo {
            id,
            name,
            visible,
            intent,
            page_indices,
            locked,
        });
    }
    out
}

/// Resolves page `/Resources /Properties` keys (e.g. `OC1`, `L0`) that should be
/// hidden during rendering based on `hidden_layer_ids` / `visible_layer_ids`.
pub fn resolve_hidden_oc_keys_for_page(
    doc: &PdfDocumentModel,
    page_idx: usize,
    hidden_layer_ids: Option<&[String]>,
    visible_layer_ids: Option<&[String]>,
) -> BTreeSet<String> {
    let mut hidden_keys = BTreeSet::new();
    let Some(page) = doc.pages.get(page_idx) else {
        return hidden_keys;
    };
    let Some(PdfObject::Dict(p_dict)) = doc.get_obj(page.obj_id) else {
        return hidden_keys;
    };
    let Some(PdfObject::Dict(res)) = p_dict.get("Resources").map(|o| doc.resolve(o)) else {
        return hidden_keys;
    };
    let Some(PdfObject::Dict(props)) = res.get("Properties").map(|o| doc.resolve(o)) else {
        return hidden_keys;
    };

    for (key, val) in props {
        let Some(ocg_id) = val.as_ref() else {
            continue;
        };
        let layer_id = format!("ocg_{}_{}", ocg_id.0, ocg_id.1);
        let is_hidden = if let Some(vis) = visible_layer_ids {
            !vis.iter().any(|v| v == &layer_id)
        } else if let Some(hid) = hidden_layer_ids {
            hid.iter().any(|h| h == &layer_id)
        } else {
            false
        };
        if is_hidden {
            hidden_keys.insert(key.clone());
        }
    }
    hidden_keys
}
