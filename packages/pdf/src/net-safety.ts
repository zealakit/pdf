export function isBlockedPrivateHost(hostname: string): boolean {
  const lower = hostname
    .toLowerCase()
    .replace(/^\[|\]$/g, "")
    .replace(/\.+$/, "");
  if (
    lower === "localhost" ||
    lower.endsWith(".localhost") ||
    lower === "metadata.google.internal" ||
    lower.endsWith(".internal") ||
    lower.endsWith(".local") ||
    lower === "::" ||
    lower === "::1" ||
    lower === "0.0.0.0"
  ) {
    return true;
  }
  if (lower.includes(":")) {
    if (
      /^(?:f[cd][0-9a-f]{2}:|fe[89ab][0-9a-f]:|ff[0-9a-f]{2}:|64:ff9b:|2002:)/i.test(
        lower,
      )
    ) {
      return true;
    }
    const v4MappedDotted = /^::ffff:(\d+\.\d+\.\d+\.\d+)$/.exec(lower);
    if (v4MappedDotted !== null && v4MappedDotted[1] !== undefined) {
      return isBlockedPrivateHost(v4MappedDotted[1]);
    }
    const v4MappedHex = /^::ffff:([0-9a-f]{1,4}):([0-9a-f]{1,4})$/.exec(lower);
    if (
      v4MappedHex !== null &&
      v4MappedHex[1] !== undefined &&
      v4MappedHex[2] !== undefined
    ) {
      const hi = Number.parseInt(v4MappedHex[1], 16);
      const lo = Number.parseInt(v4MappedHex[2], 16);
      return isBlockedPrivateHost(
        `${(hi >> 8) & 0xff}.${hi & 0xff}.${(lo >> 8) & 0xff}.${lo & 0xff}`,
      );
    }
    return false;
  }
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(lower);
  if (m === null) {
    return false;
  }
  const a = Number(m[1]);
  const b = Number(m[2]);
  if (a === 10 || a === 127 || a === 0) {
    return true;
  }
  if (a === 169 && b === 254) {
    return true;
  }
  if (a === 172 && b >= 16 && b <= 31) {
    return true;
  }
  if (a === 100 && b >= 64 && b <= 127) {
    return true;
  }
  if (a === 192 && b === 168) {
    return true;
  }
  if (a >= 224) {
    return true;
  }
  return false;
}

export const DEFAULT_MAX_FETCH_BYTES = 4_194_304;
export const DEFAULT_FETCH_TIMEOUT_MS = 10_000;

export async function fetchSafeBytes(
  initialUrl: string,
  options?: {
    readonly signal?: AbortSignal | undefined;
    readonly maxBytes?: number | undefined;
    readonly maxRedirects?: number | undefined;
    readonly timeoutMs?: number | undefined;
  },
): Promise<Uint8Array> {
  if (typeof fetch !== "function") {
    throw new Error("fetch_unavailable");
  }
  const maxBytes = options?.maxBytes ?? DEFAULT_MAX_FETCH_BYTES;
  const maxRedirects = options?.maxRedirects ?? 5;
  const timeoutMs = options?.timeoutMs ?? DEFAULT_FETCH_TIMEOUT_MS;
  const timeoutSignal =
    typeof AbortSignal !== "undefined" &&
    typeof AbortSignal.timeout === "function"
      ? AbortSignal.timeout(timeoutMs)
      : undefined;
  const requestSignal =
    options?.signal !== undefined &&
    timeoutSignal !== undefined &&
    typeof AbortSignal.any === "function"
      ? AbortSignal.any([options.signal, timeoutSignal])
      : (options?.signal ?? timeoutSignal);
  let currentUrlStr = initialUrl;

  for (let hop = 0; hop <= maxRedirects; hop++) {
    const parsed = new URL(currentUrlStr);
    if (
      (parsed.protocol !== "http:" && parsed.protocol !== "https:") ||
      isBlockedPrivateHost(parsed.hostname)
    ) {
      throw new Error("blocked_url");
    }

    const resp = await fetch(parsed.href, {
      redirect: "manual",
      ...(requestSignal !== undefined ? { signal: requestSignal } : {}),
    });

    if (resp.status >= 300 && resp.status < 400) {
      await resp.body?.cancel().catch(() => undefined);
      const location = resp.headers.get("location");
      if (location === null || location === "") {
        throw new Error(`HTTP ${resp.status}`);
      }
      const nextUrl = new URL(location, parsed.href);
      if (
        (nextUrl.protocol !== "http:" && nextUrl.protocol !== "https:") ||
        isBlockedPrivateHost(nextUrl.hostname)
      ) {
        throw new Error("blocked_redirect_target");
      }
      if (hop === maxRedirects) {
        throw new Error("too_many_redirects");
      }
      currentUrlStr = nextUrl.href;
      continue;
    }

    if (!resp.ok) {
      await resp.body?.cancel().catch(() => undefined);
      throw new Error(`HTTP ${resp.status}`);
    }

    const contentLength = resp.headers.get("content-length");
    if (contentLength !== null) {
      const declared = Number(contentLength);
      if (Number.isFinite(declared) && declared > maxBytes) {
        await resp.body?.cancel().catch(() => undefined);
        throw new Error("asset_too_large");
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
            throw new Error("asset_too_large");
          }
          chunks.push(value);
        }
      } catch (err) {
        await reader.cancel().catch(() => undefined);
        throw err;
      }
      const out = new Uint8Array(total);
      let offset = 0;
      for (const chunk of chunks) {
        out.set(chunk, offset);
        offset += chunk.byteLength;
      }
      return out;
    }

    const buf = new Uint8Array(await resp.arrayBuffer());
    if (buf.byteLength > maxBytes) {
      throw new Error("asset_too_large");
    }
    return buf;
  }

  throw new Error("too_many_redirects");
}
