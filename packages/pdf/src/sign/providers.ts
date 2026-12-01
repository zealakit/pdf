import { PdfError } from "../types.js";
import {
  ensureEcdsaDerSignature,
  type PdfHashAlgorithm,
  type PdfSignatureAlgorithm,
  type PdfSigner,
} from "./webcrypto.js";

export type Pkcs12SignerOptions = {
  readonly pfxBytes: Uint8Array;
  readonly password?: string | undefined;
  readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
  readonly signatureAlgorithm?: PdfSignatureAlgorithm | undefined;
  readonly namedCurve?: "P-256" | "P-384" | "P-521" | undefined;
  readonly privateKeyPkcs8Der?: Uint8Array | undefined;
  readonly certificateChainDer?: readonly Uint8Array[] | undefined;
};

export type ExternalKmsSignerOptions = {
  readonly keyId: string;
  readonly certificateChainDer: readonly Uint8Array[];
  readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
  readonly signatureAlgorithm?: PdfSignatureAlgorithm | undefined;
  readonly signDigest: (
    digest: Uint8Array,
    hashAlgorithm: PdfHashAlgorithm,
    keyId: string,
  ) => Promise<Uint8Array>;
};

export type GoogleCloudKmsSignerOptions = {
  readonly resourceName: string;
  readonly accessToken: string | (() => Promise<string>);
  readonly certificateChainDer: readonly Uint8Array[];
  readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
  readonly signatureAlgorithm?: PdfSignatureAlgorithm | undefined;
  readonly fetchFn?: typeof fetch | undefined;
};

export type ResolveAiaChainOptions = {
  readonly fetchFn?: typeof fetch | undefined;
  readonly maxDepth?: number | undefined;
  readonly maxCertBytes?: number | undefined;
  readonly signal?: AbortSignal | undefined;
};

const GCP_KMS_RESOURCE_RE =
  /^projects\/[A-Za-z0-9._-]+\/locations\/[A-Za-z0-9._-]+\/keyRings\/[A-Za-z0-9._-]+\/cryptoKeys\/[A-Za-z0-9._-]+\/cryptoKeyVersions\/[A-Za-z0-9._-]+$/;

function isBlockedPrivateHost(hostname: string): boolean {
  const lower = hostname.toLowerCase().replace(/^\[|\]$/g, "");
  if (
    lower === "localhost" ||
    lower.endsWith(".localhost") ||
    lower === "::1" ||
    lower === "0.0.0.0" ||
    lower.startsWith("fc") ||
    lower.startsWith("fd") ||
    lower.startsWith("fe80:")
  ) {
    return true;
  }
  const ipv4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(lower);
  if (ipv4 !== null) {
    const a = Number(ipv4[1]);
    const b = Number(ipv4[2]);
    if (
      a === 0 ||
      a === 10 ||
      a === 127 ||
      (a === 169 && b === 254) ||
      (a === 172 && b >= 16 && b <= 31) ||
      (a === 192 && b === 168)
    ) {
      return true;
    }
  }
  return false;
}

function readDerTagLen(
  bytes: Uint8Array,
  offset: number,
): {
  readonly tag: number;
  readonly len: number;
  readonly headerLen: number;
} | null {
  if (offset >= bytes.length) {
    return null;
  }
  const tag = bytes[offset] ?? 0;
  const firstLen = bytes[offset + 1];
  if (firstLen === undefined) {
    return null;
  }
  if ((firstLen & 0x80) === 0) {
    return { tag, len: firstLen, headerLen: 2 };
  }
  const numBytes = firstLen & 0x7f;
  if (numBytes === 0 || numBytes > 4 || offset + 2 + numBytes > bytes.length) {
    return null;
  }
  let len = 0;
  for (let i = 0; i < numBytes; i++) {
    len = (len << 8) | (bytes[offset + 2 + i] ?? 0);
  }
  return { tag, len, headerLen: 2 + numBytes };
}

function isDerX509Certificate(candidate: Uint8Array): boolean {
  const outer = readDerTagLen(candidate, 0);
  if (
    outer === null ||
    outer.tag !== 0x30 ||
    outer.headerLen + outer.len !== candidate.length
  ) {
    return false;
  }
  const inner = readDerTagLen(candidate, outer.headerLen);
  return inner !== null && inner.tag === 0x30;
}

function extractDerOctetStrings(
  bytes: Uint8Array,
  minLen: number,
): Uint8Array[] {
  const found: Uint8Array[] = [];
  for (let i = 0; i + 4 < bytes.length; i++) {
    if (bytes[i] === 0x04) {
      const parsed = readDerTagLen(bytes, i);
      if (
        parsed !== null &&
        parsed.len >= minLen &&
        i + parsed.headerLen + parsed.len <= bytes.length
      ) {
        found.push(
          bytes.subarray(
            i + parsed.headerLen,
            i + parsed.headerLen + parsed.len,
          ),
        );
      }
    }
  }
  return found;
}

