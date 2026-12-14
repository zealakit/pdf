#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::edits::MetadataPatchInput;
use crate::export_ir::is_safe_export_url;
use crate::generate::{GeneratePdfInput, MarginsPt, PdfBlockInput};
use crate::html::AssetWarningInput;
use crate::pagination::{
    generate_pdf_with_meta, PaginationWarning, PdfListItemInput, PdfPaginationPolicyInput,
    PdfTableColumnInput, PdfTextRunInput,
};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatexConvertInput {
    pub latex: String,
    pub title: Option<String>,
    pub metadata: Option<MetadataPatchInput>,
    pub document_class: Option<String>,
    pub page_size: Option<serde_json::Value>,
    pub orientation: Option<String>,
    pub margins_pt: Option<MarginsPt>,
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub pagination: Option<PdfPaginationPolicyInput>,
    pub subset_fonts: Option<bool>,
    pub strict_mode: Option<bool>,
    pub max_macro_depth: Option<usize>,
    pub max_macro_expansions: Option<usize>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
    pub resolved_images: Option<BTreeMap<String, Vec<u8>>>,
    pub asset_warnings: Option<Vec<AssetWarningInput>>,
    pub on_asset_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatexDiagnosticOut {
    pub severity: &'static str,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertLatexResultMeta {
    pub page_count: usize,
    pub diagnostics: Vec<LatexDiagnosticOut>,
    pub warnings: Vec<PaginationWarning>,
}

#[derive(Debug, Clone)]
struct MacroDef {
    arg_count: usize,
    body: String,
}

const FORBIDDEN_COMMANDS: &[&str] = &[
    "write18",
    "immediate",
    "input",
    "include",
    "openin",
    "openout",
    "read",
    "write",
];

const RECOGNIZED_PACKAGES: &[&str] = &[
    "geometry",
    "hyperref",
    "graphicx",
    "booktabs",
    "xcolor",
    "amsmath",
    "amssymb",
    "inputenc",
    "fontenc",
    "utf8",
    "babel",
    "vietnam",
    "listings",
    "parskip",
    "microtype",
    "enumitem",
    "array",
    "float",
];

fn line_col_at(src: &str, byte_idx: usize) -> (usize, usize) {
    let prefix = &src[..byte_idx.min(src.len())];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let last_nl = prefix.rfind('\n').map(|p| p + 1).unwrap_or(0);
    let col = prefix[last_nl..].chars().count() + 1;
    (line, col)
}

fn find_matching_end_env(src: &str, start: usize, env_name: &str) -> Option<(usize, usize)> {
    let begin_tag = format!("\\begin{{{env_name}}}");
    let end_tag = format!("\\end{{{env_name}}}");
    let mut depth = 1usize;
    let mut pos = start;
    while pos < src.len() {
        let rest = &src[pos..];
        let next_begin = rest.find(&begin_tag);
        let next_end = rest.find(&end_tag);
        match (next_begin, next_end) {
            (_, None) => return None,
            (Some(b), Some(e)) if b < e => {
                depth += 1;
                pos += b + begin_tag.len();
            }
            (_, Some(e)) => {
                depth -= 1;
                let abs_end = pos + e;
                if depth == 0 {
                    return Some((abs_end, abs_end + end_tag.len()));
                }
                pos = abs_end + end_tag.len();
            }
        }
    }
    None
}

fn parse_includegraphics_width_pt(opt: Option<&str>) -> f64 {
    let Some(raw) = opt else {
        return 280.0;
    };
    for part in raw.split(',') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        if k.trim().eq_ignore_ascii_case("width") {
            let val = v.trim();
            if let Some(num) = val.strip_suffix("\\textwidth").or_else(|| val.strip_suffix("\\linewidth")) {
                let factor = num.trim().parse::<f64>().unwrap_or(1.0);
                return (factor * 468.0).clamp(24.0, 720.0);
            }
            if let Some(num) = val.strip_suffix("pt") {
                if let Ok(pt) = num.trim().parse::<f64>() {
                    return pt.clamp(24.0, 720.0);
                }
            } else if let Some(num) = val.strip_suffix("in") {
                if let Ok(inches) = num.trim().parse::<f64>() {
                    return (inches * 72.0).clamp(24.0, 720.0);
                }
            } else if let Some(num) = val.strip_suffix("cm") {
                if let Ok(cm) = num.trim().parse::<f64>() {
                    return (cm * 28.3465).clamp(24.0, 720.0);
                }
            } else if let Some(num) = val.strip_suffix("mm") {
                if let Ok(mm) = num.trim().parse::<f64>() {
                    return (mm * 2.83465).clamp(24.0, 720.0);
                }
            }
        }
    }
    280.0
}

