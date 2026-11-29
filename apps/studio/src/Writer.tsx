// The writing surface. Each paragraph is one line. What it shows and what it keeps are two forms of the
// same thing. It shows: links as underlined words, words with an animation on them underlined in colour,
// a rabbit as the rabbit, a picture as its sketch between the lines. It keeps: lines of text with marks in
// them, the form the rest of the Studio uses. [words](where) is a link, [words](~id) an animation on words,
// and a line that is only [rabbit](where) or [picture](~id) is the rabbit or a picture with a place of its own.
// A mark is part of the text, so it travels with its words through every edit.
import { EditorContent, Mark, Node, useEditor, type Editor as Tip, type JSONContent } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import { lineOf, pictureLine, pictureOf, pieces, rabbitOf, type Piece } from '@dotwork/content';
import { useEffect, useImperativeHandle, useRef, useState, type ReactNode, type Ref } from 'react';
import { LinkIcon, Plus, Rabbit, Sparkle } from './icons.tsx';
import { Button, IconButton, Menu } from './ui.tsx';

/** How a picture with a line of its own is shown: its sketch, or for one the AI drew, a still of it. */
export interface Shown { src: string; made: boolean }
export interface WriterHandle { focus: () => void }

const Link = Mark.create({
  name: 'link',
  inclusive: false,
  addAttributes() { return { to: { default: '' } }; },
  parseHTML() { return [{ tag: 'a[data-to]', getAttrs: (el) => ({ to: (el as HTMLElement).getAttribute('data-to') }) }]; },
  renderHTML({ mark }) { return ['a', { 'data-to': mark.attrs.to, title: mark.attrs.to }, 0]; },
});
const Particles = Mark.create({
  name: 'particles',
  inclusive: false,
  addAttributes() { return { id: { default: '' } }; },
  parseHTML() { return [{ tag: 'span[data-marker]', getAttrs: (el) => ({ id: (el as HTMLElement).getAttribute('data-marker') }) }]; },
  renderHTML({ mark }) { return ['span', { 'data-marker': mark.attrs.id, class: 'wr-mark' }, 0]; },
});
const RabbitLine = Node.create({
  name: 'rabbit', group: 'block', atom: true, selectable: true, draggable: true,
  addAttributes() { return { to: { default: '/collections' } }; },
  parseHTML() { return [{ tag: 'div[data-rabbit]', getAttrs: (el) => ({ to: (el as HTMLElement).getAttribute('data-rabbit') }) }]; },
  renderHTML({ node }) { return ['div', { 'data-rabbit': node.attrs.to, class: 'wr-rabbit' }, ['i', {}], ['span', {}, node.attrs.to]]; },
});
const SketchBlock = Node.create({
  name: 'sketch', group: 'block', atom: true, selectable: true, draggable: true,
  addAttributes() { return { id: { default: '' }, src: { default: '' }, made: { default: false } }; },
  parseHTML() { return [{ tag: 'div[data-sketch]', getAttrs: (el) => ({ id: (el as HTMLElement).getAttribute('data-sketch'), src: (el as HTMLElement).querySelector('img')?.getAttribute('src') }) }]; },
  // a sketch shows the drawing; a picture the AI made, having no sketch, shows a still of itself
  renderHTML({ node }) { return ['div', { 'data-sketch': node.attrs.id, class: 'wr-sketch' + (node.attrs.made ? ' made' : '') }, ['img', { src: node.attrs.src, alt: node.attrs.made ? 'Picture' : 'Sketch', draggable: 'false' }]]; },
});

