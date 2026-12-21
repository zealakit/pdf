import { openPdf } from "../api.js";
import {
  assertResolvedHostSafe,
  DEFAULT_MAX_FETCH_BYTES,
  isBlockedPrivateHost,
} from "../net-safety.js";
import {
  PdfError,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfInput,
  type PdfRectPt,
} from "../types.js";
import { schedulePdfOp } from "../worker-scheduler.js";
import {
  bytesToHex,
  verifySignatureWithWebCrypto,
  verifyX509ChainAndRevocation,
  type PdfHashAlgorithm,
  type PdfSignatureAlgorithm,
  type PdfSigner,
} from "./webcrypto.js";

export type {
  PdfHashAlgorithm,
  PdfSignatureAlgorithm,
  PdfSigner,
} from "./webcrypto.js";
export { createWebCryptoSigner, ensureEcdsaDerSignature } from "./webcrypto.js";
export {
  createExternalKmsSigner,
  createGoogleCloudKmsSigner,
  createPkcs12Signer,
  resolveAiaCertificateChain,
  type ExternalKmsSignerOptions,
  type GoogleCloudKmsSignerOptions,
  type Pkcs12SignerOptions,
  type ResolveAiaChainOptions,
} from "./providers.js";

export type PdfTimestampAuthority = {
  readonly url?: string | undefined;
  readonly headers?: Readonly<Record<string, string>> | undefined;
  readonly requestTimestamp?:
    | ((signatureBytes: Uint8Array) => Promise<Uint8Array>)
    | undefined;
};

export type SignPdfOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly signer: PdfSigner;
  readonly reason?: string | undefined;
  readonly location?: string | undefined;
  readonly contactInfo?: string | undefined;
  readonly fieldName?: string | undefined;
  readonly visibleSignature?:
    | {
        readonly pageIndex: number;
        readonly rectPt: PdfRectPt;
        readonly label?: string | undefined;
      }
    | undefined;
  readonly padesLevel?: "B-B" | "B-T" | "B-LT" | "B-LTA" | undefined;
  readonly timestampAuthority?: PdfTimestampAuthority | undefined;
  readonly validationData?: AddSignatureValidationDataOptions | undefined;
  readonly placeholderBytes?: number | undefined;
};

export type AddSignatureValidationDataOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly certificates?: readonly Uint8Array[] | undefined;
  readonly ocspResponses?: readonly Uint8Array[] | undefined;
  readonly crls?: readonly Uint8Array[] | undefined;
  readonly updateVri?: boolean | undefined;
};

export type AddDocumentTimestampOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly timestampAuthority: PdfTimestampAuthority;
  readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
  readonly placeholderBytes?: number | undefined;
};

export type FinalizePadesArchivalOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly validationData?: AddSignatureValidationDataOptions | undefined;
  readonly timestampAuthority: PdfTimestampAuthority;
  readonly hashAlgorithm?: PdfHashAlgorithm | undefined;
  readonly placeholderBytes?: number | undefined;
};

export type VerifyPdfSignaturesOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly trustedRootsDer?: readonly Uint8Array[] | undefined;
  readonly checkTimestamps?: boolean | undefined;
};

export type PdfSignatureVerificationItem = {
  readonly fieldName: string;
  readonly subFilter: string;
  readonly valid: boolean;
  readonly digestValid: boolean;
  readonly signatureValid: boolean;
  readonly coversWholeDocument: boolean;
  readonly modifiedAfterSigning: boolean;
  readonly padesLevel: "B-B" | "B-T" | "B-LT" | "B-LTA" | "unknown";
  readonly hasTimestampToken: boolean;
  readonly hasValidationData?: boolean | undefined;
  readonly hasDocumentTimestamp?: boolean | undefined;
  readonly signedAtIso: string | null;
  readonly signer: {
    readonly subject: string;
    readonly issuer: string;
    readonly serialHex: string;
    readonly validFromIso: string | null;
    readonly validToIso: string | null;
    readonly sha256Fingerprint: string;
  } | null;
  readonly trustStatus: "trusted" | "untrusted" | "unknown";
  readonly reason: string | null;
};

