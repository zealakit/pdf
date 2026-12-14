function parseIpv6Groups(rawIp: string): number[] | null {
  const noZone = rawIp.split("%")[0] ?? "";
  let s = noZone.toLowerCase();
  if (s.includes(".")) {
    const lastColon = s.lastIndexOf(":");
    if (lastColon === -1) {
      return null;
    }
    const v4Part = s.slice(lastColon + 1);
    const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(v4Part);
    if (m === null) {
      return null;
    }
    const octets = [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4])];
    if (octets.some((o) => o > 255)) {
      return null;
    }
    const hi = ((octets[0] ?? 0) << 8) | (octets[1] ?? 0);
    const lo = ((octets[2] ?? 0) << 8) | (octets[3] ?? 0);
    s = `${s.slice(0, lastColon + 1)}${hi.toString(16)}:${lo.toString(16)}`;
  }

  const dblIdx = s.indexOf("::");
  let head: string[] = [];
  let tail: string[] = [];
  if (dblIdx !== -1) {
    if (s.indexOf("::", dblIdx + 2) !== -1) {
      return null;
    }
    const left = s.slice(0, dblIdx);
    const right = s.slice(dblIdx + 2);
    head = left === "" ? [] : left.split(":");
    tail = right === "" ? [] : right.split(":");
    if (head.length + tail.length > 7) {
      return null;
    }
  } else {
    head = s.split(":");
    if (head.length !== 8) {
      return null;
    }
  }

  const missing = 8 - (head.length + tail.length);
  const parts = [...head, ...Array<string>(missing).fill("0"), ...tail];
  if (parts.length !== 8) {
    return null;
  }
  const groups: number[] = [];
  for (const part of parts) {
    if (!/^[0-9a-f]{1,4}$/.test(part)) {
      return null;
    }
    groups.push(Number.parseInt(part, 16));
  }
  return groups;
}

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
    const groups = parseIpv6Groups(lower);
    if (groups === null) {
      return true;
    }
    const [g0 = 0, g1 = 0, g2 = 0, g3 = 0, g4 = 0, g5 = 0, g6 = 0, g7 = 0] =
      groups;
    // Unspecified :: or loopback ::1
    if (
      g0 === 0 &&
      g1 === 0 &&
      g2 === 0 &&
      g3 === 0 &&
      g4 === 0 &&
      g5 === 0 &&
      g6 === 0 &&
      (g7 === 0 || g7 === 1)
    ) {
      return true;
    }
    // ULA fc00::/7, link-local fe80::/10, multicast ff00::/8, 6to4 2002::/16, Teredo 2001:0::/32, NAT64 64:ff9b::/96 & 64:ff9b:1::/48
    if (
      (g0 & 0xfe00) === 0xfc00 ||
      (g0 & 0xffc0) === 0xfe80 ||
      (g0 & 0xff00) === 0xff00 ||
      g0 === 0x2002 ||
      (g0 === 0x2001 && g1 === 0) ||
      (g0 === 0x0064 && g1 === 0xff9b)
    ) {
      return true;
    }
    // IPv4-mapped (::ffff:a.b.c.d), IPv4-compatible (::a.b.c.d), SIIT (::ffff:0:a.b.c.d)
    const isV4Mapped =
      g0 === 0 && g1 === 0 && g2 === 0 && g3 === 0 && g4 === 0 && g5 === 0xffff;
    const isV4Compat =
      g0 === 0 && g1 === 0 && g2 === 0 && g3 === 0 && g4 === 0 && g5 === 0;
    const isSiit =
      g0 === 0 && g1 === 0 && g2 === 0 && g3 === 0 && g4 === 0xffff && g5 === 0;
    if (isV4Mapped || isV4Compat || isSiit) {
      const ipv4 = `${(g6 >> 8) & 0xff}.${g6 & 0xff}.${(g7 >> 8) & 0xff}.${g7 & 0xff}`;
      return isBlockedPrivateHost(ipv4);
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

const initialGlobalFetch =
  typeof globalThis.fetch === "function" ? globalThis.fetch : null;

export async function assertResolvedHostSafe(
  hostname: string,
): Promise<{ readonly address: string; readonly family: 4 | 6 } | null> {
  if (typeof process === "undefined" || !process.versions?.node) {
    return null;
  }
  const clean = hostname.replace(/^\[|\]$/g, "");
  if (/^\d{1,3}(?:\.\d{1,3}){3}$/.test(clean)) {
    return { address: clean, family: 4 };
  }
  if (clean.includes(":")) {
    return { address: clean, family: 6 };
  }
  const { lookup } = await import("node:dns/promises");
  const records = await lookup(clean, { all: true });
  let first: { readonly address: string; readonly family: 4 | 6 } | null = null;
  for (const rec of records) {
    if (isBlockedPrivateHost(rec.address)) {
      throw new Error("blocked_url");
    }
    if (first === null) {
      first = {
        address: rec.address,
        family: rec.family === 6 ? 6 : 4,
      };
    }
  }
  return first;
}

async function nodePinnedFetchBytes(
  parsed: URL,
  pinned: { readonly address: string; readonly family: 4 | 6 },
  maxBytes: number,
  signal: AbortSignal | undefined,
): Promise<
  | {
      readonly kind: "redirect";
      readonly location: string;
      readonly status: number;
    }
  | { readonly kind: "ok"; readonly bytes: Uint8Array }
> {
  const modName = parsed.protocol === "https:" ? "node:https" : "node:http";
  const httpMod = (await import(/* @vite-ignore */ modName)) as {
    readonly request: (
      url: URL,
      options: Record<string, unknown>,
      cb: (res: {
        readonly statusCode?: number | undefined;
        readonly headers: Record<string, string | string[] | undefined>;
        resume: () => void;
        destroy: () => void;
        on: (ev: string, fn: (arg: unknown) => void) => void;
      }) => void,
    ) => {
      on: (ev: string, fn: (err: unknown) => void) => void;
      end: () => void;
    };
  };
  return new Promise((resolve, reject) => {
    const req = httpMod.request(
      parsed,
      {
        method: "GET",
        ...(signal !== undefined ? { signal } : {}),
        lookup: (
          _hostname: string,
          _opts: unknown,
          cb: (err: Error | null, address: string, family: number) => void,
        ) => {
          cb(null, pinned.address, pinned.family);
        },
      },
      (res) => {
        const status = res.statusCode ?? 0;
        if (status >= 300 && status < 400) {
          res.resume();
          const loc = res.headers.location;
          resolve({
            kind: "redirect",
            location: typeof loc === "string" ? loc : "",
            status,
          });
          return;
        }
        if (status < 200 || status >= 300) {
          res.resume();
          reject(new Error(`HTTP ${status}`));
          return;
        }
        const cl = res.headers["content-length"];
        if (typeof cl === "string") {
          const declared = Number(cl);
          if (Number.isFinite(declared) && declared > maxBytes) {
            res.destroy();
            reject(new Error("asset_too_large"));
            return;
          }
        }
        const chunks: Buffer[] = [];
        let total = 0;
        res.on("data", (chunk: unknown) => {
          const buf = Buffer.isBuffer(chunk)
            ? chunk
            : Buffer.from(chunk as Uint8Array);
          total += buf.byteLength;
          if (total > maxBytes) {
            res.destroy();
            reject(new Error("asset_too_large"));
            return;
          }
          chunks.push(buf);
        });
        res.on("end", () => {
          resolve({
            kind: "ok",
            bytes: new Uint8Array(Buffer.concat(chunks, total)),
          });
        });
        res.on("error", reject);
      },
    );
    req.on("error", reject);
    req.end();
  });
}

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
    const pinned = await assertResolvedHostSafe(parsed.hostname);

    if (
      pinned !== null &&
      typeof process !== "undefined" &&
      Boolean(process.versions?.node) &&
      globalThis.fetch === initialGlobalFetch
    ) {
      const nodeRes = await nodePinnedFetchBytes(
        parsed,
        pinned,
        maxBytes,
        requestSignal,
      );
      if (nodeRes.kind === "redirect") {
        if (nodeRes.location === "") {
          throw new Error(`HTTP ${nodeRes.status}`);
        }
        const nextUrl = new URL(nodeRes.location, parsed.href);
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
      return nodeRes.bytes;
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
