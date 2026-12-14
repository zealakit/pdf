use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::decrypt::SecurityContext;
use crate::fonts::{encode_text_as_hex_gids, SubsettedFontResult};
use crate::inspect::PdfRectPt;
use crate::parser::{
    decode_stream_bounded, Lexer, PdfDict, PdfDocumentModel, PdfObjId, PdfObject,
};
use crate::store::PdfDocContext;
use crate::ResolvedLimits;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionInput {
    pub page_index: usize,
    pub rects_pt: Vec<PdfRectPt>,
    pub fill_color: Option<String>,
    pub overlay_text: Option<String>,
}

fn rects_intersect(a: &PdfRectPt, b: &PdfRectPt) -> bool {
    a.x < b.x + b.width
        && a.x + a.width > b.x
        && a.y < b.y + b.height
        && a.y + a.height > b.y
}

fn parse_hex_rgb(hex: &str) -> (f64, f64, f64) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.is_ascii() && clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0) as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(0) as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(0) as f64 / 255.0;
        (r, g, b)
    } else {
        (0.0, 0.0, 0.0)
    }
}

#[inline]
fn mul_mat(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn transform_rect_aabb(m: [f64; 6], x0: f64, y0: f64, x1: f64, y1: f64) -> PdfRectPt {
    let pts = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (px, py) in pts {
        let gx = px * m[0] + py * m[2] + m[4];
        let gy = px * m[1] + py * m[3] + m[5];
        if gx < min_x {
            min_x = gx;
        }
        if gy < min_y {
            min_y = gy;
        }
        if gx > max_x {
            max_x = gx;
        }
        if gy > max_y {
            max_y = gy;
        }
    }
    PdfRectPt {
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(0.0),
        height: (max_y - min_y).max(0.0),
    }
}

fn format_operand(obj: &PdfObject) -> String {
    match obj {
        PdfObject::Null => "null".to_string(),
        PdfObject::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        PdfObject::Int(i) => i.to_string(),
        PdfObject::Real(r) => {
            let s = format!("{r:.4}");
            let t = s.trim_end_matches('0').trim_end_matches('.');
            if t.is_empty() {
                "0".to_string()
            } else {
                t.to_string()
            }
        }
        PdfObject::Name(n) => format!("/{n}"),
        PdfObject::Str(bytes) => {
            let mut out = String::from("<");
            for b in bytes {
                out.push_str(&format!("{b:02X}"));
            }
            out.push('>');
            out
        }
        PdfObject::Array(arr) => {
            let parts: Vec<String> = arr.iter().map(format_operand).collect();
            format!("[{}]", parts.join(" "))
        }
        _ => String::new(),
    }
}

#[derive(Default)]
struct UsedResources {
    fonts: BTreeSet<String>,
    xobjects: BTreeSet<String>,
    ext_gstates: BTreeSet<String>,
    color_spaces: BTreeSet<String>,
    shadings: BTreeSet<String>,
    patterns: BTreeSet<String>,
    properties: BTreeSet<String>,
}

fn resolve_dict(obj: &PdfObject, objects: &BTreeMap<PdfObjId, PdfObject>) -> Option<PdfDict> {
    match obj {
        PdfObject::Dict(d) => Some(d.clone()),
        PdfObject::Ref(o, g) => objects.get(&(*o, *g)).and_then(PdfObject::as_dict).cloned(),
        _ => None,
    }
}

fn prune_resources_dict(
    res: &mut PdfDict,
    used: &UsedResources,
    objects: &BTreeMap<PdfObjId, PdfObject>,
    keep_f1: bool,
) {
    let categories: [(&str, &BTreeSet<String>, bool); 7] = [
        ("Font", &used.fonts, keep_f1),
        ("XObject", &used.xobjects, false),
        ("ExtGState", &used.ext_gstates, false),
        ("ColorSpace", &used.color_spaces, false),
        ("Shading", &used.shadings, false),
        ("Pattern", &used.patterns, false),
        ("Properties", &used.properties, false),
    ];
    for (cat, keep_set, allow_f1) in categories {
        if let Some(val) = res.get(cat).cloned() {
            if let Some(mut sub) = resolve_dict(&val, objects) {
                sub.retain(|k, _| keep_set.contains(k) || (allow_f1 && k == "F1"));
                if sub.is_empty() {
                    res.remove(cat);
                } else {
                    res.insert(cat.to_string(), PdfObject::Dict(sub));
                }
            }
        }
    }
}

struct ScrubEnv<'a> {
    objects: &'a mut BTreeMap<PdfObjId, PdfObject>,
    next_id: &'a mut u32,
    form_counter: &'a mut u32,
    limits: &'a ResolvedLimits,
    security: &'a SecurityContext,
    total_decompressed: &'a mut usize,
    rects: &'a [PdfRectPt],
    visited_forms: &'a mut BTreeSet<PdfObjId>,
}