export type PdfSignatureVerificationReport = {
  readonly hasSignatures: boolean;
  readonly allValid: boolean;
  readonly signatures: readonly PdfSignatureVerificationItem[];
};

function isDocumentHandle(
  input: PdfInput | PdfDocumentHandle,
): input is PdfDocumentHandle {
  return (
    typeof input === "object" &&
    input !== null &&
    "id" in input &&
    "inspect" in input
  );
}

type PreparedSignMeta = {
  readonly byteRange: readonly [number, number, number, number];
  readonly digestHex: string;
  readonly signedAttrsDerHex: string;
  readonly placeholderBytes: number;
};

function hexToBytesLocal(hex: string): Uint8Array {
  const clean = hex.trim();
  const len = Math.floor(clean.length / 2);
  const out = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    out[i] = Number.parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

function validateTsaUrl(rawUrl: string): URL {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      "Invalid TSA URL",
      true,
    );
  }
  if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      `Unsupported TSA protocol: ${parsed.protocol}`,
      true,
    );
  }
  if (isBlockedPrivateHost(parsed.hostname)) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      `Blocked private TSA host: ${parsed.hostname}`,
      true,
    );
  }
  return parsed;
}

function readDerNode(
  bytes: Uint8Array,
  offset: number,
): {
  readonly tag: number;
  readonly content: Uint8Array;
  readonly raw: Uint8Array;
  readonly nextOffset: number;
} | null {
  if (offset + 2 > bytes.length) {
    return null;
  }
  const tag = bytes[offset] ?? 0;
  const first = bytes[offset + 1] ?? 0;
  let len = 0;
  let hdr = 2;
  if ((first & 0x80) === 0) {
    len = first;
  } else {
    const cnt = first & 0x7f;
    if (cnt === 0 || cnt > 4 || offset + 2 + cnt > bytes.length) {
      return null;
    }
    for (let i = 0; i < cnt; i++) {
      len = len * 256 + (bytes[offset + 2 + i] ?? 0);
    }
    hdr = 2 + cnt;
  }
  if (
    !Number.isSafeInteger(len) ||
    len < 0 ||
    len > bytes.length - offset - hdr
  ) {
    return null;
  }
  const end = offset + hdr + len;
  return {
    tag,
    content: bytes.subarray(offset + hdr, end),
    raw: bytes.subarray(offset, end),
    nextOffset: end,
  };
}

export function unwrapRfc3161TimeStampToken(derBytes: Uint8Array): Uint8Array {
  const outer = readDerNode(derBytes, 0);
  if (!outer || outer.tag !== 0x30) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      "Invalid RFC 3161 timestamp response DER.",
      true,
    );
  }
  const first = readDerNode(outer.content, 0);
  if (!first) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      "Malformed RFC 3161 response.",
      true,
    );
  }
  // If already ContentInfo (OID 1.2.840.113549.1.7.2 SignedData), return directly
  if (first.tag === 0x06) {
    return outer.raw.slice();
  }
  // TimeStampResp ::= SEQUENCE { status PKIStatusInfo (SEQUENCE), timeStampToken ContentInfo OPTIONAL }
  if (first.tag !== 0x30) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      "Unexpected ASN.1 structure in RFC 3161 TimeStampResp.",
      true,
    );
  }
  const statusInt = readDerNode(first.content, 0);
  const statusVal =
    statusInt?.tag === 0x02 && statusInt.content.length === 1
      ? (statusInt.content[0] ?? 255)
      : 255;
  if (statusVal !== 0 && statusVal !== 1) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      `TSA rejected timestamp request with PKIStatus=${statusVal}.`,
      true,
    );
  }
  const tokenNode = readDerNode(outer.content, first.nextOffset);
  if (!tokenNode || tokenNode.tag !== 0x30) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      "RFC 3161 TimeStampResp missing timeStampToken ContentInfo.",
      true,
    );
  }
  return tokenNode.raw.slice();
}

