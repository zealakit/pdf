import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import {
  createFormFields,
  createPdfPath,
  disposePdfWorkers,
  drawSvgPath,
  embedPdfPages,
  generatePdf,
  getFormFields,
  getMetadata,
  getPageBoxes,
  heightAtSize,
  inspectPdf,
  isPdfError,
  measureText,
  openPdf,
  PdfError,
  removePdfEncryption,
  setMetadata,
  setPdfEncryption,
  sizeAtHeight,
  sizeAtWidth,
  widthOfTextAtSize,
} from "../dist/index.js";
import {
  convertMarkdownToPdf,
  convertMarkdownToPdfWithReport,
  convertPdfToMarkdown,
} from "../dist/markdown/index.js";
import {
  createPdfHistory,
  createPdfSession,
  reloadFromBytes,
} from "../dist/session/index.js";
import {
  addDocumentTimestamp,
  addSignatureValidationData,
  createExternalKmsSigner,
  createGoogleCloudKmsSigner,
  createPkcs12Signer,
  createWebCryptoSigner,
  finalizePadesArchival,
  resolveAiaCertificateChain,
  signPdfCryptographic,
  verifyPdfSignatures,
} from "../dist/sign/index.js";

after(async () => {
  await disposePdfWorkers();
});

function derLen(len: number): Uint8Array {
  if (len < 0x80) {
    return new Uint8Array([len]);
  }
  if (len <= 0xff) {
    return new Uint8Array([0x81, len]);
  }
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

function buildTestX509WithSpki(spkiDer: Uint8Array): Uint8Array {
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
    0x31,
    derTlv(
      0x30,
      concatBytes(
        derTlv(0x06, new Uint8Array([0x55, 0x04, 0x03])),
        derTlv(0x0c, enc.encode("Zealakit Audited Test Signer")),
      ),
    ),
  );
  const name = derTlv(0x30, cnAttr);
  const validity = derTlv(
    0x30,
    concatBytes(
      derTlv(0x17, enc.encode("250101000000Z")),
      derTlv(0x17, enc.encode("350101000000Z")),
    ),
  );
  const tbs = derTlv(
    0x30,
    concatBytes(version, serial, sigAlg, name, validity, name, spkiDer),
  );
  return derTlv(
    0x30,
    concatBytes(tbs, sigAlg, derTlv(0x03, new Uint8Array([0x00, 0x01]))),
  );
}

