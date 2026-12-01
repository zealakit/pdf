export function isBlockedPrivateHost(hostname: string): boolean {
  const lower = hostname.toLowerCase().replace(/^\[|\]$/g, "");
  if (
    lower === "localhost" ||
    lower.endsWith(".localhost") ||
    lower === "::" ||
    lower === "::1" ||
    lower === "0.0.0.0"
  ) {
    return true;
  }
  if (lower.includes(":")) {
    if (/^(?:f[cd][0-9a-f]{2}:|fe[89ab][0-9a-f]:)/.test(lower)) {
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
  if (a === 192 && b === 168) {
    return true;
  }
  return false;
}
