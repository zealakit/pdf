use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};

use crate::edits::build_image_xobject;
use crate::fonts::{
    check_glyph_coverage_and_subset_with_mode, encode_text_as_hex_gids, measure_text_pt,
    resolve_font_bytes,
};
use crate::generate::{
    GeneratePdfInput, MarginsPt, PdfBlockInput, PdfPatternSpec, PdfShadingSpec, PdfVectorDrawOp,
};
use crate::manipulate::serialize_pdf;
use crate::parser::{PdfObjId, PdfObject};

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTextRunInput {
    pub text: String,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikeout: Option<bool>,
    pub code: Option<bool>,
    pub font_size_pt: Option<f64>,
    pub color: Option<String>,
    pub background_color: Option<String>,
    pub font_name: Option<String>,
    pub link_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPaginationPolicyInput {
    pub keep_together: Option<bool>,
    pub keep_with_next: Option<bool>,
    pub break_before: Option<String>,
    pub break_after: Option<String>,
    pub orphans: Option<usize>,
    pub widows: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTableColumnInput {
    pub key: Option<String>,
    pub header: String,
    pub width_pt: Option<f64>,
    pub min_width_pt: Option<f64>,
    pub weight: Option<f64>,
    pub align: Option<String>,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTableCellInput {
    pub text: Option<String>,
    pub runs: Option<Vec<PdfTextRunInput>>,
    pub col_span: Option<usize>,
    pub row_span: Option<usize>,
    pub align: Option<String>,
    pub background_color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfListItemInput {
    pub text: Option<String>,
    pub runs: Option<Vec<PdfTextRunInput>>,
    pub indent_level: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationWarning {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratePdfMeta {
    pub page_count: usize,
    pub warnings: Vec<PaginationWarning>,
}

#[derive(Debug, Clone)]
struct ImagePlacement {
    page_idx: usize,
    name: String,
    obj_id: PdfObjId,
}

#[derive(Debug, Clone)]
struct LinkRect {
    page_idx: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    url: String,
}

#[derive(Debug, Clone)]
struct StyledLineSegment {
    text: String,
    font_size: f64,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
    color: (f64, f64, f64),
    bg_color: Option<(f64, f64, f64)>,
    link_url: Option<String>,
    width_pt: f64,
}

#[derive(Debug, Clone)]
struct StyledLine {
    segments: Vec<StyledLineSegment>,
    height_pt: f64,
    width_pt: f64,
}

pub fn parse_css_color(raw: Option<&str>, default: (f64, f64, f64)) -> (f64, f64, f64) {
    let Some(s) = raw.map(str::trim) else {
        return default;
    };
    if let Some(hex) = s.strip_prefix('#') {
        if hex.is_ascii() && hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).unwrap_or(0) * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).unwrap_or(0) * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).unwrap_or(0) * 17;
            return (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
        }
        if hex.is_ascii() && hex.len() >= 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
            return (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
        }
    }
    match s.to_ascii_lowercase().as_str() {
        "black" => (0.0, 0.0, 0.0),
        "white" => (1.0, 1.0, 1.0),
        "red" => (0.86, 0.15, 0.15),
        "blue" => (0.14, 0.39, 0.92),
        "green" => (0.09, 0.64, 0.29),
        "gray" | "grey" => (0.42, 0.45, 0.50),
        _ => default,
    }
}

fn collect_block_chars(block: &PdfBlockInput, needed: &mut BTreeSet<char>) -> Result<(), PdfWasmError> {
    match block {
        PdfBlockInput::Heading { text, runs, .. }
        | PdfBlockInput::Paragraph { text, runs, .. } => {
            for ch in text.chars() {
                needed.insert(ch);
            }
            if let Some(rs) = runs {
                for r in rs {
                    for ch in r.text.chars() {
                        needed.insert(ch);
                    }
                }
            }
        }
        PdfBlockInput::Blockquote { text, runs, .. } => {
            if let Some(t) = text {
                for ch in t.chars() {
                    needed.insert(ch);
                }
            }
            if let Some(rs) = runs {
                for r in rs {
                    for ch in r.text.chars() {
                        needed.insert(ch);
                    }
                }
            }
        }
        PdfBlockInput::CodeBlock { code, .. } => {
            for ch in code.chars() {
                needed.insert(ch);
            }
        }
        PdfBlockInput::List { ordered, items, .. } => {
            if *ordered {
                needed.insert('.');
            } else {
                needed.insert('-');
            }
            for item in items {
                if let Some(ref t) = item.text {
                    for ch in t.chars() {
                        needed.insert(ch);
                    }
                }
                if let Some(ref rs) = item.runs {
                    for r in rs {
                        for ch in r.text.chars() {
                            needed.insert(ch);
                        }
                    }
                }
            }
        }
        PdfBlockInput::Box { children, .. } => {
            for c in children {
                collect_block_chars(c, needed)?;
            }
        }
        PdfBlockInput::KeyValue { items, .. } => {
            for kv in items {
                for ch in kv.key.chars().chain(": ".chars()).chain(kv.value.chars()) {
                    needed.insert(ch);
                }
            }
        }
        PdfBlockInput::Table {
            headers,
            rows,
            columns,
            rich_rows,
            ..
        } => {
            for h in headers {
                for ch in h.chars() {
                    needed.insert(ch);
                }
            }
            if let Some(cols) = columns {
                for c in cols {
                    for ch in c.header.chars() {
                        needed.insert(ch);
                    }
                }
            }
            for row in rows {
                for cell in row {
                    for ch in cell.chars() {
                        needed.insert(ch);
                    }
                }
            }
            if let Some(rrows) = rich_rows {
                for row in rrows {
                    for cell in row {
                        match cell {
                            serde_json::Value::String(s) => {
                                for ch in s.chars() {
                                    needed.insert(ch);
                                }
                            }
                            serde_json::Value::Object(map) => {
                                if let Some(s) = map.get("text").and_then(|v| v.as_str()) {
                                    for ch in s.chars() {
                                        needed.insert(ch);
                                    }
                                }
                                if let Some(arr) = map.get("runs").and_then(|v| v.as_array()) {
                                    for item in arr {
                                        if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                                            for ch in t.chars() {
                                                needed.insert(ch);
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        PdfBlockInput::Image {
            bytes_len,
            width_pt,
            ..
        } => {
            if *bytes_len == 0 && *width_pt <= 0.0 {
                return Err(PdfWasmError::generate_spec_invalid("image"));
            }
        }
        PdfBlockInput::Vector { .. }
        | PdfBlockInput::HorizontalRule { .. }
        | PdfBlockInput::PageBreak => {}
    }
    Ok(())
}

fn wrap_runs_into_lines(
    runs: &[PdfTextRunInput],
    default_font_size: f64,
    line_height_mult: f64,
    max_width: f64,
    char_to_gid: &BTreeMap<char, u16>,
    widths: &BTreeMap<u16, u16>,
) -> Vec<StyledLine> {
    let mut lines: Vec<StyledLine> = Vec::new();
    let mut cur_segments: Vec<StyledLineSegment> = Vec::new();
    let mut cur_width = 0.0_f64;
    let mut cur_max_fs = default_font_size;

    let flush_line = |segs: &mut Vec<StyledLineSegment>,
                      w: &mut f64,
                      max_fs: &mut f64,
                      out: &mut Vec<StyledLine>| {
        out.push(StyledLine {
            segments: core::mem::take(segs),
            height_pt: *max_fs * line_height_mult,
            width_pt: *w,
        });
        *w = 0.0;
        *max_fs = default_font_size;
    };

    for run in runs {
        let fs = run.font_size_pt.unwrap_or(default_font_size);
        let bold = run.bold.unwrap_or(false);
        let italic = run.italic.unwrap_or(false);
        let underline = run.underline.unwrap_or(false);
        let strikeout = run.strikeout.unwrap_or(false);
        let code = run.code.unwrap_or(false);
        let color = parse_css_color(run.color.as_deref(), (0.07, 0.09, 0.15));
        let bg_color = run
            .background_color
            .as_deref()
            .map(|c| parse_css_color(Some(c), (0.95, 0.96, 0.98)))
            .or(if code { Some((0.94, 0.95, 0.97)) } else { None });

        for (p_idx, para) in run.text.split('\n').enumerate() {
            if p_idx > 0 {
                flush_line(&mut cur_segments, &mut cur_width, &mut cur_max_fs, &mut lines);
            }
            let mut seg_text = String::new();
            for word in para.split_inclusive(' ') {
                let word_w = measure_text_pt(word, fs, char_to_gid, widths);
                if cur_width + word_w > max_width && (!seg_text.is_empty() || !cur_segments.is_empty()) {
                    if !seg_text.is_empty() {
                        let sw = measure_text_pt(&seg_text, fs, char_to_gid, widths);
                        cur_segments.push(StyledLineSegment {
                            text: core::mem::take(&mut seg_text),
                            font_size: fs,
                            bold,
                            italic,
                            underline,
                            strikeout,
                            color,
                            bg_color,
                            link_url: run.link_url.clone(),
                            width_pt: sw,
                        });
                        cur_width += sw;
                    }
                    flush_line(&mut cur_segments, &mut cur_width, &mut cur_max_fs, &mut lines);
                }
                seg_text.push_str(word.trim_end_matches('\r'));
                cur_width += word_w;
                cur_max_fs = cur_max_fs.max(fs);
            }
            if !seg_text.is_empty() {
                let sw = measure_text_pt(&seg_text, fs, char_to_gid, widths);
                cur_segments.push(StyledLineSegment {
                    text: seg_text,
                    font_size: fs,
                    bold,
                    italic,
                    underline,
                    strikeout,
                    color,
                    bg_color,
                    link_url: run.link_url.clone(),
                    width_pt: sw,
                });
            }
        }
    }

    if !cur_segments.is_empty() || lines.is_empty() {
        flush_line(&mut cur_segments, &mut cur_width, &mut cur_max_fs, &mut lines);
    }

    lines
}

#[allow(clippy::too_many_arguments)]
fn draw_styled_line(
    line: &StyledLine,
    x_left: f64,
    y_top: f64,
    max_width: f64,
    align: Option<&str>,
    page_idx: usize,
    char_to_gid: &BTreeMap<char, u16>,
    dst: &mut String,
    links: &mut Vec<LinkRect>,
) {
    let mut x = match align {
        Some("center") => x_left + ((max_width - line.width_pt).max(0.0) * 0.5),
        Some("right") => x_left + (max_width - line.width_pt).max(0.0),
        _ => x_left,
    };

    for seg in &line.segments {
        let baseline_y = y_top - seg.font_size;
        if let Some((br, bg, bb)) = seg.bg_color {
            dst.push_str(&format!(
                "q {br:.3} {bg:.3} {bb:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                x - 1.5,
                baseline_y - 2.0,
                seg.width_pt + 3.0,
                seg.font_size * 1.2
            ));
        }

        let (r, g, b) = seg.color;
        let hex = encode_text_as_hex_gids(&seg.text, char_to_gid);
        if seg.italic {
            dst.push_str(&format!(
                "q {r:.3} {g:.3} {b:.3} rg BT /F1 {:.1} Tf 1 0 0.212 1 {:.2} {:.2} Tm {hex} Tj ET Q\n",
                seg.font_size, x, baseline_y
            ));
        } else if seg.bold {
            dst.push_str(&format!(
                "q {r:.3} {g:.3} {b:.3} rg {r:.3} {g:.3} {b:.3} RG 2 Tr 0.35 w BT /F1 {:.1} Tf {:.2} {:.2} Td {hex} Tj ET Q\n",
                seg.font_size, x, baseline_y
            ));
        } else {
            dst.push_str(&format!(
                "q {r:.3} {g:.3} {b:.3} rg BT /F1 {:.1} Tf {:.2} {:.2} Td {hex} Tj ET Q\n",
                seg.font_size, x, baseline_y
            ));
        }

        if seg.underline {
            dst.push_str(&format!(
                "q {r:.3} {g:.3} {b:.3} RG 0.7 w {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                x,
                baseline_y - 1.5,
                x + seg.width_pt,
                baseline_y - 1.5
            ));
        }
        if seg.strikeout {
            dst.push_str(&format!(
                "q {r:.3} {g:.3} {b:.3} RG 0.7 w {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                x,
                baseline_y + seg.font_size * 0.35,
                x + seg.width_pt,
                baseline_y + seg.font_size * 0.35
            ));
        }
        if let Some(ref url) = seg.link_url {
            links.push(LinkRect {
                page_idx,
                x,
                y: baseline_y - 2.0,
                w: seg.width_pt.max(4.0),
                h: seg.font_size * 1.2,
                url: url.clone(),
            });
        }
        x += seg.width_pt;
    }
}

fn resolve_page_dims(
    page_size: Option<&serde_json::Value>,
    orientation: Option<&str>,
) -> Result<(f64, f64), PdfWasmError> {
    let (mut w, mut h) = match page_size {
        None => (595.28, 841.89),
        Some(serde_json::Value::String(s)) => match s.as_str() {
            "A4" => (595.28, 841.89),
            "Letter" => (612.0, 792.0),
            _ => return Err(PdfWasmError::generate_spec_invalid("pageSize")),
        },
        Some(serde_json::Value::Object(map)) => {
            let cw = map.get("widthPt").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let ch = map.get("heightPt").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if cw <= 0.0 || ch <= 0.0 {
                return Err(PdfWasmError::generate_spec_invalid("pageSize"));
            }
            (cw, ch)
        }
        _ => return Err(PdfWasmError::generate_spec_invalid("pageSize")),
    };
    if orientation == Some("landscape") {
        core::mem::swap(&mut w, &mut h);
    }
    Ok((w, h))
}

fn estimate_block_min_height(block: &PdfBlockInput) -> f64 {
    match block {
        PdfBlockInput::Heading { level, .. } => match level {
            1 => 28.0,
            2 => 22.0,
            _ => 18.0,
        },
        PdfBlockInput::Paragraph { font_size_pt, .. } => font_size_pt.unwrap_or(11.0) * 1.35 * 2.0,
        PdfBlockInput::Image { width_pt, height_pt, .. } => height_pt.unwrap_or(*width_pt * 0.6),
        PdfBlockInput::Vector { height_pt, .. } => *height_pt,
        PdfBlockInput::Table { .. } => 36.0,
        _ => 24.0,
    }
}

type ParsedRichCell = (Vec<PdfTextRunInput>, Option<String>, Option<(f64, f64, f64)>);

fn parse_rich_cell(val: &serde_json::Value) -> ParsedRichCell {
    match val {
        serde_json::Value::String(s) => (
            vec![PdfTextRunInput {
                text: s.clone(),
                bold: None,
                italic: None,
                underline: None,
                strikeout: None,
                code: None,
                font_size_pt: None,
                color: None,
                background_color: None,
                font_name: None,
                link_url: None,
            }],
            None,
            None,
        ),
        serde_json::Value::Object(map) => {
            let align = map.get("align").and_then(|v| v.as_str()).map(str::to_string);
            let bg = map
                .get("backgroundColor")
                .and_then(|v| v.as_str())
                .map(|c| parse_css_color(Some(c), (1.0, 1.0, 1.0)));
            let runs = if let Some(arr) = map.get("runs") {
                serde_json::from_value::<Vec<PdfTextRunInput>>(arr.clone()).unwrap_or_default()
            } else if let Some(txt) = map.get("text").and_then(|v| v.as_str()) {
                vec![PdfTextRunInput {
                    text: txt.to_string(),
                    bold: None,
                    italic: None,
                    underline: None,
                    strikeout: None,
                    code: None,
                    font_size_pt: None,
                    color: None,
                    background_color: None,
                    font_name: None,
                    link_url: None,
                }]
            } else {
                Vec::new()
            };
            (runs, align, bg)
        }
        _ => (Vec::new(), None, None),
    }
}

struct VectorResources {
    ext_g_state_objs: BTreeMap<String, PdfObjId>,
    shading_objs: BTreeMap<String, PdfObjId>,
    pattern_objs: BTreeMap<String, PdfObjId>,
    form_xobj_objs: BTreeMap<String, PdfObjId>,
    ext_g_state_names: BTreeMap<String, String>,
    shading_names: BTreeMap<String, String>,
    pattern_names: BTreeMap<String, String>,
    form_xobj_names: BTreeMap<String, String>,
}

fn parse_hex_rgb_vec(hex: &str) -> (f64, f64, f64) {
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

fn tokenize_svg_path(d: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut num = String::new();
    let mut has_dot = false;
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            if !num.is_empty() {
                tokens.push(core::mem::take(&mut num));
                has_dot = false;
            }
            tokens.push(ch.to_string());
        } else if ch == ',' || ch.is_ascii_whitespace() {
            if !num.is_empty() {
                tokens.push(core::mem::take(&mut num));
                has_dot = false;
            }
        } else if (ch == '-' || ch == '+') && !num.is_empty() && !num.ends_with(['e', 'E']) {
            tokens.push(core::mem::take(&mut num));
            has_dot = false;
            num.push(ch);
        } else if ch == '.' && has_dot {
            tokens.push(core::mem::take(&mut num));
            num.push(ch);
        } else {
            if ch == '.' {
                has_dot = true;
            }
            num.push(ch);
        }
    }
    if !num.is_empty() {
        tokens.push(num);
    }
    tokens
}

fn compile_svg_path_to_pdf_ops(
    path_data: &str,
    flip_y: bool,
    scale: f64,
    x_pt: f64,
    y_pt: f64,
) -> String {
    let tokens = tokenize_svg_path(path_data);
    let mut out = String::new();
    let mut i = 0usize;
    let mut cmd = '\0';
    let mut cur_x = 0.0_f64;
    let mut cur_y = 0.0_f64;
    let mut start_x = 0.0_f64;
    let mut start_y = 0.0_f64;

    let tx = |vx: f64| -> f64 { x_pt + vx * scale };
    let ty = |vy: f64| -> f64 {
        if flip_y {
            y_pt - vy * scale
        } else {
            y_pt + vy * scale
        }
    };
    let next_num = |idx: &mut usize| -> Option<f64> {
        if *idx < tokens.len() {
            if let Ok(v) = tokens[*idx].parse::<f64>() {
                *idx += 1;
                return Some(v);
            }
        }
        None
    };

    while i < tokens.len() {
        if tokens[i].len() == 1 && tokens[i].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            cmd = tokens[i].chars().next().unwrap_or('\0');
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                out.push_str("h ");
                cur_x = start_x;
                cur_y = start_y;
                continue;
            }
        }
        match cmd {
            'M' | 'm' => {
                let Some(nx) = next_num(&mut i) else { break };
                let Some(ny) = next_num(&mut i) else { break };
                let (ax, ay) = if cmd == 'm' { (cur_x + nx, cur_y + ny) } else { (nx, ny) };
                cur_x = ax;
                cur_y = ay;
                start_x = ax;
                start_y = ay;
                out.push_str(&format!("{:.3} {:.3} m ", tx(ax), ty(ay)));
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let Some(nx) = next_num(&mut i) else { break };
                let Some(ny) = next_num(&mut i) else { break };
                let (ax, ay) = if cmd == 'l' { (cur_x + nx, cur_y + ny) } else { (nx, ny) };
                cur_x = ax;
                cur_y = ay;
                out.push_str(&format!("{:.3} {:.3} l ", tx(ax), ty(ay)));
            }
            'H' | 'h' => {
                let Some(nx) = next_num(&mut i) else { break };
                let ax = if cmd == 'h' { cur_x + nx } else { nx };
                cur_x = ax;
                out.push_str(&format!("{:.3} {:.3} l ", tx(ax), ty(cur_y)));
            }
            'V' | 'v' => {
                let Some(ny) = next_num(&mut i) else { break };
                let ay = if cmd == 'v' { cur_y + ny } else { ny };
                cur_y = ay;
                out.push_str(&format!("{:.3} {:.3} l ", tx(cur_x), ty(ay)));
            }
            'C' | 'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (ax1, ay1, ax2, ay2, ax3, ay3) = if cmd == 'c' {
                    (cur_x + x1, cur_y + y1, cur_x + x2, cur_y + y2, cur_x + x3, cur_y + y3)
                } else {
                    (x1, y1, x2, y2, x3, y3)
                };
                cur_x = ax3;
                cur_y = ay3;
                out.push_str(&format!(
                    "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                    tx(ax1), ty(ay1), tx(ax2), ty(ay2), tx(ax3), ty(ay3)
                ));
            }
            'Q' | 'q' => {
                let (Some(cx), Some(cy), Some(x3), Some(y3)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (acx, acy, ax3, ay3) = if cmd == 'q' {
                    (cur_x + cx, cur_y + cy, cur_x + x3, cur_y + y3)
                } else {
                    (cx, cy, x3, y3)
                };
                let cp1x = cur_x + (2.0 / 3.0) * (acx - cur_x);
                let cp1y = cur_y + (2.0 / 3.0) * (acy - cur_y);
                let cp2x = ax3 + (2.0 / 3.0) * (acx - ax3);
                let cp2y = ay3 + (2.0 / 3.0) * (acy - ay3);
                cur_x = ax3;
                cur_y = ay3;
                out.push_str(&format!(
                    "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                    tx(cp1x), ty(cp1y), tx(cp2x), ty(cp2y), tx(ax3), ty(ay3)
                ));
            }
            _ => {
                i += 1;
            }
        }
    }
    out
}

fn render_vector_ops_to_stream(
    ops: &[PdfVectorDrawOp],
    origin_x: f64,
    origin_y: f64,
    vres: &VectorResources,
) -> String {
    let mut s = String::new();
    for op in ops {
        s.push_str("q ");
        if let Some(ref gs_id) = op.ext_g_state_id {
            if let Some(gs_name) = vres.ext_g_state_names.get(gs_id) {
                s.push_str(&format!("/{gs_name} gs "));
            }
        }
        let has_shading = op
            .fill_shading_id
            .as_ref()
            .and_then(|id| vres.shading_names.get(id));
        let has_pattern = op
            .fill_pattern_id
            .as_ref()
            .and_then(|id| vres.pattern_names.get(id));
        let has_fill_color = op.fill_color.is_some();
        let has_stroke = op.stroke_color.is_some();

        if let Some(ref fc) = op.fill_color {
            let (r, g, b) = parse_hex_rgb_vec(fc);
            s.push_str(&format!("{r:.3} {g:.3} {b:.3} rg "));
        }
        if let Some(pat_name) = has_pattern {
            s.push_str(&format!("/Pattern cs /{pat_name} scn "));
        }
        if let Some(ref sc) = op.stroke_color {
            let (r, g, b) = parse_hex_rgb_vec(sc);
            let sw = op
                .stroke_width_pt
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(1.0);
            s.push_str(&format!("{r:.3} {g:.3} {b:.3} RG {sw:.2} w "));
        }

        let path_ops = compile_svg_path_to_pdf_ops(
            &op.path_data,
            op.flip_y.unwrap_or(false),
            op.scale.filter(|v| v.is_finite()).unwrap_or(1.0),
            origin_x + op.x_pt.filter(|v| v.is_finite()).unwrap_or(0.0),
            origin_y + op.y_pt.filter(|v| v.is_finite()).unwrap_or(0.0),
        );
        s.push_str(&path_ops);

        let evenodd = op.winding_rule.as_deref() == Some("evenodd");
        if let Some(sh_name) = has_shading {
            s.push_str(if evenodd { "W* n " } else { "W n " });
            s.push_str(&format!("/{sh_name} sh "));
        } else if (has_fill_color || has_pattern.is_some()) && has_stroke {
            s.push_str(if evenodd { "B* " } else { "B " });
        } else if has_fill_color || has_pattern.is_some() {
            s.push_str(if evenodd { "f* " } else { "f " });
        } else if has_stroke {
            s.push_str("S ");
        } else {
            s.push_str("n ");
        }
        s.push_str("Q\n");
    }
    s
}

pub fn generate_pdf_with_meta(
    spec: &GeneratePdfInput,
    extra_warnings: Vec<PaginationWarning>,
) -> Result<(Vec<u8>, GeneratePdfMeta), PdfWasmError> {
    if spec.blocks.len() > 5000 {
        return Err(PdfWasmError::generate_spec_invalid("blocks"));
    }
    let (page_w, page_h) =
        resolve_page_dims(spec.page_size.as_ref(), spec.orientation.as_deref())?;
    let margins: MarginsPt = spec.margins_pt.clone().unwrap_or_default();
    let content_w = page_w - margins.left - margins.right;
    let content_h = page_h - margins.top - margins.bottom;
    if content_w <= 0.0 || content_h <= 0.0 {
        return Err(PdfWasmError::generate_spec_invalid("marginsPt"));
    }

    let mut needed_chars = BTreeSet::new();
    needed_chars.insert(' ');
    for d in '0'..='9' {
        needed_chars.insert(d);
    }
    if let Some(ref hdr) = spec.header_text {
        for ch in hdr.chars() {
            needed_chars.insert(ch);
        }
    }
    if let Some(ref ftr) = spec.footer_text {
        for ch in ftr.chars() {
            needed_chars.insert(ch);
        }
    }
    for block in &spec.blocks {
        collect_block_chars(block, &mut needed_chars)?;
    }

    let mut objects: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
    let mut next_id = 3u32;

    let empty_fonts = BTreeMap::new();
    let custom_fonts = spec.fonts.as_ref().unwrap_or(&empty_fonts);
    let font_bytes = resolve_font_bytes(custom_fonts, "default");
    let subset_font = check_glyph_coverage_and_subset_with_mode(
        font_bytes,
        "default",
        &needed_chars,
        &mut objects,
        &mut next_id,
        spec.subset_fonts.unwrap_or(true),
    )?;

    let mut vres = VectorResources {
        ext_g_state_objs: BTreeMap::new(),
        shading_objs: BTreeMap::new(),
        pattern_objs: BTreeMap::new(),
        form_xobj_objs: BTreeMap::new(),
        ext_g_state_names: BTreeMap::new(),
        shading_names: BTreeMap::new(),
        pattern_names: BTreeMap::new(),
        form_xobj_names: BTreeMap::new(),
    };
    if let Some(ref gs_list) = spec.ext_g_states {
        for (idx, gs) in gs_list.iter().enumerate() {
            let gs_id = (next_id, 0);
            next_id += 1;
            let mut d = BTreeMap::new();
            d.insert("Type".to_string(), PdfObject::Name("ExtGState".to_string()));
            if let Some(ca) = gs.fill_opacity.filter(|v| v.is_finite()) {
                d.insert("ca".to_string(), PdfObject::Real(ca.clamp(0.0, 1.0)));
            }
            if let Some(ca_stroke) = gs.stroke_opacity.filter(|v| v.is_finite()) {
                d.insert("CA".to_string(), PdfObject::Real(ca_stroke.clamp(0.0, 1.0)));
            }
            if let Some(ref bm) = gs.blend_mode {
                d.insert("BM".to_string(), PdfObject::Name(bm.clone()));
            }
            objects.insert(gs_id, PdfObject::Dict(d));
            let name = format!("GS{}", idx + 1);
            vres.ext_g_state_objs.insert(name.clone(), gs_id);
            vres.ext_g_state_names.insert(gs.id.clone(), name);
        }
    }
    if let Some(ref sh_list) = spec.shadings {
        for (idx, sh) in sh_list.iter().enumerate() {
            let (sh_user_id, sh_type, coords, stops) = match sh {
                PdfShadingSpec::Axial { id, x0, y0, x1, y1, stops } => (
                    id.clone(),
                    2i64,
                    vec![PdfObject::Real(*x0), PdfObject::Real(*y0), PdfObject::Real(*x1), PdfObject::Real(*y1)],
                    stops,
                ),
                PdfShadingSpec::Radial { id, x0, y0, r0, x1, y1, r1, stops } => (
                    id.clone(),
                    3i64,
                    vec![
                        PdfObject::Real(*x0), PdfObject::Real(*y0), PdfObject::Real(*r0),
                        PdfObject::Real(*x1), PdfObject::Real(*y1), PdfObject::Real(*r1),
                    ],
                    stops,
                ),
            };
            let fn_id = if stops.len() > 2 {
                let mut sub_fns = Vec::new();
                let mut bounds = Vec::new();
                let mut encode = Vec::new();
                for pair_idx in 0..stops.len() - 1 {
                    let c0 = parse_hex_rgb_vec(&stops[pair_idx].color);
                    let c1 = parse_hex_rgb_vec(&stops[pair_idx + 1].color);
                    let sub_id = (next_id, 0);
                    next_id += 1;
                    let mut sf = BTreeMap::new();
                    sf.insert("FunctionType".to_string(), PdfObject::Int(2));
                    sf.insert("Domain".to_string(), PdfObject::Array(vec![PdfObject::Real(0.0), PdfObject::Real(1.0)]));
                    sf.insert("C0".to_string(), PdfObject::Array(vec![PdfObject::Real(c0.0), PdfObject::Real(c0.1), PdfObject::Real(c0.2)]));
                    sf.insert("C1".to_string(), PdfObject::Array(vec![PdfObject::Real(c1.0), PdfObject::Real(c1.1), PdfObject::Real(c1.2)]));
                    sf.insert("N".to_string(), PdfObject::Real(1.0));
                    objects.insert(sub_id, PdfObject::Dict(sf));
                    sub_fns.push(PdfObject::Ref(sub_id.0, 0));
                    encode.push(PdfObject::Real(0.0));
                    encode.push(PdfObject::Real(1.0));
                    if pair_idx + 1 < stops.len() - 1 {
                        let b = stops[pair_idx + 1].offset.clamp(0.0, 1.0);
                        bounds.push(PdfObject::Real(b));
                    }
                }
                let stitch_id = (next_id, 0);
                next_id += 1;
                let mut stitch = BTreeMap::new();
                stitch.insert("FunctionType".to_string(), PdfObject::Int(3));
                stitch.insert("Domain".to_string(), PdfObject::Array(vec![PdfObject::Real(0.0), PdfObject::Real(1.0)]));
                stitch.insert("Functions".to_string(), PdfObject::Array(sub_fns));
                stitch.insert("Bounds".to_string(), PdfObject::Array(bounds));
                stitch.insert("Encode".to_string(), PdfObject::Array(encode));
                objects.insert(stitch_id, PdfObject::Dict(stitch));
                stitch_id
            } else {
                let (c0, c1) = if stops.len() == 2 {
                    (parse_hex_rgb_vec(&stops[0].color), parse_hex_rgb_vec(&stops[1].color))
                } else if let Some(first) = stops.first() {
                    let c = parse_hex_rgb_vec(&first.color);
                    (c, c)
                } else {
                    ((0.0, 0.0, 0.0), (1.0, 1.0, 1.0))
                };
                let fid = (next_id, 0);
                next_id += 1;
                let mut fn_dict = BTreeMap::new();
                fn_dict.insert("FunctionType".to_string(), PdfObject::Int(2));
                fn_dict.insert("Domain".to_string(), PdfObject::Array(vec![PdfObject::Real(0.0), PdfObject::Real(1.0)]));
                fn_dict.insert("C0".to_string(), PdfObject::Array(vec![PdfObject::Real(c0.0), PdfObject::Real(c0.1), PdfObject::Real(c0.2)]));
                fn_dict.insert("C1".to_string(), PdfObject::Array(vec![PdfObject::Real(c1.0), PdfObject::Real(c1.1), PdfObject::Real(c1.2)]));
                fn_dict.insert("N".to_string(), PdfObject::Real(1.0));
                objects.insert(fid, PdfObject::Dict(fn_dict));
                fid
            };

            let sh_id = (next_id, 0);
            next_id += 1;
            let mut sd = BTreeMap::new();
            sd.insert("ShadingType".to_string(), PdfObject::Int(sh_type));
            sd.insert("ColorSpace".to_string(), PdfObject::Name("DeviceRGB".to_string()));
            sd.insert("Coords".to_string(), PdfObject::Array(coords));
            sd.insert("Function".to_string(), PdfObject::Ref(fn_id.0, 0));
            sd.insert("Extend".to_string(), PdfObject::Array(vec![PdfObject::Bool(true), PdfObject::Bool(true)]));
            objects.insert(sh_id, PdfObject::Dict(sd));
            let name = format!("Sh{}", idx + 1);
            vres.shading_objs.insert(name.clone(), sh_id);
            vres.shading_names.insert(sh_user_id, name);
        }
    }
    if let Some(ref pat_list) = spec.patterns {
        for (idx, pat) in pat_list.iter().enumerate() {
            let pat_id = (next_id, 0);
            next_id += 1;
            match pat {
                PdfPatternSpec::Tiling { id, width_pt, height_pt, x_step_pt, y_step_pt, ops } => {
                    let stream_str = render_vector_ops_to_stream(ops, 0.0, 0.0, &vres);
                    let mut pd = BTreeMap::new();
                    pd.insert("Type".to_string(), PdfObject::Name("Pattern".to_string()));
                    pd.insert("PatternType".to_string(), PdfObject::Int(1));
                    pd.insert("PaintType".to_string(), PdfObject::Int(1));
                    pd.insert("TilingType".to_string(), PdfObject::Int(1));
                    pd.insert("BBox".to_string(), PdfObject::Array(vec![
                        PdfObject::Int(0), PdfObject::Int(0), PdfObject::Real(*width_pt), PdfObject::Real(*height_pt),
                    ]));
                    pd.insert("XStep".to_string(), PdfObject::Real(x_step_pt.unwrap_or(*width_pt)));
                    pd.insert("YStep".to_string(), PdfObject::Real(y_step_pt.unwrap_or(*height_pt)));
                    pd.insert("Resources".to_string(), PdfObject::Dict(BTreeMap::new()));
                    objects.insert(pat_id, PdfObject::Stream { dict: pd, data: stream_str.into_bytes() });
                    let name = format!("Pat{}", idx + 1);
                    vres.pattern_objs.insert(name.clone(), pat_id);
                    vres.pattern_names.insert(id.clone(), name);
                }
                PdfPatternSpec::Image { id, width_pt, height_pt, image_bytes } => {
                    let mut res = BTreeMap::new();
                    let mut stream_str = String::new();
                    if let Ok((img_xobj, _, _)) = build_image_xobject(image_bytes) {
                        let img_id = (next_id, 0);
                        next_id += 1;
                        objects.insert(img_id, img_xobj);
                        let mut xobj_d = BTreeMap::new();
                        xobj_d.insert("ImPat".to_string(), PdfObject::Ref(img_id.0, 0));
                        res.insert("XObject".to_string(), PdfObject::Dict(xobj_d));
                        stream_str = format!("q {width_pt:.2} 0 0 {height_pt:.2} 0 0 cm /ImPat Do Q\n");
                    }
                    let mut pd = BTreeMap::new();
                    pd.insert("Type".to_string(), PdfObject::Name("Pattern".to_string()));
                    pd.insert("PatternType".to_string(), PdfObject::Int(1));
                    pd.insert("PaintType".to_string(), PdfObject::Int(1));
                    pd.insert("TilingType".to_string(), PdfObject::Int(1));
                    pd.insert("BBox".to_string(), PdfObject::Array(vec![
                        PdfObject::Int(0), PdfObject::Int(0), PdfObject::Real(*width_pt), PdfObject::Real(*height_pt),
                    ]));
                    pd.insert("XStep".to_string(), PdfObject::Real(*width_pt));
                    pd.insert("YStep".to_string(), PdfObject::Real(*height_pt));
                    pd.insert("Resources".to_string(), PdfObject::Dict(res));
                    objects.insert(pat_id, PdfObject::Stream { dict: pd, data: stream_str.into_bytes() });
                    let name = format!("Pat{}", idx + 1);
                    vres.pattern_objs.insert(name.clone(), pat_id);
                    vres.pattern_names.insert(id.clone(), name);
                }
            }
        }
    }
    if let Some(ref fx_list) = spec.form_x_objects {
        for (idx, fx) in fx_list.iter().enumerate() {
            let fx_id = (next_id, 0);
            next_id += 1;
            let stream_str = render_vector_ops_to_stream(&fx.ops, 0.0, 0.0, &vres);
            let mut fd = BTreeMap::new();
            fd.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
            fd.insert("Subtype".to_string(), PdfObject::Name("Form".to_string()));
            fd.insert("BBox".to_string(), PdfObject::Array(vec![
                PdfObject::Real(fx.bbox_pt.x),
                PdfObject::Real(fx.bbox_pt.y),
                PdfObject::Real(fx.bbox_pt.x + fx.bbox_pt.width),
                PdfObject::Real(fx.bbox_pt.y + fx.bbox_pt.height),
            ]));
            let mut fx_res = BTreeMap::new();
            if !vres.ext_g_state_objs.is_empty() {
                let mut gs_r = BTreeMap::new();
                for (name, obj_id) in &vres.ext_g_state_objs {
                    gs_r.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
                }
                fx_res.insert("ExtGState".to_string(), PdfObject::Dict(gs_r));
            }
            if !vres.shading_objs.is_empty() {
                let mut sh_r = BTreeMap::new();
                for (name, obj_id) in &vres.shading_objs {
                    sh_r.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
                }
                fx_res.insert("Shading".to_string(), PdfObject::Dict(sh_r));
            }
            if !vres.pattern_objs.is_empty() {
                let mut pat_r = BTreeMap::new();
                for (name, obj_id) in &vres.pattern_objs {
                    pat_r.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
                }
                fx_res.insert("Pattern".to_string(), PdfObject::Dict(pat_r));
            }
            if !fx_res.is_empty() {
                fd.insert("Resources".to_string(), PdfObject::Dict(fx_res));
            }
            objects.insert(fx_id, PdfObject::Stream { dict: fd, data: stream_str.into_bytes() });
            let name = format!("Fm{}", idx + 1);
            vres.form_xobj_objs.insert(name.clone(), fx_id);
            vres.form_xobj_names.insert(fx.id.clone(), name);
        }
    }

    let mut page_streams: Vec<String> = vec![String::new()];
    let mut heading_bookmarks: Vec<(String, usize, f64)> = Vec::new();
    let mut link_rects: Vec<LinkRect> = Vec::new();
    let mut image_placements: Vec<ImagePlacement> = Vec::new();
    let mut warnings = extra_warnings;

    let top_y = page_h - margins.top;
    let bottom_y = margins.bottom;
    let mut cursor_y = top_y;
    let default_orphans = spec.pagination.as_ref().and_then(|p| p.orphans).unwrap_or(2);
    let default_widows = spec.pagination.as_ref().and_then(|p| p.widows).unwrap_or(2);

    let new_page = |pages: &mut Vec<String>, cur_y: &mut f64| {
        pages.push(String::new());
        *cur_y = top_y;
    };

    #[allow(clippy::too_many_arguments)]
    fn render_blocks_slice(
        blocks: &[PdfBlockInput],
        x_left: f64,
        avail_w: f64,
        top_y: f64,
        bottom_y: f64,
        content_h: f64,
        default_orphans: usize,
        default_widows: usize,
        cursor_y: &mut f64,
        page_streams: &mut Vec<String>,
        heading_bookmarks: &mut Vec<(String, usize, f64)>,
        link_rects: &mut Vec<LinkRect>,
        image_placements: &mut Vec<ImagePlacement>,
        objects: &mut BTreeMap<PdfObjId, PdfObject>,
        next_id: &mut u32,
        warnings: &mut Vec<PaginationWarning>,
        char_to_gid: &BTreeMap<char, u16>,
        widths: &BTreeMap<u16, u16>,
        vres: &VectorResources,
    ) {
        let ensure_space = |needed: f64, cur_y: &mut f64, pages: &mut Vec<String>| {
            if *cur_y - needed < bottom_y && *cur_y < top_y - 1.0 {
                pages.push(String::new());
                *cur_y = top_y;
            }
        };

        for (b_idx, block) in blocks.iter().enumerate() {
            match block {
                PdfBlockInput::PageBreak => {
                    page_streams.push(String::new());
                    *cursor_y = top_y;
                }
                PdfBlockInput::HorizontalRule {
                    color,
                    thickness_pt,
                } => {
                    let th = thickness_pt.unwrap_or(0.75);
                    ensure_space(10.0, cursor_y, page_streams);
                    let (r, g, b) = parse_css_color(color.as_deref(), (0.8, 0.83, 0.88));
                    if let Some(cur) = page_streams.last_mut() {
                        cur.push_str(&format!(
                            "q {r:.3} {g:.3} {b:.3} RG {th:.2} w {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                            x_left,
                            *cursor_y - 4.0,
                            x_left + avail_w,
                            *cursor_y - 4.0
                        ));
                    }
                    *cursor_y -= 10.0;
                }
                PdfBlockInput::Heading {
                    level,
                    text,
                    runs,
                    align,
                    keep_with_next,
                    pagination,
                } => {
                    let sz = match level {
                        1 => 20.0,
                        2 => 16.0,
                        3 => 13.5,
                        _ => 12.0,
                    };
                    let lh = sz * 1.4;
                    let keep_next = keep_with_next
                        .or_else(|| pagination.as_ref().and_then(|p| p.keep_with_next))
                        .unwrap_or(true);
                    let next_min = if keep_next {
                        blocks
                            .get(b_idx + 1)
                            .map(estimate_block_min_height)
                            .unwrap_or(0.0)
                            .min(content_h * 0.4)
                    } else {
                        0.0
                    };
                    ensure_space(lh + next_min, cursor_y, page_streams);
                    let page_idx = page_streams.len() - 1;
                    heading_bookmarks.push((text.clone(), page_idx, *cursor_y));

                    let run_list = runs.clone().unwrap_or_else(|| {
                        vec![PdfTextRunInput {
                            text: text.clone(),
                            bold: Some(true),
                            italic: None,
                            underline: None,
                            strikeout: None,
                            code: None,
                            font_size_pt: Some(sz),
                            color: None,
                            background_color: None,
                            font_name: None,
                            link_url: None,
                        }]
                    });
                    let lines = wrap_runs_into_lines(&run_list, sz, 1.4, avail_w, char_to_gid, widths);
                    for line in &lines {
                        ensure_space(line.height_pt, cursor_y, page_streams);
                        let p_idx = page_streams.len() - 1;
                        if let Some(cur) = page_streams.last_mut() {
                            draw_styled_line(
                                line,
                                x_left,
                                *cursor_y,
                                avail_w,
                                align.as_deref(),
                                p_idx,
                                char_to_gid,
                                cur,
                                link_rects,
                            );
                        }
                        *cursor_y -= line.height_pt;
                    }
                    *cursor_y -= 4.0;
                }
                PdfBlockInput::Paragraph {
                    text,
                    runs,
                    font_size_pt,
                    align,
                    pagination,
                } => {
                    let sz = font_size_pt.unwrap_or(11.0);
                    let run_list = runs.clone().unwrap_or_else(|| {
                        vec![PdfTextRunInput {
                            text: text.clone(),
                            bold: None,
                            italic: None,
                            underline: None,
                            strikeout: None,
                            code: None,
                            font_size_pt: Some(sz),
                            color: None,
                            background_color: None,
                            font_name: None,
                            link_url: None,
                        }]
                    });
                    let lines = wrap_runs_into_lines(&run_list, sz, 1.35, avail_w, char_to_gid, widths);
                    let orphans = pagination.as_ref().and_then(|p| p.orphans).unwrap_or(default_orphans);
                    let widows = pagination.as_ref().and_then(|p| p.widows).unwrap_or(default_widows);
                    let keep_together = pagination.as_ref().and_then(|p| p.keep_together).unwrap_or(false);

                    let total_h: f64 = lines.iter().map(|l| l.height_pt).sum();
                    if keep_together {
                        if *cursor_y - total_h < bottom_y && *cursor_y < top_y - 1.0 {
                            page_streams.push(String::new());
                            *cursor_y = top_y;
                        }
                        if total_h > content_h {
                            warnings.push(PaginationWarning {
                                code: "oversized-block-sliced".to_string(),
                                message: "Paragraph with keepTogether exceeded single page height and was sliced at line boundaries.".to_string(),
                                target: Some("paragraph".to_string()),
                            });
                        }
                    } else if lines.len() >= orphans {
                        let min_start_h: f64 = lines.iter().take(orphans).map(|l| l.height_pt).sum();
                        ensure_space(min_start_h, cursor_y, page_streams);
                    }

                    for (l_idx, line) in lines.iter().enumerate() {
                        if lines.len() > widows && l_idx + widows == lines.len() {
                            let rem_h: f64 = lines[l_idx..].iter().map(|l| l.height_pt).sum();
                            if *cursor_y - rem_h < bottom_y && *cursor_y < top_y - 1.0 {
                                page_streams.push(String::new());
                                *cursor_y = top_y;
                            }
                        } else {
                            ensure_space(line.height_pt, cursor_y, page_streams);
                        }
                        let p_idx = page_streams.len() - 1;
                        if let Some(cur) = page_streams.last_mut() {
                            draw_styled_line(
                                line,
                                x_left,
                                *cursor_y,
                                avail_w,
                                align.as_deref(),
                                p_idx,
                                char_to_gid,
                                cur,
                                link_rects,
                            );
                        }
                        *cursor_y -= line.height_pt;
                    }
                    *cursor_y -= 4.0;
                }
                PdfBlockInput::Blockquote {
                    text,
                    runs,
                    border_color,
                    background_color,
                    ..
                } => {
                    let run_list = runs.clone().unwrap_or_else(|| {
                        vec![PdfTextRunInput {
                            text: text.clone().unwrap_or_default(),
                            bold: None,
                            italic: Some(true),
                            underline: None,
                            strikeout: None,
                            code: None,
                            font_size_pt: Some(10.5),
                            color: Some("#334155".to_string()),
                            background_color: None,
                            font_name: None,
                            link_url: None,
                        }]
                    });
                    let lines = wrap_runs_into_lines(&run_list, 10.5, 1.35, avail_w - 18.0, char_to_gid, widths);
                    let total_h: f64 = lines.iter().map(|l| l.height_pt).sum::<f64>() + 8.0;
                    if *cursor_y - total_h < bottom_y && *cursor_y < top_y - 1.0 && total_h <= content_h {
                        page_streams.push(String::new());
                        *cursor_y = top_y;
                    }
                    let (br, bg, bb) = parse_css_color(border_color.as_deref(), (0.39, 0.45, 0.55));
                    let (bgr, bgg, bgb) = parse_css_color(background_color.as_deref(), (0.97, 0.98, 0.99));
                    for line in &lines {
                        ensure_space(line.height_pt, cursor_y, page_streams);
                        let p_idx = page_streams.len() - 1;
                        if let Some(cur) = page_streams.last_mut() {
                            cur.push_str(&format!(
                                "q {bgr:.3} {bgg:.3} {bgb:.3} rg {:.2} {:.2} {:.2} {:.2} re f {br:.3} {bg:.3} {bb:.3} rg {:.2} {:.2} 3 {:.2} re f Q\n",
                                x_left,
                                *cursor_y - line.height_pt,
                                avail_w,
                                line.height_pt,
                                x_left,
                                *cursor_y - line.height_pt,
                                line.height_pt
                            ));
                            draw_styled_line(
                                line,
                                x_left + 12.0,
                                *cursor_y,
                                avail_w - 18.0,
                                None,
                                p_idx,
                                char_to_gid,
                                cur,
                                link_rects,
                            );
                        }
                        *cursor_y -= line.height_pt;
                    }
                    *cursor_y -= 6.0;
                }
                PdfBlockInput::CodeBlock {
                    code,
                    background_color,
                    ..
                } => {
                    let run_list = vec![PdfTextRunInput {
                        text: code.clone(),
                        bold: None,
                        italic: None,
                        underline: None,
                        strikeout: None,
                        code: Some(false),
                        font_size_pt: Some(9.5),
                        color: Some("#0f172a".to_string()),
                        background_color: None,
                        font_name: None,
                        link_url: None,
                    }];
                    let lines = wrap_runs_into_lines(&run_list, 9.5, 1.35, avail_w - 16.0, char_to_gid, widths);
                    let (bgr, bgg, bgb) = parse_css_color(background_color.as_deref(), (0.95, 0.96, 0.98));
                    for line in &lines {
                        ensure_space(line.height_pt, cursor_y, page_streams);
                        let p_idx = page_streams.len() - 1;
                        if let Some(cur) = page_streams.last_mut() {
                            cur.push_str(&format!(
                                "q {bgr:.3} {bgg:.3} {bgb:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                x_left,
                                *cursor_y - line.height_pt,
                                avail_w,
                                line.height_pt
                            ));
                            draw_styled_line(
                                line,
                                x_left + 8.0,
                                *cursor_y,
                                avail_w - 16.0,
                                None,
                                p_idx,
                                char_to_gid,
                                cur,
                                link_rects,
                            );
                        }
                        *cursor_y -= line.height_pt;
                    }
                    *cursor_y -= 6.0;
                }
                PdfBlockInput::List { ordered, start, items, .. } => {
                    let start_num = start.unwrap_or(1);
                    for (idx, item) in items.iter().enumerate() {
                        let indent = (item.indent_level.unwrap_or(0) as f64) * 14.0;
                        let prefix = if *ordered {
                            format!("{}. ", start_num + idx)
                        } else {
                            "- ".to_string()
                        };
                        let mut runs = vec![PdfTextRunInput {
                            text: prefix,
                            bold: Some(true),
                            italic: None,
                            underline: None,
                            strikeout: None,
                            code: None,
                            font_size_pt: Some(11.0),
                            color: None,
                            background_color: None,
                            font_name: None,
                            link_url: None,
                        }];
                        if let Some(ref rs) = item.runs {
                            runs.extend(rs.clone());
                        } else if let Some(ref t) = item.text {
                            runs.push(PdfTextRunInput {
                                text: t.clone(),
                                bold: None,
                                italic: None,
                                underline: None,
                                strikeout: None,
                                code: None,
                                font_size_pt: Some(11.0),
                                color: None,
                                background_color: None,
                                font_name: None,
                                link_url: None,
                            });
                        }
                        let lines = wrap_runs_into_lines(
                            &runs,
                            11.0,
                            1.35,
                            (avail_w - indent - 10.0).max(40.0),
                            char_to_gid,
                            widths,
                        );
                        for line in &lines {
                            ensure_space(line.height_pt, cursor_y, page_streams);
                            let p_idx = page_streams.len() - 1;
                            if let Some(cur) = page_streams.last_mut() {
                                draw_styled_line(
                                    line,
                                    x_left + indent + 8.0,
                                    *cursor_y,
                                    (avail_w - indent - 10.0).max(40.0),
                                    None,
                                    p_idx,
                                    char_to_gid,
                                    cur,
                                    link_rects,
                                );
                            }
                            *cursor_y -= line.height_pt;
                        }
                    }
                    *cursor_y -= 4.0;
                }
                PdfBlockInput::Box {
                    padding_pt,
                    border_width_pt,
                    border_color,
                    border_radius_pt,
                    background_color,
                    children,
                    pagination,
                } => {
                    let pad = padding_pt.unwrap_or(10.0);
                    let bw = border_width_pt.unwrap_or(1.0);
                    let keep_together = pagination
                        .as_ref()
                        .and_then(|p| p.keep_together)
                        .unwrap_or(true);
                    let est_h: f64 = children.iter().map(estimate_block_min_height).sum::<f64>() + pad * 2.0;
                    if keep_together && *cursor_y - est_h < bottom_y && *cursor_y < top_y - 1.0 {
                        page_streams.push(String::new());
                        *cursor_y = top_y;
                        if est_h > content_h {
                            warnings.push(PaginationWarning {
                                code: "oversized-block-sliced".to_string(),
                                message: "Box container exceeded full page height and was sliced across pages.".to_string(),
                                target: Some("box".to_string()),
                            });
                        }
                    }
                    let start_page = page_streams.len() - 1;
                    let start_y = *cursor_y;
                    *cursor_y -= pad;
                    render_blocks_slice(
                        children,
                        x_left + pad,
                        (avail_w - pad * 2.0).max(40.0),
                        top_y,
                        bottom_y,
                        content_h,
                        default_orphans,
                        default_widows,
                        cursor_y,
                        page_streams,
                        heading_bookmarks,
                        link_rects,
                        image_placements,
                        objects,
                        next_id,
                        warnings,
                        char_to_gid,
                        widths,
                        vres,
                    );
                    *cursor_y -= pad;
                    if page_streams.len() - 1 == start_page {
                        let box_h = (start_y - *cursor_y).max(pad * 2.0);
                        let (br, bg, bb) = parse_css_color(border_color.as_deref(), (0.8, 0.84, 0.89));
                        let rad = border_radius_pt
                            .unwrap_or(0.0)
                            .max(0.0)
                            .min((avail_w * 0.5).min(box_h * 0.5));
                        let bx = x_left;
                        let by = start_y - box_h;
                        let path_ops = if rad > 0.5 {
                            let k = 0.5522847498 * rad;
                            format!(
                                "{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h",
                                bx + rad, by,
                                bx + avail_w - rad, by,
                                bx + avail_w - rad + k, by, bx + avail_w, by + rad - k, bx + avail_w, by + rad,
                                bx + avail_w, by + box_h - rad,
                                bx + avail_w, by + box_h - rad + k, bx + avail_w - rad + k, by + box_h, bx + avail_w - rad, by + box_h,
                                bx + rad, by + box_h,
                                bx + rad - k, by + box_h, bx, by + box_h - rad + k, bx, by + box_h - rad,
                                bx, by + rad,
                                bx, by + rad - k, bx + rad - k, by, bx + rad, by,
                            )
                        } else {
                            format!("{bx:.2} {by:.2} {avail_w:.2} {box_h:.2} re")
                        };
                        if let Some(cur) = page_streams.last_mut() {
                            let mut prefix = String::new();
                            if let Some(ref bgc) = background_color {
                                let (bgr, bgg, bgb) = parse_css_color(Some(bgc), (0.98, 0.99, 1.0));
                                prefix.push_str(&format!(
                                    "q {bgr:.3} {bgg:.3} {bgb:.3} rg {path_ops} f Q\n"
                                ));
                            }
                            if bw > 0.0 {
                                prefix.push_str(&format!(
                                    "q {br:.3} {bg:.3} {bb:.3} RG {bw:.2} w {path_ops} S Q\n"
                                ));
                            }
                            if !prefix.is_empty() {
                                prefix.push_str(cur);
                                *cur = prefix;
                            }
                        }
                    }
                    *cursor_y -= 6.0;
                }
                PdfBlockInput::KeyValue { items, .. } => {
                    let sz = 10.5;
                    let lh = 15.0;
                    for kv in items {
                        ensure_space(lh, cursor_y, page_streams);
                        let line = format!("{}: {}", kv.key, kv.value);
                        let hex = encode_text_as_hex_gids(&line, char_to_gid);
                        if let Some(cur) = page_streams.last_mut() {
                            cur.push_str(&format!(
                                "BT /F1 {sz:.1} Tf {:.2} {:.2} Td {hex} Tj ET\n",
                                x_left,
                                *cursor_y - sz
                            ));
                        }
                        *cursor_y -= lh;
                    }
                    *cursor_y -= 4.0;
                }
                PdfBlockInput::Table {
                    headers,
                    rows,
                    columns,
                    rich_rows,
                    repeat_header,
                    wide_table_strategy,
                    pinned_column_count,
                    ..
                } => {
                    let repeat_hdr = repeat_header.unwrap_or(true);
                    let effective_headers: Vec<String> = if let Some(cols) = columns {
                        cols.iter().map(|c| c.header.clone()).collect()
                    } else {
                        headers.clone()
                    };
                    let col_count = effective_headers
                        .len()
                        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
                        .max(
                            rich_rows
                                .as_ref()
                                .and_then(|rr| rr.iter().map(Vec::len).max())
                                .unwrap_or(0),
                        )
                        .max(1);

                    let desired_widths: Vec<f64> = (0..col_count)
                        .map(|i| {
                            columns
                                .as_ref()
                                .and_then(|cols| cols.get(i))
                                .and_then(|c| c.width_pt)
                                .unwrap_or(avail_w / (col_count as f64))
                        })
                        .collect();
                    let total_desired: f64 = desired_widths.iter().sum();

                    let split_mode = wide_table_strategy.as_deref() == Some("split-columns")
                        && total_desired > avail_w + 1.0;

                    let bands: Vec<Vec<usize>> = if split_mode {
                        let pin_n = pinned_column_count.unwrap_or_else(|| {
                            columns
                                .as_ref()
                                .map(|cols| cols.iter().take_while(|c| c.pinned == Some(true)).count())
                                .unwrap_or(0)
                        });
                        let pinned: Vec<usize> = (0..pin_n.min(col_count)).collect();
                        let pinned_w: f64 = pinned.iter().map(|&i| desired_widths[i]).sum();
                        let mut out_bands = Vec::new();
                        let mut cur_band = pinned.clone();
                        let mut cur_w = pinned_w;
                        for (idx, &cw) in desired_widths
                            .iter()
                            .enumerate()
                            .take(col_count)
                            .skip(pin_n)
                        {
                            if cur_w + cw > avail_w && cur_band.len() > pinned.len() {
                                out_bands.push(cur_band);
                                cur_band = pinned.clone();
                                cur_w = pinned_w;
                            }
                            cur_band.push(idx);
                            cur_w += cw;
                        }
                        if !cur_band.is_empty() {
                            out_bands.push(cur_band);
                        }
                        out_bands
                    } else {
                        vec![(0..col_count).collect()]
                    };

                    let row_h = 18.0;
                    for band in bands {
                        let band_sum: f64 = band.iter().map(|&i| desired_widths[i]).sum::<f64>().max(1.0);
                        let scale = if band_sum > avail_w { avail_w / band_sum } else { 1.0 };
                        let col_xs: Vec<(usize, f64, f64)> = {
                            let mut acc = x_left;
                            let mut res = Vec::with_capacity(band.len());
                            for &cidx in &band {
                                let w = desired_widths[cidx] * scale;
                                res.push((cidx, acc, w));
                                acc += w;
                            }
                            res
                        };

                        let draw_hdr = |y: f64, dst: &mut String| {
                            dst.push_str(&format!(
                                "q 0.94 0.96 0.98 rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                x_left,
                                y - row_h,
                                avail_w,
                                row_h
                            ));
                            for &(cidx, cx, _) in &col_xs {
                                let text = effective_headers.get(cidx).map(String::as_str).unwrap_or("");
                                let hex = encode_text_as_hex_gids(text, char_to_gid);
                                dst.push_str(&format!(
                                    "BT /F1 9.5 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                                    cx + 3.0,
                                    y - 13.0
                                ));
                            }
                        };

                        if !effective_headers.is_empty() {
                            ensure_space(row_h, cursor_y, page_streams);
                            if let Some(cur) = page_streams.last_mut() {
                                draw_hdr(*cursor_y, cur);
                            }
                            *cursor_y -= row_h;
                        }

                        let row_len = rich_rows.as_ref().map_or(rows.len(), Vec::len);
                        for r_idx in 0..row_len {
                            if *cursor_y - row_h < bottom_y && *cursor_y < top_y - 1.0 {
                                page_streams.push(String::new());
                                *cursor_y = top_y;
                                if repeat_hdr && !effective_headers.is_empty() {
                                    if let Some(cur) = page_streams.last_mut() {
                                        draw_hdr(*cursor_y, cur);
                                    }
                                    *cursor_y -= row_h;
                                }
                            }
                            let p_idx = page_streams.len() - 1;
                            if let Some(cur) = page_streams.last_mut() {
                                for &(cidx, cx, cw) in &col_xs {
                                    if let Some(ref rrows) = rich_rows {
                                        if let Some(cell_val) = rrows[r_idx].get(cidx) {
                                            let (runs, align, bg) = parse_rich_cell(cell_val);
                                            if let Some((bgr, bgg, bgb)) = bg {
                                                cur.push_str(&format!(
                                                    "q {bgr:.3} {bgg:.3} {bgb:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                                    cx, *cursor_y - row_h, cw, row_h
                                                ));
                                            }
                                            let lines = wrap_runs_into_lines(
                                                &runs,
                                                9.5,
                                                1.3,
                                                (cw - 4.0).max(16.0),
                                                char_to_gid,
                                                widths,
                                            );
                                            if let Some(first_line) = lines.first() {
                                                draw_styled_line(
                                                    first_line,
                                                    cx + 2.0,
                                                    *cursor_y - 2.0,
                                                    (cw - 4.0).max(16.0),
                                                    align.as_deref(),
                                                    p_idx,
                                                    char_to_gid,
                                                    cur,
                                                    link_rects,
                                                );
                                            }
                                        }
                                    } else if let Some(cell) = rows[r_idx].get(cidx) {
                                        let hex = encode_text_as_hex_gids(cell, char_to_gid);
                                        cur.push_str(&format!(
                                            "BT /F1 9.5 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                                            cx + 3.0,
                                            *cursor_y - 13.0
                                        ));
                                    }
                                }
                            }
                            *cursor_y -= row_h;
                        }
                        *cursor_y -= 6.0;
                    }
                }
                PdfBlockInput::Image {
                    bytes,
                    width_pt,
                    height_pt,
                    alt_text,
                    ..
                } => {
                    let ih = height_pt.unwrap_or(*width_pt * 0.6).min(content_h);
                    let iw = (*width_pt).min(avail_w);
                    ensure_space(ih, cursor_y, page_streams);
                    let p_idx = page_streams.len() - 1;
                    let mut embedded = false;
                    if let Some(raw) = bytes.as_deref().filter(|b| !b.is_empty()) {
                        if let Ok((xobj, _, _)) = build_image_xobject(raw) {
                            let img_id = (*next_id, 0);
                            *next_id += 1;
                            let xname = format!("ImGen{}", img_id.0);
                            objects.insert(img_id, xobj);
                            image_placements.push(ImagePlacement {
                                page_idx: p_idx,
                                name: xname.clone(),
                                obj_id: img_id,
                            });
                            if let Some(cur) = page_streams.last_mut() {
                                cur.push_str(&format!(
                                    "q {iw:.2} 0 0 {ih:.2} {x_left:.2} {:.2} cm /{xname} Do Q\n",
                                    *cursor_y - ih
                                ));
                            }
                            embedded = true;
                        }
                    }
                    if !embedded {
                        if let Some(alt) = alt_text {
                            if let Some(cur) = page_streams.last_mut() {
                                cur.push_str(&format!(
                                    "q 0.95 0.96 0.98 rg 0.65 0.70 0.78 RG 0.75 w {:.2} {:.2} {:.2} {:.2} re B Q\n",
                                    x_left,
                                    *cursor_y - ih,
                                    iw,
                                    ih
                                ));
                                let hex = encode_text_as_hex_gids(alt, char_to_gid);
                                cur.push_str(&format!(
                                    "BT /F1 9 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                                    x_left + 6.0,
                                    *cursor_y - (ih * 0.5)
                                ));
                            }
                        }
                    }
                    *cursor_y -= ih + 6.0;
                }
                PdfBlockInput::Vector {
                    width_pt: _,
                    height_pt,
                    ops,
                    form_x_object_id,
                    ..
                } => {
                    let vh = (*height_pt).min(content_h);
                    ensure_space(vh, cursor_y, page_streams);
                    let y_bottom = *cursor_y - vh;
                    if let Some(cur) = page_streams.last_mut() {
                        if let Some(ref fx_id) = form_x_object_id {
                            if let Some(fm_name) = vres.form_xobj_names.get(fx_id) {
                                cur.push_str(&format!(
                                    "q 1 0 0 1 {x_left:.2} {y_bottom:.2} cm /{fm_name} Do Q\n"
                                ));
                            }
                        }
                        if let Some(ref draw_ops) = ops {
                            cur.push_str(&render_vector_ops_to_stream(
                                draw_ops, x_left, y_bottom, vres,
                            ));
                        }
                    }
                    *cursor_y -= vh + 6.0;
                }
            }
        }
    }

    render_blocks_slice(
        &spec.blocks,
        margins.left,
        content_w,
        top_y,
        bottom_y,
        content_h,
        default_orphans,
        default_widows,
        &mut cursor_y,
        &mut page_streams,
        &mut heading_bookmarks,
        &mut link_rects,
        &mut image_placements,
        &mut objects,
        &mut next_id,
        &mut warnings,
        &subset_font.char_to_gid,
        &subset_font.glyph_widths_1000,
        &vres,
    );
    let _ = &new_page;

    let total_pages = page_streams.len();
    let mut page_ids = Vec::with_capacity(total_pages);

    for (idx, mut body) in page_streams.into_iter().enumerate() {
        let page_num_str = (idx + 1).to_string();
        let total_str = total_pages.to_string();
        if let Some(ref hdr) = spec.header_text {
            let rendered = hdr
                .replace("{{page}}", &page_num_str)
                .replace("{{totalPages}}", &total_str);
            let hex = encode_text_as_hex_gids(&rendered, &subset_font.char_to_gid);
            body.push_str(&format!(
                "BT /F1 9 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                margins.left,
                page_h - margins.top + 14.0
            ));
        }
        if let Some(ref ftr) = spec.footer_text {
            let rendered = ftr
                .replace("{{page}}", &page_num_str)
                .replace("{{totalPages}}", &total_str);
            let hex = encode_text_as_hex_gids(&rendered, &subset_font.char_to_gid);
            body.push_str(&format!(
                "BT /F1 9 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                margins.left,
                margins.bottom - 18.0
            ));
        }

        let content_id = (next_id, 0);
        next_id += 1;
        objects.insert(
            content_id,
            PdfObject::Stream {
                dict: BTreeMap::new(),
                data: body.into_bytes(),
            },
        );

        let mut annot_refs = Vec::new();
        for lr in link_rects.iter().filter(|l| l.page_idx == idx) {
            let aid = (next_id, 0);
            next_id += 1;
            let mut action = BTreeMap::new();
            action.insert("Type".to_string(), PdfObject::Name("Action".to_string()));
            action.insert("S".to_string(), PdfObject::Name("URI".to_string()));
            action.insert("URI".to_string(), PdfObject::Str(lr.url.as_bytes().to_vec()));
            let mut adict = BTreeMap::new();
            adict.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
            adict.insert("Subtype".to_string(), PdfObject::Name("Link".to_string()));
            adict.insert(
                "Rect".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Real(lr.x),
                    PdfObject::Real(lr.y),
                    PdfObject::Real(lr.x + lr.w),
                    PdfObject::Real(lr.y + lr.h),
                ]),
            );
            adict.insert("A".to_string(), PdfObject::Dict(action));
            objects.insert(aid, PdfObject::Dict(adict));
            annot_refs.push(PdfObject::Ref(aid.0, 0));
        }

        let page_id = (next_id, 0);
        next_id += 1;
        let mut pdict = BTreeMap::new();
        pdict.insert("Type".to_string(), PdfObject::Name("Page".to_string()));
        pdict.insert("Parent".to_string(), PdfObject::Ref(2, 0));
        pdict.insert(
            "MediaBox".to_string(),
            PdfObject::Array(vec![
                PdfObject::Int(0),
                PdfObject::Int(0),
                PdfObject::Real(page_w),
                PdfObject::Real(page_h),
            ]),
        );
        pdict.insert("Contents".to_string(), PdfObject::Ref(content_id.0, 0));
        if !annot_refs.is_empty() {
            pdict.insert("Annots".to_string(), PdfObject::Array(annot_refs));
        }
        let mut font_res = BTreeMap::new();
        font_res.insert(
            "F1".to_string(),
            PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
        );
        let mut res_dict = BTreeMap::new();
        res_dict.insert("Font".to_string(), PdfObject::Dict(font_res));
        let mut xobj_res = BTreeMap::new();
        for img in image_placements.iter().filter(|im| im.page_idx == idx) {
            xobj_res.insert(
                img.name.clone(),
                PdfObject::Ref(img.obj_id.0, img.obj_id.1),
            );
        }
        for (name, obj_id) in &vres.form_xobj_objs {
            xobj_res.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
        }
        if !xobj_res.is_empty() {
            res_dict.insert("XObject".to_string(), PdfObject::Dict(xobj_res));
        }
        if !vres.ext_g_state_objs.is_empty() {
            let mut gs_res = BTreeMap::new();
            for (name, obj_id) in &vres.ext_g_state_objs {
                gs_res.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
            }
            res_dict.insert("ExtGState".to_string(), PdfObject::Dict(gs_res));
        }
        if !vres.shading_objs.is_empty() {
            let mut sh_res = BTreeMap::new();
            for (name, obj_id) in &vres.shading_objs {
                sh_res.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
            }
            res_dict.insert("Shading".to_string(), PdfObject::Dict(sh_res));
        }
        if !vres.pattern_objs.is_empty() {
            let mut pat_res = BTreeMap::new();
            for (name, obj_id) in &vres.pattern_objs {
                pat_res.insert(name.clone(), PdfObject::Ref(obj_id.0, obj_id.1));
            }
            res_dict.insert("Pattern".to_string(), PdfObject::Dict(pat_res));
        }
        pdict.insert("Resources".to_string(), PdfObject::Dict(res_dict));
        objects.insert(page_id, PdfObject::Dict(pdict));
        page_ids.push(page_id);
    }

    let kids: Vec<PdfObject> = page_ids
        .iter()
        .map(|&(o, g)| PdfObject::Ref(o, g))
        .collect();
    let mut pages_dict = BTreeMap::new();
    pages_dict.insert("Type".to_string(), PdfObject::Name("Pages".to_string()));
    pages_dict.insert("Kids".to_string(), PdfObject::Array(kids));
    pages_dict.insert("Count".to_string(), PdfObject::Int(total_pages as i64));
    objects.insert((2, 0), PdfObject::Dict(pages_dict));

    let mut cat_dict = BTreeMap::new();
    cat_dict.insert("Type".to_string(), PdfObject::Name("Catalog".to_string()));
    cat_dict.insert("Pages".to_string(), PdfObject::Ref(2, 0));

    if !heading_bookmarks.is_empty() {
        let outlines_id = (next_id, 0);
        next_id += 1;
        let first_item_id = next_id;
        let count = heading_bookmarks.len();
        for (i, (title, pidx, y_pt)) in heading_bookmarks.into_iter().enumerate() {
            let item_id = (first_item_id + i as u32, 0);
            let target = page_ids[pidx];
            let mut item = BTreeMap::new();
            item.insert("Title".to_string(), PdfObject::Str(title.into_bytes()));
            item.insert("Parent".to_string(), PdfObject::Ref(outlines_id.0, 0));
            item.insert(
                "Dest".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Ref(target.0, target.1),
                    PdfObject::Name("XYZ".to_string()),
                    PdfObject::Int(0),
                    PdfObject::Real(y_pt),
                    PdfObject::Null,
                ]),
            );
            if i + 1 < count {
                item.insert("Next".to_string(), PdfObject::Ref(item_id.0 + 1, 0));
            }
            if i > 0 {
                item.insert("Prev".to_string(), PdfObject::Ref(item_id.0 - 1, 0));
            }
            objects.insert(item_id, PdfObject::Dict(item));
        }
        let mut outlines_dict = BTreeMap::new();
        outlines_dict.insert("Type".to_string(), PdfObject::Name("Outlines".to_string()));
        outlines_dict.insert("First".to_string(), PdfObject::Ref(first_item_id, 0));
        outlines_dict.insert(
            "Last".to_string(),
            PdfObject::Ref(first_item_id + count as u32 - 1, 0),
        );
        outlines_dict.insert("Count".to_string(), PdfObject::Int(count as i64));
        objects.insert(outlines_id, PdfObject::Dict(outlines_dict));
        cat_dict.insert("Outlines".to_string(), PdfObject::Ref(outlines_id.0, 0));
    }

    objects.insert((1, 0), PdfObject::Dict(cat_dict));
    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(1, 0));

    let mut info = BTreeMap::new();
    let eff_title = spec
        .metadata
        .as_ref()
        .and_then(|m| m.title.as_ref())
        .or(spec.title.as_ref());
    if let Some(title) = eff_title {
        info.insert("Title".to_string(), PdfObject::Str(title.as_bytes().to_vec()));
    }
    if let Some(ref meta) = spec.metadata {
        let mut put_meta = |k: &str, v: &Option<String>| {
            if let Some(s) = v {
                info.insert(k.to_string(), PdfObject::Str(s.as_bytes().to_vec()));
            }
        };
        put_meta("Author", &meta.author);
        put_meta("Subject", &meta.subject);
        put_meta("Keywords", &meta.keywords);
        put_meta("Creator", &meta.creator);
        put_meta("Producer", &meta.producer);
    }
    if !info.is_empty() {
        let info_id = (objects.keys().map(|(o, _)| *o).max().unwrap_or(2) + 1, 0);
        objects.insert(info_id, PdfObject::Dict(info));
        trailer.insert("Info".to_string(), PdfObject::Ref(info_id.0, 0));
    }

    let bytes = serialize_pdf(&objects, &trailer);
    Ok((
        bytes,
        GeneratePdfMeta {
            page_count: total_pages,
            warnings,
        },
    ))
}
