export type HtmlPaperFormat = "A4" | "A5";
export type HtmlPresetId = "basic" | "long-pagination" | "complex-report";

export type HtmlPaperSpec = {
  readonly label: string;
  readonly pageSize:
    | "A4"
    | "Letter"
    | { readonly widthPt: number; readonly heightPt: number };
};

export const HTML_PAPER_FORMATS: Readonly<
  Record<HtmlPaperFormat, HtmlPaperSpec>
> = {
  A4: {
    label: "A4 (595.28 × 841.89 pt)",
    pageSize: "A4",
  },
  A5: {
    label: "A5 (419.53 × 595.28 pt)",
    pageSize: { widthPt: 419.53, heightPt: 595.28 },
  },
};

export const BASIC_HTML = `<article style="font-family: sans-serif; color: #0f172a; padding: 12px;">
  <h1 style="color: #1d4ed8; margin-bottom: 8px;">Báo cáo Kỹ thuật Vector HTML-to-PDF</h1>
  <p style="margin-bottom: 12px;">Xuất PDF chuẩn vector với đầy đủ dấu Tiếng Việt (ă, â, đ, ê, ô, ơ, ư) và bảng biểu linh hoạt.</p>
  <table style="width: 100%; border-collapse: collapse;">
    <thead>
      <tr style="background: #e2e8f0;">
        <th style="padding: 8px; text-align: left;">Thành phần</th>
        <th style="padding: 8px; text-align: left;">Động cơ</th>
        <th style="padding: 8px; text-align: left;">Trạng thái</th>
      </tr>
    </thead>
    <tbody>
      <tr><td style="padding: 8px;">Core &amp; Diff</td><td style="padding: 8px;">Rust / Wasm</td><td style="padding: 8px;">Sẵn sàng</td></tr>
      <tr><td style="padding: 8px;">PAdES Sign</td><td style="padding: 8px;">ECDSA P-256</td><td style="padding: 8px;">Xác thực</td></tr>
    </tbody>
  </table>
</article>`;

function buildLongPaginationHtml(): string {
  const sections = Array.from({ length: 14 }, (_, idx) => {
    const n = idx + 1;
    return `
  <section style="margin-bottom: 14px; padding: 10px; border: 1px solid #cbd5e1; border-radius: 6px; background: ${idx % 2 === 0 ? "#ffffff" : "#f8fafc"};">
    <h2 style="color: #1e40af; font-size: 15px; margin: 0 0 6px 0;">Section ${n}: Automatic Pagination &amp; Flowing Content Block</h2>
    <p style="margin: 0 0 6px 0; line-height: 1.5;">
      Paragraph ${n}.1 verifies natural line wrapping, widow/orphan handling, and automatic page breaks when flowing long narrative content across A4 or A5 boundaries. Tiếng Việt có dấu: ă, â, đ, ê, ô, ơ, ư — kiểm tra ngắt trang tự động.
    </p>
    <ul style="margin: 0; padding-left: 18px; line-height: 1.45;">
      <li>Item ${n}.A — Deterministic glyph positioning and font metrics verification.</li>
      <li>Item ${n}.B — Automatic page break check when block height exceeds remaining printable area.</li>
    </ul>
  </section>`;
  }).join("\n");

  const rows = Array.from({ length: 36 }, (_, idx) => {
    const row = idx + 1;
    const status =
      row % 3 === 0 ? "Verified" : row % 3 === 1 ? "Pass" : "Queued";
    return `      <tr style="background: ${idx % 2 === 0 ? "#ffffff" : "#f1f5f9"};">
        <td style="padding: 6px 8px; border-bottom: 1px solid #e2e8f0;">#${String(row).padStart(2, "0")}</td>
        <td style="padding: 6px 8px; border-bottom: 1px solid #e2e8f0;">Pagination Checkpoint ${row}</td>
        <td style="padding: 6px 8px; border-bottom: 1px solid #e2e8f0;">Auto-flow</td>
        <td style="padding: 6px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">${(row * 17.5).toFixed(1)} pt</td>
        <td style="padding: 6px 8px; border-bottom: 1px solid #e2e8f0;">${status}</td>
      </tr>`;
  }).join("\n");

  return `<article style="font-family: sans-serif; color: #0f172a; font-size: 12px;">
  <header style="border-bottom: 2px solid #1d4ed8; padding-bottom: 10px; margin-bottom: 14px;">
    <h1 style="color: #0f172a; font-size: 20px; margin: 0 0 4px 0;">Long Multi-Page Pagination Stress Test</h1>
    <p style="color: #475569; margin: 0;">14 flowing sections + 36-row table to verify automatic page breaks on A4 and A5.</p>
  </header>
${sections}
  <h2 style="color: #1e40af; font-size: 16px; margin: 16px 0 8px 0;">Continuous Multi-Page Table (36 Rows)</h2>
  <table style="width: 100%; border-collapse: collapse; font-size: 11px;">
    <thead>
      <tr style="background: #1e293b; color: #f8fafc;">
        <th style="padding: 7px 8px; text-align: left;">ID</th>
        <th style="padding: 7px 8px; text-align: left;">Checkpoint</th>
        <th style="padding: 7px 8px; text-align: left;">Mode</th>
        <th style="padding: 7px 8px; text-align: right;">Offset</th>
        <th style="padding: 7px 8px; text-align: left;">Status</th>
      </tr>
    </thead>
    <tbody>
${rows}
    </tbody>
  </table>
</article>`;
}

