use pdf_core_wasm::latex::{convert_latex_to_pdf, LatexConvertInput};
use pdf_core_wasm::pdf_to_latex::{export_pdf_to_latex, PdfToLatexOpts};
use pdf_core_wasm::store::with_handle;
use pdf_core_wasm::text::{extract_text, ExtractTextOpts};
use pdf_core_wasm::{open_document, OpenOptions};

#[test]
fn compiles_latex_subset_with_vietnamese_tables_macros_and_roundtrips() {
    let latex = r#"
\documentclass{article}
\usepackage[margin=48pt]{geometry}
\usepackage{booktabs}
\usepackage{hyperref}

\title{Báo cáo Kỹ thuật Tiếng Việt}
\author{Huy Ed. Nguyen}
\newcommand{\proj}{Zealakit PDF}

\begin{document}
\maketitle

\section{Tổng quan hệ thống}
Tài liệu thử nghiệm \textbf{\proj} với dấu tiếng Việt đầy đủ (a á à ả ã ạ ă ắ ằ ẳ ẵ ặ â ấ ầ ẩ ẫ ậ đ) và công thức inline $a^2 + b^2 = c^2$.

\subsection{Danh sách tính năng}
\begin{itemize}
  \item Biên dịch \textit{PDF} không cần TeX Live
  \item Hỗ trợ \texttt{verbatim} và bảng \textbf{booktabs}
\end{itemize}

\begin{tabular}{lr}
\toprule
Thành phần & Giá trị \\
\midrule
Chi phí & 100\% \\
Tỷ lệ & A\_1 \\
\bottomrule
\end{tabular}

\end{document}
"#;

    let (pdf_bytes, meta) = convert_latex_to_pdf(&LatexConvertInput {
        latex: latex.to_string(),
        ..Default::default()
    })
    .expect("latex compiles to pdf");

    assert!(meta.page_count >= 1);
    assert!(meta
        .diagnostics
        .iter()
        .any(|d| d.code == "math-fallback-unicode"));

    let handle = open_document(&pdf_bytes, &OpenOptions::default()).expect("open pdf");
    let extracted = with_handle(handle, |ctx| {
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
    .expect("extract text");

    let combined: String = extracted.into_iter().map(|p| p.text).collect();
    assert!(combined.contains("Báo cáo Kỹ thuật Tiếng Việt"));
    assert!(combined.contains("Zealakit PDF"));
    assert!(combined.contains("Huy Ed. Nguyen"));
    assert!(combined.contains("100%"));

    let (_assets, export_meta) = with_handle(handle, |ctx| {
        export_pdf_to_latex(
            ctx,
            &PdfToLatexOpts {
                include_preamble: Some(true),
                document_class: Some("article".to_string()),
                table_style: Some("booktabs".to_string()),
                escape_special_chars: Some(true),
                ..Default::default()
            },
        )
    })
    .expect("export pdf to latex");

    assert!(export_meta.is_best_effort_reflow);
    assert!(export_meta.page_count >= 1);
    assert!(export_meta.preamble.contains("\\documentclass{article}"));
    assert!(export_meta.latex.contains("\\begin{document}"));
    assert!(export_meta.latex.contains("100\\%"));
    assert!(export_meta.latex.contains("\\_"));

    let (_assets2, body_only) = with_handle(handle, |ctx| {
        export_pdf_to_latex(
            ctx,
            &PdfToLatexOpts {
                include_preamble: Some(false),
                table_style: Some("tabular".to_string()),
                ..Default::default()
            },
        )
    })
    .expect("export body only");

    assert_eq!(body_only.latex, body_only.body);
    assert!(!body_only.latex.contains("\\documentclass"));
}

#[test]
fn rejects_sandbox_escapes_syntax_errors_and_macro_bombs() {
    let write18 = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\documentclass{article}\n\\begin{document}\n\\immediate\\write18{id}\n\\end{document}".to_string(),
        ..Default::default()
    })
    .expect_err("write18 must fail");
    assert_eq!(write18.code, "PDF4018_LATEX_UNSUPPORTED_FEATURE");

    let input_fs = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\begin{document}\n\\input{/etc/passwd}\n\\end{document}".to_string(),
        ..Default::default()
    })
    .expect_err("input must fail");
    assert_eq!(input_fs.code, "PDF4018_LATEX_UNSUPPORTED_FEATURE");

    let syntax = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\section{Broken\nNext line}".to_string(),
        ..Default::default()
    });
    if let Err(err) = syntax {
        assert_eq!(err.code, "PDF4017_LATEX_SYNTAX_ERROR");
        assert!(err.details["line"].as_u64().is_some());
    }

    let unbalanced_env = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\begin{itemize}\n\\item One\n\\end{enumerate}".to_string(),
        ..Default::default()
    })
    .expect_err("mismatched env must fail");
    assert_eq!(unbalanced_env.code, "PDF4017_LATEX_SYNTAX_ERROR");
    assert!(unbalanced_env.details["line"].as_u64().is_some());

    let bomb = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\newcommand{\\loopx}{\\loopx\\loopx}\n\\begin{document}\n\\loopx\n\\end{document}".to_string(),
        max_macro_depth: Some(8),
        max_macro_expansions: Some(64),
        ..Default::default()
    })
    .expect_err("macro bomb must fail");
    assert_eq!(bomb.code, "PDF4019_LATEX_COMPILE_FAILED");

    let permissive = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\unknowncommand{abc}".to_string(),
        strict_mode: Some(false),
        ..Default::default()
    })
    .expect("non-strict warns on unknown cmd");
    assert!(permissive
        .1
        .diagnostics
        .iter()
        .any(|d| d.code == "unsupported-latex-command" && d.severity == "warning"));

    let strict = convert_latex_to_pdf(&LatexConvertInput {
        latex: "\\unknowncommand{abc}".to_string(),
        strict_mode: Some(true),
        ..Default::default()
    })
    .expect_err("strict mode rejects unknown cmd");
    assert_eq!(strict.code, "PDF4018_LATEX_UNSUPPORTED_FEATURE");
}

#[test]
fn handles_utf8_verbatim_comments_escaped_ampersand_and_omit_asset_policy() {
    let latex = r#"
\documentclass{article}
\begin{document}
\begin{verbatim}
Tiếng Việt % giữ nguyên comment trong verbatim
\end{verbatim}
\begin{tabular}{lr}
\toprule
Bộ phận & Ngân sách \\
\midrule
R\&D & 100\% \\
\bottomrule
\end{tabular}
\begin{figure}
\includegraphics{missing.png}
\caption{Biểu đồ doanh thu}
\end{figure}
\end{document}
"#;

    let (pdf_omit, meta_omit) = convert_latex_to_pdf(&LatexConvertInput {
        latex: latex.to_string(),
        on_asset_error: Some("omit".to_string()),
        ..Default::default()
    })
    .expect("utf8 verbatim and escaped tabular compile cleanly");

    assert!(meta_omit.page_count >= 1);
    assert!(!meta_omit
        .warnings
        .iter()
        .any(|w| w.code == "asset-placeholder-used"));

    let h = open_document(&pdf_omit, &OpenOptions::default()).expect("open pdf");
    let pages = with_handle(h, |ctx| {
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
    .expect("extract text");
    let combined: String = pages.into_iter().map(|p| p.text).collect();
    assert!(combined.contains("Tiếng Việt % giữ nguyên comment trong verbatim"));
    assert!(combined.contains("R&D"));
    assert!(combined.contains("Biểu đồ doanh thu"));
}
