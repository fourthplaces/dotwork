// The page editor: the folder's pages, the text, and the Reader's view of it.
import { useCallback, useEffect, useRef, useState, type DragEvent } from 'react';
import { framesOf, lastProblems } from './capture.ts';
import { api, sketchOf, type Folder, type FullPage, type Past, type Point, type Source, LOOSE } from './api.ts';
import { isRead, plain, rabbitOf } from '@dotwork/content';
import { onAfter, readingOf } from '@dotwork/score';
import { Rabbit } from './icons.tsx';
import { Chevron, Close, LinkIcon, PlayPause, Send, Sparkle, Trash } from './icons.tsx';
import { AudioBar, Bubble, Composer, HistoryBar, IconButton, Input, Menu, Moves, Quote, SplitButton, ThreadHead, Toolbar } from './ui.tsx';
import { Writer, type WriterHandle } from './Writer.tsx';
import { Stage } from './Stage.tsx';

const isAudio = (f: File) => f.type.startsWith('audio/') || /\.(mp3|m4a|wav|aac|ogg)$/i.test(f.name);
const split = (text: string) => text.split('\n').map((l) => l.trim()).filter(Boolean);

/** The recording: play, its sound wave, the time, and a way to remove it. */
/** Chooses where a link or a rabbit leads: the library, a folder, a page, or a web address. */
function LinkPicker({ folders, onPick, onClose }: { folders: Folder[]; onPick: (to: string) => void; onClose: () => void }) {
  const [q, setQ] = useState('');
  const top = (f: Folder): Folder => (f.parentId ? folders.find((x) => x.id === f.parentId) || f : f);
  const places = [
    { to: '/collections', title: 'Library', note: 'All collections' },
    ...folders.filter((f) => f.id !== LOOSE && !f.parentId).map((f) => ({ to: '/' + f.id, title: f.title, note: 'Collection' })),
    ...folders.flatMap((f) => f.pages.map((p) => ({ to: f.id === LOOSE ? '/' + p.id : '/' + top(f).id + '/' + p.id, title: p.title, note: f.id === LOOSE ? 'Page' : top(f).title }))),
  ];
  const typed = q.trim(), web = /^https?:\/\//i.test(typed) ? typed : /^[^\s/]+\.[a-z]{2,}(\/\S*)?$/i.test(typed) ? 'https://' + typed : null;
  const found = [...places.filter((p) => p.title.toLowerCase().includes(typed.toLowerCase())).slice(0, 7), ...(web ? [{ to: web, title: web, note: 'Web address' }] : [])];
  return (
    <div className="menu here picker" role="dialog" aria-label="Where it leads" onKeyDown={(e) => { if (e.key === 'Escape') onClose(); }}>
      <Input autoFocus aria-label="Find a collection or page, or type a web address" placeholder="A collection, a page, or a web address" value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && found[0]) onPick(found[0].to); }} />
      {found.map((p) => <button key={p.to} type="button" onClick={() => onPick(p.to)}><span>{p.title}</span><small>{p.note}</small></button>)}
      {!found.length && <p>Nothing by that name.</p>}
    </div>
  );
}

interface Said { who: 'author' | 'ai'; text: string; sources?: Source[]; images?: string[]; }
/** The marker the companion is turned to: what to call it, and its images. */
interface About { id: string; words: string; block?: boolean; thumb?: string | null }

/** The preview: the picture as the Reader draws it at one line, under the text. Arrows step through the page; it can be folded away. */
/** How long each line is held, as the Reader paces a page that has no word timings. */
const paceOf = (lines: string[]) => lines.map((l, i) => (i === 0 ? 3.2 : !isRead(l) ? 0 : Math.max(2.2, plain(l).split(' ').length * 0.37 + 1.1)));
/** The line a recording has reached, its lines spread across it by their length. */
/** The line a recording has reached. When its words have been timed, that is exact; otherwise lines are spread across it by their length. */
function spokenLine(page: { timings?: ({ start: number } | null)[] | null }, lines: string[], at: number, length: number): number {
  const times = page.timings;
  if (!times || times.length !== lines.length) return lineAt(lines, length ? at / length : 0);
  let line = 0;
  times.forEach((t, i) => { if (t && t.start <= at + 0.05) line = i; });
  return line;
}
function lineAt(lines: string[], part: number) {
  const pace = paceOf(lines), total = pace.reduce((a, b) => a + b, 0);
  let t = part * total, i = 0;
  while (i < pace.length - 1 && t >= pace[i]) { t -= pace[i]; i++; }
  return i;
}

