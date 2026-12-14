use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::edits::MetadataPatchInput;
use crate::generate::{GeneratePdfInput, MarginsPt, PdfBlockInput};
use crate::pagination::{
    generate_pdf_with_meta, GeneratePdfMeta, PaginationWarning, PdfListItemInput,
    PdfPaginationPolicyInput, PdfTableColumnInput, PdfTextRunInput,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfStyledNodeInput {
    pub tag_name: String,
    pub text_content: Option<String>,
    pub attrs: Option<BTreeMap<String, String>>,
    pub styles: Option<BTreeMap<String, String>>,
    pub children: Option<Vec<PdfStyledNodeInput>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlConvertInput {
    pub html: Option<String>,
    pub snapshot: Option<PdfStyledNodeInput>,
    pub base_css: Option<String>,
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub header_html: Option<String>,
    pub footer_html: Option<String>,
    pub page_size: Option<serde_json::Value>,
    pub orientation: Option<String>,
    pub margins_pt: Option<MarginsPt>,
    pub pagination: Option<PdfPaginationPolicyInput>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
    pub asset_warnings: Option<Vec<AssetWarningInput>>,
    pub title: Option<String>,
    pub metadata: Option<MetadataPatchInput>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
    pub resolved_images: Option<BTreeMap<String, Vec<u8>>>,
    pub on_asset_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetWarningInput {
    pub code: String,
    pub message: String,
    pub target: Option<String>,
}

fn parse_css_rules(css: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut rules: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let sel = rest[..open].trim().to_ascii_lowercase();
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let body = &after[..close];
        let decls = parse_inline_style(body);
        for single_sel in sel.split(',') {
            let s = single_sel.trim().to_string();
            if !s.is_empty() {
                rules.entry(s).or_default().extend(decls.clone());
            }
        }
        rest = &after[close + 1..];
    }
    rules
}

fn parse_inline_style(style_str: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for decl in style_str.split(';') {
        if let Some((k, v)) = decl.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn decode_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

#[derive(Debug, Clone)]
enum HtmlToken {
    StartTag {
        name: String,
        attrs: BTreeMap<String, String>,
        self_closing: bool,
    },
    EndTag(String),
    Text(String),
}

fn parse_tag_attrs(raw: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let k_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = raw[k_start..i].trim().to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let s = raw[v_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
                s
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                raw[v_start..i].to_string()
            };
            if !key.is_empty() {
                attrs.insert(key, decode_html_entities(&val));
            }
        } else if !key.is_empty() {
            attrs.insert(key, String::new());
        }
    }
    attrs
}

fn tokenize_html(html: &str) -> Vec<HtmlToken> {
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    while pos < html.len() {
        if let Some(lt) = html[pos..].find('<') {
            if lt > 0 {
                let txt = decode_html_entities(&html[pos..pos + lt]);
                if !txt.is_empty() {
                    tokens.push(HtmlToken::Text(txt));
                }
            }
            let tag_start = pos + lt + 1;
            if html[tag_start..].starts_with("!--") {
                if let Some(end) = html[tag_start..].find("-->") {
                    pos = tag_start + end + 3;
                    continue;
                }
                break;
            }
            let Some(gt_rel) = html[tag_start..].find('>') else {
                break;
            };
            let raw_tag = html[tag_start..tag_start + gt_rel].trim();
            pos = tag_start + gt_rel + 1;
            if raw_tag.starts_with('!') || raw_tag.starts_with('?') {
                continue;
            }
            if let Some(end_name) = raw_tag.strip_prefix('/') {
                tokens.push(HtmlToken::EndTag(
                    end_name.trim().to_ascii_lowercase(),
                ));
                continue;
            }
            let self_closing = raw_tag.ends_with('/');
            let clean = raw_tag.trim_end_matches('/').trim();
            let (name, attr_str) = match clean.find(char::is_whitespace) {
                Some(sp) => {
                    let ws_len = clean[sp..].chars().next().map_or(0, char::len_utf8);
                    (&clean[..sp], &clean[sp + ws_len..])
                }
                None => (clean, ""),
            };
            let lname = name.to_ascii_lowercase();
            let void_tag = matches!(
                lname.as_str(),
                "br" | "hr" | "img" | "meta" | "link" | "input"
            );
            tokens.push(HtmlToken::StartTag {
                name: lname,
                attrs: parse_tag_attrs(attr_str),
                self_closing: self_closing || void_tag,
            });
        } else {
            let txt = decode_html_entities(&html[pos..]);
            if !txt.is_empty() {
                tokens.push(HtmlToken::Text(txt));
            }
            break;
        }
    }
    tokens
}

fn build_dom_tree(
    tokens: &[HtmlToken],
    idx: &mut usize,
    tag_name: &str,
    attrs: BTreeMap<String, String>,
    css_rules: &BTreeMap<String, BTreeMap<String, String>>,
) -> PdfStyledNodeInput {
    build_dom_tree_depth(tokens, idx, tag_name, attrs, css_rules, 0)
}

fn build_dom_tree_depth(
    tokens: &[HtmlToken],
    idx: &mut usize,
    tag_name: &str,
    attrs: BTreeMap<String, String>,
    css_rules: &BTreeMap<String, BTreeMap<String, String>>,
    depth: usize,
) -> PdfStyledNodeInput {
    let mut children = Vec::new();
    let mut text_parts = Vec::new();

    while *idx < tokens.len() {
        match &tokens[*idx] {
            HtmlToken::EndTag(end) => {
                *idx += 1;
                if end == tag_name || tag_name == "root" {
                    break;
                }
            }
            HtmlToken::Text(t) => {
                *idx += 1;
                if tag_name == "style" || tag_name == "script" {
                    text_parts.push(t.clone());
                } else {
                    children.push(PdfStyledNodeInput {
                        tag_name: "#text".to_string(),
                        text_content: Some(t.clone()),
                        attrs: None,
                        styles: None,
                        children: None,
                    });
                }
            }
            HtmlToken::StartTag {
                name,
                attrs: child_attrs,
                self_closing,
            } => {
                *idx += 1;
                if *self_closing {
                    let mut st = resolve_node_styles(name, child_attrs, css_rules);
                    if let Some(inline) = child_attrs.get("style") {
                        st.extend(parse_inline_style(inline));
                    }
                    children.push(PdfStyledNodeInput {
                        tag_name: name.clone(),
                        text_content: None,
                        attrs: Some(child_attrs.clone()),
                        styles: Some(st),
                        children: None,
                    });
                } else if depth + 1 < pdf_common::limits::DEFAULT_MAX_RECURSION_DEPTH {
                    let child =
                        build_dom_tree_depth(tokens, idx, name, child_attrs.clone(), css_rules, depth + 1);
                    children.push(child);
                }
            }
        }
    }

    let mut styles = resolve_node_styles(tag_name, &attrs, css_rules);
    if let Some(inline) = attrs.get("style") {
        styles.extend(parse_inline_style(inline));
    }

    PdfStyledNodeInput {
        tag_name: tag_name.to_string(),
        text_content: if text_parts.is_empty() {
            None
        } else {
            Some(text_parts.join(""))
        },
        attrs: Some(attrs),
        styles: Some(styles),
        children: Some(children),
    }
}

fn resolve_node_styles(
    tag_name: &str,
    attrs: &BTreeMap<String, String>,
    css_rules: &BTreeMap<String, BTreeMap<String, String>>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(r) = css_rules.get(tag_name) {
        out.extend(r.clone());
    }
    if let Some(classes) = attrs.get("class") {
        for cls in classes.split_whitespace() {
            let key = format!(".{}", cls.to_ascii_lowercase());
            if let Some(r) = css_rules.get(&key) {
                out.extend(r.clone());
            }
        }
    }
    if let Some(id) = attrs.get("id") {
        let key = format!("#{}", id.to_ascii_lowercase());
        if let Some(r) = css_rules.get(&key) {
            out.extend(r.clone());
        }
    }
    out
}

fn extract_style_tags_css(tokens: &[HtmlToken]) -> String {
    let mut css = String::new();
    let mut in_style = false;
    for tok in tokens {
        match tok {
            HtmlToken::StartTag { name, .. } if name == "style" => in_style = true,
            HtmlToken::EndTag(name) if name == "style" => in_style = false,
            HtmlToken::Text(t) if in_style => {
                css.push_str(t);
                css.push('\n');
            }
            _ => {}
        }
    }
    css
}

fn parse_px_or_pt(raw: Option<&str>) -> Option<f64> {
    let s = raw?.trim().to_ascii_lowercase();
    if let Some(pt) = s.strip_suffix("pt") {
        return pt.trim().parse::<f64>().ok();
    }
    if let Some(px) = s.strip_suffix("px") {
        return px.trim().parse::<f64>().ok().map(|v| v * 0.75);
    }
    if let Some(rem) = s.strip_suffix("rem").or_else(|| s.strip_suffix("em")) {
        return rem.trim().parse::<f64>().ok().map(|v| v * 12.0);
    }
    s.parse::<f64>().ok()
}

fn check_unsupported_css(
    styles: &BTreeMap<String, String>,
    seen: &mut BTreeSet<String>,
    warnings: &mut Vec<PaginationWarning>,
) {
    let mut warn_once = |prop: &str, val: &str| {
        let key = format!("{prop}:{val}");
        if seen.insert(key.clone()) {
            warnings.push(PaginationWarning {
                code: "unsupported-css-ignored".to_string(),
                message: format!("Unsupported web-only CSS `{key}` ignored cleanly."),
                target: Some(prop.to_string()),
            });
        }
    };

    if let Some(pos) = styles.get("position").map(|s| s.to_ascii_lowercase()) {
        if matches!(pos.as_str(), "fixed" | "sticky" | "absolute") {
            warn_once("position", &pos);
        }
    }
    if let Some(disp) = styles.get("display").map(|s| s.to_ascii_lowercase()) {
        if disp == "grid" || disp == "inline-grid" {
            warn_once("display", &disp);
        }
    }
    for prop in ["animation", "transform", "transition", "filter"] {
        if let Some(v) = styles.get(prop) {
            if v != "none" {
                warn_once(prop, v);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_inline_runs(
    node: &PdfStyledNodeInput,
    inherited_color: Option<String>,
    inherited_bold: bool,
    inherited_italic: bool,
    inherited_underline: bool,
    inherited_fs: Option<f64>,
    inherited_link: Option<String>,
    out: &mut Vec<PdfTextRunInput>,
) {
    collect_inline_runs_depth(
        node,
        inherited_color,
        inherited_bold,
        inherited_italic,
        inherited_underline,
        inherited_fs,
        inherited_link,
        out,
        0,
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_inline_runs_depth(
    node: &PdfStyledNodeInput,
    inherited_color: Option<String>,
    inherited_bold: bool,
    inherited_italic: bool,
    inherited_underline: bool,
    inherited_fs: Option<f64>,
    inherited_link: Option<String>,
    out: &mut Vec<PdfTextRunInput>,
    depth: usize,
) {
    if depth >= pdf_common::limits::DEFAULT_MAX_RECURSION_DEPTH {
        return;
    }
    let tag = node.tag_name.to_ascii_lowercase();
    if tag == "#text" {
        if let Some(ref txt) = node.text_content {
            let collapsed = txt.split_whitespace().collect::<Vec<_>>().join(" ");
            if !collapsed.is_empty() {
                let needs_leading = txt.starts_with(char::is_whitespace);
                let needs_trailing = txt.ends_with(char::is_whitespace);
                let mut text = String::new();
                if needs_leading && !out.is_empty() {
                    text.push(' ');
                }
                text.push_str(&collapsed);
                if needs_trailing {
                    text.push(' ');
                }
                out.push(PdfTextRunInput {
                    text,
                    bold: if inherited_bold { Some(true) } else { None },
                    italic: if inherited_italic { Some(true) } else { None },
                    underline: if inherited_underline { Some(true) } else { None },
                    strikeout: None,
                    code: None,
                    font_size_pt: inherited_fs,
                    color: inherited_color,
                    background_color: None,
                    font_name: None,
                    link_url: inherited_link,
                });
            }
        }
        return;
    }

    if tag == "br" {
        out.push(PdfTextRunInput {
            text: "\n".to_string(),
            bold: None,
            italic: None,
            underline: None,
            strikeout: None,
            code: None,
            font_size_pt: inherited_fs,
            color: None,
            background_color: None,
            font_name: None,
            link_url: None,
        });
        return;
    }

    let empty_map = BTreeMap::new();
    let st = node.styles.as_ref().unwrap_or(&empty_map);
    if st.get("display").map(|s| s.to_ascii_lowercase()).as_deref() == Some("none") {
        return;
    }

    let bold = inherited_bold
        || matches!(tag.as_str(), "strong" | "b")
        || st.get("font-weight").is_some_and(|w| w == "bold" || w == "700" || w == "600");
    let italic = inherited_italic
        || matches!(tag.as_str(), "em" | "i")
        || st.get("font-style").is_some_and(|s| s == "italic");
    let underline = inherited_underline
        || tag == "u"
        || st.get("text-decoration").is_some_and(|d| d.contains("underline"));
    let color = st.get("color").cloned().or(inherited_color);
    let fs = parse_px_or_pt(st.get("font-size").map(String::as_str)).or(inherited_fs);
    let link = if tag == "a" {
        node.attrs
            .as_ref()
            .and_then(|a| a.get("href"))
            .filter(|u| u.starts_with("https://") || u.starts_with("http://") || u.starts_with("mailto:"))
            .cloned()
            .or(inherited_link)
    } else {
        inherited_link
    };

    if tag == "code" {
        let mut inner = String::new();
        gather_plain_text(node, &mut inner);
        if !inner.is_empty() {
            out.push(PdfTextRunInput {
                text: inner,
                bold: Some(bold),
                italic: Some(italic),
                underline: Some(underline),
                strikeout: None,
                code: Some(true),
                font_size_pt: fs,
                color,
                background_color: st.get("background-color").cloned(),
                font_name: None,
                link_url: link,
            });
        }
        return;
    }

    if let Some(ref children) = node.children {
        for c in children {
            collect_inline_runs_depth(
                c,
                color.clone(),
                bold,
                italic,
                underline,
                fs,
                link.clone(),
                out,
                depth + 1,
            );
        }
    }
}

fn gather_plain_text(node: &PdfStyledNodeInput, out: &mut String) {
    if node.tag_name == "#text" {
        if let Some(ref t) = node.text_content {
            out.push_str(t);
        }
        return;
    }
    if let Some(ref children) = node.children {
        for c in children {
            gather_plain_text(c, out);
        }
    }
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
            }
            '>' => {
                in_tag = false;
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn map_node_to_blocks(
    node: &PdfStyledNodeInput,
    resolved_images: &BTreeMap<String, Vec<u8>>,
    on_asset_error: Option<&str>,
    seen_css: &mut BTreeSet<String>,
    warnings: &mut Vec<PaginationWarning>,
    out: &mut Vec<PdfBlockInput>,
) {
    map_node_to_blocks_depth(node, resolved_images, on_asset_error, seen_css, warnings, out, 0);
}

fn map_node_to_blocks_depth(
    node: &PdfStyledNodeInput,
    resolved_images: &BTreeMap<String, Vec<u8>>,
    on_asset_error: Option<&str>,
    seen_css: &mut BTreeSet<String>,
    warnings: &mut Vec<PaginationWarning>,
    out: &mut Vec<PdfBlockInput>,
    depth: usize,
) {
    if depth >= pdf_common::limits::DEFAULT_MAX_RECURSION_DEPTH {
        return;
    }
    let tag = node.tag_name.to_ascii_lowercase();
    if matches!(tag.as_str(), "style" | "script" | "head" | "meta" | "link" | "title") {
        return;
    }
    let empty_map = BTreeMap::new();
    let st = node.styles.as_ref().unwrap_or(&empty_map);
    if st.get("display").map(|s| s.to_ascii_lowercase()).as_deref() == Some("none") {
        return;
    }
    check_unsupported_css(st, seen_css, warnings);

    if st.get("break-before").or_else(|| st.get("page-break-before")).map(|s| s.to_ascii_lowercase()).as_deref() == Some("page")
        || st.get("break-before").map(|s| s.to_ascii_lowercase()).as_deref() == Some("always")
    {
        out.push(PdfBlockInput::PageBreak);
    }

    let keep_together = st
        .get("break-inside")
        .or_else(|| st.get("page-break-inside"))
        .is_some_and(|v| v.to_ascii_lowercase().contains("avoid"));
    let policy = if keep_together {
        Some(PdfPaginationPolicyInput {
            keep_together: Some(true),
            ..Default::default()
        })
    } else {
        None
    };
    let align = st.get("text-align").cloned();

    match tag.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = match tag.as_str() {
                "h1" => 1,
                "h2" => 2,
                "h3" => 3,
                _ => 4,
            };
            let mut text = String::new();
            gather_plain_text(node, &mut text);
            let mut runs = Vec::new();
            collect_inline_runs(node, st.get("color").cloned(), true, false, false, None, None, &mut runs);
            out.push(PdfBlockInput::Heading {
                level,
                text: text.trim().to_string(),
                runs: if runs.is_empty() { None } else { Some(runs) },
                align,
                keep_with_next: Some(true),
                pagination: policy,
            });
        }
        "p" | "#text" => {
            let mut runs = Vec::new();
            collect_inline_runs(
                node,
                st.get("color").cloned(),
                false,
                false,
                false,
                parse_px_or_pt(st.get("font-size").map(String::as_str)),
                None,
                &mut runs,
            );
            if !runs.is_empty() {
                out.push(PdfBlockInput::Paragraph {
                    text: String::new(),
                    runs: Some(runs),
                    font_size_pt: parse_px_or_pt(st.get("font-size").map(String::as_str)),
                    align,
                    pagination: policy,
                });
            }
        }
        "blockquote" => {
            let mut runs = Vec::new();
            collect_inline_runs(node, st.get("color").cloned(), false, true, false, None, None, &mut runs);
            out.push(PdfBlockInput::Blockquote {
                text: None,
                runs: Some(runs),
                border_color: st.get("border-left-color").or_else(|| st.get("border-color")).cloned(),
                background_color: st.get("background-color").cloned(),
                pagination: policy,
            });
        }
        "pre" => {
            let mut code = String::new();
            gather_plain_text(node, &mut code);
            out.push(PdfBlockInput::CodeBlock {
                code,
                language: None,
                background_color: st.get("background-color").cloned(),
                pagination: policy,
            });
        }
        "ul" | "ol" => {
            let ordered = tag == "ol";
            let mut items = Vec::new();
            if let Some(ref children) = node.children {
                for li in children {
                    if li.tag_name.eq_ignore_ascii_case("li") {
                        let mut runs = Vec::new();
                        collect_inline_runs(li, None, false, false, false, None, None, &mut runs);
                        items.push(PdfListItemInput {
                            text: None,
                            runs: Some(runs),
                            indent_level: Some(0),
                        });
                    }
                }
            }
            if !items.is_empty() {
                out.push(PdfBlockInput::List {
                    ordered,
                    start: Some(1),
                    items,
                    pagination: policy,
                });
            }
        }
        "hr" => {
            out.push(PdfBlockInput::HorizontalRule {
                color: st.get("border-color").cloned(),
                thickness_pt: Some(0.75),
            });
        }
        "img" => {
            let w = node
                .attrs
                .as_ref()
                .and_then(|a| a.get("width"))
                .and_then(|v| v.parse::<f64>().ok())
                .map(|px| px * 0.75)
                .unwrap_or(180.0);
            let h = node
                .attrs
                .as_ref()
                .and_then(|a| a.get("height"))
                .and_then(|v| v.parse::<f64>().ok())
                .map(|px| px * 0.75);
            let alt = node
                .attrs
                .as_ref()
                .and_then(|a| a.get("alt"))
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Image".to_string());
            let src_attr = node
                .attrs
                .as_ref()
                .and_then(|a| a.get("src"))
                .cloned()
                .unwrap_or_default();
            let src_bytes = resolved_images.get(&src_attr).cloned();
            if src_bytes.is_some() || on_asset_error != Some("omit") {
                if src_bytes.is_none() {
                    warnings.push(PaginationWarning {
                        code: "asset-placeholder-used".to_string(),
                        message: format!("Image asset '{src_attr}' not resolved; rendered placeholder."),
                        target: Some(src_attr),
                    });
                }
                out.push(PdfBlockInput::Image {
                    bytes_len: src_bytes.as_ref().map(|b| b.len()).unwrap_or(0),
                    bytes: src_bytes,
                    bytes_offset: 0,
                    width_pt: w,
                    height_pt: h,
                    alt_text: Some(alt),
                    pagination: policy,
                });
            }
        }
        "table" => {
            let mut headers: Vec<String> = Vec::new();
            let mut rows: Vec<Vec<String>> = Vec::new();
            let mut active_rowspans: Vec<usize> = Vec::new();
            let mut collect_tr = |tr: &PdfStyledNodeInput, in_thead: bool| {
                let mut cells = Vec::new();
                let mut col_idx = 0usize;
                let mut next_rowspans: Vec<usize> = Vec::new();
                let flush_carried = |idx: &mut usize, out_cells: &mut Vec<String>, next_rs: &mut Vec<usize>| {
                    while *idx < active_rowspans.len() && active_rowspans[*idx] > 0 {
                        out_cells.push(String::new());
                        next_rs.push(active_rowspans[*idx].saturating_sub(1));
                        *idx += 1;
                    }
                };
                if let Some(ref ch) = tr.children {
                    for cell in ch {
                        if cell.tag_name.eq_ignore_ascii_case("th")
                            || cell.tag_name.eq_ignore_ascii_case("td")
                        {
                            flush_carried(&mut col_idx, &mut cells, &mut next_rowspans);
                            let mut txt = String::new();
                            gather_plain_text(cell, &mut txt);
                            let colspan = cell
                                .attrs
                                .as_ref()
                                .and_then(|a| a.get("colspan"))
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 256);
                            let rowspan = cell
                                .attrs
                                .as_ref()
                                .and_then(|a| a.get("rowspan"))
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 1024);
                            cells.push(txt.trim().to_string());
                            next_rowspans.push(rowspan.saturating_sub(1));
                            col_idx += 1;
                            for _ in 1..colspan {
                                cells.push(String::new());
                                next_rowspans.push(rowspan.saturating_sub(1));
                                col_idx += 1;
                            }
                        }
                    }
                }
                flush_carried(&mut col_idx, &mut cells, &mut next_rowspans);
                active_rowspans = next_rowspans;
                if !cells.is_empty() {
                    if in_thead && headers.is_empty() {
                        headers = cells;
                    } else {
                        rows.push(cells);
                    }
                }
            };
            if let Some(ref children) = node.children {
                for sec in children {
                    match sec.tag_name.to_ascii_lowercase().as_str() {
                        "thead" => {
                            if let Some(ref trs) = sec.children {
                                for tr in trs {
                                    if tr.tag_name.eq_ignore_ascii_case("tr") {
                                        collect_tr(tr, true);
                                    }
                                }
                            }
                        }
                        "tbody" | "tfoot" => {
                            if let Some(ref trs) = sec.children {
                                for tr in trs {
                                    if tr.tag_name.eq_ignore_ascii_case("tr") {
                                        collect_tr(tr, false);
                                    }
                                }
                            }
                        }
                        "tr" => collect_tr(sec, false),
                        _ => {}
                    }
                }
            }
            let col_specs: Vec<PdfTableColumnInput> = headers
                .iter()
                .map(|h| PdfTableColumnInput {
                    key: None,
                    header: h.clone(),
                    width_pt: None,
                    min_width_pt: None,
                    weight: None,
                    align: None,
                    pinned: None,
                })
                .collect();
            out.push(PdfBlockInput::Table {
                headers,
                rows,
                columns: if col_specs.is_empty() {
                    None
                } else {
                    Some(col_specs)
                },
                rich_rows: None,
                repeat_header: Some(true),
                wide_table_strategy: Some("scale-to-fit".to_string()),
                pinned_column_count: None,
                pagination: policy,
            });
        }
        _ => {
            let is_flex_row = st
                .get("display")
                .is_some_and(|v| v.to_ascii_lowercase().contains("flex"))
                && st
                    .get("flex-direction")
                    .map(|v| v.to_ascii_lowercase())
                    .as_deref()
                    != Some("column");
            if is_flex_row {
                if let Some(ref children) = node.children {
                    let mut cells: Vec<serde_json::Value> = Vec::new();
                    for c in children {
                        let mut runs = Vec::new();
                        collect_inline_runs(c, None, false, false, false, None, None, &mut runs);
                        if !runs.is_empty() {
                            if let Ok(val) = serde_json::to_value(serde_json::json!({
                                "runs": runs,
                            })) {
                                cells.push(val);
                            }
                        } else {
                            let mut txt = String::new();
                            gather_plain_text(c, &mut txt);
                            let trimmed = txt.trim();
                            if !trimmed.is_empty() {
                                cells.push(serde_json::json!({
                                    "text": trimmed,
                                }));
                            }
                        }
                    }
                    if !cells.is_empty() {
                        let col_count = cells.len();
                        let headers = vec![String::new(); col_count];
                        out.push(PdfBlockInput::Table {
                            headers,
                            rows: Vec::new(),
                            columns: None,
                            rich_rows: Some(vec![cells]),
                            repeat_header: Some(false),
                            wide_table_strategy: Some("scale-to-fit".to_string()),
                            pinned_column_count: None,
                            pagination: policy,
                        });
                        return;
                    }
                }
            }
            let has_box_style = st.contains_key("border")
                || st.contains_key("border-color")
                || st.contains_key("background-color")
                || keep_together;
            if has_box_style {
                let mut inner_blocks = Vec::new();
                if let Some(ref children) = node.children {
                    for c in children {
                        map_node_to_blocks_depth(
                            c,
                            resolved_images,
                            on_asset_error,
                            seen_css,
                            warnings,
                            &mut inner_blocks,
                            depth + 1,
                        );
                    }
                }
                if !inner_blocks.is_empty() {
                    out.push(PdfBlockInput::Box {
                        padding_pt: parse_px_or_pt(st.get("padding").map(String::as_str)),
                        border_width_pt: parse_px_or_pt(st.get("border-width").map(String::as_str))
                            .or_else(|| {
                                if st.contains_key("border") {
                                    Some(1.0)
                                } else {
                                    Some(0.0)
                                }
                            }),
                        border_color: st.get("border-color").cloned(),
                        border_radius_pt: parse_px_or_pt(st.get("border-radius").map(String::as_str)),
                        background_color: st.get("background-color").cloned(),
                        children: inner_blocks,
                        pagination: policy,
                    });
                }
            } else if let Some(ref children) = node.children {
                for c in children {
                    map_node_to_blocks_depth(
                        c,
                        resolved_images,
                        on_asset_error,
                        seen_css,
                        warnings,
                        out,
                        depth + 1,
                    );
                }
            }
        }
    }

    if st.get("break-after").or_else(|| st.get("page-break-after")).map(|s| s.to_ascii_lowercase()).as_deref() == Some("page") {
        out.push(PdfBlockInput::PageBreak);
    }
}

pub fn convert_html_to_pdf(
    input: &HtmlConvertInput,
) -> Result<(Vec<u8>, GeneratePdfMeta), PdfWasmError> {
    let mut warnings: Vec<PaginationWarning> = input
        .asset_warnings
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|w| PaginationWarning {
            code: w.code.clone(),
            message: w.message.clone(),
            target: w.target.clone(),
        })
        .collect();

    let root_node = if let Some(ref snap) = input.snapshot {
        snap.clone()
    } else if let Some(ref html_str) = input.html {
        let tokens = tokenize_html(html_str);
        let mut combined_css = input.base_css.clone().unwrap_or_default();
        combined_css.push('\n');
        combined_css.push_str(&extract_style_tags_css(&tokens));
        let css_rules = parse_css_rules(&combined_css);
        let mut idx = 0usize;
        build_dom_tree(&tokens, &mut idx, "root", BTreeMap::new(), &css_rules)
    } else {
        return Err(PdfWasmError::generate_spec_invalid("html"));
    };

    let mut seen_css = BTreeSet::new();
    let mut blocks = Vec::new();
    let empty_images = BTreeMap::new();
    let resolved_images = input.resolved_images.as_ref().unwrap_or(&empty_images);
    map_node_to_blocks(
        &root_node,
        resolved_images,
        input.on_asset_error.as_deref(),
        &mut seen_css,
        &mut warnings,
        &mut blocks,
    );

    let header_text = input
        .header_text
        .clone()
        .or_else(|| input.header_html.as_deref().map(strip_html_tags));
    let footer_text = input
        .footer_text
        .clone()
        .or_else(|| input.footer_html.as_deref().map(strip_html_tags));

    generate_pdf_with_meta(
        &GeneratePdfInput {
            title: input.title.clone(),
            metadata: input.metadata.clone(),
            page_size: input.page_size.clone(),
            orientation: input.orientation.clone(),
            margins_pt: input.margins_pt.clone(),
            header_text,
            footer_text,
            pagination: input.pagination.clone(),
            blocks,
            ext_g_states: None,
            shadings: None,
            patterns: None,
            form_x_objects: None,
            subset_fonts: None,
            fonts: input.fonts.clone(),
        },
        warnings,
    )
}
