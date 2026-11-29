// The Studio's kit: the parts every screen is built from. Their look is in ui.css.
// To see them all together, open the Studio at #/kit.
import { useEffect, useRef, useState, type ButtonHTMLAttributes, type HTMLAttributes, type InputHTMLAttributes, type ReactNode, type Ref } from 'react';
import { Chevron, Clip, Close, FolderIcon, PlayPause, Plus, Send, Upload } from './icons.tsx';

const cx = (...names: (string | false | null | undefined)[]) => names.filter(Boolean).join(' ');
type Btn = ButtonHTMLAttributes<HTMLButtonElement> & { ref?: Ref<HTMLButtonElement> };

/** A button with words on it. `primary` is the one thing to do next; `quiet` states a fact more than it asks for a press; `ghost` sits on the page itself. */
export function Button({ kind, className, ...rest }: Btn & { kind?: 'primary' | 'quiet' | 'ghost' }) {
  return <button type="button" {...rest} className={cx('btn', kind, className)} />;
}

/** A button that is only an icon. It must say what it does: give it an aria-label. */
export function IconButton({ lit, round, narrow, className, ...rest }: Btn & { lit?: boolean; round?: boolean; narrow?: boolean }) {
  return <button type="button" {...rest} className={cx('icon', lit && 'lit', round && 'round', narrow && 'narrow', className)} />;
}

/** One action, with an arrow beside it that opens the rarer ones. Leave `more` out and it is a plain button. */
export function SplitButton({ kind, more, className, children, ...rest }: Btn & { kind?: 'primary' | 'quiet'; more?: Btn }) {
  return (
    <span className={cx('split', className)}>
      <Button kind={kind} {...rest}>{children}</Button>
      {more && <Button kind={kind} aria-haspopup="menu" {...more}><Chevron /></Button>}
    </span>
  );
}

export interface MenuItem { label: string; note?: string; icon?: ReactNode; run?: () => void }
/** A list of things to do. With `at` it sits at that point on the screen; without, its parent places it. */
export function Menu({ items, at, className, onPick, empty }: { items: MenuItem[]; at?: { x: number; y: number }; className?: string; onPick?: () => void; empty?: string }) {
  return (
    <div className={cx('menu', !at && 'here', className)} role="menu" style={at ? { left: at.x, top: at.y } : undefined} onClick={(e) => e.stopPropagation()}>
      {items.map((it) => (
        <button key={it.label + (it.note || '')} type="button" role="menuitem" disabled={!it.run} onClick={() => { onPick?.(); it.run?.(); }}>
          {it.icon}<span>{it.label}</span>{it.note && <small>{it.note}</small>}
        </button>
      ))}
      {!items.length && empty && <p>{empty}</p>}
    </div>
  );
}

export interface Confirm { title: string; body: string; action: string; run: () => void }
/** Asks before something is done. Escape, or a click outside, is a no. */
export function Dialog({ confirm, close }: { confirm: Confirm; close: () => void }): ReactNode {
  const ok = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    ok.current?.focus();
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [close]);
  return (
    <div className="veil" onClick={close}>
      <div className="dialog" role="alertdialog" aria-modal="true" aria-labelledby="dlg-t" aria-describedby="dlg-b" onClick={(e) => e.stopPropagation()}>
        <h2 id="dlg-t">{confirm.title}</h2>
        <p id="dlg-b">{confirm.body}</p>
        <div className="acts">
          <Button onClick={close}>Cancel</Button>
          <Button kind="primary" ref={ok} onClick={() => { close(); confirm.run(); }}>{confirm.action}</Button>
        </div>
      </div>
    </div>
  );
}

/** A one-line text box. */
export function Input({ className, ...rest }: InputHTMLAttributes<HTMLInputElement> & { ref?: Ref<HTMLInputElement> }) {
  return <input {...rest} className={cx('input', className)} />;
}

// ---------- words ----------

/** A small heading in capitals, for a section. */
export function Label({ children }: { children: ReactNode }) { return <span className="label">{children}</span>; }

