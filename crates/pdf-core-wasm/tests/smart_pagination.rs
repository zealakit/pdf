use pdf_core_wasm::generate::{generate_pdf_report, GeneratePdfInput, PdfBlockInput};
use pdf_core_wasm::inspect::inspect_document;
use pdf_core_wasm::pagination::{
    PdfPaginationPolicyInput, PdfTableColumnInput, PdfTextRunInput,
};
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::text::{extract_text, ExtractTextOpts};
use pdf_core_wasm::{open_document, OpenOptions};

#[test]
fn smart_pagination_keeps_heading_with_next_and_handles_oversized_box() {
    let mut blocks = Vec::new();
    for i in 0..32 {
        blocks.push(PdfBlockInput::Paragraph {
            text: format!("Filler paragraph line {i} to push cursor toward bottom of page."),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        });
    }
    blocks.push(PdfBlockInput::Heading {
        level: 2,
        text: "Section Kept With Body".to_string(),
        runs: None,
        align: None,
        keep_with_next: Some(true),
        pagination: None,
    });
    blocks.push(PdfBlockInput::Paragraph {
        text: "First paragraph under kept heading with Vietnamese: Tiếng Việt có dấu.".to_string(),
        runs: None,
        font_size_pt: Some(12.0),
        align: None,
        pagination: None,
    });
    // Oversized box taller than a full page
    let mut oversized_children = Vec::new();
    for i in 0..60 {
        oversized_children.push(PdfBlockInput::Paragraph {
            text: format!("Oversized box child line {i}."),
            runs: None,
            font_size_pt: Some(12.0),
            align: None,
            pagination: None,
        });
    }
    blocks.push(PdfBlockInput::Box {
        padding_pt: Some(10.0),
        border_width_pt: Some(1.0),
        border_color: Some("#cbd5e1".to_string()),
        border_radius_pt: None,
        background_color: Some("#f8fafc".to_string()),
        children: oversized_children,
        pagination: Some(PdfPaginationPolicyInput {
            keep_together: Some(true),
            ..Default::default()
        }),
    });

    let (bytes, meta) = generate_pdf_report(&GeneratePdfInput {
        title: Some("Smart Pagination".to_string()),
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: Some("Page {{page}} of {{totalPages}}".to_string()),
        footer_text: None,
        pagination: None,
        blocks,
        fonts: None,
        ..Default::default()
    })
    .expect("generate smart pagination");

    assert!(meta.page_count >= 2);
    assert!(meta
        .warnings
        .iter()
        .any(|w| w.code == "oversized-block-sliced"));

    let h = open_document(&bytes, &OpenOptions::default()).expect("open generated");
    let insp = with_handle(h, inspect_document).expect("inspect");
    assert_eq!(insp.page_count, meta.page_count);
    let text = with_handle(h, |ctx| {
        extract_text(
            ctx,
            &ExtractTextOpts {
                pages: None,
                start_page: None,
                end_page: None,
                include_spans: None,
                normalize_nfc: Some(true),
            },
        )
    })
    .expect("extract");
    let combined: String = text.into_iter().map(|p| p.text).collect();
    assert!(combined.contains("Tiếng Việt có dấu"));
}

#[test]
fn wide_table_split_columns_with_pinned_column_and_rich_runs() {
    let columns = (0..8)
        .map(|i| PdfTableColumnInput {
            key: Some(format!("col{i}")),
            header: format!("Column {i}"),
            width_pt: Some(120.0),
            min_width_pt: None,
            weight: None,
            align: None,
            pinned: Some(i == 0),
        })
        .collect();
    let rows = (0..60)
        .map(|r| {
            (0..8)
                .map(|c| format!("R{r}C{c}"))
                .collect::<Vec<String>>()
        })
        .collect();

    let (bytes, meta) = generate_pdf_report(&GeneratePdfInput {
        title: None,
        metadata: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        header_text: None,
        footer_text: None,
        pagination: None,
        blocks: vec![
            PdfBlockInput::Paragraph {
                text: String::new(),
                runs: Some(vec![
                    PdfTextRunInput {
                        text: "Bold ".to_string(),
                        bold: Some(true),
                        italic: None,
                        underline: None,
                        strikeout: None,
                        code: None,
                        font_size_pt: None,
                        color: None,
                        background_color: None,
                        font_name: None,
                        link_url: None,
                    },
                    PdfTextRunInput {
                        text: "Link".to_string(),
                        bold: None,
                        italic: Some(true),
                        underline: Some(true),
                        strikeout: None,
                        code: None,
                        font_size_pt: None,
                        color: Some("#2563eb".to_string()),
                        background_color: None,
                        font_name: None,
                        link_url: Some("https://example.com".to_string()),
                    },
                ]),
                font_size_pt: Some(11.0),
                align: None,
                pagination: None,
            },
            PdfBlockInput::Table {
                headers: vec![],
                rows,
                columns: Some(columns),
                rich_rows: None,
                repeat_header: Some(true),
                wide_table_strategy: Some("split-columns".to_string()),
                pinned_column_count: Some(1),
                pagination: None,
            },
        ],
        fonts: None,
        ..Default::default()
    })
    .expect("wide table");

    assert!(meta.page_count >= 2);
    assert!(bytes.starts_with(b"%PDF-"));
}