fn strip_latex_comments_preserving_lines(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut in_comment = false;
    let mut prev_backslash = false;
    let mut in_verbatim: Option<&'static str> = None;
    let mut i = 0usize;

    while i < src.len() {
        let rest = &src[i..];
        if let Some(end_tag) = in_verbatim {
            if rest.starts_with(end_tag) {
                out.push_str(end_tag);
                i += end_tag.len();
                in_verbatim = None;
                prev_backslash = false;
                continue;
            }
            if let Some(ch) = rest.chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        if !in_comment {
            if rest.starts_with("\\begin{verbatim}") {
                out.push_str("\\begin{verbatim}");
                i += "\\begin{verbatim}".len();
                in_verbatim = Some("\\end{verbatim}");
                prev_backslash = false;
                continue;
            }
            if rest.starts_with("\\begin{lstlisting}") {
                out.push_str("\\begin{lstlisting}");
                i += "\\begin{lstlisting}".len();
                in_verbatim = Some("\\end{lstlisting}");
                prev_backslash = false;
                continue;
            }
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        i += ch.len_utf8();
        if in_comment {
            if ch == '\n' {
                in_comment = false;
                out.push('\n');
            }
            continue;
        }
        if ch == '%' && !prev_backslash {
            in_comment = true;
            prev_backslash = false;
            continue;
        }
        if ch == '\\' {
            prev_backslash = !prev_backslash;
        } else {
            prev_backslash = false;
        }
        out.push(ch);
    }
    out
}

fn validate_security_and_syntax(src: &str) -> Result<(), PdfWasmError> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut brace_depth: i32 = 0;
    let mut env_stack: Vec<(String, usize)> = Vec::new();
    let mut in_verbatim = false;

    while i < bytes.len() {
        if in_verbatim {
            if src[i..].starts_with("\\end{verbatim}") {
                in_verbatim = false;
                if let Some((top, _)) = env_stack.pop() {
                    if top != "verbatim" {
                        let (line, col) = line_col_at(src, i);
                        return Err(PdfWasmError::latex_syntax_error(
                            &format!("Mismatched \\end{{verbatim}} for \\begin{{{top}}}"),
                            line,
                            col,
                        ));
                    }
                }
                i += "\\end{verbatim}".len();
                continue;
            }
            if src[i..].starts_with("\\end{lstlisting}") {
                in_verbatim = false;
                if let Some((top, _)) = env_stack.pop() {
                    if top != "lstlisting" {
                        let (line, col) = line_col_at(src, i);
                        return Err(PdfWasmError::latex_syntax_error(
                            &format!("Mismatched \\end{{lstlisting}} for \\begin{{{top}}}"),
                            line,
                            col,
                        ));
                    }
                }
                i += "\\end{lstlisting}".len();
                continue;
            }
            if let Some(ch) = src[i..].chars().next() {
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }

        let b = bytes[i];
        if b == b'\\' {
            if i + 1 < bytes.len() && !bytes[i + 1].is_ascii_alphabetic() {
                // Escaped single symbol like \{, \}, \\ or non-ASCII char
                let next_len = src[i + 1..]
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(1);
                i += 1 + next_len;
                continue;
            }
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end].is_ascii_alphabetic() || bytes[end].is_ascii_digit()) {
                end += 1;
            }
            let cmd = &src[start..end];
            if FORBIDDEN_COMMANDS.contains(&cmd) {
                let (line, col) = line_col_at(src, i);
                return Err(PdfWasmError::latex_unsupported_feature(
                    &format!("\\{cmd}"),
                    line,
                    col,
                ));
            }
            if (cmd == "begin" || cmd == "end") && end < bytes.len() {
                if let Some((env_name, after_env)) = read_braced_arg(src, end) {
                    if cmd == "begin" {
                        env_stack.push((env_name.clone(), i));
                        if env_name == "verbatim" || env_name == "lstlisting" {
                            in_verbatim = true;
                        }
                    } else {
                        match env_stack.pop() {
                            Some((expected, _)) if expected == env_name => {}
                            Some((expected, _)) => {
                                let (line, col) = line_col_at(src, i);
                                return Err(PdfWasmError::latex_syntax_error(
                                    &format!("Expected \\end{{{expected}}}, found \\end{{{env_name}}}"),
                                    line,
                                    col,
                                ));
                            }
                            None => {
                                let (line, col) = line_col_at(src, i);
                                return Err(PdfWasmError::latex_syntax_error(
                                    &format!("Unexpected \\end{{{env_name}}} without matching \\begin"),
                                    line,
                                    col,
                                ));
                            }
                        }
                    }
                    i = after_env;
                    continue;
                }
            }
            i = end.max(i + 1);
            continue;
        }
        if b == b'{' {
            brace_depth += 1;
        } else if b == b'}' {
            brace_depth -= 1;
            if brace_depth < 0 {
                let (line, col) = line_col_at(src, i);
                return Err(PdfWasmError::latex_syntax_error(
                    "Unexpected closing brace '}'",
                    line,
                    col,
                ));
            }
        }
        i += 1;
    }

    if brace_depth > 0 {
        let (line, col) = line_col_at(src, src.len());
        return Err(PdfWasmError::latex_syntax_error(
            "Unclosed opening brace '{'",
            line,
            col,
        ));
    }
    if let Some((unclosed, pos)) = env_stack.pop() {
        let (line, col) = line_col_at(src, pos);
        return Err(PdfWasmError::latex_syntax_error(
            &format!("Unclosed environment \\begin{{{unclosed}}}"),
            line,
            col,
        ));
    }
    Ok(())
}

fn skip_ws(src: &str, mut idx: usize) -> usize {
    let bytes = src.as_bytes();
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    idx
}

fn read_bracket_arg(src: &str, start_idx: usize) -> Option<(String, usize)> {
    let idx = skip_ws(src, start_idx);
    if idx >= src.len() || src.as_bytes()[idx] != b'[' {
        return None;
    }
    let mut i = idx + 1;
    let bytes = src.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b']' {
            return Some((src[idx + 1..i].to_string(), i + 1));
        }
        i += 1;
    }
    None
}

fn read_braced_arg(src: &str, start_idx: usize) -> Option<(String, usize)> {
    let idx = skip_ws(src, start_idx);
    if idx >= src.len() || src.as_bytes()[idx] != b'{' {
        return None;
    }
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut i = idx;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next_len = src[i + 1..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            i += 1 + next_len;
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some((src[idx + 1..i].to_string(), i + 1));
            }
        }
        i += 1;
    }
    None
}

