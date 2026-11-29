// Every part of the kit on one page, at #/kit, each in every state it can be in. If two things on a
// screen look different and should not, this is where to compare them, and ui.css is where to make
// them the same. A part that is not on this page is not in the kit.
import { useState, type ReactNode } from 'react';
import { Chevron, Close, Eye, FolderIcon, Home, LinkIcon, Logo, More, PageIcon, PlayPause, Plus, Rabbit, Send, Sliders, Sparkle, Trash } from './icons.tsx';
import { AudioBar, Bubble, Button, Cell, Composer, Dialog, FolderCard, HistoryBar, IconButton, Input, Label, Menu, Moves, Name, NewCell, Note, Progress, Quote, Row, ThreadHead, SplitButton, Toolbar } from './ui.tsx';

/** A stand-in image for the kit page. */
const PIC = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 70"><rect width="100" height="70" fill="#faf8f1"/><circle cx="50" cy="35" r="22" fill="none" stroke="#222" stroke-width="2"/></svg>');
const COLOURS: [string, string][] = [['--bg', 'the page'], ['--side', 'the sidebar, strips'], ['--cell', 'cards'], ['--surface', 'menus, dialogs'], ['--raised', 'on, or quiet'], ['--hover', 'under the pointer'], ['--edge', 'round a surface'], ['--line', 'between areas'], ['--track', 'tracks'], ['--tick', 'marks on a track'], ['--text', 'words'], ['--soft', 'quieter words'], ['--muted', 'notes'], ['--faint', 'placeholders']];
const TYPE: [string, string, string][] = [['--t-title', 'serif', 'A screen’s heading, a page’s title'], ['--t-name', 'serif', 'A page’s name on its cell'], ['--t-read', 'serif', 'The author’s text, while writing'], ['--t-body', 'sans', 'The Studio’s own words'], ['--t-small', 'sans', 'Notes, counts, times'], ['--t-label', 'sans', 'SECTION HEADINGS']];
// a short silent recording, so the audio bar has something to hold
const SILENCE = 'data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQAAAAA=';
const POINTS = Array.from({ length: 12 }, (_, i) => ({ id: 'p' + i, at: new Date(Date.UTC(2026, 10, 19, 18, i * 7)).toISOString(), published: i === 3 || i === 8, live: i === 8 }));

function Part({ name, about, children }: { name: string; about: string; children: ReactNode }) {
  return <section><h2>{name}</h2><p className="about">{about}</p>{children}</section>;
}

