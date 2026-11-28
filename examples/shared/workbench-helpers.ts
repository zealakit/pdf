export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export type GeneratePdfFn = (spec: {
  readonly title?: string;
  readonly author?: string;
  readonly blocks: readonly (
    | {
        readonly kind: "heading";
        readonly text: string;
        readonly level: 1 | 2 | 3;
      }
    | { readonly kind: "paragraph"; readonly text: string }
    | {
        readonly kind: "table";
        readonly headers: readonly string[];
        readonly rows: readonly (readonly string[])[];
      }
    | { readonly kind: "pageBreak" }
  )[];
}) => Promise<Uint8Array>;

export async function generateMultiPageShowcasePdf(
  generatePdfFn: GeneratePdfFn,
): Promise<Uint8Array> {
  return generatePdfFn({
    title: "Zealakit Enterprise Blueprint & Form",
    author: "nqhed - Huy Ed. Nguyen",
    blocks: [
      {
        kind: "heading",
        text: "1. Architectural Blueprint & Layers",
        level: 1,
      },
      {
        kind: "paragraph",
        text: "Multi-page vector PDF generated locally in Rust/Wasm with embedded Latin+Vietnamese glyphs, interactive search, and round-trip annotations.",
      },
      {
        kind: "table",
        headers: ["Module", "Status", "Target"],
        rows: [
          ["@zealakit/pdf", "Ready", "Core + Forms + Redaction"],
          ["@zealakit/pdf/html", "Ready", "Vector HTML-to-PDF"],
          ["@zealakit/pdf/diff", "Ready", "Revision Diffing"],
          ["@zealakit/pdf/sign", "Ready", "PAdES B-B / B-T"],
        ],
      },
      { kind: "pageBreak" },
      { kind: "heading", text: "2. Vietnamese & Unicode Typography", level: 1 },
      {
        kind: "paragraph",
        text: "Báo cáo kỹ thuật hỗ trợ đầy đủ dấu Tiếng Việt (ă, â, đ, ê, ô, ơ, ư) với bộ font nhúng chuẩn vector.",
      },
    ],
  });
}

export async function generateDiffPairPdfs(
  generatePdfFn: GeneratePdfFn,
): Promise<{
  readonly basePdf: Uint8Array;
  readonly revisedPdf: Uint8Array;
}> {
  const basePdf = await generatePdfFn({
    title: "Service Agreement v1.0",
    blocks: [
      { kind: "heading", text: "Service Agreement — Revision 1", level: 1 },
      {
        kind: "paragraph",
        text: "Monthly retainer fee: $2,500 USD. Payment terms: Net 30 days.",
      },
      {
        kind: "paragraph",
        text: "Support SLA: 99.5% uptime during business hours.",
      },
    ],
  });
  const revisedPdf = await generatePdfFn({
    title: "Service Agreement v2.0",
    blocks: [
      { kind: "heading", text: "Service Agreement — Revision 2", level: 1 },
      {
        kind: "paragraph",
        text: "Monthly retainer fee: $3,200 USD. Payment terms: Net 15 days.",
      },
      {
        kind: "paragraph",
        text: "Support SLA: 99.95% uptime 24/7 with dedicated enterprise channel.",
      },
    ],
  });
  return { basePdf, revisedPdf };
}

function derLen(len: number): Uint8Array {
  if (len < 0x80) return new Uint8Array([len]);
  if (len <= 0xff) return new Uint8Array([0x81, len]);
  return new Uint8Array([0x82, (len >> 8) & 0xff, len & 0xff]);
}

function derTlv(tag: number, content: Uint8Array): Uint8Array {
  const l = derLen(content.length);
  const out = new Uint8Array(1 + l.length + content.length);
  out[0] = tag;
  out.set(l, 1);
  out.set(content, 1 + l.length);
  return out;
}

function concatBytes(...chunks: Uint8Array[]): Uint8Array {
  const total = chunks.reduce((acc, c) => acc + c.length, 0);
  const out = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    out.set(c, offset);
    offset += c.length;
  }
  return out;
}

export function buildSelfSignedX509WithSpki(spkiDer: Uint8Array): Uint8Array {
  const enc = new TextEncoder();
  const version = derTlv(0xa0, derTlv(0x02, new Uint8Array([0x02])));
  const serial = derTlv(0x02, new Uint8Array([0x01, 0x02, 0x03]));
  const sigAlg = derTlv(
    0x30,
    new Uint8Array([
      0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02,
    ]),
  );
  const cnAttr = derTlv(
    0x30,
    concatBytes(
      new Uint8Array([0x06, 0x03, 0x55, 0x04, 0x03]),
      derTlv(0x0c, enc.encode("Zealakit Signer")),
    ),
  );
  const name = derTlv(0x30, derTlv(0x31, cnAttr));
  const validity = derTlv(
    0x30,
    concatBytes(
      derTlv(0x17, enc.encode("260101000000Z")),
      derTlv(0x17, enc.encode("300101000000Z")),
    ),
  );
  const tbs = derTlv(
    0x30,
    concatBytes(version, serial, sigAlg, name, validity, name, spkiDer),
  );
  const sigBits = derTlv(0x03, new Uint8Array([0x00, 0x01]));
  return derTlv(0x30, concatBytes(tbs, sigAlg, sigBits));
}