function buildComplexReportHtml(): string {
  const appendixItems = Array.from({ length: 12 }, (_, idx) => {
    const n = idx + 1;
    return `    <li style="margin-bottom: 6px;">
      <strong>Audit Rule A-${String(n).padStart(2, "0")}:</strong> Ensures deterministic font embedding, color contrast, table cell padding, and clean automatic page break transitions across A4 and compact A5 sheets.
    </li>`;
  }).join("\n");

  return `<article style="font-family: sans-serif; color: #0f172a; font-size: 12px; line-height: 1.5;">
  <header style="background: #0f172a; color: #f8fafc; padding: 14px 16px; border-radius: 8px; margin-bottom: 14px;">
    <div style="font-size: 10px; text-transform: uppercase; letter-spacing: 0.08em; color: #38bdf8;">Zealakit PDF Engine · Q4 Technical Dossier</div>
    <h1 style="margin: 4px 0 6px 0; font-size: 20px; color: #ffffff;">Complex HTML-to-PDF Layout &amp; Pagination Report</h1>
    <p style="margin: 0; color: #cbd5e1; font-size: 11px;">Báo cáo tổng hợp: KPI cards, nested tables, callouts, code blocks, inline SVG, and multi-page appendix.</p>
  </header>

  <section style="margin-bottom: 14px;">
    <h2 style="font-size: 15px; color: #1d4ed8; border-bottom: 1px solid #cbd5e1; padding-bottom: 4px;">1. Executive KPI Summary</h2>
    <table style="width: 100%; border-collapse: separate; border-spacing: 8px 0; margin-top: 8px;">
      <tr>
        <td style="background: #eff6ff; border: 1px solid #bfdbfe; border-radius: 6px; padding: 10px; width: 33%;">
          <div style="font-size: 10px; color: #1e40af;">RENDER THROUGHPUT</div>
          <div style="font-size: 18px; font-weight: 700; color: #0f172a;">1,240 p/min</div>
          <div style="font-size: 10px; color: #475569;">+18.4% vs baseline</div>
        </td>
        <td style="background: #ecfdf5; border: 1px solid #a7f3d0; border-radius: 6px; padding: 10px; width: 33%;">
          <div style="font-size: 10px; color: #065f46;">FONT SUBSETTING</div>
          <div style="font-size: 18px; font-weight: 700; color: #0f172a;">99.8%</div>
          <div style="font-size: 10px; color: #475569;">Latin + Vietnamese UTF-8</div>
        </td>
        <td style="background: #fefce8; border: 1px solid #fde68a; border-radius: 6px; padding: 10px; width: 33%;">
          <div style="font-size: 10px; color: #92400e;">WASM FOOTPRINT</div>
          <div style="font-size: 18px; font-weight: 700; color: #0f172a;">&lt; 900 KB</div>
          <div style="font-size: 10px; color: #475569;">Single-threaded +simd128</div>
        </td>
      </tr>
    </table>
  </section>

  <section style="margin-bottom: 14px;">
    <h2 style="font-size: 15px; color: #1d4ed8; border-bottom: 1px solid #cbd5e1; padding-bottom: 4px;">2. Inline Vector SVG Chart</h2>
    <div style="border: 1px solid #e2e8f0; border-radius: 6px; padding: 10px; background: #f8fafc; margin-top: 8px;">
      <svg xmlns="http://www.w3.org/2000/svg" width="460" height="110" viewBox="0 0 460 110">
        <rect x="0" y="0" width="460" height="110" rx="6" fill="#ffffff" />
        <rect x="24" y="54" width="60" height="36" rx="4" fill="#38bdf8" />
        <rect x="110" y="34" width="60" height="56" rx="4" fill="#2563eb" />
        <rect x="196" y="20" width="60" height="70" rx="4" fill="#1d4ed8" />
        <rect x="282" y="42" width="60" height="48" rx="4" fill="#0ea5e9" />
        <rect x="368" y="14" width="60" height="76" rx="4" fill="#0284c7" />
        <text x="36" y="104" font-size="10" fill="#334155">Core</text>
        <text x="120" y="104" font-size="10" fill="#334155">HTML</text>
        <text x="206" y="104" font-size="10" fill="#334155">Diff</text>
        <text x="292" y="104" font-size="10" fill="#334155">Sign</text>
        <text x="374" y="104" font-size="10" fill="#334155">PDF/A</text>
      </svg>
    </div>
  </section>

  <section style="margin-bottom: 14px;">
    <h2 style="font-size: 15px; color: #1d4ed8; border-bottom: 1px solid #cbd5e1; padding-bottom: 4px;">3. Detailed Benchmark Matrix</h2>
    <table style="width: 100%; border-collapse: collapse; margin-top: 8px; font-size: 11px;">
      <thead>
        <tr style="background: #1e293b; color: #ffffff;">
          <th style="padding: 7px 8px; text-align: left;">Module</th>
          <th style="padding: 7px 8px; text-align: left;">Paper Size</th>
          <th style="padding: 7px 8px; text-align: right;">Pages</th>
          <th style="padding: 7px 8px; text-align: right;">Latency</th>
          <th style="padding: 7px 8px; text-align: left;">Verification</th>
        </tr>
      </thead>
      <tbody>
        <tr><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">htmlToPdf</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">A4 Portrait</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">3</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">14.2 ms</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">Pass</td></tr>
        <tr style="background: #f8fafc;"><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">htmlToPdf</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">A5 Compact</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">5</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">18.9 ms</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">Pass</td></tr>
        <tr><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">signPdfCryptographic</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">A4 / A5</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">1–5</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">6.1 ms</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">ECDSA P-256</td></tr>
        <tr style="background: #f8fafc;"><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">convertToPdfA</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">A4 Archival</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">3</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0; text-align: right;">9.8 ms</td><td style="padding: 7px 8px; border-bottom: 1px solid #e2e8f0;">PDF/A-2b</td></tr>
      </tbody>
    </table>
  </section>

  <section style="margin-bottom: 14px;">
    <h2 style="font-size: 15px; color: #1d4ed8; border-bottom: 1px solid #cbd5e1; padding-bottom: 4px;">4. Callouts, Blockquote &amp; Code Snippet</h2>
    <div style="background: #eff6ff; border-left: 4px solid #2563eb; padding: 10px 12px; margin: 8px 0;">
      <strong>Architecture Note:</strong> Universal Core runs without DOM globals in Node.js, Edge Workers, and Browser Workers.
    </div>
    <div style="background: #fef2f2; border-left: 4px solid #dc2626; padding: 10px 12px; margin: 8px 0;">
      <strong>Compliance Warning:</strong> Never embed external unverified remote fonts or HTML sinks without sanitization.
    </div>
    <blockquote style="margin: 8px 0; padding: 8px 12px; border-left: 3px solid #94a3b8; color: #334155; font-style: italic;">
      "Deterministic layout ensures identical page breaks across macOS, Linux, and browser runtimes."
    </blockquote>
    <pre style="background: #0f172a; color: #e2e8f0; padding: 10px 12px; border-radius: 6px; font-size: 11px; overflow: hidden;"><code>const report = await convertHtmlToPdfWithReport(html, {
  pageSize: { widthPt: 419.53, heightPt: 595.28 }, // A5
  orientation: "portrait",
  marginsPt: { top: 36, right: 32, bottom: 36, left: 32 },
});</code></pre>
  </section>

  <section>
    <h2 style="font-size: 15px; color: #1d4ed8; border-bottom: 1px solid #cbd5e1; padding-bottom: 4px;">5. Multi-Page Appendix &amp; Audit Checklist</h2>
    <ol style="padding-left: 20px; margin-top: 8px;">
${appendixItems}
    </ol>
  </section>
</article>`;
}

export const HTML_PRESETS: Readonly<
  Record<HtmlPresetId, { readonly label: string; readonly html: string }>
> = {
  basic: {
    label: "Basic (Latin + Vietnamese)",
    html: BASIC_HTML,
  },
  "long-pagination": {
    label: "Long Content (Auto Page Break Stress)",
    html: buildLongPaginationHtml(),
  },
  "complex-report": {
    label: "Complex Report (KPI + SVG + Table + Callouts + Code)",
    html: buildComplexReportHtml(),
  },
};
