use pdf_core_wasm::manipulate::{
    merge_pdfs, split_pdf, MergeOpts, PageRangeSpec, SplitOpts,
};
use pdf_core_wasm::store::{remove_handle, with_handle, with_handles};
use pdf_core_wasm::tables::{extract_tables, ExtractTablesOpts};
use pdf_core_wasm::text::{extract_text, search_text, ExtractTextOpts, SearchTextOpts};
use pdf_core_wasm::{open_document, OpenOptions};

fn build_pdf(objects: &[(u32, Vec<u8>)], trailer_extra: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (id, body) in objects {
        offsets.push((*id, out.len()));
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = out.len();
    let max_id = objects.iter().map(|(id, _)| *id).max().unwrap_or(0);
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max_id + 1).as_bytes());
    for i in 1..=max_id {
        if let Some((_, off)) = offsets.iter().find(|(id, _)| *id == i) {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        } else {
            out.extend_from_slice(b"0000000000 65535 f \n");
        }
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R {trailer_extra} >>\nstartxref\n{xref_pos}\n%%EOF\n",
            max_id + 1
        )
        .as_bytes(),
    );
    out
}

fn stream_obj(data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

#[test]
fn extracts_two_column_reading_order_and_nfc_vietnamese_search_ec_pdf_21() {
    // NFD Vietnamese: "Tie\u{0302}\u{0301}ng Vie\u{0323}\u{0302}t"
    // Two columns separated by >= 12pt gutter: Left at x=50, Right at x=350
    let cmap = b"/CIDInit /ProcSet findresource begin
12 dict begin begincmap
1 beginbfchar
<01> <0054>
<02> <0069>
<03> <0065>
<04> <0302>
<05> <0301>
<06> <006E>
<07> <0067>
endbfchar
endcmap";

    // Left column (x=50): "LeftTop" (y=700), "LeftBottom" (y=680)
    // Right column (x=350): "RightTop" (y=700), plus NFD "Tieng" via ToUnicode
    let content = b"BT /F1 12 Tf 1 0 0 1 50 700 Tm (LeftTop) Tj 1 0 0 1 350 700 Tm (RightTop) Tj 1 0 0 1 50 680 Tm (LeftBottom) Tj 1 0 0 1 350 680 Tm <01020304050607> Tj ET";

    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type0 /ToUnicode 6 0 R >>".to_vec()),
            (5, stream_obj(content)),
            (6, stream_obj(cmap)),
        ],
        "",
    );

    let handle = open_document(&pdf, &OpenOptions::default()).expect("open");
    let pages = with_handle(handle, |ctx| {
        extract_text(
            ctx,
            &ExtractTextOpts {
                include_spans: Some(true),
                normalize_nfc: Some(true),
                ..Default::default()
            },
        )
    })
    .expect("extract");

    let text = &pages[0].text;
    let left_pos = text.find("LeftBottom").expect("LeftBottom");
    let right_pos = text.find("RightTop").expect("RightTop");
    assert!(left_pos < right_pos, "Left column must finish before right column: {text}");
    assert!(text.contains("Tiếng"), "Expected NFC normalized Tiếng in: {text}");

    let matches = with_handle(handle, |ctx| {
        search_text(
            ctx,
            &SearchTextOpts {
                query: "tieng".to_string(),
                pages: None,
                case_sensitive: Some(false),
                diacritic_insensitive: Some(true),
                whole_word: Some(true),
                max_matches: None,
            },
        )
    })
    .expect("search");
    assert_eq!(matches.len(), 1);
    assert!(!matches[0].rects_pt.is_empty());
    let _ = remove_handle(handle);
}

#[test]
fn extracts_table_and_guards_csv_formulas() {
    let content = b"BT /F1 12 Tf \
1 0 0 1 50 700 Tm (Item) Tj 1 0 0 1 200 700 Tm (Formula) Tj \
1 0 0 1 50 680 Tm (Calc) Tj 1 0 0 1 200 680 Tm (=cmd|'/C calc'!A0) Tj ET";

    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_vec()),
            (4, stream_obj(content)),
        ],
        "",
    );

    let handle = open_document(&pdf, &OpenOptions::default()).expect("open");
    let tables = with_handle(handle, |ctx| extract_tables(ctx, &ExtractTablesOpts::default()))
        .expect("tables");
    assert_eq!(tables.len(), 1);
    let csv = tables[0].csv.as_deref().expect("csv");
    assert!(csv.contains("'=cmd|'/C calc'!A0"), "CSV formula guard missing: {csv}");
    let _ = remove_handle(handle);
}