fn resolve_page_resources(
    page_id: PdfObjId,
    objects: &BTreeMap<PdfObjId, PdfObject>,
) -> PdfDict {
    let mut chain = Vec::new();
    let mut cur = Some(page_id);
    let mut seen = BTreeSet::new();
    while let Some(id) = cur {
        if !seen.insert(id) || chain.len() >= 32 {
            break;
        }
        if let Some(pd) = objects.get(&id).and_then(PdfObject::as_dict) {
            if let Some(res_obj) = pd.get("Resources") {
                if let Some(rd) = resolve_dict(res_obj, objects) {
                    chain.push(rd);
                }
            }
            cur = pd.get("Parent").and_then(PdfObject::as_ref);
        } else {
            break;
        }
    }
    let mut merged = PdfDict::new();
    for rd in chain.into_iter().rev() {
        for (k, v) in rd {
            if let Some(sub_new) = resolve_dict(&v, objects) {
                if let Some(mut sub_existing) = merged.get(&k).and_then(|ev| resolve_dict(ev, objects)) {
                    for (sk, sv) in sub_new {
                        sub_existing.insert(sk, sv);
                    }
                    merged.insert(k, PdfObject::Dict(sub_existing));
                    continue;
                }
            }
            merged.insert(k, v);
        }
    }
    merged
}

fn resolve_page_contents(
    page_id: PdfObjId,
    objects: &BTreeMap<PdfObjId, PdfObject>,
) -> Vec<(PdfObjId, PdfDict, Vec<u8>)> {
    let mut out = Vec::new();
    let Some(contents_obj) = objects
        .get(&page_id)
        .and_then(PdfObject::as_dict)
        .and_then(|pd| pd.get("Contents"))
    else {
        return out;
    };
    let mut ids = Vec::new();
    match contents_obj {
        PdfObject::Ref(o, g) => {
            let id = (*o, *g);
            if let Some(PdfObject::Array(arr)) = objects.get(&id) {
                for item in arr {
                    if let Some(cid) = item.as_ref() {
                        ids.push(cid);
                    }
                }
            } else {
                ids.push(id);
            }
        }
        PdfObject::Array(arr) => {
            for item in arr {
                if let Some(cid) = item.as_ref() {
                    ids.push(cid);
                }
            }
        }
        _ => {}
    }
    for cid in ids {
        if let Some(PdfObject::Stream { dict, data }) = objects.get(&cid) {
            out.push((cid, dict.clone(), data.clone()));
        }
    }
    out
}