async function fetchRfc3161Timestamp(
  tsa: PdfTimestampAuthority,
  dataOrDigest: Uint8Array,
  hashAlgorithm: PdfHashAlgorithm,
  signal?: AbortSignal,
  isPrehashedDigest = false,
): Promise<Uint8Array> {
  if (tsa.requestTimestamp) {
    return tsa.requestTimestamp(dataOrDigest);
  }
  if (!tsa.url) {
    throw new PdfError(
      "PDF4014_TIMESTAMP_FAILED",
      "runtime",
      "Timestamp requested without timestampAuthority.url or requestTimestamp",
      true,
    );
  }
  const url = validateTsaUrl(tsa.url);
  let hash: Uint8Array;
  if (isPrehashedDigest) {
    hash = dataOrDigest;
  } else {
    const subtle = globalThis.crypto?.subtle;
    if (!subtle) {
      throw new PdfError(
        "PDF4014_TIMESTAMP_FAILED",
        "runtime",
        "SubtleCrypto is required for RFC 3161 timestamping",
        false,
      );
    }
    const sigCopy = new Uint8Array(dataOrDigest.length);
    sigCopy.set(dataOrDigest);
    hash = new Uint8Array(
      await subtle.digest({ name: hashAlgorithm }, sigCopy.buffer),
    );
  }
  // RFC 3161 TimeStampReq DER with matching hash algorithm OID
  const oidBytes =
    hashAlgorithm === "SHA-384"
      ? new Uint8Array([
          0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02,
        ])
      : hashAlgorithm === "SHA-512"
        ? new Uint8Array([
            0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03,
          ])
        : new Uint8Array([
            0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
          ]);
  const algId = new Uint8Array(2 + oidBytes.length + 2);
  algId[0] = 0x30;
  algId[1] = oidBytes.length + 2;
  algId.set(oidBytes, 2);
  algId[2 + oidBytes.length] = 0x05;
  algId[3 + oidBytes.length] = 0x00;

  const octet = new Uint8Array(2 + hash.length);
  octet[0] = 0x04;
  octet[1] = hash.length;
  octet.set(hash, 2);

  const msgImprint = new Uint8Array(2 + algId.length + octet.length);
  msgImprint[0] = 0x30;
  msgImprint[1] = algId.length + octet.length;
  msgImprint.set(algId, 2);
  msgImprint.set(octet, 2 + algId.length);

  const ver = new Uint8Array([0x02, 0x01, 0x01]);
  const certReq = new Uint8Array([0x01, 0x01, 0xff]);
  const reqBodyLen = ver.length + msgImprint.length + certReq.length;
  const req = new Uint8Array(2 + reqBodyLen);
  req[0] = 0x30;
  req[1] = reqBodyLen;
  req.set(ver, 2);
  req.set(msgImprint, 2 + ver.length);
  req.set(certReq, 2 + ver.length + msgImprint.length);

  const headers: Record<string, string> = {
    "content-type": "application/timestamp-query",
  };
  if (tsa.headers) {
    for (const [k, v] of Object.entries(tsa.headers)) {
      headers[k] = v;
    }
  }
  const maxRedirects = 5;
  const maxBytes = DEFAULT_MAX_FETCH_BYTES;
  const tsaTimeoutMs = 10_000;
  let currentUrl = url;

  for (let hop = 0; hop <= maxRedirects; hop++) {
    await assertResolvedHostSafe(currentUrl.hostname);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), tsaTimeoutMs);
    const reqSignal =
      signal !== undefined && typeof AbortSignal.any === "function"
        ? AbortSignal.any([signal, controller.signal])
        : (signal ?? controller.signal);
    try {
      let resp: Response;
      try {
        resp = await fetch(currentUrl.toString(), {
          method: "POST",
          headers,
          body: req.buffer,
          redirect: "manual",
          signal: reqSignal,
        });
      } catch (err) {
        throw new PdfError(
          "PDF4014_TIMESTAMP_FAILED",
          "runtime",
          `TSA request failed: ${err instanceof Error ? err.message : String(err)}`,
          true,
        );
      }

      if (resp.status >= 300 && resp.status < 400) {
        await resp.body?.cancel().catch(() => undefined);
        const location = resp.headers.get("location");
        if (location === null || location === "") {
          throw new PdfError(
            "PDF4014_TIMESTAMP_FAILED",
            "runtime",
            `TSA responded with HTTP ${resp.status}`,
            true,
          );
        }
        const nextUrl = validateTsaUrl(new URL(location, currentUrl.href).href);
        if (hop === maxRedirects) {
          throw new PdfError(
            "PDF4014_TIMESTAMP_FAILED",
            "runtime",
            "TSA request exceeded maximum redirects",
            true,
          );
        }
        currentUrl = nextUrl;
        continue;
      }

      if (!resp.ok) {
        await resp.body?.cancel().catch(() => undefined);
        throw new PdfError(
          "PDF4014_TIMESTAMP_FAILED",
          "runtime",
          `TSA responded with HTTP ${resp.status}`,
          true,
        );
      }

      const contentLength = resp.headers.get("content-length");
      if (contentLength !== null) {
        const declared = Number(contentLength);
        if (Number.isFinite(declared) && declared > maxBytes) {
          await resp.body?.cancel().catch(() => undefined);
          throw new PdfError(
            "PDF4014_TIMESTAMP_FAILED",
            "runtime",
            `TSA response exceeded ${maxBytes} byte limit`,
            true,
          );
        }
      }

      if (resp.body !== null) {
        const reader = resp.body.getReader();
        const chunks: Uint8Array[] = [];
        let total = 0;
        try {
          while (true) {
            const { done, value } = await reader.read();
            if (done) {
              break;
            }
            total += value.byteLength;
            if (total > maxBytes) {
              await reader.cancel().catch(() => undefined);
              throw new PdfError(
                "PDF4014_TIMESTAMP_FAILED",
                "runtime",
                `TSA response exceeded ${maxBytes} byte limit`,
                true,
              );
            }
            chunks.push(value);
          }
        } catch (err) {
          await reader.cancel().catch(() => undefined);
          if (err instanceof PdfError) {
            throw err;
          }
          throw new PdfError(
            "PDF4014_TIMESTAMP_FAILED",
            "runtime",
            `TSA response stream failed: ${err instanceof Error ? err.message : String(err)}`,
            true,
          );
        }
        const out = new Uint8Array(total);
        let offset = 0;
        for (const chunk of chunks) {
          out.set(chunk, offset);
          offset += chunk.byteLength;
        }
        return unwrapRfc3161TimeStampToken(out);
      }

      const buf = new Uint8Array(await resp.arrayBuffer());
      if (buf.byteLength > maxBytes) {
        throw new PdfError(
          "PDF4014_TIMESTAMP_FAILED",
          "runtime",
          `TSA response exceeded ${maxBytes} byte limit`,
          true,
        );
      }
      return unwrapRfc3161TimeStampToken(buf);
    } finally {
      clearTimeout(timer);
    }
  }

  throw new PdfError(
    "PDF4014_TIMESTAMP_FAILED",
    "runtime",
    "TSA request exceeded maximum redirects",
    true,
  );
}

