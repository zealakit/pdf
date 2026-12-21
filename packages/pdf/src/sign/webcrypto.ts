import { PdfError } from "../types.js";

export type PdfSignatureAlgorithm = "ECDSA" | "RSA-PSS" | "RSASSA-PKCS1-v1_5";
export type PdfHashAlgorithm = "SHA-256" | "SHA-384" | "SHA-512";

export type PdfSigner = {
  readonly certificateChainDer: readonly Uint8Array[];
  readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
  readonly signatureAlgorithm?: PdfSignatureAlgorithm | undefined;
  readonly sign: (
    digest: Uint8Array,
    signedAttrsDer: Uint8Array,
  ) => Promise<Uint8Array>;
};

export function bytesToHex(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i++) {
    const b = bytes[i] ?? 0;
    out += b.toString(16).padStart(2, "0");
  }
  return out;
}

export function hexToBytes(hex: string): Uint8Array {
  const clean = hex.trim();
  const len = Math.floor(clean.length / 2);
  const out = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    out[i] = Number.parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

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
  const len = derLen(content.length);
  const out = new Uint8Array(1 + len.length + content.length);
  out[0] = tag;
  out.set(len, 1);
  out.set(content, 1 + len.length);
  return out;
}

function derUnsignedInt(raw: Uint8Array): Uint8Array {
  let start = 0;
  while (start < raw.length - 1 && (raw[start] ?? 0) === 0) {
    start++;
  }
  const trimmed = raw.subarray(start);
  if (((trimmed[0] ?? 0) & 0x80) !== 0) {
    const padded = new Uint8Array(trimmed.length + 1);
    padded[0] = 0;
    padded.set(trimmed, 1);
    return derTlv(0x02, padded);
  }
  return derTlv(0x02, trimmed);
}

/**
 * Converts WebCrypto IEEE P1363 raw (r || s) ECDSA signature into ASN.1 DER
 * SEQUENCE { INTEGER r, INTEGER s } when not already DER-encoded.
 */
export function ensureEcdsaDerSignature(sig: Uint8Array): Uint8Array {
  if (sig.length >= 2 && sig[0] === 0x30) {
    return sig;
  }
  if (sig.length < 2 || sig.length % 2 !== 0) {
    return sig;
  }
  const half = sig.length / 2;
  const r = derUnsignedInt(sig.subarray(0, half));
  const s = derUnsignedInt(sig.subarray(half));
  const seqBody = new Uint8Array(r.length + s.length);
  seqBody.set(r, 0);
  seqBody.set(s, r.length);
  return derTlv(0x30, seqBody);
}

function readDerTlv(
  bytes: Uint8Array,
  offset: number,
): {
  readonly tag: number;
  readonly headerLen: number;
  readonly len: number;
  readonly content: Uint8Array;
  readonly raw: Uint8Array;
  readonly nextOffset: number;
} | null {
  if (offset + 2 > bytes.length) {
    return null;
  }
  const tag = bytes[offset] ?? 0;
  const firstLen = bytes[offset + 1] ?? 0;
  let len = 0;
  let headerLen = 2;
  if ((firstLen & 0x80) === 0) {
    len = firstLen;
  } else {
    const count = firstLen & 0x7f;
    if (count === 0 || count > 4 || offset + 2 + count > bytes.length) {
      return null;
    }
    for (let i = 0; i < count; i++) {
      len = len * 256 + (bytes[offset + 2 + i] ?? 0);
    }
    headerLen = 2 + count;
  }
  if (
    !Number.isSafeInteger(len) ||
    len < 0 ||
    len > bytes.length - offset - headerLen
  ) {
    return null;
  }
  const end = offset + headerLen + len;
  return {
    tag,
    headerLen,
    len,
    content: bytes.subarray(offset + headerLen, end),
    raw: bytes.subarray(offset, end),
    nextOffset: end,
  };
}

