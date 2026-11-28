use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};

use crate::decrypt::require_permission;
use crate::inspect::PdfRectPt;
use crate::store::PdfDocContext;
use crate::text::{extract_text, resolve_page_indices, ExtractTextOpts, PdfTextSpan};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractTablesOpts {
    pub pages: Option<Vec<usize>>,
    pub csv_formula_guard: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTableCell {
    pub row: usize,
    pub col: usize,
    pub row_span: usize,
    pub col_span: usize,
    pub text: String,
    pub rect_pt: PdfRectPt,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTable {
    pub page_index: usize,
    pub bbox_pt: PdfRectPt,
    pub row_count: usize,
    pub col_count: usize,
    pub cells: Vec<PdfTableCell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markdown: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub csv: Option<String>,
}

pub fn escape_csv_cell(raw: &str, formula_guard: bool) -> String {
    let guarded = if formula_guard
        && matches!(raw.bytes().next(), Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r'))
    {
        format!("'{raw}")
    } else {
        raw.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

pub fn extract_tables(
    ctx: &PdfDocContext,
    opts: &ExtractTablesOpts,
) -> Result<Vec<PdfTable>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_copy, "extractTables")?;
    let page_indices = resolve_page_indices(
        ctx.document.pages.len(),
        opts.pages.as_deref(),
        None,
        None,
    )?;
    let formula_guard = opts.csv_formula_guard.unwrap_or(true);
    let text_pages = extract_text(
        ctx,
        &ExtractTextOpts {
            pages: Some(page_indices),
            start_page: None,
            end_page: None,
            include_spans: Some(true),
            normalize_nfc: Some(true),
        },
    )?;

    let mut tables = Vec::new();
    for page in text_pages {
        let spans = page.spans.unwrap_or_default();
        if let Some(table) = detect_table_from_spans(page.page_index, &spans, formula_guard) {
            tables.push(table);
        }
    }
    Ok(tables)
}

fn detect_table_from_spans(
    page_index: usize,
    spans: &[PdfTextSpan],
    formula_guard: bool,
) -> Option<PdfTable> {
    if spans.len() < 4 {
        return None;
    }

    // Cluster Y rows (descending Y)
    let mut row_ys: Vec<f64> = Vec::new();
    for sp in spans {
        if !row_ys.iter().any(|&y| (y - sp.rect_pt.y).abs() <= 4.0) {
            row_ys.push(sp.rect_pt.y);
        }
    }
    row_ys.sort_by(|a, b| b.total_cmp(a));
    if row_ys.len() < 2 {
        return None;
    }

    // Cluster X columns (ascending X)
    let mut col_xs: Vec<f64> = Vec::new();
    for sp in spans {
        if !col_xs.iter().any(|&x| (x - sp.rect_pt.x).abs() <= 10.0) {
            col_xs.push(sp.rect_pt.x);
        }
    }
    col_xs.sort_by(|a, b| a.total_cmp(b));
    if col_xs.len() < 2 {
        return None;
    }

    let row_count = row_ys.len();
    let col_count = col_xs.len();
    let mut grid: Vec<Vec<String>> = vec![vec![String::new(); col_count]; row_count];
    let mut rects: Vec<Vec<Option<PdfRectPt>>> = vec![vec![None; col_count]; row_count];

    for sp in spans {
        let r = row_ys
            .iter()
            .enumerate()
            .min_by(|(_, ya), (_, yb)| (sp.rect_pt.y - *ya).abs().total_cmp(&(sp.rect_pt.y - *yb).abs()))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let c = col_xs
            .iter()
            .enumerate()
            .min_by(|(_, xa), (_, xb)| (sp.rect_pt.x - *xa).abs().total_cmp(&(sp.rect_pt.x - *xb).abs()))
            .map(|(i, _)| i)
            .unwrap_or(0);

        if !grid[r][c].is_empty() {
            grid[r][c].push(' ');
        }
        grid[r][c].push_str(sp.text.trim());
        rects[r][c] = Some(sp.rect_pt.clone());
    }

    let mut cells = Vec::with_capacity(row_count * col_count);
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for r in 0..row_count {
        for c in 0..col_count {
            let rect_pt = rects[r][c].clone().unwrap_or(PdfRectPt {
                x: col_xs[c],
                y: row_ys[r],
                width: 40.0,
                height: 12.0,
            });
            min_x = min_x.min(rect_pt.x);
            min_y = min_y.min(rect_pt.y);
            max_x = max_x.max(rect_pt.x + rect_pt.width);
            max_y = max_y.max(rect_pt.y + rect_pt.height);
            cells.push(PdfTableCell {
                row: r,
                col: c,
                row_span: 1,
                col_span: 1,
                text: grid[r][c].clone(),
                rect_pt,
            });
        }
    }

    let mut md_lines = Vec::with_capacity(row_count + 1);
    for (r_idx, row) in grid.iter().enumerate() {
        let cols: Vec<String> = row.iter().map(|c| c.replace('|', "\\|")).collect();
        md_lines.push(format!("| {} |", cols.join(" | ")));
        if r_idx == 0 {
            let sep = vec!["---"; col_count].join(" | ");
            md_lines.push(format!("| {sep} |"));
        }
    }

    let mut csv_lines = Vec::with_capacity(row_count);
    for row in &grid {
        let cols: Vec<String> = row
            .iter()
            .map(|c| escape_csv_cell(c, formula_guard))
            .collect();
        csv_lines.push(cols.join(","));
    }

    Some(PdfTable {
        page_index,
        bbox_pt: PdfRectPt {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
        },
        row_count,
        col_count,
        cells,
        markdown: Some(md_lines.join("\n")),
        csv: Some(csv_lines.join("\n")),
    })
}