function PicturePanel({ page, lines, at, folded, playing, onStep, onDone, onFold }: { page: Pick<FullPage, 'lines' | 'markers'>; lines: string[]; at: number; folded: boolean; /** The page is being played through at a reading pace, from the bar below. */ playing: boolean; onStep: (next: number) => void; onDone: () => void; onFold: (folded: boolean) => void }) {
  const here = Math.max(0, Math.min(lines.length - 1, at));
  // playing: each line is held for its reading time, then the next one comes
  useEffect(() => {
    if (!playing) return;
    if (here >= lines.length - 1) { const end = setTimeout(onDone, paceOf(lines)[here] * 1000); return () => clearTimeout(end); }
    const next = setTimeout(() => onStep(here + 1), paceOf(lines)[here] * 1000);
    return () => clearTimeout(next);
  }, [playing, here, lines.join('\n')]);
  // the cue saved for this line; while a line is being typed, the nearest saved one
  const saved = page.lines[Math.min(here, page.lines.length - 1)]?.cue ?? { field: 1, stage: 0 };
  // which animation is on at this line comes from the marks in the text: the last to arrive on or before it
  const drawn = new Set(page.markers.filter((m) => ((m.scene as { layers?: unknown[] } | null)?.layers || []).length).map((m) => m.id));
  const reading = readingOf(lines, (id) => drawn.has(id)), after = onAfter(reading.arrivals);
  let row = -1; reading.rows.forEach((line, k) => { if (line <= here) row = k; });
  // a picture's own line shows that picture, even where another arrives later on the line above it
  const own = page.markers.find((m) => m.kind === 'block' && m.line === here && drawn.has(m.id));
  const cue = { ...saved, picture: own ? own.id : row >= 0 ? after[row] : null };
  return (
    <section className={'panel' + (folded ? ' folded' : '')} aria-label="Preview">
      {!folded && <Stage center cue={cue} scenes={page.markers.map((m) => ({ id: m.id, scene: m.scene }))} />}
      <IconButton className="away" aria-expanded={!folded} aria-label={folded ? 'Show the preview' : 'Put the preview away'} onClick={() => onFold(!folded)}><Chevron size={20} to={folded ? 'up' : 'down'} /></IconButton>
      {!folded && (
        <div className="stepper">
          <IconButton aria-label="Previous line" disabled={here === 0} onClick={() => onStep(here - 1)}><Chevron size={20} to="left" /></IconButton>
          <p key={here} aria-live={playing ? 'off' : 'polite'}>{here > 0 && rabbitOf(lines[here]) ? <Rabbit size={30} /> : isRead(lines[here]) ? plain(lines[here]) : ''}</p>
          <IconButton aria-label="Next line" disabled={here >= lines.length - 1} onClick={() => onStep(here + 1)}><Chevron size={20} to="right" /></IconButton>
        </div>
      )}
    </section>
  );
}

