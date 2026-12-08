/** Pure parser and validator for OS-dispatched `dotwork://session/<id>[?query][#fragment]` URIs. */

export interface ParsedDotworkDeepLink {
  url: string;
  sessionId: string;
  hasTargetParams: boolean;
}

const VALID_SESSION_ID_RE = /^[A-Za-z0-9._-]{1,64}$/;

export function parseDotworkDeepLink(raw: string): ParsedDotworkDeepLink | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 2048) return null;
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return null;
  const match = /^dotwork:\/\/session\/([^/?#]+)(\?[^#]*)?(#.*)?$/i.exec(trimmed);
  if (!match) return null;
  let sessionId: string;
  try {
    sessionId = decodeURIComponent(match[1] ?? '');
  } catch {
    return null;
  }
  if (!VALID_SESSION_ID_RE.test(sessionId) || sessionId.includes('..')) {
    return null;
  }
  const query = match[2] ?? '';
  const hash = match[3] ?? '';
  const hasTargetParams = query.length > 1 || hash.length > 1;
  return {
    url: `dotwork://session/${encodeURIComponent(sessionId)}${query}${hash}`,
    sessionId,
    hasTargetParams,
  };
}