/** A name that turns into a text box while it is being changed, where it stands. */
export function Name({ value, editing, onDone, className }: { value: string; editing: boolean; onDone: (next: string | null) => void; className?: string }) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => { if (editing && ref.current) { ref.current.focus(); ref.current.select(); } }, [editing]);
  if (!editing) return <span className={className}>{value}</span>;
  return (
    <input
      ref={ref} className={cx('rename', className)} defaultValue={value} aria-label="Name"
      onClick={(e) => e.preventDefault()}
      onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => { if (e.key === 'Enter') onDone(e.currentTarget.value); if (e.key === 'Escape') onDone(null); e.stopPropagation(); }}
      onBlur={(e) => onDone(e.currentTarget.value)}
    />
  );
}

// ---------- the sidebar's rows ----------

/**
 * One line in the sidebar. `level` indents it (0 at the top, 1 inside a folder, 2 inside a folder in a folder).
 * `actions` are its buttons, which show when the pointer is on it. `dim` is for what readers cannot see.
 */
export function Row({ ref, icon, children, actions, level = 0, on, dim, head, leaf, drop, dragging, onOpen, openLabel, current, className, ...rest }: Omit<HTMLAttributes<HTMLDivElement>, 'children'> & {
  ref?: Ref<HTMLDivElement>; icon?: ReactNode; children: ReactNode; actions?: ReactNode; level?: 0 | 1 | 2; on?: boolean; dim?: boolean;
  /** The heading row of the list. */ head?: boolean; /** A page listed under its folder. */ leaf?: boolean;
  drop?: boolean; dragging?: boolean; onOpen?: () => void; openLabel?: string; current?: boolean;
}) {
  return (
    <div ref={ref} {...rest} className={cx('row', level === 1 && 'in1', level === 2 && 'in2', head && 'head', leaf && 'leaf', on && 'on', dim && 'dim', drop && 'drop', dragging && 'dragging', className)}>
      <button type="button" className="open" onClick={onOpen} aria-label={openLabel} aria-current={current ? 'page' : undefined}>{icon}{children}</button>
      {actions}
    </div>
  );
}

// ---------- cards ----------

/** A page, as a cell in a folder. `dim` is a draft; `recorded` shows it has a recording; `waiting` that it has changes not yet published. */
export function Cell({ ref, name, art, recorded, waiting, dim, className, ...rest }: HTMLAttributes<HTMLDivElement> & { ref?: Ref<HTMLDivElement>; name: ReactNode; art?: string | null; recorded?: boolean; waiting?: boolean; dim?: boolean }) {
  return (
    <div ref={ref} {...rest} className={cx('cell', dim && 'draft', className)}>
      {art && <img className="art" src={art} alt="" />}
      {recorded && <span className="wave" aria-hidden="true"><i /><i /><i /><i /></span>}
      {name}
      {waiting && <span className="waiting"><i />Changes not published</span>}
    </div>
  );
}
/** The empty cell at the end of a folder: adds a page. */
export function NewCell(props: Btn) { return <button type="button" aria-label="New page" {...props} className="cell new"><Plus size={26} /></button>; }

/** A folder inside the folder on show, as a strip above its pages. */
export function FolderCard({ title, count, dim, ...rest }: Btn & { title: string; count: string; dim?: boolean }) {
  return <button type="button" {...rest} className={cx('folder-card', dim && 'dim')}><FolderIcon /><span>{title}</span><small>{count}</small></button>;
}

// ---------- feedback ----------

/** Says that something went wrong, in the place it went wrong. */
export function Note({ children }: { children: ReactNode }) { return <div className="note" role="alert">{children}</div>; }

/** How far a file has been read. `part` runs from 0 to 1. */
export function Progress({ name, count, part, error }: { name: string; count: string; part: number; error?: string | null }) {
  return (
    <div className="progress" role="status">
      <div className="line"><span className="file">{name}</span><span className="count">{count}</span></div>
      <div className="meter" role="progressbar" aria-label={'Importing ' + name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(part * 100)}><div style={{ width: Math.max(4, part * 100) + '%' }} /></div>
      {error && <div className="err">{error}</div>}
    </div>
  );
}

// ---------- the editor's strips ----------

/** The strip of actions along the top of the editor. Anything that went wrong is said at its left; the actions sit at its right. */
export function Toolbar({ problem, children }: { problem?: string | null; children: ReactNode }) {
  return <div className="toolbar">{problem && <span className="problem" role="alert">{problem}</span>}<div className="grow" />{children}</div>;
}

