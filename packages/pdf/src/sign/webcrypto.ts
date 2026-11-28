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

/**
 * Converts ASN.1 DER SEQUENCE { INTEGER r, INTEGER s } ECDSA signature into
 * IEEE P1363 raw (r || s) for WebCrypto verify().
 */
function derEcdsaToP1363(sig: Uint8Array, coordLen: number): Uint8Array | null {
  if (sig.length < 6 || sig[0] !== 0x30) {
    return null;
  }
  let pos = 1;
  const firstLen = sig[pos++] ?? 0;
  if ((firstLen & 0x80) !== 0) {
    const count = firstLen & 0x7f;
    pos += count;
  }
  if (sig[pos++] !== 0x02) {
    return null;
  }
  const rLen = sig[pos++] ?? 0;
  const rBytes = sig.subarray(pos, pos + rLen);
  pos += rLen;
  if (sig[pos++] !== 0x02) {
    return null;
  }
  const sLen = sig[pos++] ?? 0;
  const sBytes = sig.subarray(pos, pos + sLen);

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

function namedCurveForSpkiLen(spki: Uint8Array): "P-256" | "P-384" | "P-521" {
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
        const curve = namedCurveForSpkiLen(spki);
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
