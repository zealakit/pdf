import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import { disposePdfWorkers, generatePdf } from "../dist/index.js";
import {
  createWebCryptoSigner,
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

describe("@zealakit/pdf /sign PAdES-B-B & PAdES-B-T WebCrypto", () => {
  test("[EC-PDF-34][EC-PDF-39] signs with WebCrypto ECDSA P-256, countersigns B-T, and detects tampering", async () => {
    const basePdf = await generatePdf({
      title: "Signed Agreement",
      blocks: [
        { kind: "heading", text: "Master Service Agreement", level: 1 },
        { kind: "paragraph", text: "Contract terms and conditions." },
      ],
    });

    const kp = await globalThis.crypto.subtle.generateKey(
      { name: "ECDSA", namedCurve: "P-256" },
      true,
      ["sign", "verify"],
    );
    const spkiDer = new Uint8Array(
      await globalThis.crypto.subtle.exportKey("spki", kp.publicKey),
    );
    const certDer = buildTestX509WithSpki(spkiDer);
    const signer = createWebCryptoSigner(kp.privateKey, [certDer]);

    const signed1 = await signPdfCryptographic(basePdf, {
      signer,
      fieldName: "Sig1",
      reason: "Approved",
      location: "HCMC",
      padesLevel: "B-B",
    });

    const report1 = await verifyPdfSignatures(signed1, {
      trustedRootsDer: [certDer],
    });
    assert.equal(report1.hasSignatures, true);
    assert.equal(report1.allValid, true);
    assert.equal(report1.signatures.length, 1);
    const s1 = report1.signatures[0];
    assert.ok(s1);
    assert.equal(s1.valid, true);
    assert.equal(s1.digestValid, true);
    assert.equal(s1.signatureValid, true);
    assert.equal(s1.coversWholeDocument, true);
    assert.equal(s1.modifiedAfterSigning, false);
    assert.equal(s1.padesLevel, "B-B");
    assert.equal(s1.trustStatus, "trusted");
    assert.equal(s1.signer?.subject, "Zealakit Signer");

    // Countersign with PAdES-B-T
    const tstToken = derTlv(
      0x30,
      new Uint8Array([
        0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02,
      ]),
    );
    const signed2 = await signPdfCryptographic(signed1, {
      signer,
      fieldName: "Sig2",
      reason: "Timestamped Countersign",
      padesLevel: "B-T",
      timestampAuthority: {
        requestTimestamp: async () => tstToken,
      },
    });

    const report2 = await verifyPdfSignatures(signed2);
    assert.equal(report2.hasSignatures, true);
    assert.equal(report2.allValid, true);
    assert.equal(report2.signatures.length, 2);
    assert.ok(report2.signatures.some((s) => s.padesLevel === "B-T"));
    assert.ok(report2.signatures.some((s) => s.coversWholeDocument === true));

    // Tamper with a byte in the signed PDF body
    const tampered = new Uint8Array(signed1);
    const idx = tampered.indexOf(0x41); // 'A' in header/body
    assert.ok(idx > 20);
    tampered[idx] = (tampered[idx] ?? 0) ^ 0x01;
    const tamperedReport = await verifyPdfSignatures(tampered);
    assert.equal(tamperedReport.allValid, false);
    assert.equal(tamperedReport.signatures[0]?.digestValid, false);
  });
});