function findDerCertificates(bytes: Uint8Array): Uint8Array[] {
  const certs: Uint8Array[] = [];
  for (const candidate of extractDerOctetStrings(bytes, 128)) {
    if (isDerX509Certificate(candidate)) {
      certs.push(candidate.slice());
    }
  }
  return certs;
}

function findUnencryptedPkcs8Key(bytes: Uint8Array): Uint8Array | null {
  for (const candidate of extractDerOctetStrings(bytes, 48)) {
    const outer = readDerTagLen(candidate, 0);
    if (
      outer !== null &&
      outer.tag === 0x30 &&
      outer.headerLen + outer.len === candidate.length &&
      candidate[outer.headerLen] === 0x02 &&
      candidate[outer.headerLen + 1] === 0x01 &&
      candidate[outer.headerLen + 2] === 0x00
    ) {
      return candidate.slice();
    }
  }
  return null;
}

async function digestSignedAttrs(
  signedAttrsDer: Uint8Array,
  hashAlgorithm: PdfHashAlgorithm,
): Promise<Uint8Array> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new PdfError(
      "PDF4013_SIGNER_FAILED",
      "runtime",
      "SubtleCrypto is required to hash CMS signedAttrs.",
      false,
    );
  }
  const copy = new Uint8Array(signedAttrsDer.byteLength);
  copy.set(signedAttrsDer);
  return new Uint8Array(await subtle.digest(hashAlgorithm, copy.buffer));
}

export async function createPkcs12Signer(
  options: Pkcs12SignerOptions,
): Promise<PdfSigner> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new PdfError(
      "PDF4013_SIGNER_FAILED",
      "runtime",
      "SubtleCrypto is required for PKCS#12 signing.",
      false,
    );
  }
  if (options.pfxBytes.byteLength === 0) {
    throw new PdfError(
      "PDF4013_SIGNER_FAILED",
      "runtime",
      "PKCS#12 container bytes are empty.",
      true,
    );
  }
  const hashAlgorithm = options.hashAlgorithm ?? "SHA-256";
  const signatureAlgorithm = options.signatureAlgorithm ?? "ECDSA";
  const namedCurve = options.namedCurve ?? "P-256";
  const pssSaltLen =
    hashAlgorithm === "SHA-512" ? 64 : hashAlgorithm === "SHA-384" ? 48 : 32;

  const certs =
    options.certificateChainDer !== undefined &&
    options.certificateChainDer.length > 0
      ? options.certificateChainDer
      : findDerCertificates(options.pfxBytes);
  if (certs.length === 0) {
    throw new PdfError(
      "PDF4016_CERT_CHAIN_INVALID",
      "runtime",
      "No X.509 certificates found in PKCS#12 container.",
      true,
    );
  }

  const pkcs8 =
    options.privateKeyPkcs8Der ?? findUnencryptedPkcs8Key(options.pfxBytes);
  if (pkcs8 === null) {
    throw new PdfError(
      "PDF4013_SIGNER_FAILED",
      "runtime",
      "Unable to extract unencrypted PKCS#8 private key from PKCS#12 container; provide privateKeyPkcs8Der or use an unencrypted shrouded key.",
      true,
    );
  }

  const pkcs8Copy = new Uint8Array(pkcs8.byteLength);
  pkcs8Copy.set(pkcs8);

  const keyAlg: EcKeyImportParams | RsaHashedImportParams =
    signatureAlgorithm === "ECDSA"
      ? { name: "ECDSA", namedCurve }
      : {
          name:
            signatureAlgorithm === "RSA-PSS" ? "RSA-PSS" : "RSASSA-PKCS1-v1_5",
          hash: hashAlgorithm,
        };

  let privateKey: CryptoKey;
  try {
    privateKey = await subtle.importKey(
      "pkcs8",
      pkcs8Copy.buffer,
      keyAlg,
      false,
      ["sign"],
    );
  } catch (err) {
    throw new PdfError(
      "PDF4013_SIGNER_FAILED",
      "runtime",
      `Failed to import PKCS#12 private key: ${err instanceof Error ? err.message : String(err)}`,
      true,
    );
  }

  return {
    certificateChainDer: certs,
    hashAlgorithm,
    signatureAlgorithm,
    async sign(
      _digest: Uint8Array,
      signedAttrsDer: Uint8Array,
    ): Promise<Uint8Array> {
      const dataCopy = new Uint8Array(signedAttrsDer.byteLength);
      dataCopy.set(signedAttrsDer);
      const signAlg: EcdsaParams | RsaPssParams | AlgorithmIdentifier =
        signatureAlgorithm === "ECDSA"
          ? { name: "ECDSA", hash: hashAlgorithm }
          : signatureAlgorithm === "RSA-PSS"
            ? { name: "RSA-PSS", saltLength: pssSaltLen }
            : { name: "RSASSA-PKCS1-v1_5" };
      const raw = new Uint8Array(
        await subtle.sign(signAlg, privateKey, dataCopy.buffer),
      );
      return signatureAlgorithm === "ECDSA"
        ? ensureEcdsaDerSignature(raw)
        : raw;
    },
  };
}

