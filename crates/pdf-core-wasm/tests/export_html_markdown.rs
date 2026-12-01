use pdf_core_wasm::html::{convert_html_to_pdf, HtmlConvertInput};
use pdf_core_wasm::pdf_to_html::{export_pdf_to_html, PdfToHtmlOpts};
use pdf_core_wasm::pdf_to_md::{export_pdf_to_markdown, PdfToMarkdownOpts};
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::{open_document, OpenOptions};

fn build_minimal_pdf(pages_spec: &[(&str, u16, Option<&str>)]) -> Vec<u8> {
    let mut out = Vec::from(b"%PDF-1.4\n".as_slice());
    let mut offsets = Vec::new();
    let mut next_id = 3u32;
    let mut page_entries = Vec::new();

    for (content, rot, uri) in pages_spec {
        let content_id = next_id;
        next_id += 1;
        let page_id = next_id;
        next_id += 1;
        let annot_id = if uri.is_some() {
            let id = next_id;
            next_id += 1;
            Some(id)
        } else {
            None
        };
        page_entries.push((page_id, content_id, annot_id, *rot, *content, *uri));
    }

    let font_id = next_id;

    let push_obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, id: u32, body: &str| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
    };

    push_obj(&mut out, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = page_entries.iter().map(|p| format!("{} 0 R", p.0)).collect();
    push_obj(
        &mut out,
        &mut offsets,
        2,
        &format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_entries.len()),
    );

    for (page_id, content_id, annot_id, rot, content, uri) in &page_entries {
        let stream_body = format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            content
        );
        push_obj(&mut out, &mut offsets, *content_id, &stream_body);
        let annots_entry = match annot_id {
            Some(aid) => format!(" /Annots [{aid} 0 R]"),
            None => String::new(),
        };
        let page_body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /CropBox [0 0 595 842] /Rotate {rot} /Resources << /Font << /F1 {font_id} 0 R >> >> /Contents {content_id} 0 R{annots_entry} >>"
        );
        push_obj(&mut out, &mut offsets, *page_id, &page_body);
        if let (Some(aid), Some(u)) = (annot_id, uri) {
            let annot_body = format!(
                "<< /Type /Annot /Subtype /Link /Rect [50 700 300 730] /A << /S /URI /URI ({u}) >> >>"
            );
            push_obj(&mut out, &mut offsets, *aid, &annot_body);
        }
    }

    push_obj(
        &mut out,
        &mut offsets,
        font_id,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    );

    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn ec_pdf_41_html_xss_and_unsafe_uri_neutralization() {
    let bytes = build_minimal_pdf(&[(
        "BT /F1 12 Tf 60 710 Td (<script>alert(1)</script>) Tj ET",
        0,
        Some("javascript:alert(1)"),
    )]);
    let h = open_document(&bytes, &OpenOptions::default()).expect("open");
    let (_, meta) = with_handle(h, |ctx| {
        export_pdf_to_html(
            ctx,
            &PdfToHtmlOpts {
                standalone: Some(true),
                ..Default::default()
            },
        )
    })
    .expect("export html");

    assert!(!meta.html.contains("<script>alert(1)</script>"));
    assert!(meta.html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!meta.html.contains("javascript:alert"));
    assert!(meta
        .warnings
        .iter()
        .any(|w| w.code == "unsafe-link-stripped"));

    let bad_prefix = with_handle(h, |ctx| {
        export_pdf_to_html(
            ctx,
            &PdfToHtmlOpts {
                class_prefix: Some("bad\"onclick=alert(1)".to_string()),
                ..Default::default()
            },
        )
    });
    assert!(bad_prefix.is_err());
    assert_eq!(bad_prefix.err().map(|e| e.code), Some("PDF1006_INVALID_TOOL_ARGS"));
}