/** The companion. It has two levels: the page's conversation, and one for each marker, about that marker's picture alone. Both are kept. */
function Chat({ ready, turns, busy, watching, told, problem, quote, about, attached, onAttach, onDetach, onClearQuote, onClearAbout, onSend }: {
  ready: boolean | null; turns: Said[]; busy: boolean; /** It has changed a picture and is watching it move. */ watching?: boolean; /** How the open marker's picture moves, in plain words. */ told?: { arrives?: string; stays?: string; leaves?: string } | null; problem: string | null; quote: string;
  /** The marker being talked about, if one is. */ about: About | null;
  /** The images going with the next message. */ attached: string[];
  onAttach: (file: File) => void; onDetach: (index: number) => void;
  onClearQuote: () => void; onClearAbout: () => void; onSend: (text: string) => void;
}) {
  const [draft, setDraft] = useState('');
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => { end.current?.scrollIntoView({ block: 'end' }); }, [turns.length, busy]);
  const send = () => { const text = draft.trim(); if (!text || busy || !ready) return; setDraft(''); onSend(text); };
  const hint = about ? 'Describe how this should look or move' : 'Ask about the text or the picture';
  return (
    <aside className="chat" aria-label={about ? 'Companion, for this marker' : 'Companion'}
      onDragOver={about ? (e) => { if (Array.from(e.dataTransfer.types).includes('Files')) { e.preventDefault(); e.stopPropagation(); } } : undefined}
      onDrop={about ? (e) => { const f = Array.from(e.dataTransfer.files).find((x) => x.type.startsWith('image/')); if (f) { e.preventDefault(); e.stopPropagation(); onAttach(f); } } : undefined}>
      {about && <ThreadHead backLabel="Back to the page's conversation" onBack={onClearAbout} thumb={about.thumb ? <img src={about.thumb} alt="" /> : undefined}>{about.block ? about.words : <>“{about.words}”</>}</ThreadHead>}
      {quote && <Quote onClear={onClearQuote}>{quote}</Quote>}
      <div className="turns">
        {ready === false && <Bubble who="ai">No AI is connected yet. To talk about this page, set ANTHROPIC_API_KEY on the server and start it again.</Bubble>}
        {turns.map((t, i) => <Bubble key={i} who={t.who === 'author' ? 'me' : 'ai'} sources={t.sources} images={t.images}>{t.text}</Bubble>)}
        {told && !busy && <Moves {...told} />}
        {busy && <Bubble who="ai" waiting>{watching ? 'Watching it move' : 'Thinking'}</Bubble>}
        {problem && <Bubble who="ai" alert>{problem}</Bubble>}
        <div ref={end} />
      </div>
      <Composer value={draft} onChange={setDraft} onSend={send} disabled={ready === false} busy={busy || !ready} label={hint} placeholder={ready === false ? 'No AI connected' : hint}
        attach={about ? { images: attached, onFile: onAttach, onRemove: onDetach } : undefined} />
    </aside>
  );
}