#[test]
fn split_gc_drops_unreachable_image_and_strips_dangerous_js() {
    let huge_img = vec![0xABu8; 200_000];
    let mut img_obj = format!(
        "<< /Type /XObject /Subtype /Image /Width 100 /Height 100 /Length {} >>\nstream\n",
        huge_img.len()
    )
    .into_bytes();
    img_obj.extend_from_slice(&huge_img);
    img_obj.extend_from_slice(b"\nendstream");

    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (app.alert(1)) >> >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
            (4, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Big 5 0 R >> >> >>".to_vec()),
            (5, img_obj),
        ],
        "",
    );

    let handle = open_document(&pdf, &OpenOptions::default()).expect("open");
    let split_bytes = with_handle(handle, |ctx| {
        split_pdf(
            ctx,
            &SplitOpts {
                ranges: vec![PageRangeSpec::Single(0)],
                preserve_outline: Some(false),
                strip_dangerous_actions: Some(true),
            },
        )
    })
    .expect("split");

    assert!(split_bytes.len() < 10_000, "GC failed, size = {}", split_bytes.len());
    let text = String::from_utf8_lossy(&split_bytes);
    assert!(!text.contains("/OpenAction"));
    assert!(!text.contains("/JavaScript"));
    assert!(!text.contains("/JS"));
    let _ = remove_handle(handle);
}

#[test]
fn merge_renames_colliding_acroform_fields() {
    let doc_bytes = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>".to_vec()),
            (4, b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (fullName) /Rect [10 10 100 30] >>".to_vec()),
        ],
        "",
    );

    let h0 = open_document(&doc_bytes, &OpenOptions::default()).expect("h0");
    let h1 = open_document(&doc_bytes, &OpenOptions::default()).expect("h1");
    let merged = with_handle(h0, |c0| {
        with_handle(h1, |c1| {
            merge_pdfs(
                &[c0, c1],
                &MergeOpts {
                    form_conflict_policy: Some("rename".to_string()),
                    bookmark_titles: Some(vec!["Doc 0".to_string(), "Doc 1".to_string()]),
                    strip_dangerous_actions: Some(true),
                },
            )
        })
    })
    .expect("merge");

    // Check hex-encoded field names doc0__fullName and doc1__fullName
    let hm = open_document(&merged, &OpenOptions::default()).expect("open merged");
    let has_renamed = with_handle(hm, |ctx| {
        let mut found0 = false;
        let mut found1 = false;
        for obj in ctx.document.objects.values() {
            if let Some(d) = obj.as_dict() {
                if let Some(t) = d.get("T").and_then(|o| o.as_bytes()) {
                    if t == b"doc0__fullName" {
                        found0 = true;
                    }
                    if t == b"doc1__fullName" {
                        found1 = true;
                    }
                }
            }
        }
        Ok(found0 && found1)
    })
    .expect("check");
    assert!(has_renamed);
    let _ = remove_handle(h0);
    let _ = remove_handle(h1);
    let _ = remove_handle(hm);
}

#[test]
fn merge_2050_handles_iteratively_without_stack_overflow_test_pdf_05() {
    let single_page = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec()),
        ],
        "",
    );

    let count = 2_050usize;
    let mut handles = Vec::with_capacity(count);
    for _ in 0..count {
        handles.push(open_document(&single_page, &OpenOptions::default()).expect("open"));
    }

    let merged = with_handles(&handles, |refs| {
        merge_pdfs(
            refs,
            &MergeOpts {
                form_conflict_policy: None,
                bookmark_titles: None,
                strip_dangerous_actions: Some(false),
            },
        )
    })
    .expect("merge 2050 handles");

    let hm = open_document(&merged, &OpenOptions::default()).expect("open merged");
    let page_count = with_handle(hm, |ctx| Ok(ctx.document.pages.len())).expect("pages");
    assert_eq!(page_count, count);

    let _ = remove_handle(hm);
    for h in handles {
        let _ = remove_handle(h);
    }
}
