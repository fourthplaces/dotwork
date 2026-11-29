// The Library: folders on the left, a folder's pages as cells on the right.
import { DndContext, DragOverlay, PointerSensor, closestCenter, pointerWithin, useDraggable, useDroppable, useSensor, useSensors, type CollisionDetection, type DragEndEvent, type DragStartEvent } from '@dnd-kit/core';
import { SortableContext, arrayMove, rectSortingStrategy, useSortable, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { Fragment, useCallback, useEffect, useRef, useState, type DragEvent, type MouseEvent, type ReactNode } from 'react';
import { LOOSE, api, sketchOf, type Folder, type Import, type Page } from './api.ts';
import { Editor } from './Editor.tsx';
import { session } from './Gate.tsx';
import { Eye, FolderIcon, More, Home, PageIcon, Sliders, Logo, Plus } from './icons.tsx';
import { Button, Cell, Dialog, FolderCard, IconButton, Label, Menu, Name, NewCell, Note, Progress, Row, type Confirm, type MenuItem } from './ui.tsx';

const fid = (id: string) => 'folder:' + id;
const pid = (id: string) => 'page:' + id;
const bare = (id: string | number) => String(id).slice(String(id).indexOf(':') + 1);
// a page is dragged by its cell ('page:') or, in the sidebar under its open folder, by its row ('leaf:')
const isPage = (id: string | number) => String(id).startsWith('page:') || String(id).startsWith('leaf:');
const asPage = (id: string | number) => (String(id).startsWith('leaf:') ? pid(bare(id)) : String(id));

interface MenuAt { x: number; y: number; items: MenuItem[] }


function FolderRow({ folder, on, editing, onOpen, onEye, onMenu, onRenamed }: {
  folder: Folder; on: boolean; editing: boolean; onOpen: () => void; onEye: () => void; onMenu: (e: MouseEvent) => void; onRenamed: (t: string | null) => void;
}) {
  const s = useSortable({ id: fid(folder.id) });
  const dropping = s.isOver && s.active != null && isPage(s.active.id);
  return (
    <Row ref={s.setNodeRef} {...s.attributes} {...s.listeners} style={{ transform: CSS.Translate.toString(s.transform), transition: s.transition }}
      level={folder.parentId ? 1 : 0} on={on} dim={!folder.visible} drop={dropping} dragging={s.isDragging} onContextMenu={onMenu}
      icon={<FolderIcon />} onOpen={onOpen} current={on}
      actions={<>
        <IconButton narrow className="more" aria-haspopup="menu" aria-label={'More for ' + folder.title} onClick={under(onMenu)} onPointerDown={(e) => e.stopPropagation()}><More /></IconButton>
        <IconButton className="eye" aria-pressed={folder.visible} aria-label={(folder.visible ? 'Hide ' : 'Make visible: ') + folder.title} onClick={onEye} onPointerDown={(e) => e.stopPropagation()}><Eye off={!folder.visible} /></IconButton>
      </>}>
      <Name value={folder.title} editing={editing} onDone={onRenamed} />
    </Row>
  );
}

/** The heading of the list: Documents itself. A page dropped on it leaves its folder. */
function RootRow({ on, onOpen, onMenu }: { on: boolean; onOpen: () => void; onMenu: (e: MouseEvent) => void }) {
  const d = useDroppable({ id: fid(LOOSE) });
  return (
    <Row ref={d.setNodeRef} head on={on} drop={d.isOver && d.active != null && isPage(d.active.id)} onOpen={onOpen} current={on}
      actions={<IconButton aria-haspopup="menu" aria-label="New page or folder" onClick={under(onMenu)}><More /></IconButton>}>
      <Label>Documents</Label>
    </Row>
  );
}

/** A page of the open folder, listed under it in the sidebar. It can be dragged onto another folder, or onto Documents. */
function LeafRow({ page, level, on, onOpen, onMenu }: { page: Page; level: 1 | 2; on: boolean; onOpen: () => void; onMenu: (e: MouseEvent) => void }) {
  const d = useDraggable({ id: 'leaf:' + page.id });
  return <Row ref={d.setNodeRef} {...d.attributes} {...d.listeners} leaf level={level} on={on} current={on} dim={!page.visible} dragging={d.isDragging} icon={<PageIcon />} onOpen={onOpen} onContextMenu={onMenu}><span>{page.title}</span></Row>;
}

/** Opens a menu just under the button that was pressed. */
const under = (onMenu: (e: MouseEvent) => void) => (e: MouseEvent<HTMLElement>) => { const r = e.currentTarget.getBoundingClientRect(); onMenu({ clientX: r.left, clientY: r.bottom + 4, preventDefault() {}, stopPropagation: () => e.stopPropagation() } as unknown as MouseEvent); };

/** A page that sits outside any folder, listed in the sidebar with the folders. The first one is where readers start. */
function PageRow({ page, first, on, fixed, editing, onOpen, onMenu, onRenamed }: { page: Page; first: boolean; on: boolean; fixed: boolean; editing: boolean; onOpen: () => void; onMenu: (e: MouseEvent) => void; onRenamed: (t: string | null) => void }) {
  // while Documents itself is open these pages are also cells on the right, and it is the cells that are dragged
  const s = useSortable({ id: fixed ? 'side:' + page.id : pid(page.id), disabled: fixed });
  return (
    <Row ref={s.setNodeRef} {...s.attributes} {...s.listeners} style={{ transform: CSS.Translate.toString(s.transform), transition: s.transition }}
      on={on} dim={!page.visible} dragging={s.isDragging} onContextMenu={onMenu} current={on}
      icon={first ? <Home /> : <PageIcon />} onOpen={() => { if (!editing) onOpen(); }} openLabel={first ? page.title + ', where readers start' : undefined}
      actions={<IconButton narrow className="more" aria-haspopup="menu" aria-label={'More for ' + page.title} onClick={under(onMenu)} onPointerDown={(e) => e.stopPropagation()}><More /></IconButton>}>
      <Name value={page.title} editing={editing} onDone={onRenamed} />
    </Row>
  );
}


function PageCell({ page, editing, onMenu, onRenamed, onAudio, onOpen }: { page: Page; editing: boolean; onMenu: (e: MouseEvent) => void; onRenamed: (t: string | null) => void; onAudio: (file: File) => void; onOpen: () => void }) {
  const s = useSortable({ id: pid(page.id) });
  const [over, setOver] = useState(false);
  const files = (e: DragEvent) => Array.from(e.dataTransfer.types).includes('Files');
  return (
    <Cell ref={s.setNodeRef} {...s.attributes} {...s.listeners} style={{ transform: CSS.Translate.toString(s.transform), transition: s.transition }}
      className={(s.isDragging ? 'dragging' : '') + (over ? ' over' : '')} dim={!page.visible} recorded={page.hasAudio} waiting={page.changed} art={page.markers.map(sketchOf).find(Boolean)}
      name={<Name className="name" value={page.title} editing={editing} onDone={onRenamed} />}
      onContextMenu={onMenu} aria-label={page.title + (page.visible ? '' : ', draft') + (page.hasAudio ? ', has a recording' : '')}
      onClick={() => { if (!editing) onOpen(); }}
      onKeyDown={(e) => { if (e.key === 'Enter' && !editing && e.target === e.currentTarget) onOpen(); }}
      onDragOver={(e) => { if (files(e)) { e.preventDefault(); e.stopPropagation(); setOver(true); } }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {                                        // a recording dropped on a page is attached to it
        const audio = Array.from(e.dataTransfer.files).find((f) => f.type.startsWith('audio/') || /\.(mp3|m4a|wav|aac|ogg)$/i.test(f.name));
        setOver(false);
        if (!audio) return;                                   // anything else falls through to the folder
        e.preventDefault(); e.stopPropagation(); onAudio(audio);
      }} />
  );
}

export function App() {
  const [folders, setFolders] = useState<Folder[] | null>(null);
  const [imports, setImports] = useState<Import[]>([]);
  const [open, setOpen] = useState<string | null>(() => { try { return localStorage.getItem('fl-studio-folder'); } catch { return null; } });
  const [renaming, setRenaming] = useState<string | null>(null);     // 'folder:<id>' or 'page:<id>'
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [dragging, setDragging] = useState<string | null>(null);
  const [fromSide, setFromSide] = useState(false);                  // what is being dragged was picked up in the sidebar: it looks like a row, not a cell
  const [fileOver, setFileOver] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [homeId, setHomeId] = useState<string | null>(null);
  const [settings, setSettings] = useState<string | null>(null);  // the instructions being edited, while Settings is open
  const [route, setRoute] = useState(() => location.hash);     // '#/page/<id>' opens the editor
  useEffect(() => { const on = () => setRoute(location.hash); window.addEventListener('hashchange', on); return () => window.removeEventListener('hashchange', on); }, []);
  const editing = route.startsWith('#/page/') ? decodeURIComponent(route.slice('#/page/'.length)) : null;
  const go = (pageId: string | null) => { location.hash = pageId ? '#/page/' + encodeURIComponent(pageId) : ''; };
  const busy = useRef(0);                                            // changes still being saved

  const reload = useCallback(async () => {
    try {
      const data = await api.load();
      if (busy.current === 0) setFolders([{ id: LOOSE, parentId: null, title: 'Documents', visible: true, pages: data.loose }, ...data.folders]);              // never overwrite a change that is still on its way
      setImports(data.imports);
      setHomeId(data.homePage?.id ?? null);
      setProblem(null);
    } catch (err) { setProblem((err as Error).message); }
  }, []);

  /** Shows a change at once, saves it, then reads back what the server holds. */
  const change = useCallback(async (next: Folder[] | null, save: () => Promise<unknown>) => {
    if (next) setFolders(next);
    busy.current++;
    try { await save(); } catch (err) { setProblem((err as Error).message); }
    busy.current--;
    await reload();
  }, [reload]);

  useEffect(() => { void reload(); }, [reload]);
  const running = imports.some((i) => i.state === 'running');
  useEffect(() => {                                                   // while a PDF is being read, keep looking
    if (!running) return;
    const t = setInterval(() => void reload(), 600);
    return () => clearInterval(t);
  }, [running, reload]);
  // a finished import shows its full bar for a few seconds, then goes
  const [cleared, setCleared] = useState<string[]>([]);
  const finished = imports.filter((i) => i.state === 'done').map((i) => i.id).join(' ');
  useEffect(() => {
    if (!finished) return;
    const t = setTimeout(() => setCleared((c) => [...new Set([...c, ...finished.split(' ')])]), 4000);
    return () => clearTimeout(t);
  }, [finished]);
  useEffect(() => { const close = () => setMenu(null); window.addEventListener('click', close); window.addEventListener('blur', close); return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); }; }, []);

  // the first entry is Documents itself, the root: it holds the pages outside any folder, and the top-level folders
  const loose = folders?.find((f) => f.id === LOOSE)?.pages ?? [];
  const editingIn = editing ? folders?.find((f) => f.pages.some((p) => p.id === editing)) : null;   // the folder of the page that is open
  const current = editingIn || folders?.find((f) => f.id === open) || folders?.[0] || null;
  const see = (folderId: string) => { setOpen(folderId); if (editing) go(null); };              // opening a folder leaves the page
  const inside = (f: Folder) => (folders ?? []).filter((x) => x.id !== LOOSE && (f.id === LOOSE ? !x.parentId : x.parentId === f.id));
  useEffect(() => { if (current) try { localStorage.setItem('fl-studio-folder', current.id); } catch { /* private mode */ } }, [current]);

  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
  // A page being dragged lands on a folder if the pointer is over one, otherwise next to the nearest page.
  // A folder being dragged only ever lands among folders.
  const collide: CollisionDetection = useCallback((args) => {
    const only = (test: (id: string | number) => boolean) => ({ ...args, droppableContainers: args.droppableContainers.filter((c) => test(c.id)) });
    if (!isPage(args.active.id)) return closestCenter(only((id) => !isPage(id)));
    const onFolder = pointerWithin(only((id) => !isPage(id)));
    return onFolder.length ? onFolder : closestCenter(only(isPage));
  }, []);

  if (!folders) return <div className="blank">{problem ? 'The Studio cannot reach its server. ' + problem : ''}</div>;

  const withFolder = (id: string, fn: (f: Folder) => Folder) => folders.map((f) => (f.id === id ? fn(f) : f));
  // the sidebar's order: each top-level folder followed by the folders inside it
  // a folder opens in the sidebar when it is the one on show, or holds the one on show; the rest stay closed
  const isOpen = (top: Folder) => !!current && (current.id === top.id || current.parentId === top.id);
  const tree = folders.filter((f) => !f.parentId && f.id !== LOOSE).flatMap((top) => [top, ...(isOpen(top) ? folders.filter((f) => f.parentId === top.id) : [])]);
  // where the open folder's pages are listed: after the folder itself, or after its last folder inside
  const pagesAfter = current && current.id !== LOOSE ? (current.parentId ? current.id : [...tree].reverse().find((f) => f.id === current.id || f.parentId === current.id)?.id) : null;

  function onDragStart(e: DragStartEvent) { setDragging(asPage(e.active.id)); setFromSide(!String(e.active.id).startsWith('page:') || loose.some((p) => pid(p.id) === e.active.id)); setMenu(null); }
  function onDragEnd(e: DragEndEvent) {
    setDragging(null);
    const a = asPage(e.active.id), o = e.over ? asPage(e.over.id) : null;
    if (!o || a === o) return;
    if (!isPage(a)) {                                                 // a folder is dropped beside another: it joins that one's level
      const moved = folders!.find((f) => fid(f.id) === a);
      let beside = folders!.find((f) => fid(f.id) === o);
      if (!moved || !beside || beside.id === LOOSE) return;
      // a folder that holds folders stays at the top level: dropped among chapters, it lands beside their book
      if (beside.parentId && folders!.some((f) => f.parentId === moved.id)) beside = folders!.find((f) => f.id === beside!.parentId)!;
      if (beside.id === moved.id) return;
      const parentId = beside.parentId ?? null;
      const after = tree.indexOf(moved) < tree.indexOf(beside);       // dragged downward: land after it
      const rest = folders!.filter((f) => f.id !== moved.id);
      const at = rest.indexOf(beside) + (after ? 1 : 0);
      const next = [...rest.slice(0, at), { ...moved, parentId }, ...rest.slice(at)];
      void change(next, () => api.orderFolders(next.filter((f) => f.id !== LOOSE && (f.parentId ?? null) === parentId).map((f) => f.id), parentId));
      return;
    }
    const src = folders!.find((f) => f.pages.some((p) => pid(p.id) === a));
    const page = src?.pages.find((p) => pid(p.id) === a);
    if (!src || !page) return;
    if (isPage(o)) {                                                  // dropped on a page: it takes that page's place, in that page's folder (or outside any)
      const dst = folders!.find((f) => f.pages.some((p) => pid(p.id) === o));
      if (!dst) return;
      const to = dst.pages.findIndex((p) => pid(p.id) === o);
      const pages = dst === src ? arrayMove(src.pages, src.pages.indexOf(page), to) : [...dst.pages.slice(0, to), page, ...dst.pages.slice(to)];
      void change(folders!.map((f) => (f.id === dst.id ? { ...f, pages } : f.id === src.id ? { ...f, pages: f.pages.filter((p) => p.id !== page.id) } : f)), () => api.orderPages(dst.id, pages.map((p) => p.id)));
    } else {                                                          // dropped on a folder: it moves there
      const target = folders!.find((f) => fid(f.id) === o);
      if (!target || target.id === src.id) return;
      moveTo(page, target.id);
    }
  }

  function moveTo(page: Page, folderId: string) {
    const target = folders!.find((f) => f.id === folderId)!;
    const next = folders!.map((f) => (f.id === folderId ? { ...f, pages: [...f.pages, page] } : { ...f, pages: f.pages.filter((p) => p.id !== page.id) }));
    void change(next, () => api.orderPages(folderId, [...target.pages.map((p) => p.id), page.id]));
  }
  async function addFolder(parentId: string | null = null) {
    busy.current++;
    try { const { createFolder } = await api.createFolder('Untitled', parentId); setOpen(createFolder.id); setRenaming(fid(createFolder.id)); } catch (err) { setProblem((err as Error).message); }
    busy.current--; await reload();
  }
  async function addPage(into: string | undefined = current?.id) {
    if (into == null) return;
    busy.current++;
    try { const { createPage } = await api.createPage(into, 'Untitled'); setRenaming(pid(createPage.id)); } catch (err) { setProblem((err as Error).message); }
    busy.current--; await reload();
  }
  function renamed(key: string, title: string | null) {
    setRenaming(null);
    const id = bare(key), t = title?.trim();
    if (!t) return;
    if (isPage(key)) void change(folders!.map((f) => ({ ...f, pages: f.pages.map((p) => (p.id === id ? { ...p, title: t } : p)) })), () => api.renamePage(id, t));
    else void change(withFolder(id, (f) => ({ ...f, title: t })), () => api.renameFolder(id, t));
  }
  function folderEye(f: Folder) {
    const set = (visible: boolean) => void change(withFolder(f.id, (x) => ({ ...x, visible })), () => api.setFolderVisible(f.id, visible));
    if (f.visible) set(false);
    else setConfirm({ title: 'Publish this folder?', body: `“${f.title}” and its visible pages will be shown to everyone in the Reader.`, action: 'Publish', run: () => set(true) });
  }
  function pageEye(p: Page) {
    const set = (visible: boolean) => void change(folders!.map((f) => ({ ...f, pages: f.pages.map((x) => (x.id === p.id ? { ...x, visible } : x)) })), () => api.setPageVisible(p.id, visible));
    if (p.visible) set(false);
    else setConfirm({ title: 'Publish this page?', body: `“${p.title}” will be visible to everyone in the Reader.`, action: 'Publish', run: () => set(true) });
  }
  const at = (e: MouseEvent, items: MenuItem[]) => { e.preventDefault(); e.stopPropagation(); setMenu({ x: e.clientX, y: e.clientY, items }); };
  const folderMenu = (f: Folder) => (e: MouseEvent) => at(e, [
    ...(f.parentId
      ? [{ label: 'Move out to the top', run: () => void change(folders!.map((x) => (x.id === f.id ? { ...x, parentId: null } : x)), () => api.orderFolders([...folders!.filter((x) => !x.parentId && x.id !== LOOSE).map((x) => x.id), f.id], null)) }]
      : [{ label: 'New folder inside', run: () => void addFolder(f.id) }]),
    { label: 'New page', run: () => { setOpen(f.id); void addPage(f.id); } },
    { label: 'Rename', run: () => setRenaming(fid(f.id)) },
    { label: 'Delete', run: () => setConfirm({ title: 'Delete this folder?', body: folders!.some((x) => x.parentId === f.id) ? `“${f.title}”, the folders inside it and all their pages will be removed for good.` : f.pages.length ? `“${f.title}” and its ${f.pages.length === 1 ? 'page' : f.pages.length + ' pages'} will be removed for good.` : `“${f.title}” will be removed for good.`, action: 'Delete', run: () => void change(folders!.filter((x) => x.id !== f.id && x.parentId !== f.id), () => api.deleteFolder(f.id)) }) },
  ]);
  const pageMenu = (p: Page) => (e: MouseEvent) => at(e, [
    ...(p.visible && p.changed ? [{ label: 'Publish changes', run: () => setConfirm({ title: 'Publish your changes?', body: `Readers will see “${p.title}” as it is now.`, action: 'Publish', run: () => void change(null, () => api.publishPage(p.id)) }) }] : []),
    p.visible ? { label: 'Unpublish', run: () => pageEye(p) } : p.hasAudio ? { label: 'Publish', run: () => pageEye(p) } : { label: 'Needs a recording' },
    ...(p.hasAudio ? [{ label: 'Remove recording', run: () => void change(null, () => api.removeRecording(p.id)) }] : []),
    ...(loose.includes(p) ? [] : [{ label: 'Move out of the folder', run: () => moveTo(p, LOOSE) }]),
    { label: 'Rename', run: () => setRenaming(pid(p.id)) },
    { label: 'Delete', run: () => setConfirm({ title: 'Delete this page?', body: `“${p.title}” will be removed for good.`, action: 'Delete', run: () => void change(folders!.map((f) => ({ ...f, pages: f.pages.filter((x) => x.id !== p.id) })), () => api.deletePage(p.id)) }) },
  ]);

  // a PDF dropped anywhere on the folder's space is read into it
  const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer.types).includes('Files');
  function onFileOver(e: DragEvent) { if (!hasFiles(e)) return; e.preventDefault(); setFileOver(true); }
  async function onFileDrop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault(); setFileOver(false);
    if (!current) return;
    const files = Array.from(e.dataTransfer.files);
    const pdfs = files.filter((f) => f.type === 'application/pdf' || /\.pdf$/i.test(f.name));
    if (!pdfs.length) { setProblem('Only PDFs can be dropped here for now.'); return; }
    for (const f of pdfs) { try { await api.importPdf(current.id, f); } catch (err) { setProblem((err as Error).message); } }
    await reload();
  }


  const draggedPage = dragging && isPage(dragging) ? folders.flatMap((f) => f.pages).find((p) => pid(p.id) === dragging) : null;
  const shown = imports.filter((i) => (i.state !== 'done' || i.total > 0) && !cleared.includes(i.id));

  return (
    <DndContext sensors={sensors} collisionDetection={collide} onDragStart={onDragStart} onDragEnd={onDragEnd} onDragCancel={() => setDragging(null)}>
      <div className="app">
        <nav className="side" aria-label="Documents">
          <RootRow on={!editing && current?.id === LOOSE} onOpen={() => see(LOOSE)} onMenu={(e) => at(e, [{ label: 'New page', run: () => void addPage(LOOSE) }, { label: 'New folder', run: () => void addFolder() }])} />
          <SortableContext items={loose.map((p) => pid(p.id))} strategy={verticalListSortingStrategy}>
            {loose.map((p, i) => <PageRow key={p.id} page={p} first={i === 0} on={editing === p.id} fixed={!editing && current?.id === LOOSE} editing={(!!editing || current?.id !== LOOSE) && renaming === pid(p.id)} onOpen={() => go(p.id)} onMenu={pageMenu(p)} onRenamed={(t) => renamed(pid(p.id), t)} />)}
          </SortableContext>
          <SortableContext items={tree.map((f) => fid(f.id))} strategy={verticalListSortingStrategy}>
            {tree.map((f) => (
              <Fragment key={f.id}>
                <FolderRow folder={f} on={!editing && current?.id === f.id} editing={renaming === fid(f.id)} onOpen={() => see(f.id)} onEye={() => folderEye(f)} onMenu={folderMenu(f)} onRenamed={(t) => renamed(fid(f.id), t)} />
                {pagesAfter === f.id && current!.pages.map((p) => (
                  <LeafRow key={p.id} page={p} level={current!.parentId ? 2 : 1} on={editing === p.id} onOpen={() => go(p.id)} onMenu={pageMenu(p)} />
                ))}
              </Fragment>
            ))}
          </SortableContext>
          <div className="grow" />
          {shown.map((i) => (
            <Progress key={i.id} name={i.filename} count={i.state === 'failed' ? 'Failed' : i.total ? `${i.done} of ${i.total}` : 'Reading'} part={i.total ? i.done / i.total : 0} error={i.error} />
          ))}
          <div className="foot">
            <a className="home" href={homeId ? '#/page/' + homeId : '#'} aria-label="Home page"><Logo /></a>
            <IconButton aria-label="Settings" onClick={() => { api.settings().then((r) => setSettings(r.settings.instructions), (err) => setProblem((err as Error).message)); }}>
              <Sliders />
            </IconButton>
          </div>
        </nav>

        {editing ? <Editor pageId={editing} folders={folders} onBack={() => go(null)} onOpen={go} onChanged={() => void reload()} ask={setConfirm} /> : (
        <main className={'main' + (fileOver ? ' over' : '')} onDragOver={onFileOver} onDragLeave={() => setFileOver(false)} onDrop={onFileDrop}>
          {problem && <Note>{problem}</Note>}
          {current ? (
            <>
              <h1>{current.parentId && <button type="button" className="crumb" onClick={() => setOpen(current.parentId)}>{folders.find((f) => f.id === current.parentId)?.title} /&nbsp;</button>}{current.title}</h1>
              {inside(current).length > 0 && (
                <div className="folder-cards">
                  {inside(current).map((f) => <FolderCard key={f.id} title={f.title} count={f.pages.length === 1 ? '1 page' : f.pages.length + ' pages'} dim={!f.visible} onClick={() => setOpen(f.id)} onContextMenu={folderMenu(f)} />)}
                </div>
              )}
              <div className="cells">
                <SortableContext items={current.pages.map((p) => pid(p.id))} strategy={rectSortingStrategy}>
                  {current.pages.map((p) => <PageCell key={p.id} page={p} editing={renaming === pid(p.id)} onMenu={pageMenu(p)} onRenamed={(t) => renamed(pid(p.id), t)} onAudio={(file) => void change(null, () => api.setRecording(p.id, file))} onOpen={() => go(p.id)} />)}
                </SortableContext>
                <NewCell onClick={() => void addPage()} />
              </div>
            </>
          ) : <p className="empty">Make a folder to begin.</p>}
        </main>
        )}
      </div>

      <DragOverlay dropAnimation={null}>{draggedPage && fromSide ? <Row className="lifted" icon={<PageIcon />}><span>{draggedPage.title}</span></Row> : draggedPage ? <Cell className="lifted" dim={!draggedPage.visible} recorded={draggedPage.hasAudio} waiting={draggedPage.changed} art={draggedPage.markers.map(sketchOf).find(Boolean)} name={<span className="name">{draggedPage.title}</span>} /> : null}</DragOverlay>

      {menu && <Menu at={menu} items={menu.items} onPick={() => setMenu(null)} />}
      {confirm && <Dialog confirm={confirm} close={() => setConfirm(null)} />}
      {settings != null && (
        <div className="veil" onClick={() => setSettings(null)}>
          <div className="dialog wide" role="dialog" aria-modal="true" aria-labelledby="set-t" onClick={(e) => e.stopPropagation()}>
            <h2 id="set-t">Settings</h2>
            <label className="field"><span>Instructions for the AI</span>
              <textarea className="input" rows={9} value={settings} autoFocus placeholder="How should the AI read your writing? What should it always do, or never do?" onChange={(e) => setSettings(e.target.value)} />
            </label>
            <div className="field"><span>Backup</span>
              <div className="pair">
                <a className="btn" href="/data/backup" download>Download a backup</a>
                <label className="btn">Restore from a backup<input type="file" accept=".zip,application/zip" hidden onChange={(e) => { const file = e.target.files?.[0]; e.target.value = ''; if (!file) return; setSettings(null);
                  setConfirm({ title: 'Replace everything with this backup?', body: `Every page, folder and recording in this Studio will be replaced by what is in “${file.name}”. Download a backup first if you may want this Studio's pages back.`, action: 'Replace', run: () => {
                    fetch('/data/restore', { method: 'POST', body: file }).then(async (r) => { const out = await r.json(); if (!r.ok) throw new Error(out.message); setProblem(null); await reload(); }).catch((err) => setProblem('The backup was not restored. ' + (err as Error).message));
                  } }); }} /></label>
              </div>
            </div>
            <div className="acts">
              {session.required && <Button className="left" onClick={() => void session.signOut()}>Sign out</Button>}
              <Button onClick={() => setSettings(null)}>Cancel</Button>
              <Button kind="primary" onClick={() => { const text = settings; setSettings(null); api.saveSettings(text).catch((err) => setProblem((err as Error).message)); }}>Save</Button>
            </div>
          </div>
        </div>
      )}
    </DndContext>
  );
}