function readDerChildren(bytes: Uint8Array): readonly {
  readonly tag: number;
  readonly headerLen: number;
  readonly len: number;
  readonly content: Uint8Array;
  readonly raw: Uint8Array;
  readonly nextOffset: number;
}[] {
  const out: {
    readonly tag: number;
    readonly headerLen: number;
    readonly len: number;
    readonly content: Uint8Array;
    readonly raw: Uint8Array;
    readonly nextOffset: number;
  }[] = [];
  let pos = 0;
  while (pos < bytes.length) {
    const tlv = readDerTlv(bytes, pos);
    if (tlv === null) {
      break;
    }
    out.push(tlv);
    pos = tlv.nextOffset;
  }
  return out;
}

/**
 * Converts ASN.1 DER SEQUENCE { INTEGER r, INTEGER s } ECDSA signature into
 * IEEE P1363 raw (r || s) for WebCrypto verify().
 */
function derEcdsaToP1363(sig: Uint8Array, coordLen: number): Uint8Array | null {
  const outer = readDerTlv(sig, 0);
  if (outer === null || outer.tag !== 0x30) {
    return null;
  }
  const parts = readDerChildren(outer.content);
  const rNode = parts[0];
  const sNode = parts[1];
  if (!rNode || rNode.tag !== 0x02 || !sNode || sNode.tag !== 0x02) {
    return null;
  }
  const rBytes = rNode.content;
  const sBytes = sNode.content;

  const out = new Uint8Array(coordLen * 2);
  const rTrim =
    rBytes.length > coordLen
      ? rBytes.subarray(rBytes.length - coordLen)
      : rBytes;
  const sTrim =
    sBytes.length > coordLen
      ? sBytes.subarray(sBytes.length - coordLen)
      : sBytes;
  out.set(rTrim, coordLen - rTrim.length);
  out.set(sTrim, coordLen * 2 - sTrim.length);
  return out;
}

function containsBytes(
  haystack: Uint8Array,
  needle: readonly number[],
): boolean {
  if (haystack.length < needle.length) {
    return false;
  }
  for (let i = 0; i <= haystack.length - needle.length; i++) {
    let matched = true;
    for (let j = 0; j < needle.length; j++) {
      if (haystack[i + j] !== needle[j]) {
        matched = false;
        break;
      }
    }
    if (matched) {
      return true;
    }
  }
  return false;
}

function parseAsn1Oid(bytes: Uint8Array): string {
  if (bytes.length === 0) {
    return "";
  }
  const first = bytes[0] ?? 0;
  const parts = [Math.floor(first / 40), first % 40];
  let val = 0;
  for (let i = 1; i < bytes.length; i++) {
    const b = bytes[i] ?? 0;
    val = val * 128 + (b & 0x7f);
    if ((b & 0x80) === 0) {
      parts.push(val);
      val = 0;
    }
  }
  return parts.join(".");
}

function parseAsn1TimeMs(node: {
  readonly tag: number;
  readonly content: Uint8Array;
}): number | null {
  const raw = new TextDecoder().decode(node.content).trim();
  if (node.tag === 0x17 && raw.length >= 12) {
    const yy = Number.parseInt(raw.slice(0, 2), 10);
    const year = yy < 50 ? 2000 + yy : 1900 + yy;
    const ms = Date.parse(
      `${year.toString().padStart(4, "0")}-${raw.slice(2, 4)}-${raw.slice(4, 6)}T${raw.slice(6, 8)}:${raw.slice(8, 10)}:${raw.slice(10, 12)}Z`,
    );
    return Number.isFinite(ms) ? ms : null;
  }
  if (node.tag === 0x18 && raw.length >= 14) {
    const ms = Date.parse(
      `${raw.slice(0, 4)}-${raw.slice(4, 6)}-${raw.slice(6, 8)}T${raw.slice(8, 10)}:${raw.slice(10, 12)}:${raw.slice(12, 14)}Z`,
    );
    return Number.isFinite(ms) ? ms : null;
  }
  return null;
}

function bytesEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) {
    return false;
  }
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) {
      return false;
    }
  }
  return true;
}

