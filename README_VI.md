# @zealakit/pdf

High-performance Rust/Wasm PDF core, pure-Rust rasterizer, AI /tools, and headless UI adapters.

- Phiên bản: `1.0.0-beta.1`
- Giấy phép: MIT (nqhed - Huy Ed. Nguyen)

Đọc bằng [English](./README.md) | [中文](./README_CN.md).

## Tính năng chính

- **Chỉnh sửa khứ hồi & Lưu tăng dần:** Mở PDF hiện có bằng `openPdf`, đọc/cập nhật/xoá chú thích, thay thế hoặc chèn ảnh, sửa metadata, ẩn vùng nhạy cảm (`saveMode: "rewrite"`), hoặc lưu nối đuôi an toàn chữ ký số (`saveMode: "auto" | "incremental"`).
- **Tạo PDF phân trang thông minh & HTML <-> PDF hai chiều:** Tạo PDF vector bằng `generatePdf`, chuyển đổi DOM/HTML+CSS sang PDF qua `@zealakit/pdf/html` (`convertHtmlToPdf`, `convertHtmlToPdfWithReport`), hoặc xuất PDF sang HTML5 `"semantic"` / `"layout"` an toàn XSS bằng `convertPdfToHtml`.
- **PDF-to-Markdown cho AI/RAG (`@zealakit/pdf/markdown`):** Tái cấu trúc PDF thành GitHub-Flavored Markdown sạch bằng `convertPdfToMarkdown` với khử header/footer lặp, bảng GFM không trùng lặp, nối từ gạch nối, YAML frontmatter và trích xuất ảnh có giới hạn.
- **Adapter xuất dữ liệu:** Xuất tài liệu giàu định dạng (`exportDocumentToPdf`) và bảng lớn dạng stream (`exportTableToPdf`) không phụ thuộc runtime ngoài.
- **So sánh, Tối ưu, Chữ ký số PAdES, OCR, Layer & PDF/A-2b:** So sánh phiên bản (`@zealakit/pdf/diff`), nén tài nguyên (`optimizePdf`), ký & xác thực PAdES-B-B/B-T (`@zealakit/pdf/sign`), nhúng lớp chữ OCR (`embedOcrTextLayer`), bật/tắt layer CAD `/OCG` (`getLayers`), và chuẩn hoá `PDF/A-2b`.