fn extract_macros_and_strip_defs(src: &str) -> (String, BTreeMap<String, MacroDef>) {
    let mut macros = BTreeMap::new();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;

    while i < src.len() {
        if src[i..].starts_with("\\newcommand") || src[i..].starts_with("\\renewcommand") {
            let cmd_len = if src[i..].starts_with("\\renewcommand") {
                "\\renewcommand".len()
            } else {
                "\\newcommand".len()
            };
            let mut cursor = i + cmd_len;
            if let Some((raw_name, after_name)) = read_braced_arg(src, cursor) {
                cursor = after_name;
                let mut arg_count = 0usize;
                if let Some((count_str, after_cnt)) = read_bracket_arg(src, cursor) {
                    arg_count = count_str.trim().parse::<usize>().unwrap_or(0).min(9);
                    cursor = after_cnt;
                }
                if let Some((body, after_body)) = read_braced_arg(src, cursor) {
                    let clean_name = raw_name.trim().trim_start_matches('\\').to_string();
                    if !clean_name.is_empty() {
                        macros.insert(clean_name, MacroDef { arg_count, body });
                        i = after_body;
                        continue;
                    }
                }
            }
        }
        if let Some(ch) = src[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    (out, macros)
}

fn expand_user_macros(
    src: &str,
    macros: &BTreeMap<String, MacroDef>,
    max_depth: usize,
    max_expansions: usize,
) -> Result<String, PdfWasmError> {
    if macros.is_empty() {
        return Ok(src.to_string());
    }
    let mut total_expansions = 0usize;

    fn expand_inner(
        input: &str,
        macros: &BTreeMap<String, MacroDef>,
        depth: usize,
        max_depth: usize,
        total_expansions: &mut usize,
        max_expansions: usize,
    ) -> Result<String, PdfWasmError> {
        if depth > max_depth {
            return Err(PdfWasmError::latex_compile_failed(
                &format!("Macro expansion depth exceeded maxMacroDepth ({max_depth})"),
                1,
                1,
            ));
        }
        let bytes = input.as_bytes();
        let mut out = String::with_capacity(input.len());
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                let mut end = i + 1;
                while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
                    end += 1;
                }
                let name = &input[i + 1..end];
                if let Some(def) = macros.get(name) {
                    *total_expansions += 1;
                    if *total_expansions > max_expansions {
                        return Err(PdfWasmError::latex_compile_failed(
                            &format!("Macro expansions exceeded maxMacroExpansions ({max_expansions})"),
                            1,
                            1,
                        ));
                    }
                    let mut cursor = end;
                    let mut args = Vec::with_capacity(def.arg_count);
                    for _ in 0..def.arg_count {
                        if let Some((arg_val, next_c)) = read_braced_arg(input, cursor) {
                            args.push(arg_val);
                            cursor = next_c;
                        } else {
                            args.push(String::new());
                        }
                    }
                    let mut replaced = def.body.clone();
                    for (idx, arg_val) in args.iter().enumerate() {
                        replaced = replaced.replace(&format!("#{}", idx + 1), arg_val);
                    }
                    let expanded = expand_inner(
                        &replaced,
                        macros,
                        depth + 1,
                        max_depth,
                        total_expansions,
                        max_expansions,
                    )?;
                    if out.len().saturating_add(expanded.len())
                        > pdf_common::limits::DEFAULT_MAX_MACRO_EXPANDED_BYTES
                    {
                        return Err(PdfWasmError::latex_compile_failed(
                            "Macro expansion output exceeded maxMacroExpandedBytes",
                            1,
                            1,
                        ));
                    }
                    out.push_str(&expanded);
                    i = cursor;
                    continue;
                }
            }
            if let Some(ch) = input[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        Ok(out)
    }

    expand_inner(src, macros, 0, max_depth, &mut total_expansions, max_expansions)
}

fn translate_math_unicode(math: &str) -> String {
    let mut s = math.trim().to_string();
    while let Some(pos) = s.find("\\frac") {
        let after = pos + "\\frac".len();
        if let Some((num, after_num)) = read_braced_arg(&s, after) {
            if let Some((den, after_den)) = read_braced_arg(&s, after_num) {
                let rep = format!("({num})/({den})");
                s.replace_range(pos..after_den, &rep);
                continue;
            }
        }
        break;
    }
    let replacements = [
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\epsilon", "ε"),
        ("\\theta", "θ"),
        ("\\lambda", "λ"),
        ("\\mu", "μ"),
        ("\\pi", "π"),
        ("\\sigma", "σ"),
        ("\\phi", "φ"),
        ("\\omega", "ω"),
        ("\\Delta", "Δ"),
        ("\\Sigma", "Σ"),
        ("\\Omega", "Ω"),
        ("\\sum", "∑"),
        ("\\prod", "∏"),
        ("\\int", "∫"),
        ("\\infty", "∞"),
        ("\\pm", "±"),
        ("\\times", "×"),
        ("\\cdot", "·"),
        ("\\div", "÷"),
        ("\\leq", "≤"),
        ("\\le", "≤"),
        ("\\geq", "≥"),
        ("\\ge", "≥"),
        ("\\neq", "≠"),
        ("\\approx", "≈"),
        ("\\rightarrow", "→"),
        ("\\leftarrow", "←"),
        ("\\Rightarrow", "⇒"),
        ("\\forall", "∀"),
        ("\\exists", "∃"),
        ("\\in", "∈"),
        ("\\sqrt", "√"),
    ];
    for (cmd, sym) in replacements {
        s = s.replace(cmd, sym);
    }
    s.replace(['{', '}'], "")
}

fn make_plain_run(text: &str) -> PdfTextRunInput {
    PdfTextRunInput {
        text: text.nfc().collect::<String>(),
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
    }
}

fn parse_inline_latex_runs(
    src: &str,
    strict_mode: bool,
    diagnostics: &mut Vec<LatexDiagnosticOut>,
    warnings: &mut Vec<PaginationWarning>,
) -> Result<Vec<PdfTextRunInput>, PdfWasmError> {
    parse_inline_latex_runs_depth(src, strict_mode, diagnostics, warnings, 0)
}

fn parse_inline_latex_runs_depth(
    src: &str,
    strict_mode: bool,
    diagnostics: &mut Vec<LatexDiagnosticOut>,
    warnings: &mut Vec<PaginationWarning>,
    depth: usize,
) -> Result<Vec<PdfTextRunInput>, PdfWasmError> {
    if depth >= pdf_common::limits::DEFAULT_MAX_RECURSION_DEPTH {
        return Ok(if src.is_empty() {
            Vec::new()
        } else {
            vec![make_plain_run(src)]
        });
    }
    let mut runs: Vec<PdfTextRunInput> = Vec::new();
    let mut buf = String::new();
    let mut i = 0usize;
    let bytes = src.as_bytes();

    let flush_buf = |b: &mut String, out: &mut Vec<PdfTextRunInput>| {
        if !b.is_empty() {
            out.push(make_plain_run(&core::mem::take(b)));
        }
    };

    while i < bytes.len() {
        let ch_b = bytes[i];
        if ch_b == b'$' {
            flush_buf(&mut buf, &mut runs);
            let is_display = i + 1 < bytes.len() && bytes[i + 1] == b'$';
            let delim_len = if is_display { 2 } else { 1 };
            let rest = &src[i + delim_len..];
            if let Some(end_rel) = if is_display {
                rest.find("$$")
            } else {
                rest.find('$')
            } {
                let math_raw = &rest[..end_rel];
                let rendered = translate_math_unicode(math_raw);
                runs.push(PdfTextRunInput {
                    text: rendered.nfc().collect::<String>(),
                    bold: None,
                    italic: Some(true),
                    underline: None,
                    strikeout: None,
                    code: None,
                    font_size_pt: None,
                    color: None,
                    background_color: None,
                    font_name: None,
                    link_url: None,
                });
                diagnostics.push(LatexDiagnosticOut {
                    severity: "info",
                    code: "math-fallback-unicode".to_string(),
                    message: "Inline math rendered via Unicode glyph fallback.".to_string(),
                    line: None,
                    column: None,
                    snippet: Some(math_raw.chars().take(48).collect()),
                });
                i += delim_len + end_rel + delim_len;
                continue;
            }
        }

        if ch_b == b'~' {
            buf.push(' ');
            i += 1;
            continue;
        }

        if ch_b == b'\\' {
            if i + 1 < bytes.len() {
                let next_b = bytes[i + 1];
                if matches!(next_b, b'%' | b'$' | b'&' | b'#' | b'_' | b'{' | b'}') {
                    buf.push(next_b as char);
                    i += 2;
                    continue;
                }
                if next_b == b'\\' {
                    buf.push(' ');
                    i += 2;
                    continue;
                }
            }

            let mut end = i + 1;
            while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
                end += 1;
            }
            let cmd = &src[i + 1..end];
            match cmd {
                "textbackslash" => {
                    if let Some((_, after)) = read_braced_arg(src, end) {
                        i = after;
                    } else {
                        i = end;
                    }
                    buf.push('\\');
                    continue;
                }
                "textasciitilde" => {
                    if let Some((_, after)) = read_braced_arg(src, end) {
                        i = after;
                    } else {
                        i = end;
                    }
                    buf.push('~');
                    continue;
                }
                "textasciicircum" => {
                    if let Some((_, after)) = read_braced_arg(src, end) {
                        i = after;
                    } else {
                        i = end;
                    }
                    buf.push('^');
                    continue;
                }
                "textbf" | "textit" | "emph" | "underline" | "texttt" => {
                    if let Some((arg, after)) = read_braced_arg(src, end) {
                        flush_buf(&mut buf, &mut runs);
                        let nested = parse_inline_latex_runs_depth(&arg, strict_mode, diagnostics, warnings, depth + 1)?;
                        for mut nr in nested {
                            match cmd {
                                "textbf" => nr.bold = Some(true),
                                "textit" | "emph" => nr.italic = Some(true),
                                "underline" => nr.underline = Some(true),
                                "texttt" => nr.code = Some(true),
                                _ => {}
                            }
                            runs.push(nr);
                        }
                        i = after;
                        continue;
                    }
                }
                "textcolor" => {
                    if let Some((color, after_c)) = read_braced_arg(src, end) {
                        if let Some((arg, after)) = read_braced_arg(src, after_c) {
                            flush_buf(&mut buf, &mut runs);
                            let nested = parse_inline_latex_runs_depth(&arg, strict_mode, diagnostics, warnings, depth + 1)?;
                            for mut nr in nested {
                                nr.color = Some(color.clone());
                                runs.push(nr);
                            }
                            i = after;
                            continue;
                        }
                    }
                }
                "href" => {
                    if let Some((url, after_u)) = read_braced_arg(src, end) {
                        if let Some((label, after)) = read_braced_arg(src, after_u) {
                            flush_buf(&mut buf, &mut runs);
                            let safe_url = if is_safe_export_url(&url) {
                                Some(url)
                            } else {
                                warnings.push(PaginationWarning {
                                    code: "unsafe-link-stripped".to_string(),
                                    message: "Stripped unsafe URL scheme in LaTeX \\href.".to_string(),
                                    target: Some(label.clone()),
                                });
                                None
                            };
                            let nested = parse_inline_latex_runs_depth(&label, strict_mode, diagnostics, warnings, depth + 1)?;
                            for mut nr in nested {
                                if safe_url.is_some() {
                                    nr.underline = Some(true);
                                    nr.link_url = safe_url.clone();
                                }
                                runs.push(nr);
                            }
                            i = after;
                            continue;
                        }
                    }
                }
                "url" => {
                    if let Some((url, after)) = read_braced_arg(src, end) {
                        flush_buf(&mut buf, &mut runs);
                        let safe_url = if is_safe_export_url(&url) {
                            Some(url.clone())
                        } else {
                            None
                        };
                        runs.push(PdfTextRunInput {
                            text: url.nfc().collect::<String>(),
                            bold: None,
                            italic: None,
                            underline: Some(safe_url.is_some()),
                            strikeout: None,
                            code: Some(true),
                            font_size_pt: None,
                            color: None,
                            background_color: None,
                            font_name: None,
                            link_url: safe_url,
                        });
                        i = after;
                        continue;
                    }
                }
                "newline" | "linebreak" | "par" => {
                    buf.push(' ');
                    i = end;
                    continue;
                }
                "item" => {
                    i = end;
                    continue;
                }
                _ => {
                    if !cmd.is_empty() && strict_mode {
                        return Err(PdfWasmError::latex_unsupported_feature(
                            &format!("\\{cmd}"),
                            1,
                            1,
                        ));
                    }
                    if !cmd.is_empty() {
                        diagnostics.push(LatexDiagnosticOut {
                            severity: "warning",
                            code: "unsupported-latex-command".to_string(),
                            message: format!("Unrecognized LaTeX command '\\{cmd}' ignored."),
                            line: None,
                            column: None,
                            snippet: Some(format!("\\{cmd}")),
                        });
                    }
                    if let Some((inner, after)) = read_braced_arg(src, end) {
                        buf.push_str(&inner);
                        i = after;
                    } else {
                        i = end.max(i + 1);
                    }
                    continue;
                }
            }
        }

        if ch_b == b'{' || ch_b == b'}' {
            i += 1;
            continue;
        }

        if let Some(ch) = src[i..].chars().next() {
            buf.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    flush_buf(&mut buf, &mut runs);
    Ok(runs)
}

fn runs_to_plain_text(runs: &[PdfTextRunInput]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect::<String>()
}

fn split_unescaped_ampersand(row_str: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = row_str.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let mut backslashes = 0usize;
            let mut k = i;
            while k > 0 && bytes[k - 1] == b'\\' {
                backslashes += 1;
                k -= 1;
            }
            if backslashes.is_multiple_of(2) {
                out.push(&row_str[start..i]);
                start = i + 1;
            }
        }
        i += 1;
    }
    out.push(&row_str[start..]);
    out
}