export async function signPdfCryptographic(
  input: PdfInput | PdfDocumentHandle,
  options: SignPdfOptions,
): Promise<Uint8Array> {
  const leafCert = options.signer.certificateChainDer[0];
  if (!leafCert || leafCert.length === 0) {
    throw new PdfError(
      "PDF4010_SIGNATURE_INVALID",
      "runtime",
      "signer.certificateChainDer must contain at least the leaf certificate",
      true,
    );
  }
  const hashAlgorithm: PdfHashAlgorithm =
    options.signer.hashAlgorithm ?? "SHA-256";
  const signatureAlgorithm: PdfSignatureAlgorithm =
    options.signer.signatureAlgorithm ?? "ECDSA";

  let owned: PdfDocumentHandle | null = null;
  try {
    const handle = isDocumentHandle(input)
      ? input
      : await openPdf(input, {
          password: options.password,
          signal: options.signal,
          limits: options.limits,
        });
    if (!isDocumentHandle(input)) {
      owned = handle;
    }

    const prepared = await schedulePdfOp<{
      readonly bytes: Uint8Array;
      readonly meta: PreparedSignMeta;
    }>(
      "signPrepare",
      {
        handleId: Number(handle.id),
        options: {
          leafCertDerHex: bytesToHex(leafCert),
          hashAlgorithm,
          fieldName: options.fieldName,
          reason: options.reason,
          location: options.location,
          contactInfo: options.contactInfo,
          placeholderBytes: options.placeholderBytes,
          visiblePageIndex: options.visibleSignature?.pageIndex,
          visibleRectPt: options.visibleSignature?.rectPt,
          visibleLabel: options.visibleSignature?.label,
        },
      },
      2,
      options.signal,
    );

    const digestBytes = hexToBytesLocal(prepared.meta.digestHex);
    const signedAttrsBytes = hexToBytesLocal(prepared.meta.signedAttrsDerHex);
    let sigBytes: Uint8Array;
    try {
      sigBytes = await options.signer.sign(digestBytes, signedAttrsBytes);
    } catch (err) {
      if (err instanceof PdfError) {
        throw err;
      }
      throw new PdfError(
        "PDF4013_SIGNER_FAILED",
        "runtime",
        err instanceof Error ? err.message : "Signer callback failed",
        true,
      );
    }

    let timestampTokenDerHex: string | undefined;
    const needsSigTimestamp =
      options.padesLevel === "B-T" ||
      options.padesLevel === "B-LT" ||
      options.padesLevel === "B-LTA" ||
      options.timestampAuthority !== undefined;
    if (needsSigTimestamp) {
      if (!options.timestampAuthority) {
        throw new PdfError(
          "PDF4014_TIMESTAMP_FAILED",
          "runtime",
          `timestampAuthority is required for PAdES-${options.padesLevel ?? "B-T"}`,
          true,
        );
      }
      const token = await fetchRfc3161Timestamp(
        options.timestampAuthority,
        sigBytes,
        hashAlgorithm,
        options.signal,
      );
      timestampTokenDerHex = bytesToHex(token);
    }

    const chainHex = options.signer.certificateChainDer.map((c) =>
      bytesToHex(c),
    );
    let signedBytes = await schedulePdfOp<Uint8Array>(
      "signFinalize",
      {
        pdfBytes: prepared.bytes,
        options: {
          byteRange: prepared.meta.byteRange,
          placeholderBytes: prepared.meta.placeholderBytes,
          hashAlgorithm,
          signatureAlgorithm,
          signatureDerHex: bytesToHex(sigBytes),
          signedAttrsDerHex: prepared.meta.signedAttrsDerHex,
          certificateChainDerHex: chainHex,
          timestampTokenDerHex,
        },
      },
      2,
      options.signal,
    );

    if (options.padesLevel === "B-LT" || options.padesLevel === "B-LTA") {
      signedBytes = await addSignatureValidationData(signedBytes, {
        ...options.validationData,
        password: options.password,
        certificates:
          options.validationData?.certificates ??
          options.signer.certificateChainDer,
        signal: options.signal,
      });
    }
    if (options.padesLevel === "B-LTA") {
      if (!options.timestampAuthority) {
        throw new PdfError(
          "PDF4014_TIMESTAMP_FAILED",
          "runtime",
          "PAdES-B-LTA requires timestampAuthority.",
          true,
        );
      }
      signedBytes = await addDocumentTimestamp(signedBytes, {
        password: options.password,
        timestampAuthority: options.timestampAuthority,
        hashAlgorithm,
        placeholderBytes: options.placeholderBytes,
        signal: options.signal,
      });
    }
    return signedBytes;
  } finally {
    if (owned) {
      await owned.dispose();
    }
  }
}