export function createExternalKmsSigner(
  options: ExternalKmsSignerOptions,
): PdfSigner {
  if (options.certificateChainDer.length === 0) {
    throw new PdfError(
      "PDF4016_CERT_CHAIN_INVALID",
      "runtime",
      "External KMS signer requires at least one certificate in certificateChainDer.",
      true,
    );
  }
  const hashAlgorithm = options.hashAlgorithm ?? "SHA-256";
  const signatureAlgorithm = options.signatureAlgorithm ?? "ECDSA";

  return {
    certificateChainDer: options.certificateChainDer,
    hashAlgorithm,
    signatureAlgorithm,
    async sign(
      _pdfDigest: Uint8Array,
      signedAttrsDer: Uint8Array,
    ): Promise<Uint8Array> {
      try {
        const attrsDigest = await digestSignedAttrs(
          signedAttrsDer,
          hashAlgorithm,
        );
        const rawSig = await options.signDigest(
          attrsDigest,
          hashAlgorithm,
          options.keyId,
        );
        return signatureAlgorithm === "ECDSA"
          ? ensureEcdsaDerSignature(rawSig)
          : rawSig;
      } catch (err) {
        if (err instanceof PdfError) {
          throw err;
        }
        throw new PdfError(
          "PDF4013_SIGNER_FAILED",
          "runtime",
          `External KMS signing failed: ${err instanceof Error ? err.message : String(err)}`,
          true,
          { keyId: options.keyId },
        );
      }
    },
  };
}

function bytesToBase64(bytes: Uint8Array): string {
  if (typeof Buffer !== "undefined") {
    return Buffer.from(bytes).toString("base64");
  }
  let bin = "";
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i] ?? 0);
  }
  return btoa(bin);
}