/** The lines as the editor's document. Line 0, the title, is not in here. */
function toDoc(rows: string[], pictures: Record<string, Shown>): JSONContent {
  const content: JSONContent[] = [];
  for (const row of rows) {
    const to = rabbitOf(row), id = pictureOf(row);
    if (to) content.push({ type: 'rabbit', attrs: { to } });
    else if (id) content.push({ type: 'sketch', attrs: { id, src: pictures[id]?.src ?? '', made: pictures[id]?.made ?? true } });
    else content.push({ type: 'paragraph', content: pieces(row).filter((p) => p.text).map((p) => {
      const marks = [...(p.to ? [{ type: 'link', attrs: { to: p.to } }] : []), ...(p.anim ? [{ type: 'particles', attrs: { id: p.anim } }] : [])];
      return { type: 'text', text: p.text, ...(marks.length ? { marks } : {}) };
    }) });
  }
  if (!content.some((c) => c.type === 'paragraph')) content.push({ type: 'paragraph' });
  return { type: 'doc', content };
}
/** The document back as lines, marks and all. Empty paragraphs are not lines. */
function fromDoc(doc: JSONContent): string[] {
  const rows: string[] = [];
  for (const node of doc.content ?? []) {
    if (node.type === 'sketch') rows.push(pictureLine(node.attrs!.id));
    else if (node.type === 'rabbit') rows.push(`[rabbit](${node.attrs!.to})`);
    else {
      const parts: Piece[] = (node.content ?? []).map((t) => { const to = t.marks?.find((m) => m.type === 'link')?.attrs?.to || undefined, anim = t.marks?.find((m) => m.type === 'particles')?.attrs?.id || undefined; return { text: to || anim ? (t.text ?? '').replace(/\]/g, '') : t.text ?? '', to, anim }; });   // a mark's words cannot hold the bracket that ends them
      const text = lineOf(parts).replace(/\s+/g, ' ').trim();
      if (text) rows.push(text);
    }
  }
  return rows;
}
const freshId = () => 'mk-' + Math.random().toString(36).slice(2, 10);
/** Whether a node of the document is a line of the page. */
const isLine = (node: { type: { name: string }; textContent: string }) => node.type.name === 'rabbit' || node.type.name === 'sketch' || !!node.textContent.trim();