describe("Audited @zealakit/pdf Core capabilities", () => {
  test("[PDF-ABI-09] error taxonomy & isPdfError type guard", () => {
    const err = new PdfError(
      "PDF4013_SIGNER_FAILED",
      "manipulate",
      "failed",
      true,
    );
    assert.equal(isPdfError(err), true);
    assert.equal(err.code, "PDF4013_SIGNER_FAILED");
    assert.equal(err.category, "signature");
    assert.equal(isPdfError(new Error("plain")), false);
  });

  test("[PDF-META-01] metadata trapped/language & all 5 page boxes", async () => {
    const base = await generatePdf({
      title: "Metadata Test",
      blocks: [{ kind: "paragraph", text: "Hello boxes" }],
    });
    const updated = await setMetadata(base, {
      title: "Hợp đồng tiếng Việt",
      trapped: "True",
      language: "vi-VN",
      incremental: true,
    });
    const meta = await getMetadata(updated);
    assert.equal(meta.title, "Hợp đồng tiếng Việt");
    assert.equal(meta.trapped, "True");
    assert.equal(meta.language, "vi-VN");

    const boxes = await getPageBoxes(updated, 0);
    assert.ok(boxes.mediaBox.width > 500);
    assert.ok(boxes.cropBox.width > 500);
    assert.ok("bleedBox" in boxes);
    assert.ok("trimBox" in boxes);
    assert.ok("artBox" in boxes);
  });

  test("[PDF-FONT-01] text metric helpers & subsetFonts toggle", async () => {
    const m = await measureText("Hello World", { fontSizePt: 12 });
    assert.ok(m.widthPt > 0);
    assert.ok(m.heightPt > 0);
    assert.ok(m.ascentPt > 0);
    assert.ok(m.descentPt <= 0);

    const w = await widthOfTextAtSize("Hello World", 12);
    assert.equal(w, m.widthPt);
    const h = await heightAtSize(12);
    assert.ok(h > 0);
    const sW = await sizeAtWidth("Hello World", 120);
    assert.ok(sW > 0);
    const sH = await sizeAtHeight(24);
    assert.ok(sH > 0);

    const fullFontPdf = await generatePdf({
      subsetFonts: false,
      blocks: [{ kind: "paragraph", text: "No subset" }],
    });
    assert.ok(fullFontPdf.byteLength > 0);
  });

  test("[PDF-FORM-01] createFormFields supports all kinds including multi-widget radio & flatten", async () => {
    const base = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Form Host" }],
    });
    const withFields = await createFormFields(base, {
      fields: [
        {
          kind: "text",
          name: "fullName",
          pageIndex: 0,
          rectPt: { x: 72, y: 650, width: 200, height: 22 },
          defaultValue: "Ada",
        },
        {
          kind: "checkbox",
          name: "agree",
          pageIndex: 0,
          rectPt: { x: 72, y: 610, width: 16, height: 16 },
          defaultValue: true,
        },
        {
          kind: "radio",
          name: "tier",
          options: ["free", "pro"],
          widgets: [
            {
              pageIndex: 0,
              rectPt: { x: 72, y: 570, width: 14, height: 14 },
              optionValue: "free",
            },
            {
              pageIndex: 0,
              rectPt: { x: 140, y: 570, width: 14, height: 14 },
              optionValue: "pro",
            },
          ],
        },
        {
          kind: "dropdown",
          name: "country",
          pageIndex: 0,
          rectPt: { x: 72, y: 530, width: 160, height: 22 },
          options: ["VN", "US", "JP"],
          defaultValue: "VN",
        },
        {
          kind: "listbox",
          name: "roles",
          pageIndex: 0,
          rectPt: { x: 72, y: 470, width: 160, height: 48 },
          options: ["Admin", "Editor", "Viewer"],
        },
        {
          kind: "signature",
          name: "sig1",
          pageIndex: 0,
          rectPt: { x: 72, y: 400, width: 200, height: 48 },
        },
      ],
    });
    const fields = await getFormFields(withFields);
    const names = fields.map((f) => f.name);
    assert.ok(names.includes("fullName"));
    assert.ok(names.includes("agree"));
    assert.ok(names.includes("tier"));
    assert.ok(names.includes("country"));
    assert.ok(names.includes("roles"));
    assert.ok(names.includes("sig1"));

    const flattened = await createFormFields(base, {
      flatten: true,
      fields: [
        {
          kind: "text",
          name: "flatNote",
          pageIndex: 0,
          rectPt: { x: 72, y: 650, width: 180, height: 22 },
          defaultValue: "Flattened",
        },
      ],
    });
    const flatFields = await getFormFields(flattened);
    assert.equal(flatFields.length, 0);
  });

  test("[PDF-SEC-01] setPdfEncryption, deferred allowEncryptedInspect, authenticate, removePdfEncryption", async () => {
    const base = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Confidential Secret" }],
    });
    const encrypted = await setPdfEncryption(base, {
      algorithm: "AES-128",
      userPassword: "user123",
      ownerPassword: "owner456",
      permissions: {
        canPrint: true,
        canCopy: false,
        canModify: false,
      },
    });

    const deferredDoc = await openPdf(encrypted, {
      allowEncryptedInspect: true,
    });
    try {
      const preAuth = await deferredDoc.inspect();
      assert.equal(preAuth.isEncrypted, true);
      assert.equal(preAuth.isAuthenticated, false);
      assert.equal(preAuth.accessLevel, "none");

      const postAuth = await deferredDoc.authenticate?.("owner456");
      assert.ok(postAuth !== undefined);
      assert.equal(postAuth.isAuthenticated, true);
      assert.equal(postAuth.accessLevel, "owner");
    } finally {
      await deferredDoc.dispose();
    }

    const decrypted = await removePdfEncryption(encrypted, {
      password: "owner456",
    });
    const inspDec = await inspectPdf(decrypted);
    assert.equal(inspDec.isEncrypted, false);

    // AES-256 randomized salts/IVs: encrypting twice yields distinct ciphertexts
    const aes256A = await setPdfEncryption(base, {
      algorithm: "AES-256",
      userPassword: "u256",
      ownerPassword: "o256",
    });
    const aes256B = await setPdfEncryption(base, {
      algorithm: "AES-256",
      userPassword: "u256",
      ownerPassword: "o256",
    });
    assert.notDeepEqual(aes256A, aes256B);
    const insp256 = await inspectPdf(aes256A, { password: "u256" });
    assert.equal(insp256.encryptionAlgorithm, "AES-256");
    assert.equal(insp256.accessLevel, "user");
  });

  test("[PDF-GFX-01] vector path builder, shadings/patterns/ExtGState/FormXObject & embedPdfPages", async () => {
    const op = createPdfPath()
      .moveTo(0, 0)
      .lineTo(80, 0)
      .quadraticCurveTo(80, 40, 40, 40)
      .closePath()
      .fill({ color: "#2563EB", extGStateId: "gs1" });
    const svgOp = drawSvgPath("M 0 0 L 50 0 L 25 40 Z", {
      fillShadingId: "grad1",
      windingRule: "evenodd",
    });

    const target = await generatePdf({
      extGStates: [{ id: "gs1", fillOpacity: 0.75, blendMode: "Multiply" }],
      shadings: [
        {
          id: "grad1",
          kind: "axial",
          x0: 0,
          y0: 0,
          x1: 80,
          y1: 40,
          stops: [
            { offset: 0, color: "#FF0000" },
            { offset: 1, color: "#0000FF" },
          ],
        },
      ],
      patterns: [
        {
          id: "pat1",
          kind: "tiling",
          widthPt: 10,
          heightPt: 10,
          ops: [{ pathData: "M 0 0 L 10 10", strokeColor: "#10B981" }],
        },
      ],
      formXObjects: [
        {
          id: "badge1",
          bboxPt: { x: 0, y: 0, width: 60, height: 30 },
          ops: [
            {
              pathData: "M 0 0 L 60 0 L 60 30 L 0 30 Z",
              fillPatternId: "pat1",
            },
          ],
        },
      ],
      blocks: [
        {
          kind: "vector",
          widthPt: 120,
          heightPt: 60,
          formXObjectId: "badge1",
          ops: [op, svgOp],
        },
      ],
    });
    assert.ok(target.byteLength > 0);

    const source = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Embedded watermark page" }],
    });
    const combined = await embedPdfPages(target, {
      sourcePdf: source,
      placements: [
        {
          sourcePageIndex: 0,
          targetPageIndex: 0,
          xPt: 20,
          yPt: 20,
          scale: 0.5,
          layer: "background",
        },
      ],
    });
    const insp = await inspectPdf(combined);
    assert.equal(insp.pageCount, 1);
  });

  test("[PDF-MD-01] bidirectional convertMarkdownToPdf & convertPdfToMarkdown", async () => {
    const md = [
      "# Project Brief",
      "",
      "This has **bold**, *italic*, and `code` text.",
      "",
      "- Item one",
      "- Item two",
      "",
      "| Col A | Col B |",
      "| --- | --- |",
      "| 1 | 2 |",
    ].join("\n");

    const report = await convertMarkdownToPdfWithReport(md, { title: "Brief" });
    assert.ok(report.pdfBytes.byteLength > 0);
    assert.ok(report.pageCount >= 1);
    assert.ok(report.blockCount >= 4);

    const directBytes = await convertMarkdownToPdf(md);
    assert.ok(directBytes.byteLength > 0);

    const exported = await convertPdfToMarkdown(report.pdfBytes);
    assert.ok(exported.markdown.includes("Project Brief"));
  });

  test("[PDF-SESS-01] createPdfSession, createPdfHistory, undo/redo & reloadFromBytes", async () => {
    const v1 = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Version 1" }],
    });
    const v2 = await generatePdf({
      blocks: [
        { kind: "paragraph", text: "Version 2 Page 1" },
        { kind: "pageBreak" },
        { kind: "paragraph", text: "Version 2 Page 2" },
      ],
    });

    const history = createPdfHistory(v1);
    assert.equal(history.canUndo, false);
    history.push(v2);
    assert.equal(history.canUndo, true);
    assert.ok(history.undo() !== undefined);
    assert.equal(history.canRedo, true);
    assert.ok(history.redo() !== undefined);

    const session = await createPdfSession(v1);
    try {
      const insp2 = await session.commitBytes(v2);
      assert.equal(insp2.pageCount, 2);
      assert.equal(session.handle.pageCount, 2);
      assert.equal(session.history.canUndo, true);
      const undone = await session.undo();
      assert.ok(undone !== null);
      assert.equal(session.handle.pageCount, 1);
      const redone = await session.redo();
      assert.ok(redone !== null);
      const manual = await reloadFromBytes(session.handle, v1);
      assert.equal(manual.pageCount, 1);
    } finally {
      await session.dispose();
    }
  });

  test("[PDF-SIGN-01] PAdES B-LT /DSS + B-LTA /DocTimeStamp + external KMS signer", async () => {
    const keyPair = await globalThis.crypto.subtle.generateKey(
      { name: "ECDSA", namedCurve: "P-256" },
      true,
      ["sign", "verify"],
    );
    const spki = new Uint8Array(
      await globalThis.crypto.subtle.exportKey("spki", keyPair.publicKey),
    );
    const certDer = buildTestX509WithSpki(spki);
    const webSigner = createWebCryptoSigner(keyPair.privateKey, [certDer]);
    const kmsSigner = createExternalKmsSigner({
      keyId: "projects/test/keys/k1",
      certificateChainDer: [certDer],
      async signDigest(_digest) {
        // Delegate to WebCrypto signer for deterministic DER signature
        return webSigner.sign(_digest, _digest);
      },
    });
    assert.equal(kmsSigner.certificateChainDer.length, 1);

    const pkcs8 = new Uint8Array(
      await globalThis.crypto.subtle.exportKey("pkcs8", keyPair.privateKey),
    );
    const pkcs12Signer = await createPkcs12Signer({
      pfxBytes: new Uint8Array([0x30, 0x00]),
      privateKeyPkcs8Der: pkcs8,
      certificateChainDer: [certDer],
    });
    const pdfForP12 = await generatePdf({
      blocks: [{ kind: "paragraph", text: "PKCS12 Signed" }],
    });
    const signedP12 = await signPdfCryptographic(pdfForP12, {
      signer: pkcs12Signer,
    });
    const verifyP12 = await verifyPdfSignatures(signedP12);
    assert.equal(verifyP12.allValid, true);

    assert.throws(
      () =>
        createGoogleCloudKmsSigner({
          resourceName: "projects/p/../../evil",
          accessToken: "fake-token",
          certificateChainDer: [certDer],
        }),
      (err: unknown) => isPdfError(err) && err.code === "PDF4013_SIGNER_FAILED",
    );

    // AIA SSRF guard: private/loopback URL in cert must not be fetched
    const enc = new TextEncoder();
    const ssrfUrl = enc.encode("http://169.254.169.254/latest/meta-data/");
    const aiaOid = new Uint8Array([
      0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x02,
    ]);
    const fakeCertWithPrivateAia = concatBytes(
      certDer,
      aiaOid,
      derTlv(0x86, ssrfUrl),
    );
    let fetchCalled = false;
    const aiaChain = await resolveAiaCertificateChain(fakeCertWithPrivateAia, {
      fetchFn: async () => {
        fetchCalled = true;
        throw new Error("should not fetch private IP");
      },
    });
    assert.equal(fetchCalled, false);
    assert.equal(aiaChain.length, 1);

    const gcpSigner = createGoogleCloudKmsSigner({
      resourceName:
        "projects/p/locations/global/keyRings/r/cryptoKeys/k/cryptoKeyVersions/1",
      accessToken: "fake-token",
      certificateChainDer: [certDer],
    });
    assert.equal(gcpSigner.certificateChainDer.length, 1);

    const pdf = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Archival PAdES Document" }],
    });

    const signedBt = await signPdfCryptographic(pdf, {
      signer: webSigner,
      padesLevel: "B-T",
      timestampAuthority: {
        requestTimestamp: async () =>
          new Uint8Array([0x30, 0x05, 0x02, 0x01, 0x01, 0x00]),
      },
    });

    const withDss = await addSignatureValidationData(signedBt, {
      certificates: [certDer],
      ocspResponses: [new Uint8Array([0x30, 0x03, 0x0a, 0x01, 0x00])],
    });
    const withLta = await addDocumentTimestamp(withDss, {
      timestampAuthority: {
        requestTimestamp: async () =>
          new Uint8Array([0x30, 0x06, 0x02, 0x01, 0x01, 0x05, 0x00]),
      },
    });
    const finalized = await finalizePadesArchival(signedBt, {
      validationData: { certificates: [certDer] },
      timestampAuthority: {
        requestTimestamp: async () =>
          new Uint8Array([0x30, 0x06, 0x02, 0x01, 0x01, 0x05, 0x00]),
      },
    });
    assert.ok(withLta.byteLength > signedBt.byteLength);
    assert.ok(finalized.byteLength > signedBt.byteLength);

    const report = await verifyPdfSignatures(withLta);
    assert.equal(report.hasSignatures, true);
    assert.equal(report.signatures[0]?.padesLevel, "B-LTA");
  });
});