type ParsedCertChainItem = {
  readonly der: Uint8Array;
  readonly tbsRaw: Uint8Array;
  readonly sigAlgOid: string;
  readonly sigBytes: Uint8Array;
  readonly issuerRaw: Uint8Array;
  readonly subjectRaw: Uint8Array;
  readonly spkiRaw: Uint8Array;
  readonly serialHex: string;
  readonly validFromMs: number | null;
  readonly validToMs: number | null;
};

function parseCertForChain(certDer: Uint8Array): ParsedCertChainItem | null {
  const outer = readDerTlv(certDer, 0);
  if (outer === null || outer.tag !== 0x30) {
    return null;
  }
  const parts = readDerChildren(outer.content);
  const tbs = parts[0];
  const sigAlg = parts[1];
  const sigBits = parts[2];
  if (
    !tbs ||
    !sigAlg ||
    !sigBits ||
    sigBits.tag !== 0x03 ||
    sigBits.content.length < 2
  ) {
    return null;
  }
  const tbsParts = readDerChildren(tbs.content);
  let idx = 0;
  if (tbsParts[0]?.tag === 0xa0) {
    idx = 1;
  }
  const serialNode = tbsParts[idx];
  const issuerNode = tbsParts[idx + 2];
  const validityNode = tbsParts[idx + 3];
  const subjectNode = tbsParts[idx + 4];
  const spkiNode = tbsParts[idx + 5];
  if (!serialNode || !issuerNode || !subjectNode || !spkiNode) {
    return null;
  }
  const sigAlgChildren = readDerChildren(sigAlg.content);
  const sigAlgOid =
    sigAlgChildren[0]?.tag === 0x06
      ? parseAsn1Oid(sigAlgChildren[0].content)
      : "";
  const validityTimes = validityNode
    ? readDerChildren(validityNode.content)
    : [];
  return {
    der: certDer,
    tbsRaw: tbs.raw,
    sigAlgOid,
    sigBytes: sigBits.content.subarray(1),
    issuerRaw: issuerNode.raw,
    subjectRaw: subjectNode.raw,
    spkiRaw: spkiNode.raw,
    serialHex: bytesToHex(serialNode.content).replace(/^0+/, "") || "0",
    validFromMs: validityTimes[0] ? parseAsn1TimeMs(validityTimes[0]) : null,
    validToMs: validityTimes[1] ? parseAsn1TimeMs(validityTimes[1]) : null,
  };
}

async function verifyCertSignedByIssuer(
  child: ParsedCertChainItem,
  issuer: ParsedCertChainItem,
): Promise<boolean> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    return false;
  }
  try {
    if (child.sigAlgOid.startsWith("1.2.840.10045.4.3.")) {
      const hashName = child.sigAlgOid.endsWith(".3")
        ? "SHA-384"
        : child.sigAlgOid.endsWith(".4")
          ? "SHA-512"
          : "SHA-256";
      const curve = namedCurveForSpki(issuer.spkiRaw);
      const key = await subtle.importKey(
        "spki",
        toArrayBuffer(issuer.spkiRaw),
        { name: "ECDSA", namedCurve: curve },
        false,
        ["verify"],
      );
      const p1363 = derEcdsaToP1363(child.sigBytes, coordLenForCurve(curve));
      if (!p1363) {
        return false;
      }
      return await subtle.verify(
        { name: "ECDSA", hash: { name: hashName } },
        key,
        toArrayBuffer(p1363),
        toArrayBuffer(child.tbsRaw),
      );
    }
    if (child.sigAlgOid === "1.2.840.113549.1.1.10") {
      for (const pssHash of ["SHA-256", "SHA-384", "SHA-512"] as const) {
        try {
          const saltLength =
            pssHash === "SHA-512" ? 64 : pssHash === "SHA-384" ? 48 : 32;
          const key = await subtle.importKey(
            "spki",
            toArrayBuffer(issuer.spkiRaw),
            { name: "RSA-PSS", hash: { name: pssHash } },
            false,
            ["verify"],
          );
          if (
            await subtle.verify(
              { name: "RSA-PSS", saltLength },
              key,
              toArrayBuffer(child.sigBytes),
              toArrayBuffer(child.tbsRaw),
            )
          ) {
            return true;
          }
        } catch {
          // try next hash
        }
      }
      return false;
    }
    const rsaHash =
      child.sigAlgOid === "1.2.840.113549.1.1.12"
        ? "SHA-384"
        : child.sigAlgOid === "1.2.840.113549.1.1.13"
          ? "SHA-512"
          : "SHA-256";
    const key = await subtle.importKey(
      "spki",
      toArrayBuffer(issuer.spkiRaw),
      { name: "RSASSA-PKCS1-v1_5", hash: { name: rsaHash } },
      false,
      ["verify"],
    );
    return await subtle.verify(
      { name: "RSASSA-PKCS1-v1_5" },
      key,
      toArrayBuffer(child.sigBytes),
      toArrayBuffer(child.tbsRaw),
    );
  } catch {
    return false;
  }
}