const clock = (s: number) => (isFinite(s) ? Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0') : '0:00');

export type AudioMode = 'rest' | 'count' | 'recording' | 'review' | 'blocked';
/**
 * The bar under the preview. It is always there. With no recording it plays the page through at a
 * reading pace and offers to record one or upload one; with a recording it plays that. Recording
 * happens here: a count-in, a live wave, then listen back and keep it or go again.
 */
export function AudioBar({ url, pacing, note, show, onPace, onTime, onFile, onRemove, onRecording }: {
  /** The page's recording, if it has one. */ url: string | null;
  /** With no recording: whether the page is being played through at a reading pace. */ pacing?: boolean;
  /** Something to say beside the time, such as "Timing the words". */ note?: string | null;
  /** For the kit page only: shows the bar in this state without a microphone. */ show?: AudioMode;
  onPace?: (on: boolean) => void;
  /** Where the recording has got to while it plays, in seconds, and how long it is; null when it is not playing. */
  onTime?: (at: number | null, length: number) => void;
  /** A recording was made or chosen: keep it with the page. */ onFile: (file: File) => void;
  onRemove: () => void;
  /** Recording has begun or ended. */ onRecording?: (on: boolean) => void;
}) {
  const audio = useRef<HTMLAudioElement>(null);
  const pick = useRef<HTMLInputElement>(null);
  const [playing, setPlaying] = useState(false);
  const [now, setNow] = useState(0);
  const [length, setLength] = useState(0);
  const [bars, setBars] = useState<number[]>([]);
  const [mode, setMode] = useState<AudioMode>(show ?? 'rest');
  const [count, setCount] = useState(3);
  const [levels, setLevels] = useState<number[]>(show === 'recording' ? Array.from({ length: 96 }, (_, k) => 0.2 + 0.8 * Math.abs(Math.sin(k * 1.7) * Math.cos(k * 0.31))) : []);
  const [took, setTook] = useState(show === 'recording' ? 42 : 0);
  const [take, setTake] = useState<{ file: File; url: string } | null>(null);
  const live = useRef<{ stream?: MediaStream; rec?: MediaRecorder; ctx?: AudioContext; raf?: number; timer?: ReturnType<typeof setInterval>; began?: number }>({});
  const src = mode === 'review' && take ? take.url : url;

  useEffect(() => {                                   // read the file once to draw its wave
    let gone = false;
    setBars([]); setNow(0); setPlaying(false); setLength(0);
    if (!src) return;
    (async () => {
      try {
        const data = await (await fetch(src)).arrayBuffer();
        const Ctx = window.AudioContext || (window as any).webkitAudioContext;
        const ctx = new Ctx();
        const buf = await ctx.decodeAudioData(data);
        void ctx.close();
        const ch = buf.getChannelData(0), N = 110, step = Math.max(1, Math.floor(ch.length / N)), out: number[] = [];
        for (let i = 0; i < N; i++) { let peak = 0; for (let j = i * step; j < Math.min(ch.length, (i + 1) * step); j += 16) peak = Math.max(peak, Math.abs(ch[j])); out.push(peak); }
        const top = Math.max(0.01, ...out);
        if (!gone) { setBars(out.map((v) => v / top)); setLength(buf.duration); }
      } catch { /* the bar still plays without its wave */ }
    })();
    return () => { gone = true; };
  }, [src]);
  // while the page's own recording plays, the preview reads along with it
  const tell = useRef(onTime); tell.current = onTime;
  useEffect(() => { tell.current?.(playing && length && mode === 'rest' ? now : null, length); }, [playing, now, length, mode]);
  const heard = useRef(onRecording); heard.current = onRecording;
  useEffect(() => { heard.current?.(mode === 'count' || mode === 'recording'); }, [mode]);
  const letGo = () => { const l = live.current; if (l.raf) cancelAnimationFrame(l.raf); if (l.timer) clearInterval(l.timer); l.stream?.getTracks().forEach((t) => t.stop()); void l.ctx?.close().catch(() => {}); live.current = {}; };
  useEffect(() => () => { tell.current?.(null, 0); letGo(); }, []);

  const toggle = () => { const a = audio.current; if (!a) return; if (a.paused) void a.play(); else a.pause(); };
  const part = length ? now / length : 0;

  async function record() {
    if (take) { URL.revokeObjectURL(take.url); setTake(null); }
    let stream: MediaStream;
    try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); } catch { setMode('blocked'); return; }
    live.current.stream = stream;
    onPace?.(false); setMode('count'); setCount(3);
    let left = 3;
    live.current.timer = setInterval(() => {
      left--; setCount(left);
      if (left > 0) return;
      clearInterval(live.current.timer);
      const type = ['audio/mp4', 'audio/webm;codecs=opus', 'audio/webm'].find((t) => MediaRecorder.isTypeSupported(t));
      const rec = new MediaRecorder(stream, type ? { mimeType: type } : undefined), chunks: Blob[] = [];
      rec.ondataavailable = (e) => { if (e.data.size) chunks.push(e.data); };
      rec.onstop = () => {
        const kind = rec.mimeType || type || 'audio/webm', file = new File(chunks, 'recording.' + (kind.includes('mp4') ? 'm4a' : 'webm'), { type: kind });
        letGo(); setTake({ file, url: URL.createObjectURL(file) }); setMode('review');
      };
      // a live wave: how loud the voice is, a few times a second
      const Ctx = window.AudioContext || (window as any).webkitAudioContext, ctx = new Ctx(), ear = ctx.createAnalyser(), data = new Uint8Array(1024);
      ctx.createMediaStreamSource(stream).connect(ear); ear.fftSize = 1024;
      let last = 0;
      const look = (t: number) => {
        if (t - last > 90) { last = t; ear.getByteTimeDomainData(data); let peak = 0; for (const v of data) peak = Math.max(peak, Math.abs(v - 128) / 128); setLevels((l) => [...l.slice(-95), Math.min(1, peak * 2.2)]); setTook((Date.now() - live.current.began!) / 1000); }
        live.current.raf = requestAnimationFrame(look);
      };
      Object.assign(live.current, { rec, ctx, began: Date.now() });
      setLevels([]); setTook(0); setMode('recording'); rec.start(); live.current.raf = requestAnimationFrame(look);
    }, 800);
  }
  const stop = () => { if (mode === 'count') { letGo(); setMode('rest'); } else live.current.rec?.stop(); };
  const keep = () => { if (!take) return; onFile(take.file); URL.revokeObjectURL(take.url); setTake(null); setMode('rest'); };
  const chosen = (file?: File) => { if (file) { onFile(file); setMode('rest'); } };

  const upload = <IconButton aria-label={url ? 'Upload a different recording' : 'Upload a recording'} onClick={() => pick.current?.click()}><Upload /></IconButton>;
  const recordButton = <button type="button" className="rec" aria-label={url ? 'Record again' : 'Record this page'} onClick={() => void record()}><i /></button>;
  const wave = (
    <div className="wave" role="slider" tabIndex={0} aria-label="Place in the recording" aria-valuemin={0} aria-valuemax={Math.round(length)} aria-valuenow={Math.round(now)} aria-valuetext={clock(now) + ' of ' + clock(length)}
      onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); if (audio.current && length) audio.current.currentTime = ((e.clientX - r.left) / r.width) * length; }}
      onKeyDown={(e) => { if (!audio.current) return; if (e.key === 'ArrowRight') audio.current.currentTime += 5; if (e.key === 'ArrowLeft') audio.current.currentTime -= 5; }}>
      {(bars.length ? bars : Array.from({ length: 110 }, () => 0.08)).map((v, i, all) => <i key={i} className={i / all.length < part ? 'done' : ''} style={{ height: Math.max(8, v * 100) + '%' }} />)}
    </div>
  );
  const player = src && <audio ref={audio} src={src} preload="metadata" onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => setPlaying(false)} onTimeUpdate={(e) => setNow(e.currentTarget.currentTime)} onLoadedMetadata={(e) => { if (isFinite(e.currentTarget.duration)) setLength(e.currentTarget.duration); }} />;
  const play = <IconButton round aria-label={playing ? 'Pause' : 'Play'} onClick={toggle}><PlayPause playing={playing} /></IconButton>;

  return (
    <div className="audio" role="group" aria-label="Recording" onDragOver={(e) => { if (Array.from(e.dataTransfer.types).includes('Files')) e.preventDefault(); }}>
      <input ref={pick} type="file" accept="audio/*,.mp3,.m4a,.wav,.aac,.ogg,.webm" hidden onChange={(e) => { chosen(e.target.files?.[0]); e.target.value = ''; }} />
      {mode === 'count' && <>
        <button type="button" className="rec on" aria-label="Cancel" onClick={stop}><i /></button>
        <span className="count" aria-live="assertive">{count}</span><span className="hint">Starting. Read the title first.</span>
      </>}
      {mode === 'recording' && <>
        <button type="button" className="rec on" aria-label="Stop recording" onClick={stop}><i /></button>
        <span className="dot" /><span className="time">{clock(took)}</span>
        <div className="wave live" aria-hidden="true">{levels.map((v, i) => <i key={i} style={{ height: Math.max(8, v * 100) + '%' }} />)}</div>
      </>}
      {mode === 'review' && <>
        {player}{play}{wave}<span className="time">{clock(now)} / {clock(length)}</span>
        <Button onClick={() => void record()}>Record again</Button><Button kind="primary" onClick={keep}>Keep</Button>
      </>}
      {mode === 'blocked' && <>
        <IconButton round aria-label="Play the page" onClick={() => onPace?.(!pacing)}><PlayPause playing={!!pacing} /></IconButton>
        <span className="hint strong">The microphone is blocked for this site. Allow it in the address bar, or upload a recording.</span>{recordButton}{upload}
      </>}
      {mode === 'rest' && !url && <>
        <IconButton round aria-label={pacing ? 'Pause' : 'Play the page through, without a recording'} onClick={() => onPace?.(!pacing)}><PlayPause playing={!!pacing} /></IconButton>
        <span className="hint">No recording yet. Record one, upload one, or drop one here.</span>{recordButton}{upload}
      </>}
      {mode === 'rest' && url && <>
        {player}{play}{wave}
        {note && <span className="hint">{note}</span>}
        <span className="time">{clock(now)} / {clock(length)}</span>
        {recordButton}{upload}
        <IconButton aria-label="Remove the recording" onClick={onRemove}><Close /></IconButton>
      </>}
    </div>
  );
}

