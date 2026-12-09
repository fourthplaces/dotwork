// Single-source URL & origin trust helpers shared across designers and host surfaces.

/** True if a hostname is strictly local loopback (`localhost`, `*.localhost`, `127.0.0.1`, `::1`). */
export function isLoopbackHost(hostname: string): boolean {
  const h = hostname.trim().toLowerCase().replace(/^\[|\]$/g, '');
  return h === 'localhost' || h.endsWith('.localhost') || h === '127.0.0.1' || h === '::1';
}

/**
 * Validate a `?server=` override or `?parentOrigin=` URL against same-origin or loopback.
 * Prevents untrusted query params from redirecting API/WS traffic or dynamic ESM imports
 * (`/engines-esm/*`) to an attacker-controlled remote origin.
 */
export function resolveTrustedHttpBase(
  candidate: string | null | undefined,
  currentOrigin?: string | null,
): string | null {
  const trimmed = candidate?.trim();
  if (!trimmed) return null;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null;
  if (parsed.username || parsed.password) return null;
  let sameOrigin = false;
  if (currentOrigin) {
    try {
      const cur = new URL(currentOrigin);
      sameOrigin =
        (cur.protocol === 'http:' || cur.protocol === 'https:') && cur.origin === parsed.origin;
    } catch {
      sameOrigin = false;
    }
  }
  if (!sameOrigin && !isLoopbackHost(parsed.hostname)) return null;
  return `${parsed.origin}${parsed.pathname}`.replace(/\/+$/, '');
}

/**
 * Validate a candidate URL and return its clean `origin` if same-origin, loopback HTTP(S),
 * or the Tauri v2 desktop origin (`tauri://localhost`).
 */
export function resolveTrustedOrigin(
  candidate: string | null | undefined,
  currentOrigin?: string | null,
): string | null {
  const trimmed = candidate?.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (
      parsed.protocol === 'tauri:' &&
      parsed.hostname.toLowerCase() === 'localhost' &&
      !parsed.port &&
      !parsed.username &&
      !parsed.password
    ) {
      return 'tauri://localhost';
    }
  } catch {
    return null;
  }
  const base = resolveTrustedHttpBase(trimmed, currentOrigin);
  if (!base) return null;
  try {
    return new URL(base).origin;
  } catch {
    return null;
  }
}

/** Validate a relative engine ESM entry path (no scheme, protocol-relative URL, empty or `..` segments). */
export function isSafeRelativeEnginePath(relPath: string | null | undefined): boolean {
  const trimmed = relPath?.trim();
  if (!trimmed) return false;
  if (/^(?:[a-z][a-z0-9+.-]*:)?\/\//i.test(trimmed)) return false;
  if (trimmed.startsWith('/') || trimmed.includes('\\')) return false;
  const segments = trimmed.split('/');
  return segments.every((seg) => seg.length > 0 && seg !== '.' && seg !== '..');
}