function isSerialRevokedInCrl(
  crlDer: Uint8Array,
  targetSerialHex: string,
): boolean {
  const normTarget = targetSerialHex.toLowerCase().replace(/^0+/, "") || "0";
  const crl = readDerTlv(crlDer, 0);
  if (!crl || crl.tag !== 0x30) {
    return false;
  }
  const tbs = readDerChildren(crl.content)[0];
  if (!tbs || tbs.tag !== 0x30) {
    return false;
  }
  for (const field of readDerChildren(tbs.content)) {
    if (field.tag !== 0x30) {
      continue;
    }
    const entries = readDerChildren(field.content);
    for (const entry of entries) {
      if (entry.tag !== 0x30) {
        continue;
      }
      const serialNode = readDerChildren(entry.content)[0];
      if (serialNode && serialNode.tag === 0x02) {
        const hex =
          bytesToHex(serialNode.content).toLowerCase().replace(/^0+/, "") ||
          "0";
        if (hex === normTarget) {
          return true;
        }
      }
    }
  }
  return false;
}

export async function verifyX509ChainAndRevocation(params: {
  readonly chainDerHex: readonly string[];
  readonly trustedRootsDer: readonly Uint8Array[];
  readonly crlsDerHex: readonly string[];
  readonly signerValidFromIso: string | null;
  readonly signerValidToIso: string | null;
  readonly signerSerialHex: string;
  readonly referenceTimeMs?: number | undefined;
}): Promise<{
  readonly trustStatus: "trusted" | "untrusted" | "unknown";
  readonly revoked: boolean;
  readonly reason: string | null;
}> {
  const nowMs = params.referenceTimeMs ?? Date.now();
  const parsedChain = params.chainDerHex
    .map((h) => parseCertForChain(hexToBytes(h)))
    .filter((c): c is ParsedCertChainItem => c !== null);

  const leaf = parsedChain[0] ?? null;
  const fromMs =
    leaf?.validFromMs ??
    (params.signerValidFromIso
      ? Date.parse(params.signerValidFromIso)
      : Number.NaN);
  const toMs =
    leaf?.validToMs ??
    (params.signerValidToIso
      ? Date.parse(params.signerValidToIso)
      : Number.NaN);
  if (
    (Number.isFinite(fromMs) && nowMs < fromMs) ||
    (Number.isFinite(toMs) && nowMs > toMs)
  ) {
    return {
      trustStatus: "untrusted",
      revoked: false,
      reason: "Signer certificate is expired or not yet valid",
    };
  }

  for (const crlHex of params.crlsDerHex) {
    if (isSerialRevokedInCrl(hexToBytes(crlHex), params.signerSerialHex)) {
      return {
        trustStatus: "untrusted",
        revoked: true,
        reason: "PDF4015_CERT_REVOKED: Signer certificate is revoked by CRL",
      };
    }
  }

  if (params.trustedRootsDer.length === 0) {
    return { trustStatus: "unknown", revoked: false, reason: null };
  }

  const subtle = globalThis.crypto?.subtle;
  if (!subtle || !leaf) {
    return { trustStatus: "unknown", revoked: false, reason: null };
  }

  const rootsParsed = params.trustedRootsDer
    .map((r) => parseCertForChain(r))
    .filter((c): c is ParsedCertChainItem => c !== null);
  const rootFps = await Promise.all(
    rootsParsed.map(async (r) =>
      bytesToHex(
        new Uint8Array(await subtle.digest("SHA-256", toArrayBuffer(r.der))),
      ),
    ),
  );

  let current: ParsedCertChainItem = leaf;
  const visited = new Set<string>();
  for (let hop = 0; hop < 8; hop++) {
    const curFp = bytesToHex(
      new Uint8Array(
        await subtle.digest("SHA-256", toArrayBuffer(current.der)),
      ),
    );
    if (rootFps.includes(curFp)) {
      return { trustStatus: "trusted", revoked: false, reason: null };
    }
    if (visited.has(curFp)) {
      break;
    }
    visited.add(curFp);

    for (const root of rootsParsed) {
      if (bytesEqual(current.issuerRaw, root.subjectRaw)) {
        if (await verifyCertSignedByIssuer(current, root)) {
          return { trustStatus: "trusted", revoked: false, reason: null };
        }
        return {
          trustStatus: "untrusted",
          revoked: false,
          reason:
            "Certificate chain signature verification failed against trusted root",
        };
      }
    }

    const nextParent = parsedChain.find(
      (cand) =>
        bytesEqual(current.issuerRaw, cand.subjectRaw) &&
        !bytesEqual(cand.der, current.der),
    );
    if (!nextParent) {
      break;
    }
    if (
      (nextParent.validFromMs !== null && nowMs < nextParent.validFromMs) ||
      (nextParent.validToMs !== null && nowMs > nextParent.validToMs)
    ) {
      return {
        trustStatus: "untrusted",
        revoked: false,
        reason: "Intermediate CA certificate is expired or not yet valid",
      };
    }
    if (!(await verifyCertSignedByIssuer(current, nextParent))) {
      return {
        trustStatus: "untrusted",
        revoked: false,
        reason: "Intermediate CA certificate signature verification failed",
      };
    }
    current = nextParent;
  }

  return { trustStatus: "unknown", revoked: false, reason: null };
}

