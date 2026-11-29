// Signing in to the Studio. There is one author, so there is one password, set as STUDIO_PASSWORD.
// With no password set, nothing is locked: that is for working on your own machine.
import { createHash, createHmac, timingSafeEqual } from 'node:crypto';

const DAYS = 30;
const NAME = 'fl_session';

export function makeAuth(password: string | undefined, extra = '') {
  const required = !!password;
  // the key that signs sessions comes from the password, so changing the password signs everyone out
  const key = createHash('sha256').update('dotwork:' + (password || '') + ':' + extra).digest();
  const sign = (expires: number) => createHmac('sha256', key).update(String(expires)).digest('base64url');
  const same = (a: string, b: string) => { const x = Buffer.from(a), y = Buffer.from(b); return x.length === y.length && timingSafeEqual(x, y); };
  let misses: number[] = [];                                // times of recent wrong passwords

  return {
    required,
    /** Whether a request carries a session that is still good. Always true when no password is set. */
    signedIn(cookies: string | null | undefined): boolean {
      if (!required) return true;
      const found = (cookies || '').split(';').map((c) => c.trim()).find((c) => c.startsWith(NAME + '='));
      if (!found) return false;
      const [expires, mark] = found.slice(NAME.length + 1).split('.');
      return !!mark && Number(expires) > Date.now() && same(mark, sign(Number(expires)));
    },
    /** Checks a password. After five wrong ones in a minute, every try is refused until the minute passes. */
    check(given: string): 'ok' | 'wrong' | 'wait' {
      const now = Date.now();
      misses = misses.filter((t) => now - t < 60000);
      if (misses.length >= 5) return 'wait';
      const right = required && same(createHash('sha256').update(given).digest('hex'), createHash('sha256').update(password!).digest('hex'));
      if (!right) misses.push(now);
      return right ? 'ok' : 'wrong';
    },
    /** The cookie that starts a session, or ends one. */
    cookie(on: boolean, secure: boolean): string {
      const expires = Date.now() + DAYS * 86400000;
      const value = on ? `${expires}.${sign(expires)}` : '';
      return `${NAME}=${value}; Path=/; HttpOnly; SameSite=Lax; Max-Age=${on ? DAYS * 86400 : 0}${secure ? '; Secure' : ''}`;
    },
  };
}