function base64ToBytes(b64: string): Uint8Array {
  if (typeof Buffer !== "undefined") {
    return new Uint8Array(Buffer.from(b64, "base64"));
  }
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export function createGoogleCloudKmsSigner(
  options: GoogleCloudKmsSignerOptions,
): PdfSigner {
  if (options.certificateChainDer.length === 0) {
    throw new PdfError(
      "PDF4016_CERT_CHAIN_INVALID",
      "runtime",
      "Google Cloud KMS signer requires certificateChainDer.",
      true,
    );
  }
  if (!GCP_KMS_RESOURCE_RE.test(options.resourceName)) {
    throw new PdfError(
      "PDF4013_SIGNER_FAILED",
      "runtime",
      "Invalid Google Cloud KMS CryptoKeyVersion resourceName format.",
      true,
    );
  }
  const hashAlgorithm = options.hashAlgorithm ?? "SHA-256";
  const signatureAlgorithm = options.signatureAlgorithm ?? "ECDSA";
  const digestField =
    hashAlgorithm === "SHA-256"
      ? "sha256"
      : hashAlgorithm === "SHA-384"
        ? "sha384"
        : "sha512";

  return {
    certificateChainDer: options.certificateChainDer,
    hashAlgorithm,
    signatureAlgorithm,
    async sign(
      _pdfDigest: Uint8Array,
      signedAttrsDer: Uint8Array,
    ): Promise<Uint8Array> {
      const fetchImpl = options.fetchFn ?? globalThis.fetch;
      if (!fetchImpl) {
        throw new PdfError(
          "PDF4013_SIGNER_FAILED",
          "runtime",
          "fetch is required for Google Cloud KMS signing.",
          false,
        );
      }
      const attrsDigest = await digestSignedAttrs(
        signedAttrsDer,
        hashAlgorithm,
      );
      const token =
        typeof options.accessToken === "function"
          ? await options.accessToken()
          : options.accessToken;
      const endpoint = `https://cloudkms.googleapis.com/v1/${options.resourceName}:asymmetricSign`;
      const resp = await fetchImpl(endpoint, {
        method: "POST",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${token}`,
        },
        body: JSON.stringify({
          digest: { [digestField]: bytesToBase64(attrsDigest) },
        }),
      });
      if (!resp.ok) {
        throw new PdfError(
          "PDF4013_SIGNER_FAILED",
          "runtime",
          `Google Cloud KMS asymmetricSign failed with HTTP ${resp.status}.`,
          true,
          { status: resp.status },
        );
      }
      const data = (await resp.json()) as { readonly signature?: string };
      if (!data.signature) {
        throw new PdfError(
          "PDF4013_SIGNER_FAILED",
          "runtime",
          "Google Cloud KMS response missing signature field.",
          true,
        );
      }
      const rawSig = base64ToBytes(data.signature);
      return signatureAlgorithm === "ECDSA"
        ? ensureEcdsaDerSignature(rawSig)
        : rawSig;
    },
  };
}

function extractAiaCaIssuersUrls(certDer: Uint8Array): string[] {
  // OID 1.3.6.1.5.5.7.48.2 (id-ad-caIssuers): 06 08 2b 06 01 05 05 07 30 02
  const oid = [0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x02];
  const urls: string[] = [];
  for (let i = 0; i + oid.length + 2 < certDer.length; i++) {
    let matched = true;
    for (let j = 0; j < oid.length; j++) {
      if (certDer[i + j] !== oid[j]) {
        matched = false;
        break;
      }
    }
    if (!matched) {
      continue;
    }
    const tagPos = i + oid.length;
    if (certDer[tagPos] === 0x86) {
      const lenInfo = readDerTagLen(certDer, tagPos);
      if (
        lenInfo !== null &&
        tagPos + lenInfo.headerLen + lenInfo.len <= certDer.length
      ) {
        const raw = certDer.subarray(
          tagPos + lenInfo.headerLen,
          tagPos + lenInfo.headerLen + lenInfo.len,
        );
        const url = new TextDecoder().decode(raw);
        try {
          const parsed = new URL(url);
          if (
            (parsed.protocol === "http:" || parsed.protocol === "https:") &&
            !isBlockedPrivateHost(parsed.hostname)
          ) {
            urls.push(parsed.toString());
          }
        } catch {
          // ignore malformed AIA URL
        }
      }
    }
  }
  return urls;
}

export async function resolveAiaCertificateChain(
  leafCertDer: Uint8Array,
  options?: ResolveAiaChainOptions,
): Promise<readonly Uint8Array[]> {
  const chain: Uint8Array[] = [leafCertDer.slice()];
  const maxDepth = options?.maxDepth ?? 4;
  const maxCertBytes = options?.maxCertBytes ?? 262_144;
  const fetchImpl = options?.fetchFn ?? globalThis.fetch;
  if (!fetchImpl) {
    return chain;
  }

  let current = leafCertDer;
  const seenUrls = new Set<string>();

  for (let depth = 0; depth < maxDepth; depth++) {
    const urls = extractAiaCaIssuersUrls(current);
    const nextUrl = urls.find((u) => !seenUrls.has(u));
    if (nextUrl === undefined) {
      break;
    }
    seenUrls.add(nextUrl);
    const resp = await fetchImpl(
      nextUrl,
      options?.signal !== undefined ? { signal: options.signal } : undefined,
    );
    if (!resp.ok) {
      throw new PdfError(
        "PDF4016_CERT_CHAIN_INVALID",
        "runtime",
        `Failed to fetch AIA issuer certificate from ${nextUrl}: HTTP ${resp.status}`,
        true,
        { url: nextUrl, status: resp.status },
      );
    }
    const contentLen = Number(resp.headers?.get("content-length") ?? 0);
    if (Number.isFinite(contentLen) && contentLen > maxCertBytes) {
      throw new PdfError(
        "PDF4016_CERT_CHAIN_INVALID",
        "runtime",
        `AIA issuer certificate exceeds maxCertBytes (${maxCertBytes}).`,
        true,
        { url: nextUrl, contentLength: contentLen },
      );
    }
    const issuerBytes = new Uint8Array(await resp.arrayBuffer());
    if (
      issuerBytes.byteLength === 0 ||
      issuerBytes.byteLength > maxCertBytes ||
      !isDerX509Certificate(issuerBytes)
    ) {
      throw new PdfError(
        "PDF4016_CERT_CHAIN_INVALID",
        "runtime",
        `Invalid or oversized X.509 DER issuer certificate from ${nextUrl}`,
        true,
        { url: nextUrl },
      );
    }
    chain.push(issuerBytes);
    current = issuerBytes;
  }

  return chain;
}