function namedCurveForSpki(spki: Uint8Array): "P-256" | "P-384" | "P-521" {
  // OID 1.2.840.10045.3.1.7 (prime256v1 / P-256)
  if (
    containsBytes(
      spki,
      [0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07],
    )
  ) {
    return "P-256";
  }
  // OID 1.3.132.0.34 (secp384r1 / P-384)
  if (containsBytes(spki, [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22])) {
    return "P-384";
  }
  // OID 1.3.132.0.35 (secp521r1 / P-521)
  if (containsBytes(spki, [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23])) {
    return "P-521";
  }
  if (spki.length > 130) {
    return "P-521";
  }
  if (spki.length > 100) {
    return "P-384";
  }
  return "P-256";
}

function coordLenForCurve(curve: "P-256" | "P-384" | "P-521"): number {
  if (curve === "P-521") {
    return 66;
  }
  if (curve === "P-384") {
    return 48;
  }
  return 32;
}

function toArrayBuffer(u8: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(u8.length);
  copy.set(u8);
  return copy.buffer;
}

export function createWebCryptoSigner(
  privateKey: CryptoKey,
  certificateChainDer: readonly Uint8Array[],
  opts?: {
    readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
    readonly signatureAlgorithm?: PdfSignatureAlgorithm | undefined;
  },
): PdfSigner {
  const hashAlgorithm = opts?.hashAlgorithm ?? "SHA-256";
  const keyAlgName = privateKey.algorithm.name;
  const signatureAlgorithm: PdfSignatureAlgorithm =
    opts?.signatureAlgorithm ??
    (keyAlgName === "RSA-PSS"
      ? "RSA-PSS"
      : keyAlgName === "RSASSA-PKCS1-v1_5"
        ? "RSASSA-PKCS1-v1_5"
        : "ECDSA");

  return {
    certificateChainDer,
    hashAlgorithm,
    signatureAlgorithm,
    sign: async (_digest, signedAttrsDer) => {
      const subtle = globalThis.crypto?.subtle;
      if (!subtle) {
        throw new PdfError(
          "PDF4010_SIGNATURE_INVALID",
          "runtime",
          "WebCrypto SubtleCrypto is unavailable in this runtime",
          false,
        );
      }
      const algo: AlgorithmIdentifier | RsaPssParams | EcdsaParams =
        signatureAlgorithm === "ECDSA"
          ? { name: "ECDSA", hash: { name: hashAlgorithm } }
          : signatureAlgorithm === "RSA-PSS"
            ? {
                name: "RSA-PSS",
                saltLength:
                  hashAlgorithm === "SHA-512"
                    ? 64
                    : hashAlgorithm === "SHA-384"
                      ? 48
                      : 32,
              }
            : { name: "RSASSA-PKCS1-v1_5" };
      const rawSig = new Uint8Array(
        await subtle.sign(algo, privateKey, toArrayBuffer(signedAttrsDer)),
      );
      return signatureAlgorithm === "ECDSA"
        ? ensureEcdsaDerSignature(rawSig)
        : rawSig;
    },
  };
}