#[test]
fn ec_pdf_42_43_tables_masked_once_and_repeating_headers_stripped() {
    let html = r#"
      <h1>Financial Summary</h1>
      <p>Revenue grew consistently across all quarters.</p>
      <table>
        <thead><tr><th>Quarter</th><th>Revenue</th></tr></thead>
        <tbody>
          <tr><td>Q1</td><td>1000</td></tr>
          <tr><td>Q2</td><td>1250</td></tr>
        </tbody>
      </table>
    "#;
    let (pdf_bytes, _) = convert_html_to_pdf(&HtmlConvertInput {
        html: Some(html.to_string()),
        snapshot: None,
        base_css: None,
        header_text: None,
        footer_text: None,
        header_html: None,
        footer_html: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        pagination: None,
        fonts: None,
        asset_warnings: None,
        title: Some("Report".to_string()),
        metadata: None,
        resolved_images: None,
        on_asset_error: None,
    })
    .expect("html to pdf");

    let h = open_document(&pdf_bytes, &OpenOptions::default()).expect("open");
    let (_, md) = with_handle(h, |ctx| {
        export_pdf_to_markdown(
            ctx,
            &PdfToMarkdownOpts {
                include_frontmatter: Some(true),
                ..Default::default()
            },
        )
    })
    .expect("export md");

    assert!(md.markdown.contains("---\ntitle: \"Report\""));
    assert!(md.markdown.contains("<!-- page: 1 -->"));
    assert!(md.markdown.contains("| Quarter | Revenue |"));
    assert_eq!(md.markdown.matches("1250").count(), 1);

    // 4-page repeating header/footer boilerplate stripping
    let pages = [
        ("BT /F1 10 Tf 50 800 Td (Confidential Draft - Page 1) Tj 0 -100 Td (Body alpha) Tj ET", 0, None),
        ("BT /F1 10 Tf 50 800 Td (Confidential Draft - Page 2) Tj 0 -100 Td (Body beta) Tj ET", 0, None),
        ("BT /F1 10 Tf 50 800 Td (Confidential Draft - Page 3) Tj 0 -100 Td (Body gamma) Tj ET", 0, None),
        ("BT /F1 10 Tf 50 800 Td (Confidential Draft - Page 4) Tj 0 -100 Td (Body delta) Tj ET", 0, None),
    ];
    let bp_pdf = build_minimal_pdf(&pages);
    let h2 = open_document(&bp_pdf, &OpenOptions::default()).expect("open bp");
    let (_, md2) = with_handle(h2, |ctx| {
        export_pdf_to_markdown(ctx, &PdfToMarkdownOpts::default())
    })
    .expect("export bp");

    assert!(!md2.markdown.contains("Confidential Draft"));
    assert!(md2.markdown.contains("Body alpha"));
    assert!(md2.markdown.contains("Body delta"));
}

#[test]
fn ec_pdf_44_46_rotated_layout_and_markdown_escaping() {
    let bytes = build_minimal_pdf(&[(
        "BT /F1 12 Tf 50 660 Td (# Literal hash prose) Tj 0 50 Td (Link text) Tj ET",
        90,
        Some("https://zealakit.dev/docs"),
    )]);
    let h = open_document(&bytes, &OpenOptions::default()).expect("open");
    let (_, html_res) = with_handle(h, |ctx| {
        export_pdf_to_html(
            ctx,
            &PdfToHtmlOpts {
                mode: Some("layout".to_string()),
                ..Default::default()
            },
        )
    })
    .expect("layout html");

    assert_eq!(html_res.pages[0].width_pt, 842.0);
    assert_eq!(html_res.pages[0].height_pt, 595.0);
    assert!(html_res.html.contains("data-rotation=\"90\""));

    let (_, md_res) = with_handle(h, |ctx| {
        export_pdf_to_markdown(ctx, &PdfToMarkdownOpts::default())
    })
    .expect("md");
    assert!(md_res.markdown.contains("\\# Literal hash prose"));
    assert!(md_res.markdown.contains("(https://zealakit.dev/docs)"));
}

#[test]
fn tm_scaled_font_sizes_and_paragraph_reflow_work_accurately() {
    let bytes = build_minimal_pdf(&[(
        "BT /F1 1 Tf 24 0 0 24 72 720 Tm (Sample Title) Tj 12 0 0 12 72 680 Tm (First line of body) Tj 12 0 0 12 72 666 Tm (second line merged.) Tj ET",
        0,
        None,
    )]);
    let h = open_document(&bytes, &OpenOptions::default()).expect("open");
    let (_, md_res) = with_handle(h, |ctx| {
        export_pdf_to_markdown(ctx, &PdfToMarkdownOpts::default())
    })
    .expect("md");
    assert!(md_res.markdown.contains("# Sample Title"));
    assert!(md_res.markdown.contains("First line of body second line merged."));

    let (_, html_res) = with_handle(h, |ctx| {
        export_pdf_to_html(
            ctx,
            &PdfToHtmlOpts {
                mode: Some("layout".to_string()),
                ..Default::default()
            },
        )
    })
    .expect("layout");
    assert!(html_res.html.contains("font-size:24.00pt"));
    assert!(html_res.html.contains("font-size:12.00pt"));
}