export async function addSignatureValidationData(
  input: PdfInput | PdfDocumentHandle,
  options?: AddSignatureValidationDataOptions,
): Promise<Uint8Array> {
  let owned: PdfDocumentHandle | null = null;
  try {
    const handle = isDocumentHandle(input)
      ? input
      : await openPdf(input, {
          password: options?.password,
          signal: options?.signal,
          limits: options?.limits,
        });
    if (!isDocumentHandle(input)) {
      owned = handle;
    }

    return await schedulePdfOp<Uint8Array>(
      "appendDss",
      {
        handleId: Number(handle.id),
        options: {
          certificatesDerHex: (options?.certificates ?? []).map(bytesToHex),
          ocspResponsesDerHex: (options?.ocspResponses ?? []).map(bytesToHex),
          crlsDerHex: (options?.crls ?? []).map(bytesToHex),
          updateVri: options?.updateVri ?? true,
        },
      },
      2,
      options?.signal,
    );
  } finally {
    if (owned) {
      await owned.dispose();
    }
  }
}

export async function addDocumentTimestamp(
  input: PdfInput | PdfDocumentHandle,
  options: AddDocumentTimestampOptions,
): Promise<Uint8Array> {
  let owned: PdfDocumentHandle | null = null;
  try {
    const handle = isDocumentHandle(input)
      ? input
      : await openPdf(input, {
          password: options.password,
          signal: options.signal,
          limits: options.limits,
        });
    if (!isDocumentHandle(input)) {
      owned = handle;
    }

    const hashAlgorithm = options.hashAlgorithm ?? "SHA-256";
    const prepared = await schedulePdfOp<{
      readonly bytes: Uint8Array;
      readonly meta: {
        readonly byteRange: readonly [number, number, number, number];
        readonly digestHex: string;
        readonly placeholderBytes: number;
      };
    }>(
      "docTimestampPrepare",
      {
        handleId: Number(handle.id),
        options: {
          hashAlgorithm,
          placeholderBytes: options.placeholderBytes,
        },
      },
      2,
      options.signal,
    );

    const precomputedDigest = hexToBytesLocal(prepared.meta.digestHex);

    let token: Uint8Array;
    try {
      token = await fetchRfc3161Timestamp(
        options.timestampAuthority,
        precomputedDigest,
        hashAlgorithm,
        options.signal,
        true,
      );
    } catch (err) {
      if (err instanceof PdfError) {
        throw err;
      }
      throw new PdfError(
        "PDF4014_TIMESTAMP_FAILED",
        "runtime",
        `Document timestamp failed: ${err instanceof Error ? err.message : String(err)}`,
        true,
      );
    }

    return await schedulePdfOp<Uint8Array>(
      "docTimestampFinalize",
      {
        pdfBytes: prepared.bytes,
        options: {
          byteRange: prepared.meta.byteRange,
          placeholderBytes: prepared.meta.placeholderBytes,
          timestampTokenDerHex: bytesToHex(token),
        },
      },
      2,
      options.signal,
    );
  } finally {
    if (owned) {
      await owned.dispose();
    }
  }
}