/** History: every point a page has been through, oldest on the left, now on the right. Published points are ringed; the one readers see is filled. */
export interface HistoryPoint { id: string; at: string; published?: boolean; live?: boolean }
export function HistoryBar({ points, at, onStart, onMove }: { points: HistoryPoint[]; at: number; onStart: () => void; onMove: (index: number) => void }) {
  const [held, setHeld] = useState(false);
  const last = Math.max(1, points.length - 1);
  // a tick where a new stretch of work begins: the first point after a pause of two minutes or more
  const ticks = points.map((p, i) => (i > 0 && Date.parse(p.at) - Date.parse(points[i - 1].at) > 120000 ? i : -1)).filter((i) => i > 0);
  const when = points[at] ? new Date(points[at].at).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }) : '';
  return (
    <div className="history">
      <div className="track">
        {ticks.map((i) => <i key={i} style={{ left: (i / last) * 100 + '%' }} />)}
        {points.map((p, i) => (p.published ? <b key={p.id} className={p.live ? 'live' : ''} style={{ left: (i / last) * 100 + '%' }} title={p.live ? 'Readers see this version' : 'Published earlier'} /> : null))}
        <span className="fill" style={{ width: (at / last) * 100 + '%' }} />
        {held && points.length > 1 && <span className="when" style={{ left: (at / last) * 100 + '%' }}>{points[at]?.live ? 'Readers see this' : at === points.length - 1 ? 'Now' : when}</span>}
        <input type="range" aria-label="History" min={0} max={last} step={1} value={at} disabled={points.length < 2}
          aria-valuetext={at === points.length - 1 ? 'Now' : when}
          onPointerDown={() => { setHeld(true); onStart(); }} onPointerUp={() => setHeld(false)} onBlur={() => setHeld(false)}
          onKeyDown={() => { setHeld(true); onStart(); }}
          onChange={(e) => onMove(Number(e.target.value))} />
      </div>
    </div>
  );
}