fn parse_tabular_block(
    body: &str,
    strict_mode: bool,
    diagnostics: &mut Vec<LatexDiagnosticOut>,
    warnings: &mut Vec<PaginationWarning>,
) -> Result<Option<PdfBlockInput>, PdfWasmError> {
    let (_, after_spec) = read_braced_arg(body, 0).unwrap_or((String::new(), 0));
    let mut table_src = body[after_spec..].trim().to_string();
    for rule in ["\\toprule", "\\midrule", "\\bottomrule", "\\hline"] {
        table_src = table_src.replace(rule, "");
    }
    let raw_rows: Vec<&str> = table_src
        .split("\\\\")
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect();
    if raw_rows.is_empty() {
        return Ok(None);
    }
    let mut parsed_rows: Vec<Vec<String>> = Vec::with_capacity(raw_rows.len());
    for row_str in raw_rows {
        let mut cells = Vec::new();
        for cell_raw in split_unescaped_ampersand(row_str) {
            let runs = parse_inline_latex_runs(cell_raw.trim(), strict_mode, diagnostics, warnings)?;
            cells.push(runs_to_plain_text(&runs).trim().to_string());
        }
        parsed_rows.push(cells);
    }
    let headers = parsed_rows.remove(0);
    let columns: Vec<PdfTableColumnInput> = headers
        .iter()
        .map(|h| PdfTableColumnInput {
            key: None,
            header: h.clone(),
            width_pt: None,
            min_width_pt: None,
            weight: Some(1.0),
            align: None,
            pinned: None,
        })
        .collect();
    Ok(Some(PdfBlockInput::Table {
        headers,
        rows: parsed_rows,
        columns: Some(columns),
        rich_rows: None,
        repeat_header: Some(true),
        wide_table_strategy: None,
        pinned_column_count: None,
        pagination: None,
    }))
}