export async function finalizePadesArchival(
  input: PdfInput | PdfDocumentHandle,
  options: FinalizePadesArchivalOptions,
): Promise<Uint8Array> {
  const withDss = await addSignatureValidationData(input, {
    ...options.validationData,
    password: options.password,
    signal: options.signal,
    limits: options.limits,
  });
  return addDocumentTimestamp(withDss, {
    password: options.password,
    timestampAuthority: options.timestampAuthority,
    hashAlgorithm: options.hashAlgorithm,
    placeholderBytes: options.placeholderBytes,
    signal: options.signal,
    limits: options.limits,
  });
}

type ExtractedSigRaw = {
  readonly fieldName: string;
  readonly subFilter: string;
  readonly byteRange: readonly [number, number, number, number];
  readonly digestValid: boolean;
  readonly coversWholeDocument: boolean;
  readonly modifiedAfterSigning: boolean;
  readonly hasTimestampToken: boolean;
  readonly hasValidationData?: boolean | undefined;
  readonly hasDocumentTimestamp?: boolean | undefined;
  readonly signedAtIso: string | null;
  readonly hashAlgorithm: string;
  readonly signatureAlgorithm: string;
  readonly signedAttrsSetDerHex: string;
  readonly signatureBytesHex: string;
  readonly signer: {
    readonly subject: string;
    readonly issuer: string;
    readonly serialHex: string;
    readonly validFromIso: string | null;
    readonly validToIso: string | null;
    readonly sha256Fingerprint: string;
    readonly issuerDerHex: string;
    readonly serialDerHex: string;
    readonly spkiDerHex: string;
  } | null;
  readonly certificateChainDerHex?: readonly string[] | undefined;
  readonly dssCrlsDerHex?: readonly string[] | undefined;
  readonly reason: string | null;
};

