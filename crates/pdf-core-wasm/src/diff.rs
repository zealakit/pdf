use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};

use crate::forms::get_form_fields;
use crate::inspect::{inspect_document, PdfRectPt};
use crate::store::PdfDocContext;
use crate::text::{extract_text, ExtractTextOpts};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffPdfOpts {
    pub align_pages: Option<bool>,
    pub ignore_whitespace: Option<bool>,
    pub ignore_case: Option<bool>,
    pub detect_numeric_changes: Option<bool>,
    pub compare_forms: Option<bool>,
    pub compare_metadata: Option<bool>,
    pub max_changes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NumericDelta {
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDiffChange {
    pub kind: &'static str,
    pub page_index_base: Option<usize>,
    pub page_index_revised: Option<usize>,
    pub base_text: Option<String>,
    pub revised_text: Option<String>,
    pub base_rects_pt: Vec<PdfRectPt>,
    pub revised_rects_pt: Vec<PdfRectPt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numeric_delta: Option<NumericDelta>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageDiffSummary {
    pub status: &'static str,
    pub page_index_base: Option<usize>,
    pub page_index_revised: Option<usize>,
    pub similarity_score: f64,
    pub change_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFieldDiff {
    pub field_name: String,
    pub base_value: serde_json::Value,
    pub revised_value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfMetadataDiff {
    pub key: &'static str,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDiffResult {
    pub identical: bool,
    pub page_summaries: Vec<PdfPageDiffSummary>,
    pub changes: Vec<PdfDiffChange>,
    pub truncated: bool,
    pub field_diffs: Vec<PdfFieldDiff>,
    pub metadata_diffs: Vec<PdfMetadataDiff>,
}

#[derive(Debug, Clone)]
struct WordToken {
    raw: String,
    norm: String,
    rect: PdfRectPt,
}

fn normalize_word(raw: &str, ignore_case: bool) -> String {
    if ignore_case {
        raw.to_lowercase()
    } else {
        raw.to_string()
    }
}

fn page_tokens(
    ctx: &PdfDocContext,
    ignore_whitespace: bool,
    ignore_case: bool,
) -> Result<Vec<Vec<WordToken>>, PdfWasmError> {
    let extracted = extract_text(
        ctx,
        &ExtractTextOpts {
            pages: None,
            start_page: None,
            end_page: None,
            include_spans: Some(true),
            normalize_nfc: Some(true),
        },
    )?;
    let mut pages = Vec::with_capacity(extracted.len());
    for page in extracted {
        let mut tokens = Vec::new();
        if let Some(spans) = page.spans {
            for sp in spans {
                let pieces: Vec<&str> = if ignore_whitespace {
                    sp.text.split_whitespace().collect()
                } else if sp.text.is_empty() {
                    Vec::new()
                } else {
                    vec![sp.text.as_str()]
                };
                for piece in pieces {
                    let trimmed = if ignore_whitespace {
                        piece.trim()
                    } else {
                        piece
                    };
                    if trimmed.is_empty() {
                        continue;
                    }
                    tokens.push(WordToken {
                        raw: trimmed.to_string(),
                        norm: normalize_word(trimmed, ignore_case),
                        rect: sp.rect_pt.clone(),
                    });
                }
            }
        } else {
            for piece in page.text.split_whitespace() {
                tokens.push(WordToken {
                    raw: piece.to_string(),
                    norm: normalize_word(piece, ignore_case),
                    rect: PdfRectPt {
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        height: 0.0,
                    },
                });
            }
        }
        pages.push(tokens);
    }
    Ok(pages)
}

fn shingles(tokens: &[WordToken]) -> BTreeSet<String> {
    if tokens.is_empty() {
        return BTreeSet::new();
    }
    if tokens.len() < 5 {
        return tokens.iter().map(|t| t.norm.clone()).collect();
    }
    let mut set = BTreeSet::new();
    for win in tokens.windows(5) {
        let joined = win
            .iter()
            .map(|t| t.norm.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        set.insert(joined);
    }
    set
}

fn jaccard_similarity(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let inter = a.intersection(b).count();
    let uni = a.union(b).count();
    if uni == 0 {
        0.0
    } else {
        inter as f64 / uni as f64
    }
}

fn parse_numeric(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if cleaned.is_empty() || cleaned == "-" || cleaned == "." {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

fn diff_token_slices(
    base_idx: usize,
    rev_idx: usize,
    a: &[WordToken],
    b: &[WordToken],
    detect_numeric: bool,
    remaining_budget: usize,
) -> (Vec<PdfDiffChange>, bool) {
    let n = a.len();
    let m = b.len();
    // Guard DP memory for unusually huge pages by capping LCS matrix at 1200x1200
    if n > 1200 || m > 1200 {
        let base_norm: Vec<&str> = a.iter().map(|t| t.norm.as_str()).collect();
        let rev_norm: Vec<&str> = b.iter().map(|t| t.norm.as_str()).collect();
        if base_norm == rev_norm {
            return (Vec::new(), false);
        }
        let base_str: String = a.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>().join(" ");
        let rev_str: String = b.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>().join(" ");
        let change = PdfDiffChange {
            kind: "modified",
            page_index_base: Some(base_idx),
            page_index_revised: Some(rev_idx),
            base_text: Some(base_str),
            revised_text: Some(rev_str),
            base_rects_pt: a.first().map(|t| vec![t.rect.clone()]).unwrap_or_default(),
            revised_rects_pt: b.first().map(|t| vec![t.rect.clone()]).unwrap_or_default(),
            numeric_delta: None,
        };
        return (vec![change], false);
    }

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if a[i].norm == b[j].norm {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    #[derive(Clone)]
    enum Op {
        Del(usize),
        Add(usize),
    }
    let mut ops = Vec::new();
    let mut i = 0;
    let mut j = 0;
    while i < n && j < m {
        if a[i].norm == b[j].norm {
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            ops.push(Op::Del(i));
            i += 1;
        } else {
            ops.push(Op::Add(j));
            j += 1;
        }
    }
    while i < n {
        ops.push(Op::Del(i));
        i += 1;
    }
    while j < m {
        ops.push(Op::Add(j));
        j += 1;
    }

    let mut changes = Vec::new();
    let mut truncated = false;
    let mut k = 0;
    while k < ops.len() {
        if changes.len() >= remaining_budget {
            truncated = true;
            break;
        }
        match (&ops[k], ops.get(k + 1)) {
            (Op::Del(ai), Some(Op::Add(bj))) => {
                let num_delta = if detect_numeric {
                    match (parse_numeric(&a[*ai].raw), parse_numeric(&b[*bj].raw)) {
                        (Some(f), Some(t)) if (f - t).abs() > f64::EPSILON => {
                            Some(NumericDelta { from: f, to: t })
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                changes.push(PdfDiffChange {
                    kind: "modified",
                    page_index_base: Some(base_idx),
                    page_index_revised: Some(rev_idx),
                    base_text: Some(a[*ai].raw.clone()),
                    revised_text: Some(b[*bj].raw.clone()),
                    base_rects_pt: vec![a[*ai].rect.clone()],
                    revised_rects_pt: vec![b[*bj].rect.clone()],
                    numeric_delta: num_delta,
                });
                k += 2;
            }
            (Op::Del(ai), _) => {
                changes.push(PdfDiffChange {
                    kind: "deleted",
                    page_index_base: Some(base_idx),
                    page_index_revised: Some(rev_idx),
                    base_text: Some(a[*ai].raw.clone()),
                    revised_text: None,
                    base_rects_pt: vec![a[*ai].rect.clone()],
                    revised_rects_pt: Vec::new(),
                    numeric_delta: None,
                });
                k += 1;
            }
            (Op::Add(bj), _) => {
                changes.push(PdfDiffChange {
                    kind: "added",
                    page_index_base: Some(base_idx),
                    page_index_revised: Some(rev_idx),
                    base_text: None,
                    revised_text: Some(b[*bj].raw.clone()),
                    base_rects_pt: Vec::new(),
                    revised_rects_pt: vec![b[*bj].rect.clone()],
                    numeric_delta: None,
                });
                k += 1;
            }
        }
    }
    (changes, truncated)
}

pub fn diff_pdfs(
    base: &PdfDocContext,
    revised: &PdfDocContext,
    opts: &DiffPdfOpts,
) -> Result<PdfDiffResult, PdfWasmError> {
    let align_pages = opts.align_pages.unwrap_or(true);
    let ignore_ws = opts.ignore_whitespace.unwrap_or(true);
    let ignore_case = opts.ignore_case.unwrap_or(false);
    let detect_num = opts.detect_numeric_changes.unwrap_or(true);
    let max_changes = opts.max_changes.unwrap_or(500).max(1);

    let base_pages = page_tokens(base, ignore_ws, ignore_case)?;
    let rev_pages = page_tokens(revised, ignore_ws, ignore_case)?;

    let mut page_summaries = Vec::new();
    let mut changes = Vec::new();
    let mut truncated = false;

    if !align_pages {
        let max_p = base_pages.len().max(rev_pages.len());
        for p in 0..max_p {
            match (base_pages.get(p), rev_pages.get(p)) {
                (Some(bp), Some(rp)) => {
                    let sim = jaccard_similarity(&shingles(bp), &shingles(rp));
                    let rem = max_changes.saturating_sub(changes.len());
                    let (mut ch, tr) = diff_token_slices(p, p, bp, rp, detect_num, rem);
                    if tr {
                        truncated = true;
                    }
                    let count = ch.len();
                    changes.append(&mut ch);
                    page_summaries.push(PdfPageDiffSummary {
                        status: if count == 0 { "unchanged" } else { "modified" },
                        page_index_base: Some(p),
                        page_index_revised: Some(p),
                        similarity_score: sim,
                        change_count: count,
                    });
                }
                (Some(bp), None) => {
                    page_summaries.push(PdfPageDiffSummary {
                        status: "deleted",
                        page_index_base: Some(p),
                        page_index_revised: None,
                        similarity_score: 0.0,
                        change_count: bp.len(),
                    });
                    if !bp.is_empty() {
                        if changes.len() < max_changes {
                            changes.push(PdfDiffChange {
                                kind: "deleted",
                                page_index_base: Some(p),
                                page_index_revised: None,
                                base_text: Some(
                                    bp.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>().join(" "),
                                ),
                                revised_text: None,
                                base_rects_pt: bp.iter().take(16).map(|t| t.rect.clone()).collect(),
                                revised_rects_pt: Vec::new(),
                                numeric_delta: None,
                            });
                        } else {
                            truncated = true;
                        }
                    }
                }
                (None, Some(rp)) => {
                    page_summaries.push(PdfPageDiffSummary {
                        status: "inserted",
                        page_index_base: None,
                        page_index_revised: Some(p),
                        similarity_score: 0.0,
                        change_count: rp.len(),
                    });
                    if !rp.is_empty() {
                        if changes.len() < max_changes {
                            changes.push(PdfDiffChange {
                                kind: "added",
                                page_index_base: None,
                                page_index_revised: Some(p),
                                base_text: None,
                                revised_text: Some(
                                    rp.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>().join(" "),
                                ),
                                base_rects_pt: Vec::new(),
                                revised_rects_pt: rp.iter().take(16).map(|t| t.rect.clone()).collect(),
                                numeric_delta: None,
                            });
                        } else {
                            truncated = true;
                        }
                    }
                }
                (None, None) => {}
            }
        }
    } else {
        let bn = base_pages.len();
        let rn = rev_pages.len();
        let use_dp = bn.saturating_mul(rn) <= 250_000;
        let b_shingles: Vec<BTreeSet<String>> = if use_dp {
            base_pages.iter().map(|t| shingles(t)).collect()
        } else {
            Vec::new()
        };
        let r_shingles: Vec<BTreeSet<String>> = if use_dp {
            rev_pages.iter().map(|t| shingles(t)).collect()
        } else {
            Vec::new()
        };

        // DP global sequence alignment maximizing shingle similarity across pages
        let choice = if use_dp {
            let mut score = vec![vec![f64::NEG_INFINITY; rn + 1]; bn + 1];
            let mut ch = vec![vec![0u8; rn + 1]; bn + 1]; // 1: pair, 2: del base, 3: ins rev
            score[bn][rn] = 0.0;
            for i in (0..bn).rev() {
                score[i][rn] = score[i + 1][rn] - 0.1;
                ch[i][rn] = 2;
            }
            for j in (0..rn).rev() {
                score[bn][j] = score[bn][j + 1] - 0.1;
                ch[bn][j] = 3;
            }
            for i in (0..bn).rev() {
                for j in (0..rn).rev() {
                    let sim = jaccard_similarity(&b_shingles[i], &r_shingles[j]);
                    let pair_sc = if sim >= 0.25 {
                        score[i + 1][j + 1] + sim + 0.05
                    } else {
                        f64::NEG_INFINITY
                    };
                    let del_sc = score[i + 1][j] - 0.1;
                    let ins_sc = score[i][j + 1] - 0.1;
                    if pair_sc >= del_sc && pair_sc >= ins_sc {
                        score[i][j] = pair_sc;
                        ch[i][j] = 1;
                    } else if del_sc >= ins_sc {
                        score[i][j] = del_sc;
                        ch[i][j] = 2;
                    } else {
                        score[i][j] = ins_sc;
                        ch[i][j] = 3;
                    }
                }
            }
            ch
        } else {
            Vec::new()
        };

        let mut i = 0;
        let mut j = 0;
        while i < bn || j < rn {
            let step = if !use_dp {
                if i < bn && j < rn {
                    1
                } else if i < bn {
                    2
                } else {
                    3
                }
            } else {
                choice[i][j]
            };
            match step {
                1 => {
                    let sim = if use_dp {
                        jaccard_similarity(&b_shingles[i], &r_shingles[j])
                    } else {
                        0.0
                    };
                    let rem = max_changes.saturating_sub(changes.len());
                    let (mut ch, tr) =
                        diff_token_slices(i, j, &base_pages[i], &rev_pages[j], detect_num, rem);
                    if tr {
                        truncated = true;
                    }
                    let count = ch.len();
                    changes.append(&mut ch);
                    let status = if count == 0 {
                        if i == j {
                            "unchanged"
                        } else {
                            "moved"
                        }
                    } else {
                        "modified"
                    };
                    page_summaries.push(PdfPageDiffSummary {
                        status,
                        page_index_base: Some(i),
                        page_index_revised: Some(j),
                        similarity_score: sim,
                        change_count: count,
                    });
                    i += 1;
                    j += 1;
                }
                2 => {
                    let bp = &base_pages[i];
                    page_summaries.push(PdfPageDiffSummary {
                        status: "deleted",
                        page_index_base: Some(i),
                        page_index_revised: None,
                        similarity_score: 0.0,
                        change_count: bp.len(),
                    });
                    if !bp.is_empty() {
                        if changes.len() < max_changes {
                            changes.push(PdfDiffChange {
                                kind: "deleted",
                                page_index_base: Some(i),
                                page_index_revised: None,
                                base_text: Some(
                                    bp.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>().join(" "),
                                ),
                                revised_text: None,
                                base_rects_pt: bp.iter().take(16).map(|t| t.rect.clone()).collect(),
                                revised_rects_pt: Vec::new(),
                                numeric_delta: None,
                            });
                        } else {
                            truncated = true;
                        }
                    }
                    i += 1;
                }
                _ => {
                    let rp = &rev_pages[j];
                    page_summaries.push(PdfPageDiffSummary {
                        status: "inserted",
                        page_index_base: None,
                        page_index_revised: Some(j),
                        similarity_score: 0.0,
                        change_count: rp.len(),
                    });
                    if !rp.is_empty() {
                        if changes.len() < max_changes {
                            changes.push(PdfDiffChange {
                                kind: "added",
                                page_index_base: None,
                                page_index_revised: Some(j),
                                base_text: None,
                                revised_text: Some(
                                    rp.iter().map(|t| t.raw.as_str()).collect::<Vec<_>>().join(" "),
                                ),
                                base_rects_pt: Vec::new(),
                                revised_rects_pt: rp.iter().take(16).map(|t| t.rect.clone()).collect(),
                                numeric_delta: None,
                            });
                        } else {
                            truncated = true;
                        }
                    }
                    j += 1;
                }
            }
        }
    }

    let mut field_diffs = Vec::new();
    if opts.compare_forms.unwrap_or(true) {
        let bf = get_form_fields(base)?;
        let rf = get_form_fields(revised)?;
        let b_map: BTreeMap<String, serde_json::Value> =
            bf.into_iter().map(|f| (f.name, f.value)).collect();
        let r_map: BTreeMap<String, serde_json::Value> =
            rf.into_iter().map(|f| (f.name, f.value)).collect();
        let mut all_names = BTreeSet::new();
        for k in b_map.keys() {
            all_names.insert(k.clone());
        }
        for k in r_map.keys() {
            all_names.insert(k.clone());
        }
        for name in all_names {
            let bv = b_map.get(&name).cloned().unwrap_or(serde_json::Value::Null);
            let rv = r_map.get(&name).cloned().unwrap_or(serde_json::Value::Null);
            if bv != rv {
                field_diffs.push(PdfFieldDiff {
                    field_name: name,
                    base_value: bv,
                    revised_value: rv,
                });
            }
        }
    }

    let mut metadata_diffs = Vec::new();
    if opts.compare_metadata.unwrap_or(true) {
        let bi = inspect_document(base)?;
        let ri = inspect_document(revised)?;
        let pairs: [(&'static str, Option<String>, Option<String>); 10] = [
            ("title", bi.metadata.title, ri.metadata.title),
            ("author", bi.metadata.author, ri.metadata.author),
            ("subject", bi.metadata.subject, ri.metadata.subject),
            ("keywords", bi.metadata.keywords, ri.metadata.keywords),
            ("creator", bi.metadata.creator, ri.metadata.creator),
            ("producer", bi.metadata.producer, ri.metadata.producer),
            ("creationDate", bi.metadata.creation_date, ri.metadata.creation_date),
            ("modDate", bi.metadata.mod_date, ri.metadata.mod_date),
            ("trapped", bi.metadata.trapped, ri.metadata.trapped),
            ("language", bi.metadata.language, ri.metadata.language),
        ];
        for (key, before, after) in pairs {
            if before != after {
                metadata_diffs.push(PdfMetadataDiff { key, before, after });
            }
        }
    }

    let identical = changes.is_empty()
        && field_diffs.is_empty()
        && metadata_diffs.is_empty()
        && page_summaries
            .iter()
            .all(|s| s.status == "unchanged");

    Ok(PdfDiffResult {
        identical,
        page_summaries,
        changes,
        truncated,
        field_diffs,
        metadata_diffs,
    })
}