export async function verifySignatureWithWebCrypto(params: {
  readonly spkiDerHex: string;
  readonly signedAttrsSetDerHex: string;
  readonly signatureBytesHex: string;
  readonly hashAlgorithm: string;
  readonly signatureAlgorithm: string;
}): Promise<boolean> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    return false;
  }
  const spki = hexToBytes(params.spkiDerHex);
  const signedAttrs = hexToBytes(params.signedAttrsSetDerHex);
  const sigBytes = hexToBytes(params.signatureBytesHex);
  if (spki.length === 0 || signedAttrs.length === 0 || sigBytes.length === 0) {
    return false;
  }
  const hashName =
    params.hashAlgorithm === "SHA-384"
      ? "SHA-384"
      : params.hashAlgorithm === "SHA-512"
        ? "SHA-512"
        : "SHA-256";

  const tryAlgorithms =
    params.signatureAlgorithm === "ECDSA"
      ? (["ECDSA", "RSA-PSS", "RSASSA-PKCS1-v1_5"] as const)
      : params.signatureAlgorithm === "RSA-PSS"
        ? (["RSA-PSS", "RSASSA-PKCS1-v1_5", "ECDSA"] as const)
        : (["RSASSA-PKCS1-v1_5", "RSA-PSS", "ECDSA"] as const);

  for (const alg of tryAlgorithms) {
    try {
      if (alg === "ECDSA") {
        const curve = namedCurveForSpki(spki);
        const key = await subtle.importKey(
          "spki",
          toArrayBuffer(spki),
          { name: "ECDSA", namedCurve: curve },
          false,
          ["verify"],
        );
        const p1363 =
          derEcdsaToP1363(sigBytes, coordLenForCurve(curve)) ?? sigBytes;
        const ok = await subtle.verify(
          { name: "ECDSA", hash: { name: hashName } },
          key,
          toArrayBuffer(p1363),
          toArrayBuffer(signedAttrs),
        );
        if (ok) {
          return true;
        }
      } else if (alg === "RSA-PSS") {
        const key = await subtle.importKey(
          "spki",
          toArrayBuffer(spki),
          { name: "RSA-PSS", hash: { name: hashName } },
          false,
          ["verify"],
        );
        const saltLength =
          hashName === "SHA-512" ? 64 : hashName === "SHA-384" ? 48 : 32;
        const ok = await subtle.verify(
          { name: "RSA-PSS", saltLength },
          key,
          toArrayBuffer(sigBytes),
          toArrayBuffer(signedAttrs),
        );
        if (ok) {
          return true;
        }
      } else {
        const key = await subtle.importKey(
          "spki",
          toArrayBuffer(spki),
          { name: "RSASSA-PKCS1-v1_5", hash: { name: hashName } },
          false,
          ["verify"],
        );
        const ok = await subtle.verify(
          { name: "RSASSA-PKCS1-v1_5" },
          key,
          toArrayBuffer(sigBytes),
          toArrayBuffer(signedAttrs),
        );
        if (ok) {
          return true;
        }
      }
    } catch {
      // Try next algorithm candidate
    }
  }
  return false;
}