// ---------- conversation ----------

export interface SourceLink { title: string; url: string }
/** One thing said. `me` is the author, on the right; `ai` is the companion, on the left, with any sources it leant on. */
export function Bubble({ who, children, sources, images, waiting, alert }: { who: 'me' | 'ai'; children: ReactNode; sources?: SourceLink[]; /** Images sent with it. */ images?: string[]; waiting?: boolean; alert?: boolean }) {
  return (
    <div className={cx('bubble', who, waiting && 'wait')} role={alert ? 'alert' : undefined}>
      {waiting
        // working: a few particles gathering and loosening beside the word, which has light passing through it
        ? <p className="working"><span className="motes" aria-hidden="true"><i /><i /><i /><i /><i /></span><span>{children}</span></p>
        : <p>{children}</p>}
      {images && images.length > 0 && <Thumbs images={images} />}
      {sources && sources.length > 0 && <div className="sources">{sources.map((src) => <a key={src.url} href={src.url} target="_blank" rel="noreferrer"><span>{src.title}</span><small>{new URL(src.url).hostname.replace(/^www\./, '')} (opens in a new tab)</small></a>)}</div>}
    </div>
  );
}

/** The passage being talked about, with a way to let go of it. */
export function Quote({ children, label, onClear }: { children: ReactNode; label?: string; onClear: () => void }) {
  return <div className="quote"><p>{children}</p><IconButton aria-label={label ?? 'Stop talking about this passage'} onClick={onClear}><Close /></IconButton></div>;
}