export function Kit() {
  const [asking, setAsking] = useState(false);
  const [draft, setDraft] = useState('');
  const [at, setAt] = useState(11);
  const [renaming, setRenaming] = useState(false);
  const none = () => {};
  return (
    <div className="kit">
      <header><h1>The Studio’s kit</h1><p className="about">Every part the Studio is built from, in every state. Sizes, corners and colours are set once, in ui.css.</p></header>

      <h3>Foundations</h3>
      <Part name="Colours" about="Fourteen, each with one job.">
        <div className="kit-row">{COLOURS.map(([c, use]) => <div key={c} className="swatch"><i style={{ background: `var(${c})` }} />{c.slice(2)}<br /><span>{use}</span></div>)}</div>
      </Part>
      <Part name="Type" about="Two families: the serif for the author’s words, Inter for the Studio’s own.">
        <div className="kit-col">{TYPE.map(([size, family, sample]) => <div key={size} className="type"><code>{size.slice(4)}</code><span style={{ fontSize: `var(${size})`, fontFamily: family === 'serif' ? 'var(--serif)' : undefined, letterSpacing: size === '--t-label' ? '0.12em' : undefined, color: size === '--t-label' ? 'var(--muted)' : undefined }}>{sample}</span></div>)}</div>
      </Part>
      <Part name="Sizes and corners" about="One height for every control. Two corners: controls, and anything that holds things.">
        <div className="kit-row"><div className="measure" style={{ height: 'var(--control)', borderRadius: 'var(--r-control)' }}>control 40, corner 8</div><div className="measure" style={{ height: 72, borderRadius: 'var(--r-surface)' }}>surface corner 12</div></div>
      </Part>
      <Part name="Icons" about="One set, drawn on the same grid with the same line.">
        <div className="kit-row" style={{ gap: 22 }}><Plus /><FolderIcon /><PageIcon /><Home /><Eye /><Eye off /><More /><Sliders /><LinkIcon /><Rabbit size={18} /><Sparkle /><Trash /><Close /><Send /><Chevron /><Chevron to="up" /><Chevron to="left" /><Chevron to="right" /><PlayPause playing={false} /><PlayPause playing /><Logo size={32} /></div>
      </Part>

      <h3>Controls</h3>
      <Part name="Button" about="Primary is the one thing to do next. Quiet states a fact. Ghost sits on the page itself.">
        <div className="kit-row"><Button kind="primary">Publish</Button><Button>Cancel</Button><Button kind="quiet">Published</Button><Button kind="ghost"><Rabbit size={16} />Add a rabbit</Button><Button disabled>Publish</Button></div>
      </Part>
      <Part name="Button with more" about="One action, and an arrow for the rarer ones.">
        <div className="kit-row"><SplitButton disabled>Publish</SplitButton><SplitButton kind="primary">Publish</SplitButton><SplitButton kind="quiet" more={{ 'aria-label': 'More' }}>Published</SplitButton><SplitButton kind="primary" more={{ 'aria-label': 'More' }}>Publish changes</SplitButton></div>
      </Part>
      <Part name="Icon button" about="Plain, on, round, narrow, and unavailable.">
        <div className="kit-row"><IconButton aria-label="Link"><LinkIcon /></IconButton><IconButton aria-label="Companion" lit><Sparkle /></IconButton><IconButton aria-label="Play" round><PlayPause playing={false} /></IconButton><IconButton aria-label="More" narrow><More /></IconButton><IconButton aria-label="Unavailable" disabled><Trash /></IconButton></div>
      </Part>
      <Part name="Text box" about="One line, or several.">
        <div className="kit-col" style={{ maxWidth: 420 }}><Input placeholder="A collection, a page, or a web address" /><Input defaultValue="mind" /><textarea className="input" rows={3} placeholder="Instructions for the AI" /></div>
      </Part>

      <h3>The sidebar</h3>
      <Part name="Row" about="The heading; a page; the page readers start on; a folder; a folder that is open; inside it a folder and pages; hidden things dimmed. Hover a row for its buttons.">
        <div className="kit-side">
          <Row head actions={<IconButton aria-label="New page or folder"><More /></IconButton>}><Label>Documents</Label></Row>
          <Row icon={<Home />} actions={<IconButton narrow aria-label="More"><More /></IconButton>}><span>Welcome</span></Row>
          <Row icon={<PageIcon />} dim actions={<IconButton narrow aria-label="More"><More /></IconButton>}><span>About the author</span></Row>
          <Row icon={<FolderIcon />} on actions={<><IconButton narrow aria-label="More"><More /></IconButton><IconButton aria-label="Hide"><Eye /></IconButton></>}><Name value="Sample Stories" editing={renaming} onDone={() => setRenaming(false)} /></Row>
          <Row icon={<FolderIcon />} level={1} actions={<><IconButton narrow aria-label="More"><More /></IconButton><IconButton aria-label="Hide"><Eye /></IconButton></>}><span>Drafts</span></Row>
          <Row icon={<PageIcon />} leaf level={1}><span>Who Goes There?</span></Row>
          <Row icon={<PageIcon />} leaf level={1} dim><span>Shadow of Time</span></Row>
          <Row icon={<PageIcon />} leaf level={2}><span>A page two levels in</span></Row>
          <Row icon={<FolderIcon />} dim actions={<><IconButton narrow aria-label="More"><More /></IconButton><IconButton aria-label="Show"><Eye off /></IconButton></>}><span>Dotwork</span></Row>
          <Row icon={<FolderIcon />} drop><span>A page is held over this one</span></Row>
        </div>
        <div className="kit-row"><Button onClick={() => setRenaming(!renaming)}>{renaming ? 'Stop renaming' : 'Rename “Sample Stories” in place'}</Button></div>
      </Part>

      <h3>The Library</h3>
      <Part name="Folder card" about="A folder inside the folder on show. Dimmed when hidden.">
        <div className="folder-cards"><FolderCard title="Drafts" count="4 pages" /><FolderCard title="Ideas" count="1 page" dim /></div>
      </Part>
      <Part name="Cell" about="A page: published; with a recording; a draft; published with changes waiting; and the one that adds a page.">
        <div className="cells">
          <Cell name={<span className="name">Who Goes There?</span>} />
          <Cell recorded name={<span className="name">Echo on the Hill</span>} />
          <Cell dim name={<span className="name">Shadow of Time</span>} />
          <Cell recorded waiting name={<span className="name">Balance</span>} />
          <NewCell />
        </div>
      </Part>
      <Part name="Progress and notes" about="A PDF being read; one that failed; something that went wrong.">
        <div className="kit-col" style={{ maxWidth: 300 }}><Progress name="Rev2.pdf" count="9 of 16" part={9 / 16} /><Progress name="Notes.pdf" count="Failed" part={0.3} error="That file could not be read as a PDF." /></div>
        <div className="kit-col" style={{ maxWidth: 520, marginTop: 14 }}><Note>Open a folder first, then drop the PDF on it.</Note></div>
      </Part>

      <h3>Things that float</h3>
      <Part name="Menu" about="With icons, with a note at the right, and with a line that cannot be chosen.">
        <div className="kit-row" style={{ alignItems: 'flex-start' }}>
          <Menu items={[{ label: 'New folder inside', icon: <FolderIcon />, run: none }, { label: 'New page', icon: <PageIcon />, run: none }, { label: 'Rename', run: none }, { label: 'Delete', run: none }]} />
          <Menu items={[{ label: 'Library', note: 'All collections', run: none }, { label: 'Sample Stories', note: 'Collection', run: none }, { label: 'Who Goes There?', note: 'Sample Stories', run: none }, { label: 'Needs a recording' }]} />
          <Menu items={[]} empty="Nothing by that name." />
        </div>
      </Part>
      <Part name="Floating bar" about="Over highlighted words.">
        <div className="kit-row"><div className="floating" style={{ position: 'static' }}><IconButton aria-label="Link"><LinkIcon /></IconButton><IconButton aria-label="Ask the companion"><Sparkle /></IconButton></div><div className="floating" style={{ position: 'static' }}><IconButton lit aria-label="Remove the link"><LinkIcon /></IconButton><IconButton aria-label="Ask the companion"><Sparkle /></IconButton></div></div>
      </Part>
      <Part name="Dialog" about="Asks before something is done.">
        <div className="dialog"><h2>Publish this page?</h2><p>“Who Goes There?” will be visible to everyone in the Reader.</p><div className="acts"><Button>Cancel</Button><Button kind="primary">Publish</Button></div></div>
        <div className="kit-row" style={{ marginTop: 14 }}><Button onClick={() => setAsking(true)}>Open a real one</Button></div>
      </Part>

      <h3>The editor</h3>
      <Part name="Toolbar" about="Along the top of a page. A problem is said at the left.">
        <div className="kit-frame"><Toolbar><IconButton lit aria-label="Companion"><Sparkle /></IconButton><IconButton aria-label="Delete"><Trash /></IconButton><SplitButton className="pub" kind="primary" more={{ 'aria-label': 'More' }}>Publish changes</SplitButton></Toolbar></div>
        <div className="kit-frame" style={{ marginTop: 10 }}><Toolbar problem="The server could not be reached."><IconButton aria-label="Companion"><Sparkle /></IconButton><IconButton aria-label="Delete"><Trash /></IconButton><SplitButton className="pub" disabled>Publish</SplitButton></Toolbar></div>
      </Part>
      <Part name="Audio bar" about="Always under the preview. No recording; counting in; recording; listening back; a kept recording, being timed; the microphone blocked. The record button here is real.">
        <div className="kit-col" style={{ maxWidth: 640 }}>
          <div className="kit-frame"><AudioBar url={null} onFile={none} onRemove={none} /></div>
          <div className="kit-frame"><AudioBar url={null} show="count" onFile={none} onRemove={none} /></div>
          <div className="kit-frame"><AudioBar url={null} show="recording" onFile={none} onRemove={none} /></div>
          <div className="kit-frame"><AudioBar url={SILENCE} note="Timing the words" onFile={none} onRemove={none} /></div>
          <div className="kit-frame"><AudioBar url={null} show="blocked" onFile={none} onRemove={none} /></div>
        </div>
      </Part>
      <Part name="History bar" about="Drag it. Rings were published; the filled one is what readers see.">
        <div className="kit-frame"><HistoryBar points={POINTS} at={at} onStart={none} onMove={setAt} /></div>
      </Part>

      <h3>The companion</h3>
      <Part name="Conversation" about="The passage in question; the author; the companion, with sources; waiting; something wrong.">
        <div className="kit-chat">
          <ThreadHead backLabel="Back to the page's conversation" onBack={none}>“Floating Leaf”</ThreadHead>
          <Bubble who="me" images={[PIC]}>A slow spiral of light, like this sketch.</Bubble>
          <Quote onClear={none}>Some people call this place the river or the sea.</Quote>
          <Bubble who="me">Who else has called it the sea?</Bubble>
          <Bubble who="ai" sources={[{ title: 'River', url: 'https://en.wikipedia.org/wiki/River' }]}>Many writers have, and they do not all mean the same thing by it.</Bubble>
          <Bubble who="ai" waiting>Thinking</Bubble>
          <Bubble who="ai" alert>The AI could not be reached. Try again in a moment.</Bubble>
          <Moves arrives="Gathers out of mist" stays="Turns slowly" leaves="Scatters upward" />
          <Composer value={draft} onChange={setDraft} onSend={() => setDraft('')} label="Ask about the text or the picture" />
          <Composer value="" onChange={none} onSend={none} label="Describe how this should look or move" attach={{ images: [PIC], onFile: none, onRemove: none }} />
          <Composer value="" onChange={none} onSend={none} disabled label="No AI connected" />
        </div>
      </Part>

      {asking && <Dialog confirm={{ title: 'Delete this folder?', body: '“Movement” and its 3 pages will be removed for good.', action: 'Delete', run: none }} close={() => setAsking(false)} />}
    </div>
  );
}