fn parse_list_items(
    body: &str,
    strict_mode: bool,
    diagnostics: &mut Vec<LatexDiagnosticOut>,
    warnings: &mut Vec<PaginationWarning>,
) -> Result<Vec<PdfListItemInput>, PdfWasmError> {
    let mut items = Vec::new();
    for part in body.split("\\item").skip(1) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let runs = parse_inline_latex_runs(trimmed, strict_mode, diagnostics, warnings)?;
        let txt = runs_to_plain_text(&runs);
        items.push(PdfListItemInput {
            text: Some(txt),
            runs: Some(runs),
            indent_level: Some(0),
        });
    }
    Ok(items)
}

fn parse_geometry_margin_pt(opts_str: &str) -> Option<f64> {
    for part in opts_str.split(',') {
        let p = part.trim().to_ascii_lowercase();
        if let Some(val) = p.strip_prefix("margin=") {
            if let Some(num) = val.strip_suffix("in").and_then(|s| s.parse::<f64>().ok()) {
                return Some((num * 72.0).clamp(18.0, 144.0));
            }
            if let Some(num) = val.strip_suffix("cm").and_then(|s| s.parse::<f64>().ok()) {
                return Some((num * 28.3465).clamp(18.0, 144.0));
            }
            if let Some(num) = val.strip_suffix("pt").and_then(|s| s.parse::<f64>().ok()) {
                return Some(num.clamp(18.0, 144.0));
            }
        }
    }
    None
}