/** How a picture moves, in plain words: how it arrives, what it does while it stays, how it leaves. */
export function Moves({ arrives, stays, leaves }: { arrives?: string; stays?: string; leaves?: string }) {
  return (
    <dl className="moves">
      {([['Arrives', arrives], ['Stays', stays], ['Leaves', leaves]] as const).map(([name, text]) => <div key={name}><dt>{name}</dt><dd>{text || 'As usual'}</dd></div>)}
    </dl>
  );
}

/** The top of a conversation that is about one thing: a way back, and what it is about. */
export function ThreadHead({ children, thumb, backLabel, onBack }: { children: ReactNode; thumb?: ReactNode; backLabel: string; onBack: () => void }) {
  return <div className="threadhead"><IconButton aria-label={backLabel} onClick={onBack}><Chevron to="left" /></IconButton>{thumb}<p>{children}</p></div>;
}

/** A row of small images. `onRemove` puts a cross on each. */
export function Thumbs({ images, onRemove }: { images: string[]; onRemove?: (index: number) => void }) {
  return (
    <div className="thumbs">
      {images.map((url, i) => <span key={url + i} className="thumb"><img src={url} alt="" />{onRemove && <button type="button" aria-label="Take this image off the message" onClick={() => onRemove(i)}><Close size={12} /></button>}</span>)}
    </div>
  );
}

/** The box to type a message in. Enter sends; Shift and Enter makes a new line. With `attach`, images can be added: by the clip, by pasting, or by dropping. */
export function Composer({ value, onChange, onSend, disabled, busy, label, placeholder, attach }: { value: string; onChange: (next: string) => void; onSend: () => void; disabled?: boolean; busy?: boolean; label: string; placeholder?: string; attach?: { images: string[]; onFile: (file: File) => void; onRemove: (index: number) => void } }) {
  const image = (files: FileList | null | undefined) => Array.from(files ?? []).find((f) => f.type.startsWith('image/'));
  return (
    <form className={cx('composer', attach && attach.images.length > 0 && 'with')} onSubmit={(e) => { e.preventDefault(); onSend(); }}
      onDragOver={attach ? (e) => { if (Array.from(e.dataTransfer.types).includes('Files')) e.preventDefault(); } : undefined}
      onDrop={attach ? (e) => { const f = image(e.dataTransfer.files); if (f) { e.preventDefault(); e.stopPropagation(); attach.onFile(f); } } : undefined}>
      {attach && attach.images.length > 0 && <Thumbs images={attach.images} onRemove={attach.onRemove} />}
      <textarea rows={2} aria-label={label} placeholder={placeholder ?? label} value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}
        onPaste={attach ? (e) => { const f = image(e.clipboardData.files); if (f) { e.preventDefault(); attach.onFile(f); } } : undefined}
        onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); onSend(); } }} />
      {attach && <label className={cx('icon', 'clip', disabled && 'off')} aria-label="Attach an image or a sketch"><Clip /><input type="file" accept="image/*" disabled={disabled} onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) attach.onFile(f); }} /></label>}
      <IconButton round type="submit" aria-label="Send" disabled={disabled || busy || !value.trim()}><Send /></IconButton>
    </form>
  );
}
