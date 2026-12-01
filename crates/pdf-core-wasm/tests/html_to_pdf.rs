use pdf_core_wasm::html::{convert_html_to_pdf, HtmlConvertInput};
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::text::{extract_text, ExtractTextOpts};
use pdf_core_wasm::{open_document, OpenOptions};

#[test]
fn converts_styled_html_with_vietnamese_tables_and_ignores_web_css() {
    let html = r#"
      <style>
        .card { border: 1px solid #cbd5e1; background-color: #f8fafc; padding: 12pt; break-inside: avoid; }
        .floating { position: fixed; transform: rotate(5deg); display: grid; }
      </style>
      <div class="floating">
        <h1>Hóa đơn Tiếng Việt</h1>
      </div>
      <div class="card">
        <p>Khách hàng: <strong>Nguyễn Văn A</strong> — <em>Đã thanh toán</em></p>
      </div>
      <table>
        <thead><tr><th>Mặt hàng</th><th>Số tiền</th></tr></thead>
        <tbody>
          <tr><td>Dịch vụ A</td><td>100 USD</td></tr>
          <tr><td>Dịch vụ B</td><td>200 USD</td></tr>
        </tbody>
      </table>
    "#;

    let (bytes, meta) = convert_html_to_pdf(&HtmlConvertInput {
        html: Some(html.to_string()),
        snapshot: None,
        base_css: None,
        header_text: Some("Header {{page}}/{{totalPages}}".to_string()),
        footer_text: None,
        header_html: None,
        footer_html: None,
        page_size: None,
        orientation: None,
        margins_pt: None,
        pagination: None,
        fonts: None,
        asset_warnings: None,
        title: Some("Invoice".to_string()),
        metadata: None,
        resolved_images: None,
        on_asset_error: None,
    })
    .expect("convert html");

    assert!(meta.page_count >= 1);
    assert!(meta
        .warnings
        .iter()
        .any(|w| w.code == "unsupported-css-ignored"));

    let h = open_document(&bytes, &OpenOptions::default()).expect("open");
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
    assert!(combined.contains("Hóa đơn Tiếng Việt"));
    assert!(combined.contains("Nguyễn Văn A"));
}
