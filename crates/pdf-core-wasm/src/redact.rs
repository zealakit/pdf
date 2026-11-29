use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::fonts::{encode_text_as_hex_gids, SubsettedFontResult};
use crate::inspect::PdfRectPt;
use crate::parser::{decode_stream_bounded, Lexer, PdfDocumentModel, PdfObjId, PdfObject};
use crate::store::PdfDocContext;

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
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0) as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(0) as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(0) as f64 / 255.0;
        (r, g, b)
    } else {
        (0.0, 0.0, 0.0)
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

fn scrub_stream_bytes(stream: &[u8], rects: &[PdfRectPt]) -> Vec<u8> {
    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    let mut out = String::new();
    let mut ctm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut ctm_stack: Vec<[f64; 6]> = Vec::new();
    let mut tm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut font_size = 12.0_f64;
    let mut pending_path_rects: Vec<PdfRectPt> = Vec::new();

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
                    | "BDC"
                    | "BMC"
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
                match op.as_str() {
                    "q" => ctm_stack.push(ctm),
                    "Q" => {
                        if let Some(prev) = ctm_stack.pop() {
                            ctm = prev;
                        }
                    }
                    "cm" if operands.len() >= 6 => {
                        let n = operands.len();
                        let a = operands[n - 6].as_f64().unwrap_or(1.0);
                        let b = operands[n - 5].as_f64().unwrap_or(0.0);
                        let c = operands[n - 4].as_f64().unwrap_or(0.0);
                        let d = operands[n - 3].as_f64().unwrap_or(1.0);
                        let e = operands[n - 2].as_f64().unwrap_or(0.0);
                        let f = operands[n - 1].as_f64().unwrap_or(0.0);
                        ctm = [
                            a * ctm[0] + b * ctm[2],
                            a * ctm[1] + b * ctm[3],
                            c * ctm[0] + d * ctm[2],
                            c * ctm[1] + d * ctm[3],
                            e * ctm[0] + f * ctm[2] + ctm[4],
                            e * ctm[1] + f * ctm[3] + ctm[5],
                        ];
                    }
                    "BT" => tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                    "Tf" if operands.len() >= 2 => {
                        font_size = operands[operands.len() - 1].as_f64().unwrap_or(12.0).abs();
                    }
                    "Td" | "TD" if operands.len() >= 2 => {
                        let n = operands.len();
                        tm[4] += operands[n - 2].as_f64().unwrap_or(0.0) * tm[0];
                        tm[5] += operands[n - 1].as_f64().unwrap_or(0.0) * tm[3];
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
                    }
                    "Tj" | "'" | "\"" => {
                        let char_count = operands
                            .last()
                            .and_then(PdfObject::as_bytes)
                            .map(|b| b.len().max(1))
                            .unwrap_or(1) as f64;
                        let est_w = (char_count * font_size * 0.5).max(font_size);
                        let tbox = PdfRectPt {
                            x: tm[4] * ctm[0] + ctm[4],
                            y: tm[5] * ctm[3] + ctm[5],
                            width: est_w,
                            height: font_size.max(8.0),
                        };
                        if rects.iter().any(|r| rects_intersect(&tbox, r)) {
                            drop_op = true;
                        }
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
                        let est_w = (char_count.max(1) as f64 * font_size * 0.5).max(font_size);
                        let tbox = PdfRectPt {
                            x: tm[4] * ctm[0] + ctm[4],
                            y: tm[5] * ctm[3] + ctm[5],
                            width: est_w,
                            height: font_size.max(8.0),
                        };
                        if rects.iter().any(|r| rects_intersect(&tbox, r)) {
                            drop_op = true;
                        }
                    }
                    "Do" => {
                        let ibox = PdfRectPt {
                            x: ctm[4],
                            y: ctm[5],
                            width: ctm[0].hypot(ctm[1]).max(1.0),
                            height: ctm[2].hypot(ctm[3]).max(1.0),
                        };
                        if rects.iter().any(|r| rects_intersect(&ibox, r)) {
                            drop_op = true;
                        }
                    }
                    "re" if operands.len() >= 4 => {
                        let n = operands.len();
                        let rx = operands[n - 4].as_f64().unwrap_or(0.0);
                        let ry = operands[n - 3].as_f64().unwrap_or(0.0);
                        let rw = operands[n - 2].as_f64().unwrap_or(0.0);
                        let rh = operands[n - 1].as_f64().unwrap_or(0.0);
                        pending_path_rects.push(PdfRectPt {
                            x: rx * ctm[0] + ctm[4],
                            y: ry * ctm[3] + ctm[5],
                            width: rw.abs() * ctm[0].abs().max(1.0),
                            height: rh.abs() * ctm[3].abs().max(1.0),
                        });
                    }
                    "n" => {
                        pending_path_rects.clear();
                    }
                    "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" => {
                        if pending_path_rects
                            .iter()
                            .any(|pb| rects.iter().any(|r| rects_intersect(pb, r)))
                        {
                            drop_op = true;
                            out.push_str("n\n");
                        }
                        pending_path_rects.clear();
                    }
                    _ => {}
                }

                if !drop_op {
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
    out.into_bytes()
}

pub fn apply_redactions(
    ctx: &PdfDocContext,
    model: &PdfDocumentModel,
    objects: &mut BTreeMap<PdfObjId, PdfObject>,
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

    let mut total_decompressed = 0usize;
    for (pidx, reds) in by_page {
        let page = &model.pages[pidx];
        let all_rects: Vec<PdfRectPt> = reds.iter().flat_map(|r| r.rects_pt.iter().cloned()).collect();

        let mut new_stream_bytes = Vec::new();
        for (cid, sdict, raw_stream) in &page.contents {
            let decoded = decode_stream_bounded(
                sdict,
                raw_stream,
                *cid,
                &ctx.security,
                false,
                &model.limits,
                &mut total_decompressed,
            )?;
            let scrubbed = scrub_stream_bytes(&decoded, &all_rects);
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

        let kept_annots: Option<Vec<PdfObject>> = objects
            .get(&page.obj_id)
            .and_then(PdfObject::as_dict)
            .and_then(|pd| pd.get("Annots"))
            .and_then(PdfObject::as_array)
            .map(|annots| {
                annots
                    .iter()
                    .filter(|a| {
                        let rect = a
                            .as_ref()
                            .and_then(|id| objects.get(&id))
                            .and_then(PdfObject::as_dict)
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
                        match rect {
                            Some(ar) => !all_rects.iter().any(|rr| rects_intersect(&ar, rr)),
                            None => true,
                        }
                    })
                    .cloned()
                    .collect()
            });

        if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
            pd.insert(
                "Contents".to_string(),
                PdfObject::Array(vec![PdfObject::Ref(sid.0, 0)]),
            );
            if has_overlay_text {
                let mut res = pd
                    .get("Resources")
                    .and_then(PdfObject::as_dict)
                    .cloned()
                    .unwrap_or_default();
                let mut fonts = res
                    .get("Font")
                    .and_then(PdfObject::as_dict)
                    .cloned()
                    .unwrap_or_default();
                fonts.insert(
                    "F1".to_string(),
                    PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
                );
                res.insert("Font".to_string(), PdfObject::Dict(fonts));
                pd.insert("Resources".to_string(), PdfObject::Dict(res));
            }
            if let Some(kept) = kept_annots {
                if kept.is_empty() {
                    pd.remove("Annots");
                } else {
                    pd.insert("Annots".to_string(), PdfObject::Array(kept));
                }
            }
        }
    }
    Ok(())
}
