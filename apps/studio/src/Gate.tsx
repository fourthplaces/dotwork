// The Studio's door. When the server has a password set, nothing is shown until the author has signed in.
import { useEffect, useState, type ReactNode } from 'react';
import { Logo } from './icons.tsx';
import { Button, Input } from './ui.tsx';

/** What the rest of the Studio needs to know about the lock. */
export const session = { required: false, signOut: async () => {} };

export function Gate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<'asking' | 'out' | 'in' | 'down'>('asking');
  const [password, setPassword] = useState('');
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    fetch('/auth/me').then((r) => r.json()).then((me: { required: boolean; signedIn: boolean }) => {
      session.required = me.required;
      session.signOut = async () => { await fetch('/auth/signout', { method: 'POST' }); setPassword(''); setState('out'); };
      setState(me.signedIn ? 'in' : 'out');
    }, () => setState('down'));
  }, []);
  async function signIn() {
    if (!password || busy) return;
    setBusy(true); setProblem(null);
    try {
      const res = await fetch('/auth/signin', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ password }) });
      const out = (await res.json()) as { signedIn: boolean; message?: string };
      if (out.signedIn) setState('in'); else setProblem(out.message || 'That password is not right.');
    } catch { setProblem('The Studio cannot reach its server.'); }
    setBusy(false);
  }
  if (state === 'in') return <>{children}</>;
  if (state === 'asking') return <div className="blank" />;
  if (state === 'down') return <div className="blank">The Studio cannot reach its server.</div>;
  return (
    <form className="gate" onSubmit={(e) => { e.preventDefault(); void signIn(); }}>
      <Logo size={64} />
      <Input type="password" autoFocus autoComplete="current-password" aria-label="Password" placeholder="Password" value={password} onChange={(e) => setPassword(e.target.value)} />
      <Button type="submit" kind="primary" disabled={!password || busy}>Sign in</Button>
      {problem && <p role="alert">{problem}</p>}
    </form>
  );
}