export function Writer({ ref, value, pictures, open, dim, picker, onChange, onLine, onQuote, onParticles, onMark, onSketch, onImage, onBlur }: {
  ref?: Ref<WriterHandle>;
  /** The lines under the title, one per row, with their marks. */
  value: string;
  /** How each picture with a line of its own is shown, by id. */
  pictures: Record<string, Shown>;
  /** The marker being talked about, if any: it is shown lit. */
  open?: string | null;
  dim?: boolean;
  /** Draws the chooser of where a link or a rabbit leads. */
  picker: (onPick: (to: string) => void, onClose: () => void) => ReactNode;
  onChange: (value: string) => void;
  /** The reading line the cursor is on, counting the title as 0. */
  onLine: (line: number) => void;
  /** The highlighted words, or '' when nothing is highlighted. */
  onQuote: (words: string) => void;
  /** The author asked for particles on the highlighted words: a marker was put on them. */
  onParticles: (id: string, words: string) => void;
  /** Marked words were clicked. */
  onMark: (id: string) => void;
  onSketch: (id: string) => void;
  /** An image was dropped into the text, or chosen for an empty line. `after` is the line it comes after (the title is 0). */
  onImage: (file: File, after: number) => void;
  onBlur: () => void;
}) {
  const wrap = useRef<HTMLDivElement>(null);
  const pickImage = useRef<HTMLInputElement>(null);
  const sent = useRef(value);
  const [bar, setBar] = useState<{ left: number; top: number; linked: boolean; marked: boolean } | null>(null);   // the small bar over highlighted words
  const [choosing, setChoosing] = useState<'link' | 'insert' | 'rabbit' | null>(null);
  const [gap, setGap] = useState<{ top: number; pos: number } | null>(null);                     // the cursor is on an empty line: something can be put there
  const [empty, setEmpty] = useState(!value.trim());
  const calls = useRef({ onChange, onLine, onQuote, onSketch, onMark, onImage, onBlur });
  calls.current = { onChange, onLine, onQuote, onSketch, onMark, onImage, onBlur };
  /** How many lines (paragraphs with words, and rabbits) come before a place in the document. */
  const linesBefore = (ed: Tip, pos: number) => { let n = 0; ed.state.doc.forEach((node, offset) => { if (offset < pos && isLine(node)) n++; }); return n; };

  const place = (ed: Tip) => {
    const { from, to, empty: none } = ed.state.selection;
    // which line holds the cursor: lines before it that have words, plus the title
    let line = 0, here = 0;
    ed.state.doc.forEach((node, offset) => { if (offset < from && isLine(node)) { line++; here = line; } });
    calls.current.onLine(Math.max(1, here));
    const words = none ? '' : ed.state.doc.textBetween(from, to, ' ').replace(/\s+/g, ' ').trim();
    calls.current.onQuote(words.slice(0, 600));
    // on an empty line, a small plus in the margin offers what can be put there
    const $at = ed.state.selection.$from, para = $at.parent;
    if (none && wrap.current && para.type.name === 'paragraph' && para.content.size === 0 && $at.depth === 1) setGap({ top: ed.view.coordsAtPos(from).top - wrap.current.getBoundingClientRect().top - 6, pos: $at.before(1) });
    else setGap(null);
    if (!words || !wrap.current) { setBar(null); return; }
    const a = ed.view.coordsAtPos(from), box = wrap.current.getBoundingClientRect();
    setBar({ left: Math.max(0, a.left - box.left), top: a.top - box.top - 48 < -8 ? a.bottom - box.top + 6 : a.top - box.top - 48, linked: ed.isActive('link'), marked: ed.isActive('particles') });
  };

  const editor = useEditor({
    extensions: [StarterKit.configure({ heading: false, bold: false, italic: false, strike: false, code: false, codeBlock: false, blockquote: false, bulletList: false, orderedList: false, listItem: false, listKeymap: false, horizontalRule: false, hardBreak: false, link: false, underline: false }), Link, Particles, RabbitLine, SketchBlock],
    content: toDoc(value ? value.split('\n') : [], pictures),
    editorProps: {
      attributes: { 'aria-label': 'Text, one reading line per paragraph', role: 'textbox', 'aria-multiline': 'true', spellcheck: 'true' },
      handleClickOn(_view, _pos, node) { if (node.type.name === 'sketch') calls.current.onSketch(node.attrs.id); return false; },
      handleDrop(view, event) {
        const file = Array.from(event.dataTransfer?.files ?? []).find((f) => f.type.startsWith('image/'));
        if (!file) return false;
        event.preventDefault(); event.stopPropagation();
        const at = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos ?? view.state.doc.content.size;
        let n = 0; view.state.doc.forEach((node, offset) => { if (offset < at && isLine(node)) n++; });
        calls.current.onImage(file, n);
        return true;
      },
      handleClick(_view, _pos, event) { const id = (event.target as HTMLElement | null)?.closest?.('[data-marker]')?.getAttribute('data-marker'); if (id) calls.current.onMark(id); return false; },
    },
    onUpdate({ editor: ed }) {
      const rows = fromDoc(ed.getJSON());
      sent.current = rows.join('\n');
      setEmpty(!rows.length);
      calls.current.onChange(sent.current);
    },
    onSelectionUpdate({ editor: ed }) { place(ed); },
    onFocus({ editor: ed }) { place(ed); },
    onBlur() { calls.current.onBlur(); },
  });
  useImperativeHandle(ref, () => ({ focus: () => editor?.commands.focus('start') }), [editor]);

  // the text was changed from outside (another page, a past version, the companion), or a picture has a new look: show that
  const looks = Object.keys(pictures).sort().map((id) => id + pictures[id].src).join(' ');
  const given = useRef({ value, looks });
  useEffect(() => {
    // only what is newly handed in counts: while a save is on its way, the text handed in is still the old one
    const fresh = (value !== given.current.value && value !== sent.current) || looks !== given.current.looks;
    given.current = { value, looks };
    if (!editor || !fresh) return;
    sent.current = value;
    editor.commands.setContent(toDoc(value ? value.split('\n') : [], pictures), { emitUpdate: false });
    setEmpty(!value.trim()); setBar(null); setChoosing(null);
  }, [editor, value, looks]);

  const link = (to: string) => { editor?.chain().focus().setMark('link', { to }).run(); setChoosing(null); };
  // particles for the highlighted words: a marker goes on them, and the companion is turned to it
  const particles = () => {
    if (!editor) return;
    const { from, to } = editor.state.selection, id = freshId();
    const words = editor.state.doc.textBetween(from, to, ' ').replace(/\s+/g, ' ').trim();
    if (!words) return;
    editor.chain().focus().unsetMark('particles').setMark('particles', { id }).run();      // words carry one marker: this one takes the place of any they had
    setBar(null);
    onParticles(id, words);
  };
  const rabbit = (to: string) => {
    if (!editor) return;
    // one rabbit to a page: a new one takes the old one's place. It goes on the empty line the author was on.
    const old: { from: number; to: number }[] = [];
    editor.state.doc.forEach((node, offset) => { if (node.type.name === 'rabbit') old.push({ from: offset, to: offset + node.nodeSize }); });
    const here = gap ? editor.state.doc.nodeAt(gap.pos) : null;
    let chain = editor.chain();
    if (gap && here) chain = chain.insertContentAt({ from: gap.pos, to: gap.pos + here.nodeSize }, { type: 'rabbit', attrs: { to } });
    else chain = chain.insertContentAt(editor.state.doc.content.size, { type: 'rabbit', attrs: { to } });
    // the old ones sit at the places they had before this insertion, shifted if they come after it
    const grew = gap && here ? 1 - here.nodeSize : 0;
    old.reverse().forEach((r) => { const shift = gap && r.from > gap.pos ? grew : 0; chain = chain.deleteRange({ from: r.from + shift, to: r.to + shift }); });
    chain.run();
    setChoosing(null); setGap(null);
  };

  return (
    <div className={'writer' + (dim ? ' past' : '') + (empty ? ' empty' : '')} ref={wrap}>
      {open && <style>{`.writer [data-marker="${open.replace(/[^a-z0-9-]/gi, '')}"] { background-color: rgba(255, 255, 255, 0.12); box-shadow: 0 0 0 3px rgba(255, 255, 255, 0.12); border-radius: 3px 3px 0 0; }`}</style>}
      <EditorContent editor={editor} />
      {bar && !choosing && (
        <div className="floating" role="toolbar" aria-label="For the highlighted words" style={{ left: bar.left, top: bar.top }} onMouseDown={(e) => e.preventDefault()}>
          {bar.linked
            ? <IconButton lit aria-label="Remove the link" onClick={() => { editor?.chain().focus().extendMarkRange('link').unsetMark('link').run(); setBar(null); }}><LinkIcon /></IconButton>
            : <IconButton aria-label="Make these words a link" onClick={() => setChoosing('link')}><LinkIcon /></IconButton>}
          {bar.marked
            ? <Button kind="ghost" aria-label="Take the particles off these words" onClick={() => { editor?.chain().focus().extendMarkRange('particles').unsetMark('particles').run(); setBar(null); }}><Sparkle />Remove particles</Button>
            : <Button kind="ghost" aria-label="Attach particles to these words" onClick={particles}><Sparkle />Particles</Button>}
        </div>
      )}
      {choosing === 'link' && bar && <div className="wr-pick" style={{ left: Math.min(bar.left, 200), top: bar.top }}>{picker(link, () => setChoosing(null))}</div>}
      {gap && !bar && (
        <div className="wr-plus" style={{ top: gap.top }}>
          <IconButton narrow onMouseDown={(e) => e.preventDefault()} aria-haspopup="menu" aria-expanded={choosing === 'insert'} aria-label="Put something on this line" onClick={() => setChoosing(choosing ? null : 'insert')}><Plus /></IconButton>
          {choosing === 'insert' && <Menu items={[{ label: 'A rabbit that leads somewhere', icon: <Rabbit size={16} />, run: () => setChoosing('rabbit') }, { label: 'An image or a sketch', icon: <Sparkle size={16} />, run: () => { setChoosing(null); pickImage.current?.click(); } }]} />}
          <input ref={pickImage} type="file" accept="image/*" hidden onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f && editor && gap) { onImage(f, linesBefore(editor, gap.pos)); setGap(null); } }} />
          {choosing === 'rabbit' && <div className="wr-pick">{picker(rabbit, () => setChoosing(null))}</div>}
        </div>
      )}
    </div>
  );
}