export function Editor({ pageId, folders, onBack, onOpen, onChanged, ask }: {
  pageId: string; folders: Folder[]; onBack: () => void; onOpen: (id: string) => void; onChanged: () => void;
  ask: (c: { title: string; body: string; action: string; run: () => void }) => void;
}) {
  const [page, setPage] = useState<FullPage | null>(null);
  const [title, setTitle] = useState('');
  const [text, setText] = useState('');
  const [at, setAt] = useState(0);                  // the reading line the cursor is on; 0 is the title
  const [problem, setProblem] = useState<string | null>(null);
  const [over, setOver] = useState(false);
  const writer = useRef<WriterHandle>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pending = useRef<{ id: string; lines: string[] } | null>(null);
  const [back, setBack] = useState<Past | null>(null);            // the past version on screen while the scrubber is pulled back
  const restoring = useRef<Promise<unknown> | null>(null);
  const [chatting, setChatting] = useState(true);                 // the companion, on the right
  const [turns, setTurns] = useState<Said[]>([]);                  // the conversation on screen: the page's, or the open marker's
  const [thinking, setThinking] = useState(false);
  const [watching, setWatching] = useState(false);                // the companion is looking at a picture it just changed
  const [chatProblem, setChatProblem] = useState<string | null>(null);
  const [quote, setQuote] = useState('');                          // the passage the author highlighted
  const [about, setAbout] = useState<About | null>(null);         // the marker being talked about
  const [attached, setAttached] = useState<{ id: string; url: string }[]>([]);   // images going with the next message
  const [ai, setAi] = useState<boolean | null>(null);
  const [panel, setPanel] = useState<number | null>(null);         // a line the preview was stepped to; otherwise it follows the cursor
  const [pubMenu, setPubMenu] = useState(false);
  useEffect(() => { const close = () => setPubMenu(false); window.addEventListener('click', close); return () => window.removeEventListener('click', close); }, []);
  const [pacing, setPacing] = useState(false);                    // the page is being played through without a recording
  const [recording, setRecording] = useState(false);              // the author is recording: everything else steps back
  useEffect(() => { setPacing(false); }, [pageId]);
  const [spoken, setSpoken] = useState<number | null>(null);      // the line the recording is on while it plays
  const [folded, setFolded] = useState(() => { try { return localStorage.getItem('fl-preview') === 'away'; } catch { return false; } });
  const fold = (v: boolean) => { setFolded(v); try { localStorage.setItem('fl-preview', v ? 'away' : 'shown'); } catch { /* private mode */ } };
  useEffect(() => { api.aiReady().then((r) => setAi(r.aiReady), () => setAi(false)); }, []);
  const [aim, setAim] = useState<number | null>(null);            // where the scrubber's handle is while a past version is being fetched
  const asked = useRef(0);
  // kept in a ref so that the Library refreshing itself never restarts this screen mid-sentence
  const changed = useRef(onChanged);
  changed.current = onChanged;

  const flush = useCallback(async () => {
    if (timer.current) { clearTimeout(timer.current); timer.current = null; }
    const job = pending.current; pending.current = null;
    if (restoring.current) { try { await restoring.current; } catch { /* reported where it was started */ } restoring.current = null; }
    if (!job) return;
    try {
      const { savePageText } = await api.savePageText(job.id, job.lines);
      setPage((p) => (p && p.id === savePageText.id ? savePageText : p));   // picks up the cues; the text on screen is left alone
      setProblem(null); changed.current();
    } catch (err) { setProblem((err as Error).message); }
  }, []);

  useEffect(() => () => { void flush(); }, [flush]);   // leaving the editor saves what was being typed

  useEffect(() => {                                   // open a page; save the one being left first
    let gone = false;
    (async () => {
      try {
        const { page } = await api.page(pageId);
        if (gone) return;
        if (!page) { setProblem('That page is no longer here.'); return; }
        // everything changes together, so going from page to page does not flash
        setBack(null); setAim(null); setTurns([]); setAbout(null); setQuote(''); setPanel(null); setChatProblem(null);
        setPage(page); setTitle(page.lines[0]?.text ?? page.title); setText(page.lines.slice(1).map((l) => l.text).join('\n')); setAt(0); setProblem(null);
      } catch (err) { if (!gone) setProblem((err as Error).message); }
    })();
    return () => { gone = true; void flush(); };
  }, [pageId, flush]);

  // while the words of a recording are being timed, keep looking for the result
  const working = page?.timing === 'working';
  useEffect(() => {
    if (!working) return;
    const t = setInterval(() => { api.page(pageId).then((r) => { if (r.page) setPage((p) => (p && p.id === r.page!.id ? { ...p, timing: r.page!.timing, timingProblem: r.page!.timingProblem, timings: r.page!.timings, history: r.page!.history, changed: r.page!.changed } : p)); }, () => {}); }, 1500);
    return () => clearInterval(t);
  }, [working, pageId]);

  // the kept conversation for what is open: the page, or one of its markers
  const thread = about?.id ?? null;
  useEffect(() => {
    let gone = false;
    setTurns([]); setChatProblem(null); setAttached([]);
    api.thread(pageId, thread).then((r) => { if (!gone) setTurns((now) => (now.length ? now : r.thread.map((m) => ({ who: m.who === 'author' ? 'author' : 'ai', text: m.text, sources: m.sources, images: m.images })))); }, () => {});
    return () => { gone = true; };
  }, [pageId, thread]);

  if (!page) return <div className="blank">{problem || ''}</div>;

  const lines = [title.trim() || 'Untitled', ...split(text)];
  const folder = folders.find((f) => f.id === (page.folderId ?? LOOSE)) || null;
  const write = (nextTitle: string, nextText: string) => {
    pending.current = { id: page.id, lines: [nextTitle.trim() || 'Untitled', ...split(nextText)] };
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => void flush(), 700);
  };
  // Typing while the scrubber is pulled back makes that past version the present one.
  // Later versions are not lost: they stay in history.
  const edited = (nextTitle: string, nextText: string) => {
    if (!back) { setTitle(nextTitle); setText(nextText); write(nextTitle, nextText); return; }
    const point = back;
    const go = () => {
      setBack(null); setTitle(nextTitle); setText(nextText);
      restoring.current = api.restorePoint(page.id, point.id).then((r) => setPage(r.restorePoint)).catch((err) => setProblem((err as Error).message));
      write(nextTitle, nextText);
    };
    go();
  };
  const show = (p: { lines: { text: string }[] }) => { setTitle(p.lines[0]?.text ?? ''); setText(p.lines.slice(1).map((l) => l.text).join('\n')); };
  const scrubTo = async (index: number) => {
    const point = page.history[index];
    if (!point) return;
    const mine = ++asked.current;                          // the handle moves at once; only the latest request lands
    setAim(index);
    if (index === page.history.length - 1) { setBack(null); show(page); setAim(null); return; }
    try {
      const { past } = await api.past(page.id, point.id);
      if (mine !== asked.current) return;
      if (past) { setBack(past); show(past); }
    } catch (err) { setProblem((err as Error).message); }
    if (mine === asked.current) setAim(null);
  };
  const seen = back || page;                              // the version on screen: a past one, or the present
  const here = aim ?? (back ? Math.max(0, page.history.findIndex((h) => h.id === back.id)) : page.history.length - 1);
  const reload = async () => { try { const { page: p } = await api.page(page.id); if (p) { setPage(p); if (!pending.current && p.lines.map((l) => l.text).join('\n') !== lines.join('\n')) show(p); } changed.current(); } catch (err) { setProblem((err as Error).message); } };   // the text may have been changed on the server: a picture placed in it, a mark put on words
  const act = async (fn: () => Promise<unknown>) => { await flush(); try { await fn(); setProblem(null); } catch (err) { setProblem((err as Error).message); } await reload(); };
  const discard = () => void (async () => { await flush(); try { await api.discardChanges(page.id); const fresh = (await api.page(page.id)).page; if (fresh) { setPage(fresh); show(fresh); } setBack(null); setProblem(null); changed.current(); } catch (err) { setProblem((err as Error).message); } })();
  const publish = () => ask(page.visible
    ? { title: 'Publish your changes?', body: `Readers will see “${lines[0]}” as it is now.`, action: 'Publish', run: () => void act(() => api.publishPage(page.id)) }
    : { title: 'Publish this page?', body: `“${lines[0]}” will be visible to everyone in the Reader.`, action: 'Publish', run: () => void act(() => api.publishPage(page.id)) });
  const files = (e: DragEvent) => Array.from(e.dataTransfer.types).includes('Files');
  const drop = (e: DragEvent) => {
    if (!files(e)) return;
    e.preventDefault(); e.stopPropagation(); setOver(false);
    const audio = Array.from(e.dataTransfer.files).find(isAudio);
    const image = Array.from(e.dataTransfer.files).find((f) => f.type.startsWith('image/'));
    if (!audio && image) { void act(() => api.addImage(page.id, Math.max(0, at), image)); return; }   // an image: into the page, after the line the cursor is on
    if (!audio) { setProblem('Drop a recording here (mp3, m4a or wav), or an image.'); return; }
    void act(() => api.setRecording(page.id, audio));
  };
  // an image dropped, pasted or clipped into the open marker's conversation: it waits in the message box and goes with the next thing said
  const keepImage = async (file: File) => {
    if (!about) return;
    await flush();                                           // a marker just made exists once the page is saved
    try {
      const before = new Set((page.markers.find((m) => m.id === about.id)?.sources ?? []).map((x) => x.id));
      const { addSource } = await api.addSource(about.id, file);
      const fresh = addSource.sources.find((x) => !before.has(x.id)) ?? addSource.sources[addSource.sources.length - 1];
      if (fresh) setAttached((a) => [...a, { id: fresh.id, url: fresh.url }]);
      setChatProblem(null); await reload();
    } catch (err) { setChatProblem((err as Error).message); }
  };
  const tell = async (text: string) => {
    const sending = attached; setAttached([]);
    setTurns((t) => [...t, { who: 'author', text, images: sending.map((x) => x.url) }]); setThinking(true); setChatProblem(null);
    await flush();
    try {
      // the companion sees the open picture as it moves now, and again after each change it makes, before it answers
      const sceneOf = (p: FullPage, id: string) => p.markers.find((m) => m.id === id)?.scene;
      let out = (await api.converse(page.id, text, about ? null : quote || null, at, about?.id ?? null, sending.map((x) => x.id), about ? framesOf(sceneOf(page, about.id)) : [])).converse;
      for (let n = 0; out.look && n < 3; n++) {
        const waiting = out.look;
        setPage(out.page); show(out.page); setBack(null); setWatching(true);
        const m = out.page.markers.find((x) => x.id === waiting.markerId);
        if (m) { setPanel(m.line); fold(false); }
        await new Promise((r) => setTimeout(r, 60));          // let the change reach the screen before the frames are taken
        const frames = framesOf(m?.scene);
        out = (await api.look(waiting.token, frames, lastProblems)).look;
      }
      const converse = out;
      setTurns((t) => [...t, { who: 'ai', text: converse.reply, sources: converse.sources }]);
      setPage(converse.page); show(converse.page); setBack(null); changed.current();   // the text may carry a new mark
      const touched = converse.page.markers.find((p) => converse.changedMarkers.includes(p.id));
      if (touched) { setPanel(touched.line); fold(false); }   // a picture was changed: show it so the change can be seen
    } catch (err) { setChatProblem((err as Error).message); }
    setThinking(false); setWatching(false);
  };

  return (
    <div className={'editor' + (over ? ' over' : '')} onDragOver={(e) => { if (files(e)) { e.preventDefault(); setOver(true); } }} onDragLeave={() => setOver(false)} onDrop={drop}>
      <main className="work">
        <Toolbar problem={problem}>
          <IconButton lit={chatting} aria-pressed={chatting} aria-label="Companion" onClick={() => setChatting((v) => !v)}>
            <Sparkle />
          </IconButton>
            <IconButton aria-label="Delete this page" onClick={() => ask({ title: 'Delete this page?', body: `“${lines[0]}” and its history will be removed for good.`, action: 'Delete', run: () => { pending.current = null; api.deletePage(page.id).then(() => { changed.current(); onBack(); }, (err) => setProblem((err as Error).message)); } })}>
              <Trash />
            </IconButton>
          <SplitButton className="pub" kind={!page.visible ? (page.publishable ? 'primary' : undefined) : page.changed ? 'primary' : 'quiet'}
            disabled={!page.publishable && (!page.visible || page.changed)} title={!page.publishable && (!page.visible || page.changed) ? 'Needs a recording' : undefined}
            onClick={() => { if (!page.visible || page.changed) publish(); }}
            more={page.visible ? { 'aria-expanded': pubMenu, 'aria-label': 'More about publishing', onClick: (e) => { e.stopPropagation(); setPubMenu((v) => !v); } } : undefined}>
            {!page.visible ? 'Publish' : page.changed ? 'Publish changes' : 'Published'}
          </SplitButton>
          {pubMenu && <Menu className="pubmenu" onPick={() => setPubMenu(false)} items={[
            ...(page.changed ? [{ label: 'Discard changes', run: () => ask({ title: 'Discard your changes?', body: 'The page goes back to the version readers see. What you changed stays in history.', action: 'Discard', run: discard }) }] : []),
            { label: 'Unpublish', run: () => ask({ title: 'Unpublish this page?', body: `“${lines[0]}” will be taken out of the Reader. Your draft is kept.`, action: 'Unpublish', run: () => void act(() => api.unpublishPage(page.id)) }) },
          ]} />}
        </Toolbar>
        <div className="cols">
          <div className="write">
            <section className={'text' + (back ? ' past' : '')} aria-label="Text">
              <input className="title" aria-label="Title" value={title} onFocus={() => setAt(0)}
                onChange={(e) => edited(e.target.value, text)}
                onKeyDown={(e) => { if (e.key === 'Enter' || e.key === 'ArrowDown') { e.preventDefault(); writer.current?.focus(); } }} />
              <Writer ref={writer} value={text} open={about?.id} dim={!!back || recording}
                pictures={Object.fromEntries(seen.markers.filter((m) => m.kind === 'block').map((m) => [m.id, { src: sketchOf(m) ?? m.stillUrl, made: !sketchOf(m) }]))}
                picker={(onPick, onClose) => <LinkPicker folders={folders} onPick={onPick} onClose={onClose} />}
                onChange={(next) => edited(title, next)}
                onLine={(line) => { setAt(Math.min(lines.length - 1, line)); setPanel(null); }}
                onQuote={setQuote}
                onParticles={(id, words) => { setAbout({ id, words }); setChatting(true); setTimeout(() => (document.querySelector('.composer textarea') as HTMLTextAreaElement | null)?.focus(), 50); }}
                onMark={(id) => { const m = seen.markers.find((x) => x.id === id); if (m) { setAbout({ id, words: m.words ?? '' }); setChatting(true); setPanel(Math.min(lines.length - 1, m.line)); fold(false); } }}
                onSketch={(id) => {
                  const pic = seen.markers.find((x) => x.id === id);
                  if (!pic) return;
                  setPanel(Math.min(lines.length - 1, pic.line)); fold(false);
                  // clicking a sketch or a picture opens its conversation, as clicking marked words does
                  const after = plain(lines[Math.max(0, Math.min(lines.length - 1, pic.line - 1))] ?? '');   // the line it sits under
                  setAbout({ id, block: true, thumb: sketchOf(pic) ?? pic.stillUrl, words: `${sketchOf(pic) ? 'Sketch' : 'Picture'}, after “${after.length > 40 ? after.slice(0, 40) + '…' : after}”` }); setChatting(true);
                }}
                onImage={(file, after) => { setOver(false); void act(() => api.addImage(page.id, after, file)); }}
                onBlur={() => void flush()} />
            </section>
            <PicturePanel page={seen} lines={lines} at={spoken ?? panel ?? at} folded={folded} playing={pacing && !seen.audioUrl} onStep={setPanel} onDone={() => setPacing(false)} onFold={fold} />
            <AudioBar url={seen.audioUrl} pacing={pacing}
              note={page.timing === 'working' ? 'Timing the words' : page.timing === 'failed' ? 'The words could not be timed' : null}
              onPace={(on) => { if (on && (panel ?? at) >= lines.length - 1) setPanel(0); setPacing(on); }}
              onTime={(t, length) => setSpoken(t == null ? null : spokenLine(seen, lines, t, length))}
              onFile={(file) => void act(() => api.setRecording(page.id, file))}
              onRecording={setRecording}
              onRemove={() => ask({ title: 'Remove the recording?', body: page.visible ? 'It comes off your draft. Readers keep hearing the published version until you publish again.' : 'The recording will be taken off this page.', action: 'Remove', run: () => void act(() => api.removeRecording(page.id)) })} />
            <HistoryBar points={page.history} at={here} onStart={() => void flush()} onMove={(index) => void scrubTo(index)} />
          </div>
          {chatting && <Chat ready={ai} turns={turns} busy={thinking} watching={watching} told={about ? ((seen.markers.find((m) => m.id === about.id)?.scene as { told?: { arrives?: string; stays?: string; leaves?: string } } | null)?.told ?? null) : null} problem={chatProblem} quote={about ? '' : quote} about={about}
            attached={attached.map((x) => x.url)} onAttach={(f) => void keepImage(f)} onDetach={(i) => setAttached((a) => a.filter((_, k) => k !== i))}
            onClearAbout={() => setAbout(null)} onClearQuote={() => setQuote('')} onSend={(text) => void tell(text)} />}
        </div>
      </main>
    </div>
  );
}