pub fn convert_latex_to_pdf(
    input: &LatexConvertInput,
) -> Result<(Vec<u8>, ConvertLatexResultMeta), PdfWasmError> {
    if input.latex.trim().is_empty() {
        return Err(PdfWasmError::latex_syntax_error("LaTeX input is empty", 1, 1));
    }
    let strict_mode = input.strict_mode.unwrap_or(false);
    let cleaned = strip_latex_comments_preserving_lines(&input.latex);
    validate_security_and_syntax(&cleaned)?;

    let (without_defs, macros) = extract_macros_and_strip_defs(&cleaned);
    let expanded = expand_user_macros(
        &without_defs,
        &macros,
        input.max_macro_depth.unwrap_or(64),
        input.max_macro_expansions.unwrap_or(10_000),
    )?;
    validate_security_and_syntax(&expanded)?;

    let mut diagnostics: Vec<LatexDiagnosticOut> = Vec::new();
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

    let mut page_size = input.page_size.clone();
    let mut orientation = input.orientation.clone();
    let mut margins_pt = input.margins_pt.clone();
    let mut doc_title = input.title.clone();
    let mut doc_author: Option<String> = None;
    let mut doc_date: Option<String> = None;

    let (preamble, body) = if let Some(begin_pos) = expanded.find("\\begin{document}") {
        let after_begin = begin_pos + "\\begin{document}".len();
        let end_pos = expanded[after_begin..]
            .find("\\end{document}")
            .map(|r| after_begin + r)
            .unwrap_or(expanded.len());
        (&expanded[..begin_pos], &expanded[after_begin..end_pos])
    } else {
        ("", expanded.as_str())
    };

    // Inspect preamble commands
    let mut pi = 0usize;
    while pi < preamble.len() {
        if preamble.as_bytes()[pi] == b'\\' {
            let mut end = pi + 1;
            while end < preamble.len() && preamble.as_bytes()[end].is_ascii_alphabetic() {
                end += 1;
            }
            let cmd = &preamble[pi + 1..end];
            let opt_arg = read_bracket_arg(preamble, end);
            let after_opt = opt_arg.as_ref().map(|(_, n)| *n).unwrap_or(end);
            match cmd {
                "documentclass" => {
                    if let Some((opts_s, _)) = opt_arg {
                        let lower = opts_s.to_ascii_lowercase();
                        if lower.contains("a4paper") && page_size.is_none() {
                            page_size = Some(serde_json::json!("A4"));
                        } else if lower.contains("letterpaper") && page_size.is_none() {
                            page_size = Some(serde_json::json!("Letter"));
                        }
                        if lower.contains("landscape") && orientation.is_none() {
                            orientation = Some("landscape".to_string());
                        }
                    }
                    if let Some((cls, after)) = read_braced_arg(preamble, after_opt) {
                        if !matches!(cls.trim(), "article" | "report" | "book") && strict_mode {
                            return Err(PdfWasmError::latex_unsupported_feature(
                                &format!("\\documentclass{{{cls}}}"),
                                1,
                                1,
                            ));
                        }
                        pi = after;
                        continue;
                    }
                }
                "usepackage" => {
                    if let Some((opts_s, _)) = opt_arg {
                        if let Some(m) = parse_geometry_margin_pt(&opts_s) {
                            if margins_pt.is_none() {
                                margins_pt = Some(MarginsPt {
                                    top: m,
                                    right: m,
                                    bottom: m,
                                    left: m,
                                });
                            }
                        }
                    }
                    if let Some((pkgs, after)) = read_braced_arg(preamble, after_opt) {
                        for pkg in pkgs.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            if !RECOGNIZED_PACKAGES.contains(&pkg) {
                                if strict_mode {
                                    return Err(PdfWasmError::latex_unsupported_feature(
                                        &format!("\\usepackage{{{pkg}}}"),
                                        1,
                                        1,
                                    ));
                                }
                                diagnostics.push(LatexDiagnosticOut {
                                    severity: "warning",
                                    code: "unsupported-latex-package".to_string(),
                                    message: format!("LaTeX package '{pkg}' is not part of the built-in subset and was ignored."),
                                    line: None,
                                    column: None,
                                    snippet: Some(pkg.to_string()),
                                });
                            }
                        }
                        pi = after;
                        continue;
                    }
                }
                "title" => {
                    if let Some((t, after)) = read_braced_arg(preamble, after_opt) {
                        if doc_title.is_none() {
                            let runs = parse_inline_latex_runs(&t, strict_mode, &mut diagnostics, &mut warnings)?;
                            doc_title = Some(runs_to_plain_text(&runs));
                        }
                        pi = after;
                        continue;
                    }
                }
                "author" => {
                    if let Some((a, after)) = read_braced_arg(preamble, after_opt) {
                        let runs = parse_inline_latex_runs(&a, strict_mode, &mut diagnostics, &mut warnings)?;
                        doc_author = Some(runs_to_plain_text(&runs));
                        pi = after;
                        continue;
                    }
                }
                "date" => {
                    if let Some((d, after)) = read_braced_arg(preamble, after_opt) {
                        let runs = parse_inline_latex_runs(&d, strict_mode, &mut diagnostics, &mut warnings)?;
                        doc_date = Some(runs_to_plain_text(&runs));
                        pi = after;
                        continue;
                    }
                }
                _ => {
                    pi = end;
                    continue;
                }
            }
        }
        pi += 1;
    }

    let empty_images = BTreeMap::new();
    let resolved_images = input.resolved_images.as_ref().unwrap_or(&empty_images);
    let mut blocks: Vec<PdfBlockInput> = Vec::new();
    let mut section_titles: Vec<String> = Vec::new();
    let mut toc_insert_idx: Option<usize> = None;

    // Compile body in two passes: collect structural blocks
    let mut bi = 0usize;
    let mut para_buf = String::new();
    let flush_para = |pbuf: &mut String,
                      out: &mut Vec<PdfBlockInput>,
                      diags: &mut Vec<LatexDiagnosticOut>,
                      warns: &mut Vec<PaginationWarning>|
     -> Result<(), PdfWasmError> {
        let trimmed = pbuf.trim().to_string();
        pbuf.clear();
        if trimmed.is_empty() {
            return Ok(());
        }
        let runs = parse_inline_latex_runs(&trimmed, strict_mode, diags, warns)?;
        let txt = runs_to_plain_text(&runs);
        if !txt.trim().is_empty() {
            out.push(PdfBlockInput::Paragraph {
                text: txt,
                runs: Some(runs),
                font_size_pt: None,
                align: None,
                pagination: None,
            });
        }
        Ok(())
    };

    while bi < body.len() {
        let rest = &body[bi..];
        if rest.starts_with("\n\n") || rest.starts_with("\r\n\r\n") {
            flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
            bi += if rest.starts_with("\r\n\r\n") { 4 } else { 2 };
            continue;
        }
        if let Some(after_open) = rest.strip_prefix("\\[") {
            if let Some(end_rel) = after_open.find("\\]") {
                flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                let math_raw = &after_open[..end_rel];
                let rendered = translate_math_unicode(math_raw);
                blocks.push(PdfBlockInput::Paragraph {
                    text: rendered.clone(),
                    runs: Some(vec![PdfTextRunInput {
                        text: rendered,
                        bold: None,
                        italic: Some(true),
                        underline: None,
                        strikeout: None,
                        code: None,
                        font_size_pt: None,
                        color: None,
                        background_color: None,
                        font_name: None,
                        link_url: None,
                    }]),
                    font_size_pt: None,
                    align: Some("center".to_string()),
                    pagination: None,
                });
                diagnostics.push(LatexDiagnosticOut {
                    severity: "info",
                    code: "math-fallback-unicode".to_string(),
                    message: "Display math rendered via Unicode glyph fallback.".to_string(),
                    line: None,
                    column: None,
                    snippet: Some(math_raw.chars().take(48).collect()),
                });
                bi += 4 + end_rel;
                continue;
            }
        }
        if body.as_bytes()[bi] == b'\\' {
            let mut end = bi + 1;
            while end < body.len() && body.as_bytes()[end].is_ascii_alphabetic() {
                end += 1;
            }
            if end < body.len() && body.as_bytes()[end] == b'*' {
                end += 1;
            }
            let cmd_raw = &body[bi + 1..end];
            let cmd = cmd_raw.trim_end_matches('*');
            match cmd {
                "maketitle" => {
                    flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                    if let Some(ref t) = doc_title {
                        blocks.push(PdfBlockInput::Heading {
                            level: 1,
                            text: t.clone(),
                            runs: Some(vec![make_plain_run(t)]),
                            align: Some("center".to_string()),
                            keep_with_next: Some(true),
                            pagination: None,
                        });
                    }
                    let meta_line = [doc_author.clone(), doc_date.clone()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" — ");
                    if !meta_line.is_empty() {
                        blocks.push(PdfBlockInput::Paragraph {
                            text: meta_line.clone(),
                            runs: Some(vec![make_plain_run(&meta_line)]),
                            font_size_pt: None,
                            align: Some("center".to_string()),
                            pagination: None,
                        });
                    }
                    bi = end;
                    continue;
                }
                "tableofcontents" => {
                    flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                    toc_insert_idx = Some(blocks.len());
                    blocks.push(PdfBlockInput::HorizontalRule {
                        color: None,
                        thickness_pt: None,
                    });
                    bi = end;
                    continue;
                }
                "section" | "subsection" | "subsubsection" | "paragraph" => {
                    let level = match cmd {
                        "section" => 1,
                        "subsection" => 2,
                        "subsubsection" => 3,
                        _ => 4,
                    };
                    if let Some((title_raw, after)) = read_braced_arg(body, end) {
                        flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                        let runs = parse_inline_latex_runs(&title_raw, strict_mode, &mut diagnostics, &mut warnings)?;
                        let txt = runs_to_plain_text(&runs);
                        section_titles.push(txt.clone());
                        blocks.push(PdfBlockInput::Heading {
                            level,
                            text: txt,
                            runs: Some(runs),
                            align: None,
                            keep_with_next: Some(true),
                            pagination: None,
                        });
                        bi = after;
                        continue;
                    }
                }
                "newpage" | "pagebreak" | "clearpage" => {
                    flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                    blocks.push(PdfBlockInput::PageBreak);
                    bi = end;
                    continue;
                }
                "hrule" | "rule" => {
                    flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                    let mut after = end;
                    if cmd == "rule" {
                        if let Some((_, a1)) = read_braced_arg(body, after) {
                            if let Some((_, a2)) = read_braced_arg(body, a1) {
                                after = a2;
                            }
                        }
                    }
                    blocks.push(PdfBlockInput::HorizontalRule {
                        color: None,
                        thickness_pt: None,
                    });
                    bi = after;
                    continue;
                }
                "includegraphics" => {
                    let (opt_arg, after_opt) = match read_bracket_arg(body, end) {
                        Some((opt, next)) => (Some(opt), next),
                        None => (None, end),
                    };
                    let width_pt = parse_includegraphics_width_pt(opt_arg.as_deref());
                    if let Some((img_key, after)) = read_braced_arg(body, after_opt) {
                        flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                        let bytes = resolved_images.get(img_key.trim()).cloned();
                        let omit_missing = input.on_asset_error.as_deref() == Some("omit");
                        if bytes.is_some() || !omit_missing {
                            if bytes.is_none() {
                                warnings.push(PaginationWarning {
                                    code: "asset-placeholder-used".to_string(),
                                    message: format!("Image asset '{img_key}' not resolved; rendered placeholder."),
                                    target: Some(img_key.clone()),
                                });
                            }
                            blocks.push(PdfBlockInput::Image {
                                bytes_len: bytes.as_ref().map(|b| b.len()).unwrap_or(0),
                                bytes,
                                bytes_offset: 0,
                                width_pt,
                                height_pt: Some((width_pt * 0.57).round()),
                                alt_text: Some(img_key),
                                pagination: None,
                            });
                        }
                        bi = after;
                        continue;
                    }
                }
                "begin" => {
                    if let Some((env_name, after_begin_brace)) = read_braced_arg(body, end) {
                        if let Some((end_abs, after_env)) =
                            find_matching_end_env(body, after_begin_brace, &env_name)
                        {
                            flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;
                            let inner = &body[after_begin_brace..end_abs];
                            match env_name.as_str() {
                                "itemize" | "enumerate" | "description" => {
                                    let items = parse_list_items(
                                        inner,
                                        strict_mode,
                                        &mut diagnostics,
                                        &mut warnings,
                                    )?;
                                    blocks.push(PdfBlockInput::List {
                                        ordered: env_name == "enumerate",
                                        start: None,
                                        items,
                                        pagination: None,
                                    });
                                }
                                "quote" | "quotation" => {
                                    let runs = parse_inline_latex_runs(
                                        inner.trim(),
                                        strict_mode,
                                        &mut diagnostics,
                                        &mut warnings,
                                    )?;
                                    let txt = runs_to_plain_text(&runs);
                                    blocks.push(PdfBlockInput::Blockquote {
                                        text: Some(txt),
                                        runs: Some(runs),
                                        border_color: None,
                                        background_color: None,
                                        pagination: None,
                                    });
                                }
                                "verbatim" | "lstlisting" => {
                                    blocks.push(PdfBlockInput::CodeBlock {
                                        code: inner.trim_matches('\n').nfc().collect(),
                                        language: None,
                                        background_color: None,
                                        pagination: None,
                                    });
                                }
                                "tabular" => {
                                    if let Some(tbl) = parse_tabular_block(
                                        inner,
                                        strict_mode,
                                        &mut diagnostics,
                                        &mut warnings,
                                    )? {
                                        blocks.push(tbl);
                                    }
                                }
                                "figure" | "table" => {
                                    // Unwrap simple tabular/includegraphics inside float
                                    if let Some(t_pos) = inner.find("\\begin{tabular}") {
                                        let t_start = t_pos + "\\begin{tabular}".len();
                                        let t_end = inner[t_start..]
                                            .find("\\end{tabular}")
                                            .map(|r| t_start + r)
                                            .unwrap_or(inner.len());
                                        if let Some(tbl) = parse_tabular_block(
                                            &inner[t_start..t_end],
                                            strict_mode,
                                            &mut diagnostics,
                                            &mut warnings,
                                        )? {
                                            blocks.push(tbl);
                                        }
                                    }
                                    if let Some(ig_pos) = inner.find("\\includegraphics") {
                                        let ig_after = ig_pos + "\\includegraphics".len();
                                        let after_opt = read_bracket_arg(inner, ig_after)
                                            .map(|(_, n)| n)
                                            .unwrap_or(ig_after);
                                        if let Some((img_key, _)) = read_braced_arg(inner, after_opt) {
                                            let bytes = resolved_images.get(img_key.trim()).cloned();
                                            let omit_missing =
                                                input.on_asset_error.as_deref() == Some("omit");
                                            if bytes.is_some() || !omit_missing {
                                                if bytes.is_none() {
                                                    warnings.push(PaginationWarning {
                                                        code: "asset-placeholder-used".to_string(),
                                                        message: format!("Image asset '{img_key}' not resolved; rendered placeholder."),
                                                        target: Some(img_key.clone()),
                                                    });
                                                }
                                                blocks.push(PdfBlockInput::Image {
                                                    bytes_len: bytes.as_ref().map(|b| b.len()).unwrap_or(0),
                                                    bytes,
                                                    bytes_offset: 0,
                                                    width_pt: 280.0,
                                                    height_pt: Some(160.0),
                                                    alt_text: Some(img_key),
                                                    pagination: None,
                                                });
                                            }
                                        }
                                    }
                                    if let Some(cap_pos) = inner.find("\\caption") {
                                        let cap_after = cap_pos + "\\caption".len();
                                        if let Some((cap_raw, _)) = read_braced_arg(inner, cap_after) {
                                            let runs = parse_inline_latex_runs(
                                                cap_raw.trim(),
                                                strict_mode,
                                                &mut diagnostics,
                                                &mut warnings,
                                            )?;
                                            let txt = runs_to_plain_text(&runs);
                                            if !txt.trim().is_empty() {
                                                blocks.push(PdfBlockInput::Paragraph {
                                                    text: txt,
                                                    runs: Some(runs),
                                                    font_size_pt: Some(10.0),
                                                    align: Some("center".to_string()),
                                                    pagination: None,
                                                });
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    if strict_mode {
                                        let (line, col) = line_col_at(body, bi);
                                        return Err(PdfWasmError::latex_unsupported_feature(
                                            &format!("\\begin{{{env_name}}}"),
                                            line,
                                            col,
                                        ));
                                    }
                                    let runs = parse_inline_latex_runs(
                                        inner.trim(),
                                        strict_mode,
                                        &mut diagnostics,
                                        &mut warnings,
                                    )?;
                                    let txt = runs_to_plain_text(&runs);
                                    if !txt.trim().is_empty() {
                                        blocks.push(PdfBlockInput::Paragraph {
                                            text: txt,
                                            runs: Some(runs),
                                            font_size_pt: None,
                                            align: None,
                                            pagination: None,
                                        });
                                    }
                                }
                            }
                            bi = after_env;
                            continue;
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(ch) = body[bi..].chars().next() {
            if ch == '\n' || ch == '\r' {
                para_buf.push(' ');
            } else {
                para_buf.push(ch);
            }
            bi += ch.len_utf8();
        } else {
            break;
        }
    }
    flush_para(&mut para_buf, &mut blocks, &mut diagnostics, &mut warnings)?;

    if let Some(idx) = toc_insert_idx {
        if !section_titles.is_empty() {
            let items: Vec<PdfListItemInput> = section_titles
                .iter()
                .map(|s| PdfListItemInput {
                    text: Some(s.clone()),
                    runs: Some(vec![make_plain_run(s)]),
                    indent_level: Some(0),
                })
                .collect();
            blocks.insert(
                idx,
                PdfBlockInput::List {
                    ordered: true,
                    start: None,
                    items,
                    pagination: None,
                },
            );
        }
    }

    if blocks.is_empty() {
        blocks.push(PdfBlockInput::Paragraph {
            text: " ".to_string(),
            runs: Some(vec![make_plain_run(" ")]),
            font_size_pt: None,
            align: None,
            pagination: None,
        });
    }

    let mut metadata = input.metadata.clone();
    if metadata.is_none() && (doc_title.is_some() || doc_author.is_some()) {
        metadata = Some(MetadataPatchInput {
            title: doc_title.clone(),
            author: doc_author,
            subject: None,
            keywords: None,
            creator: Some("@zealakit/pdf/latex".to_string()),
            producer: None,
        });
    }

    let (pdf_bytes, meta) = generate_pdf_with_meta(
        &GeneratePdfInput {
            title: doc_title,
            metadata,
            page_size,
            orientation,
            margins_pt,
            header_text: input.header_text.clone(),
            footer_text: input.footer_text.clone(),
            pagination: input.pagination.clone(),
            blocks,
            ext_g_states: None,
            shadings: None,
            patterns: None,
            form_x_objects: None,
            subset_fonts: input.subset_fonts,
            fonts: input.fonts.clone(),
        },
        warnings,
    )?;

    Ok((
        pdf_bytes,
        ConvertLatexResultMeta {
            page_count: meta.page_count,
            diagnostics,
            warnings: meta.warnings,
        },
    ))
}