fn scrub_stream_bytes(
    stream: &[u8],
    initial_ctm: [f64; 6],
    res_dict: &mut PdfDict,
    env: &mut ScrubEnv<'_>,
    depth: usize,
) -> Result<(Vec<u8>, UsedResources), PdfWasmError> {
    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    let mut out = String::new();
    let mut ctm: [f64; 6] = initial_ctm;
    let mut ctm_stack: Vec<[f64; 6]> = Vec::new();
    let mut tm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tl: f64 = 0.0;
    let mut font_size = 12.0_f64;
    let mut pending_path_rects: Vec<PdfRectPt> = Vec::new();
    let mut used = UsedResources::default();

    while let Some(obj) = lex.parse_object(0) {
        if let PdfObject::Name(ref op) = obj {
            let is_operator = matches!(
                op.as_str(),
                "q" | "Q"
                    | "cm"
                    | "BT"
                    | "ET"
                    | "Tf"
                    | "Td"
                    | "TD"
                    | "Tm"
                    | "T*"
                    | "Tj"
                    | "TJ"
                    | "'"
                    | "\""
                    | "Do"
                    | "m"
                    | "l"
                    | "c"
                    | "v"
                    | "y"
                    | "h"
                    | "re"
                    | "S"
                    | "s"
                    | "f"
                    | "F"
                    | "f*"
                    | "B"
                    | "B*"
                    | "b"
                    | "b*"
                    | "n"
                    | "W"
                    | "W*"
                    | "rg"
                    | "RG"
                    | "g"
                    | "G"
                    | "k"
                    | "K"
                    | "cs"
                    | "CS"
                    | "sc"
                    | "SC"
                    | "scn"
                    | "SCN"
                    | "sh"
                    | "BDC"
                    | "BMC"
                    | "DP"
                    | "MP"
                    | "EMC"
                    | "w"
                    | "J"
                    | "j"
                    | "M"
                    | "d"
                    | "gs"
                    | "Tc"
                    | "Tw"
                    | "Tz"
                    | "TL"
                    | "Tr"
                    | "Ts"
            );
            if is_operator {
                let mut drop_op = false;
                let mut replacement_op: Option<&'static str> = None;
                match op.as_str() {
                    "q" => ctm_stack.push(ctm),
                    "Q" => {
                        if let Some(prev) = ctm_stack.pop() {
                            ctm = prev;
                        }
                    }
                    "cm" if operands.len() >= 6 => {
                        let n = operands.len();
                        let m = [
                            operands[n - 6].as_f64().unwrap_or(1.0),
                            operands[n - 5].as_f64().unwrap_or(0.0),
                            operands[n - 4].as_f64().unwrap_or(0.0),
                            operands[n - 3].as_f64().unwrap_or(1.0),
                            operands[n - 2].as_f64().unwrap_or(0.0),
                            operands[n - 1].as_f64().unwrap_or(0.0),
                        ];
                        ctm = mul_mat(m, ctm);
                    }
                    "BT" => {
                        tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                        tlm = tm;
                    }
                    "Tf" if operands.len() >= 2 => {
                        let n = operands.len();
                        if let PdfObject::Name(ref fname) = operands[n - 2] {
                            used.fonts.insert(fname.clone());
                        }
                        font_size = operands[n - 1].as_f64().unwrap_or(12.0).abs();
                    }
                    "TL" if !operands.is_empty() => {
                        tl = operands[operands.len() - 1].as_f64().unwrap_or(0.0);
                    }
                    "Td" if operands.len() >= 2 => {
                        let n = operands.len();
                        let tx = operands[n - 2].as_f64().unwrap_or(0.0);
                        let ty = operands[n - 1].as_f64().unwrap_or(0.0);
                        tlm = mul_mat([1.0, 0.0, 0.0, 1.0, tx, ty], tlm);
                        tm = tlm;
                    }
                    "TD" if operands.len() >= 2 => {
                        let n = operands.len();
                        let tx = operands[n - 2].as_f64().unwrap_or(0.0);
                        let ty = operands[n - 1].as_f64().unwrap_or(0.0);
                        tl = -ty;
                        tlm = mul_mat([1.0, 0.0, 0.0, 1.0, tx, ty], tlm);
                        tm = tlm;
                    }
                    "Tm" if operands.len() >= 6 => {
                        let n = operands.len();
                        tm = [
                            operands[n - 6].as_f64().unwrap_or(1.0),
                            operands[n - 5].as_f64().unwrap_or(0.0),
                            operands[n - 4].as_f64().unwrap_or(0.0),
                            operands[n - 3].as_f64().unwrap_or(1.0),
                            operands[n - 2].as_f64().unwrap_or(0.0),
                            operands[n - 1].as_f64().unwrap_or(0.0),
                        ];
                        tlm = tm;
                    }
                    "T*" => {
                        tlm = mul_mat([1.0, 0.0, 0.0, 1.0, 0.0, -tl], tlm);
                        tm = tlm;
                    }
                    "'" | "\"" => {
                        tlm = mul_mat([1.0, 0.0, 0.0, 1.0, 0.0, -tl], tlm);
                        tm = tlm;
                        let char_count = operands
                            .last()
                            .and_then(PdfObject::as_bytes)
                            .map(|b| b.len().max(1))
                            .unwrap_or(1) as f64;
                        let fs = font_size.max(1.0);
                        let est_w = (char_count * fs * 0.5).max(fs);
                        let m = mul_mat(tm, ctm);
                        let tbox = transform_rect_aabb(m, 0.0, -0.25 * fs, est_w, fs);
                        if env.rects.iter().any(|r| rects_intersect(&tbox, r)) {
                            drop_op = true;
                            replacement_op = Some("T*\n");
                        }
                        tm = mul_mat([1.0, 0.0, 0.0, 1.0, est_w, 0.0], tm);
                    }
                    "Tj" => {
                        let char_count = operands
                            .last()
                            .and_then(PdfObject::as_bytes)
                            .map(|b| b.len().max(1))
                            .unwrap_or(1) as f64;
                        let fs = font_size.max(1.0);
                        let est_w = (char_count * fs * 0.5).max(fs);
                        let m = mul_mat(tm, ctm);
                        let tbox = transform_rect_aabb(m, 0.0, -0.25 * fs, est_w, fs);
                        if env.rects.iter().any(|r| rects_intersect(&tbox, r)) {
                            drop_op = true;
                        }
                        tm = mul_mat([1.0, 0.0, 0.0, 1.0, est_w, 0.0], tm);
                    }
                    "TJ" => {
                        let char_count: usize = operands
                            .last()
                            .and_then(PdfObject::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(PdfObject::as_bytes)
                                    .map(|b| b.len())
                                    .sum()
                            })
                            .unwrap_or(1);
                        let fs = font_size.max(1.0);
                        let est_w = (char_count.max(1) as f64 * fs * 0.5).max(fs);
                        let m = mul_mat(tm, ctm);
                        let tbox = transform_rect_aabb(m, 0.0, -0.25 * fs, est_w, fs);
                        if env.rects.iter().any(|r| rects_intersect(&tbox, r)) {
                            drop_op = true;
                        }
                        tm = mul_mat([1.0, 0.0, 0.0, 1.0, est_w, 0.0], tm);
                    }
                    "Do" => {
                        let xname = operands.last().and_then(|o| match o {
                            PdfObject::Name(n) => Some(n.clone()),
                            _ => None,
                        });
                        let mut handled_form = false;
                        if let Some(ref name) = xname {
                            let xobj_ref = res_dict
                                .get("XObject")
                                .and_then(|xo| resolve_dict(xo, env.objects))
                                .and_then(|d| d.get(name).cloned());
                            if let Some(PdfObject::Ref(xid, xgen)) = xobj_ref {
                                let form_id = (xid, xgen);
                                if let Some(PdfObject::Stream { dict: fdict, data: fdata }) =
                                    env.objects.get(&form_id).cloned()
                                {
                                    let is_form = fdict
                                        .get("Subtype")
                                        .and_then(PdfObject::as_name)
                                        == Some("Form");
                                    if is_form {
                                        handled_form = true;
                                        if depth < 16 && env.visited_forms.insert(form_id) {
                                            let form_matrix = fdict
                                                .get("Matrix")
                                                .and_then(PdfObject::as_array)
                                                .filter(|a| a.len() >= 6)
                                                .map(|a| {
                                                    [
                                                        a[0].as_f64().unwrap_or(1.0),
                                                        a[1].as_f64().unwrap_or(0.0),
                                                        a[2].as_f64().unwrap_or(0.0),
                                                        a[3].as_f64().unwrap_or(1.0),
                                                        a[4].as_f64().unwrap_or(0.0),
                                                        a[5].as_f64().unwrap_or(0.0),
                                                    ]
                                                })
                                                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                                            let form_ctm = mul_mat(form_matrix, ctm);
                                            let decoded = decode_stream_bounded(
                                                &fdict,
                                                &fdata,
                                                form_id,
                                                env.security,
                                                false,
                                                env.limits,
                                                env.total_decompressed,
                                            )?;
                                            let mut form_res = fdict
                                                .get("Resources")
                                                .and_then(|r| resolve_dict(r, env.objects))
                                                .unwrap_or_else(|| res_dict.clone());
                                            let (scrubbed_form, form_used) = scrub_stream_bytes(
                                                &decoded,
                                                form_ctm,
                                                &mut form_res,
                                                env,
                                                depth + 1,
                                            )?;
                                            env.visited_forms.remove(&form_id);
                                            prune_resources_dict(
                                                &mut form_res,
                                                &form_used,
                                                env.objects,
                                                false,
                                            );
                                            let mut new_fdict = fdict;
                                            new_fdict.remove("Filter");
                                            new_fdict.remove("DecodeParms");
                                            new_fdict.remove("Length");
                                            new_fdict.insert(
                                                "Resources".to_string(),
                                                PdfObject::Dict(form_res),
                                            );
                                            let new_fid = (*env.next_id, 0);
                                            *env.next_id += 1;
                                            env.objects.insert(
                                                new_fid,
                                                PdfObject::Stream {
                                                    dict: new_fdict,
                                                    data: scrubbed_form,
                                                },
                                            );
                                            let mut xobjs = res_dict
                                                .get("XObject")
                                                .and_then(|xo| resolve_dict(xo, env.objects))
                                                .unwrap_or_default();
                                            let unique_name = format!("FmR_{}", *env.form_counter);
                                            *env.form_counter += 1;
                                            xobjs.insert(
                                                unique_name.clone(),
                                                PdfObject::Ref(new_fid.0, new_fid.1),
                                            );
                                            res_dict.insert(
                                                "XObject".to_string(),
                                                PdfObject::Dict(xobjs),
                                            );
                                            used.xobjects.insert(unique_name.clone());
                                            if let Some(last_op) = operands.last_mut() {
                                                *last_op = PdfObject::Name(unique_name);
                                            }
                                        } else {
                                            drop_op = true;
                                        }
                                    }
                                }
                            }
                        }
                        if !handled_form {
                            let ibox = transform_rect_aabb(ctm, 0.0, 0.0, 1.0, 1.0);
                            if env.rects.iter().any(|r| rects_intersect(&ibox, r)) {
                                drop_op = true;
                            } else if let Some(name) = xname {
                                used.xobjects.insert(name);
                            }
                        }
                    }
                    "re" if operands.len() >= 4 => {
                        let n = operands.len();
                        let rx = operands[n - 4].as_f64().unwrap_or(0.0);
                        let ry = operands[n - 3].as_f64().unwrap_or(0.0);
                        let rw = operands[n - 2].as_f64().unwrap_or(0.0);
                        let rh = operands[n - 1].as_f64().unwrap_or(0.0);
                        pending_path_rects.push(transform_rect_aabb(ctm, rx, ry, rx + rw, ry + rh));
                    }
                    "n" => {
                        pending_path_rects.clear();
                    }
                    "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" => {
                        if pending_path_rects
                            .iter()
                            .any(|pb| env.rects.iter().any(|r| rects_intersect(pb, r)))
                        {
                            drop_op = true;
                            replacement_op = Some("n\n");
                        }
                        pending_path_rects.clear();
                    }
                    "gs" => {
                        if let Some(PdfObject::Name(name)) = operands.last() {
                            used.ext_gstates.insert(name.clone());
                        }
                    }
                    "cs" | "CS" => {
                        if let Some(PdfObject::Name(name)) = operands.last() {
                            used.color_spaces.insert(name.clone());
                        }
                    }
                    "sh" => {
                        if let Some(PdfObject::Name(name)) = operands.last() {
                            used.shadings.insert(name.clone());
                        }
                    }
                    "scn" | "SCN" => {
                        if let Some(PdfObject::Name(name)) = operands.last() {
                            used.patterns.insert(name.clone());
                        }
                    }
                    "BDC" | "DP" if operands.len() >= 2 => {
                        if let PdfObject::Name(ref name) = operands[operands.len() - 1] {
                            used.properties.insert(name.clone());
                        }
                    }
                    _ => {}
                }

                if drop_op {
                    if let Some(rep) = replacement_op {
                        out.push_str(rep);
                    }
                } else {
                    for arg in &operands {
                        let s = format_operand(arg);
                        if !s.is_empty() {
                            out.push_str(&s);
                            out.push(' ');
                        }
                    }
                    out.push_str(op);
                    out.push('\n');
                }
                operands.clear();
                continue;
            }
        }
        operands.push(obj);
        if operands.len() > 64 {
            operands.drain(..32);
        }
    }
    Ok((out.into_bytes(), used))
}