export async function verifyPdfSignatures(
  input: PdfInput | PdfDocumentHandle,
  options?: VerifyPdfSignaturesOptions,
): Promise<PdfSignatureVerificationReport> {
  let owned: PdfDocumentHandle | null = null;
  try {
    const handle = isDocumentHandle(input)
      ? input
      : await openPdf(input, {
          password: options?.password,
          signal: options?.signal,
          limits: options?.limits,
        });
    if (!isDocumentHandle(input)) {
      owned = handle;
    }

    const rawSigs = await schedulePdfOp<readonly ExtractedSigRaw[]>(
      "verifySignaturesInspect",
      { handleId: Number(handle.id) },
      2,
      options?.signal,
    );

    const trustedRoots = options?.trustedRootsDer ?? [];
    const signatures: PdfSignatureVerificationItem[] = [];

    for (const raw of rawSigs) {
      const signatureValid = raw.signer
        ? await verifySignatureWithWebCrypto({
            spkiDerHex: raw.signer.spkiDerHex,
            signedAttrsSetDerHex: raw.signedAttrsSetDerHex,
            signatureBytesHex: raw.signatureBytesHex,
            hashAlgorithm: raw.hashAlgorithm,
            signatureAlgorithm: raw.signatureAlgorithm,
          })
        : false;

      let valid = raw.digestValid && signatureValid;
      let reason = raw.reason;
      let trustStatus: "trusted" | "untrusted" | "unknown" = "unknown";
      if (!valid) {
        trustStatus = "untrusted";
      } else if (raw.signer) {
        const refMs =
          options?.checkTimestamps && raw.signedAtIso
            ? Date.parse(raw.signedAtIso)
            : undefined;
        const chainOutcome = await verifyX509ChainAndRevocation({
          chainDerHex: raw.certificateChainDerHex ?? [],
          trustedRootsDer: trustedRoots,
          crlsDerHex: raw.dssCrlsDerHex ?? [],
          signerValidFromIso: raw.signer.validFromIso,
          signerValidToIso: raw.signer.validToIso,
          signerSerialHex: raw.signer.serialHex,
          referenceTimeMs:
            refMs !== undefined && Number.isFinite(refMs) ? refMs : undefined,
        });
        trustStatus = chainOutcome.trustStatus;
        if (chainOutcome.revoked || chainOutcome.trustStatus === "untrusted") {
          valid = false;
        }
        if (chainOutcome.reason !== null) {
          reason = chainOutcome.reason;
        }
      }

      const padesLevel: "B-B" | "B-T" | "B-LT" | "B-LTA" | "unknown" =
        raw.hasDocumentTimestamp && raw.hasValidationData
          ? "B-LTA"
          : raw.hasValidationData && raw.hasTimestampToken
            ? "B-LT"
            : raw.hasTimestampToken
              ? "B-T"
              : raw.subFilter === "ETSI.CAdES.detached"
                ? "B-B"
                : "unknown";

      signatures.push({
        fieldName: raw.fieldName,
        subFilter: raw.subFilter,
        valid,
        digestValid: raw.digestValid,
        signatureValid,
        coversWholeDocument: raw.coversWholeDocument,
        modifiedAfterSigning: raw.modifiedAfterSigning,
        padesLevel,
        hasTimestampToken: raw.hasTimestampToken,
        hasValidationData: raw.hasValidationData,
        hasDocumentTimestamp: raw.hasDocumentTimestamp,
        signedAtIso: raw.signedAtIso,
        signer: raw.signer
          ? {
              subject: raw.signer.subject,
              issuer: raw.signer.issuer,
              serialHex: raw.signer.serialHex,
              validFromIso: raw.signer.validFromIso,
              validToIso: raw.signer.validToIso,
              sha256Fingerprint: raw.signer.sha256Fingerprint,
            }
          : null,
        trustStatus,
        reason,
      });
    }

    return {
      hasSignatures: signatures.length > 0,
      allValid: signatures.length > 0 && signatures.every((sig) => sig.valid),
      signatures,
    };
  } finally {
    if (owned) {
      await owned.dispose();
    }
  }
}