fn push_down_inherited_resources(
    objects: &mut BTreeMap<PdfObjId, PdfObject>,
    page_ids: &[PdfObjId],
) {
    let mut resolved_pages: Vec<(PdfObjId, PdfDict)> = Vec::with_capacity(page_ids.len());
    for &pid in page_ids {
        resolved_pages.push((pid, resolve_page_resources(pid, objects)));
    }
    for (pid, res) in resolved_pages {
        if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&pid) {
            if !res.is_empty() {
                pd.insert("Resources".to_string(), PdfObject::Dict(res));
            }
        }
    }
    let pages_node_ids: Vec<PdfObjId> = objects
        .iter()
        .filter_map(|(&id, obj)| {
            let is_pages = obj
                .as_dict()
                .and_then(|d| d.get("Type"))
                .and_then(PdfObject::as_name)
                == Some("Pages");
            if is_pages { Some(id) } else { None }
        })
        .collect();
    for nid in pages_node_ids {
        if let Some(PdfObject::Dict(ref mut nd)) = objects.get_mut(&nid) {
            nd.remove("Resources");
        }
    }
}

pub fn apply_redactions(
    ctx: &PdfDocContext,
    model: &PdfDocumentModel,
    objects: &mut BTreeMap<PdfObjId, PdfObject>,
    trailer: &mut PdfDict,
    redactions: &[RedactionInput],
    subset_font: &SubsettedFontResult,
    next_id: &mut u32,
) -> Result<(), PdfWasmError> {
    let mut by_page: BTreeMap<usize, Vec<&RedactionInput>> = BTreeMap::new();
    for red in redactions {
        if red.page_index >= model.pages.len() {
            return Err(PdfWasmError::page_out_of_range(
                red.page_index,
                model.pages.len(),
            ));
        }
        by_page.entry(red.page_index).or_default().push(red);
    }

    // Push down inherited /Resources from /Pages nodes to individual pages
    // so /Pages never pins unredacted Form XObjects after page-level pruning.
    let all_page_ids: Vec<PdfObjId> = model.pages.iter().map(|p| p.obj_id).collect();
    push_down_inherited_resources(objects, &all_page_ids);

    // Strip /Info from trailer and /Metadata, /Outlines, /StructTreeRoot from /Catalog
    // so hidden document-level strings cannot leak after redaction.
    trailer.remove("Info");
    if let Some(root_id) = trailer.get("Root").and_then(PdfObject::as_ref) {
        if let Some(PdfObject::Dict(ref mut cat)) = objects.get_mut(&root_id) {
            cat.remove("Metadata");
            cat.remove("Outlines");
            cat.remove("StructTreeRoot");
        }
    }

    let mut total_decompressed = 0usize;
    let mut visited_forms = BTreeSet::new();
    let mut form_counter = 0u32;
    let mut removed_widget_refs: BTreeSet<PdfObjId> = BTreeSet::new();
    for (pidx, reds) in by_page {
        let page = &model.pages[pidx];
        let all_rects: Vec<PdfRectPt> = reds.iter().flat_map(|r| r.rects_pt.iter().cloned()).collect();

        let mut page_res = resolve_page_resources(page.obj_id, objects);
        let page_contents = resolve_page_contents(page.obj_id, objects);

        let mut new_stream_bytes = Vec::new();
        let mut page_used = UsedResources::default();
        for (cid, sdict, raw_stream) in &page_contents {
            let decoded = decode_stream_bounded(
                sdict,
                raw_stream,
                *cid,
                &ctx.security,
                false,
                &model.limits,
                &mut total_decompressed,
            )?;
            let mut env = ScrubEnv {
                objects,
                next_id,
                form_counter: &mut form_counter,
                limits: &model.limits,
                security: &ctx.security,
                total_decompressed: &mut total_decompressed,
                rects: &all_rects,
                visited_forms: &mut visited_forms,
            };
            let (scrubbed, used) = scrub_stream_bytes(
                &decoded,
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                &mut page_res,
                &mut env,
                0,
            )?;
            page_used.fonts.extend(used.fonts);
            page_used.xobjects.extend(used.xobjects);
            page_used.ext_gstates.extend(used.ext_gstates);
            page_used.color_spaces.extend(used.color_spaces);
            page_used.shadings.extend(used.shadings);
            page_used.patterns.extend(used.patterns);
            page_used.properties.extend(used.properties);
            new_stream_bytes.extend_from_slice(&scrubbed);
            new_stream_bytes.push(b'\n');
        }

        let mut overlay_ops = String::from("q\n");
        let mut has_overlay_text = false;
        for red in reds {
            let (r, g, b) = parse_hex_rgb(red.fill_color.as_deref().unwrap_or("#000000"));
            for rect in &red.rects_pt {
                overlay_ops.push_str(&format!(
                    "{r:.3} {g:.3} {b:.3} rg {:.2} {:.2} {:.2} {:.2} re f\n",
                    rect.x, rect.y, rect.width, rect.height
                ));
                if let Some(ref txt) = red.overlay_text {
                    has_overlay_text = true;
                    overlay_ops.push_str(&format!(
                        "1 1 1 rg BT /F1 8 Tf {:.2} {:.2} Td {} Tj ET\n",
                        rect.x + 2.0,
                        rect.y + (rect.height * 0.35),
                        encode_text_as_hex_gids(txt, &subset_font.char_to_gid)
                    ));
                }
            }
        }
        overlay_ops.push_str("Q\n");
        new_stream_bytes.extend_from_slice(overlay_ops.as_bytes());

        let sid = (*next_id, 0);
        *next_id += 1;
        objects.insert(
            sid,
            PdfObject::Stream {
                dict: BTreeMap::new(),
                data: new_stream_bytes,
            },
        );

        let annots_raw = objects
            .get(&page.obj_id)
            .and_then(PdfObject::as_dict)
            .and_then(|pd| pd.get("Annots"))
            .cloned();
        let annots_arr = match annots_raw {
            Some(PdfObject::Array(arr)) => Some(arr),
            Some(PdfObject::Ref(ao, ag)) => objects
                .get(&(ao, ag))
                .and_then(PdfObject::as_array)
                .map(|a| a.to_vec()),
            _ => None,
        };
        let kept_annots: Option<Vec<PdfObject>> = annots_arr.map(|annots| {
            annots
                .iter()
                .filter(|a| {
                    let annot_dict = match a {
                        PdfObject::Ref(o, g) => objects.get(&(*o, *g)).and_then(PdfObject::as_dict),
                        PdfObject::Dict(d) => Some(d),
                        _ => None,
                    };
                    let rect = annot_dict
                        .and_then(|d| d.get("Rect"))
                        .and_then(PdfObject::as_array)
                        .and_then(|arr| {
                            if arr.len() >= 4 {
                                let x0 = arr[0].as_f64().unwrap_or(0.0);
                                let y0 = arr[1].as_f64().unwrap_or(0.0);
                                let x1 = arr[2].as_f64().unwrap_or(0.0);
                                let y1 = arr[3].as_f64().unwrap_or(0.0);
                                Some(PdfRectPt {
                                    x: x0.min(x1),
                                    y: y0.min(y1),
                                    width: (x1 - x0).abs(),
                                    height: (y1 - y0).abs(),
                                })
                            } else {
                                None
                            }
                        });
                    let keep = match rect {
                        Some(ar) => !all_rects.iter().any(|rr| rects_intersect(&ar, rr)),
                        None => true,
                    };
                    if !keep {
                        if let Some(id) = a.as_ref() {
                            removed_widget_refs.insert(id);
                        }
                    }
                    keep
                })
                .cloned()
                .collect()
        });

        prune_resources_dict(&mut page_res, &page_used, objects, has_overlay_text);
        if has_overlay_text {
            let mut fonts = page_res
                .get("Font")
                .and_then(|f| resolve_dict(f, objects))
                .unwrap_or_default();
            fonts.insert(
                "F1".to_string(),
                PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
            );
            page_res.insert("Font".to_string(), PdfObject::Dict(fonts));
        }

        if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
            pd.remove("Metadata");
            pd.insert(
                "Contents".to_string(),
                PdfObject::Array(vec![PdfObject::Ref(sid.0, 0)]),
            );
            pd.insert("Resources".to_string(), PdfObject::Dict(page_res));
            if let Some(kept) = kept_annots {
                if kept.is_empty() {
                    pd.remove("Annots");
                } else {
                    pd.insert("Annots".to_string(), PdfObject::Array(kept));
                }
            }
        }
    }

    if !removed_widget_refs.is_empty() {
        if let Some(root_id) = trailer.get("Root").and_then(PdfObject::as_ref) {
            let acro_ref = objects
                .get(&root_id)
                .and_then(PdfObject::as_dict)
                .and_then(|c| c.get("AcroForm"))
                .cloned();
            match acro_ref {
                Some(PdfObject::Ref(aid, agen)) => {
                    if let Some(PdfObject::Dict(ref mut af)) = objects.get_mut(&(aid, agen)) {
                        if let Some(PdfObject::Array(ref mut fields)) = af.get_mut("Fields") {
                            fields.retain(|f| {
                                f.as_ref()
                                    .map(|id| !removed_widget_refs.contains(&id))
                                    .unwrap_or(true)
                            });
                        }
                    }
                }
                Some(PdfObject::Dict(mut af)) => {
                    if let Some(PdfObject::Array(ref mut fields)) = af.get_mut("Fields") {
                        fields.retain(|f| {
                            f.as_ref()
                                .map(|id| !removed_widget_refs.contains(&id))
                                .unwrap_or(true)
                        });
                    }
                    if let Some(PdfObject::Dict(ref mut cat)) = objects.get_mut(&root_id) {
                        cat.insert("AcroForm".to_string(), PdfObject::Dict(af));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}
