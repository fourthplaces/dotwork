// The Reader: the manuscript, the paging and the library. The picture comes from
// @dotwork/particles and the pages from published files. The body of this file was
// moved as-is from the first single-file Reader.
import { loadLibrary, pieces, plain, rabbitOf } from '@dotwork/content';
import { createPicture } from '@dotwork/particles';
import { onAfter, pictureAt, playingAt, readingOf, scheduleOf } from '@dotwork/score';

loadLibrary('/graphql').then(start, function (err) {
  console.error(err);
  var fb = document.getElementById('fallback'); fb.textContent = 'This page could not be loaded. Try again in a moment.'; fb.style.display = 'flex';
});

function start(library) {
  'use strict';

  // A page is a list of rows: [text, cue]. The first row is its title.
  // It also carries the page's traced pictures and its recording.
  function rowsOf(pg) {
    // The text carries marks. Read as lines: which are read aloud, and which animations arrive on each, at which word.
    // A rabbit's line is not read: it becomes the rabbit at the foot of the page, and remembers where it leads.
    var rabbit = null, has = {};
    (pg.markers || []).forEach(function (m) { has[m.id] = !!(m.scene && (m.scene.layers || []).length); });
    pg.lines.forEach(function (ln, i) { var to = i > 0 ? rabbitOf(ln.text) : null; if (to) rabbit = to; });
    var reading = readingOf(pg.lines.map(function (ln) { return ln.text; }), function (id) { return !!has[id]; });
    var after = onAfter(reading.arrivals);          // reading by hand, a line shows the last animation to arrive on it
    var rows = reading.rows.map(function (i, row) {
      var cue = {}, base = pg.lines[i].cue; Object.keys(base).forEach(function (k) { cue[k] = base[k]; });
      if (after[row] != null) cue.picture = after[row];
      return [pg.lines[i].text, cue];
    });
    rows.rabbit = rabbit;
    rows.arrivals = reading.arrivals;
    // when each line and word is spoken, if the recording has been timed
    rows.times = pg.timings && pg.audioUrl ? reading.rows.map(function (i) { return pg.timings[i] || null; }) : null;
    rows.scenes = (pg.markers || []).filter(function (m) { return m.scene; }).map(function (m) { return { id: m.id, scene: m.scene }; });
    rows.audio = pg.audioUrl || null;
    return rows;
  }
  var PAGEK = library.home ? rowsOf(library.home) : [['Dotwork', { field: 1, stage: 1 }]];       // home: the first thing every visitor meets
  // The library: collections hold chapters, and chapters hold pages.
  var LIBRARY = library.collections.map(function (col) {
    return { id: col.id, title: col.title, chapters: col.chapters.map(function (ch) {
      return { title: ch.title, pages: ch.pages.map(function (pg) { return { id: pg.id, title: pg.title, lines: rowsOf(pg) }; }) };
    }) };
  });
  function pagesOf(col) { var out = []; col.chapters.forEach(function (ch) { ch.pages.forEach(function (pg) { out.push(pg); }); }); return out; }
  if (!LIBRARY.length) LIBRARY.push({ id: 'empty', title: 'Nothing here yet', chapters: [] });
  // pages outside any folder (other than home) are kept in a collection the library does not list; links lead to them
  if (library.pages.length) LIBRARY.push({ id: '-', title: '', hidden: true, chapters: [{ title: '', pages: library.pages.map(function (pg) { return { id: pg.id, title: pg.title, lines: rowsOf(pg) }; }) }] });
  var colIdx = 0, META = pagesOf(LIBRARY[0]), PAGES = META.map(function (m) { return m.lines; }), PAGE = PAGEK, pageIdx = -1, atHome = true;
  var picture = null, picker = document.getElementById('picker');

  var linesEl = document.getElementById('lines'), scriptEl = document.getElementById('script');
  var playBtn = document.getElementById('play'), progEl = document.getElementById('prog');
  var RING = 2 * Math.PI * 29;
  progEl.style.strokeDasharray = RING;

  var lineEls = [], wordEls = [], starts = [], durs = [], total = 0;
  // While a page plays, its clock is the time, and each picture has its place on it: when it arrives, and when each of
  // its own words is spoken. Worked out afresh whenever the lines' timings change (a recording loads, or has been timed).
  var schedule = [], driven = false;
  function plan() {
    schedule = PAGE.arrivals ? scheduleOf(PAGE.arrivals, starts.map(function (st, row) { return { start: st, dur: durs[row], words: wordEls[row] ? wordEls[row].length : 0, spoken: wordTimes && wordTimes[row] }; })) : [];
    if (picture && picture.setWords) schedule.forEach(function (cue) { picture.setWords(cue.picture, cue.words); });
  }
  var wordTimes = null;          // when each word of each line begins, when the recording has been timed
  var audio = null;              // the page's recording, when it has one
  function buildPage() {
   if (audio) { audio.pause(); audio = null; }
   if (picture) picture.setScenes(PAGE.scenes || []);
   linesEl.innerHTML = ''; lineEls = []; wordEls = []; starts = []; durs = []; total = 0; wordTimes = null;
   PAGE.forEach(function (row, i) {
    var p = document.createElement('p'), words = plain(row[0]).split(' '), spans = [];
    if (i === 0) p.className = 'title';
    pieces(row[0]).forEach(function (piece) {                  // words, and links that hold words
      var into = p;
      if (piece.to) { into = document.createElement('a'); into.href = /^https?:/i.test(piece.to) ? piece.to : '#' + piece.to; into.addEventListener('click', function (e) { e.preventDefault(); e.stopPropagation(); follow(piece.to); }); p.appendChild(into); }
      piece.text.split(/( +)/).forEach(function (w) {
        if (!w) return;
        if (w.charAt(0) === ' ') { into.appendChild(document.createTextNode(' ')); return; }
        var s = document.createElement('span'); s.className = 'w'; s.textContent = w; into.appendChild(s); spans.push(s);
      });
    });
    p.addEventListener('click', function () { seek(starts[i] + 0.01); });
    linesEl.appendChild(p);
    lineEls.push(p); wordEls.push(spans);
    // stand-in pacing until there is a recording: a calm reading speed plus a breath
    var dur = i === 0 ? 3.2 : Math.max(2.2, words.length * 0.37 + 1.1);
    starts.push(total); durs.push(dur); total += dur;
   });
   if (PAGE.audio) {
     // the lines are spread across the recording in proportion to their length, until word timings exist
     var voice = audio = new Audio(PAGE.audio), st = starts, du = durs;
     voice.preload = 'metadata';
     voice.addEventListener('loadedmetadata', function () {
       if (audio !== voice || !isFinite(voice.duration) || voice.duration <= 0) return;
       var times = PAGE.times;
       if (times && times.some(Boolean)) {
         // the recording has been timed: each line starts when its first word is spoken
         for (var q = 0; q < st.length; q++) st[q] = times[q] ? times[q].start : (q ? st[q - 1] + 0.01 : 0);
         st[0] = 0;                                              // the page is at its title from the first moment
         for (q = 0; q < st.length; q++) du[q] = Math.max(0.2, (q < st.length - 1 ? st[q + 1] : voice.duration) - st[q]);
         wordTimes = times.map(function (t) { return t ? t.words : null; });
       } else {
         var k = voice.duration / total;
         for (q = 0; q < st.length; q++) { st[q] *= k; du[q] *= k; }
       }
       total = voice.duration;
       plan();
     });
     voice.addEventListener('ended', function () { if (audio === voice) { clock = total; setPlaying(false); } });
   }
   driven = false; plan();
   var oldGo = document.getElementById('enter'); if (oldGo) oldGo.parentNode.removeChild(oldGo);
   if (atHome || PAGE.rabbit) {
     var go = document.createElement('button'); go.type = 'button'; go.id = 'enter'; go.setAttribute('aria-label', 'Step inside');
     go.innerHTML = '<svg viewBox="0 0 56.6 64.0" aria-hidden="true" fill="#fff"><path d="M38.61 3.25 L38.17 3.14 L37.68 3.47 L36.83 6.50 L36.43 7.02 L35.85 7.25 L35.41 7.13 L34.98 6.79 L31.20 2.31 L30.77 2.06 L30.47 2.06 L30.10 2.31 L29.87 2.87 L29.17 8.10 L29.17 9.55 L29.40 11.01 L30.39 13.77 L33.30 18.13 L33.61 19.00 L33.82 20.31 L33.67 21.47 L33.57 25.39 L33.13 26.84 L32.22 28.15 L30.91 29.23 L29.75 29.71 L28.88 29.89 L27.71 29.89 L22.34 29.17 L20.45 29.10 L18.85 29.17 L16.96 29.44 L13.91 30.33 L11.15 31.64 L8.39 33.67 L5.69 36.58 L4.41 38.61 L3.47 40.50 L2.52 43.55 L2.00 47.04 L2.10 48.92 L2.64 51.98 L3.20 54.01 L3.83 55.46 L4.70 56.77 L5.49 57.64 L7.52 59.03 L12.17 60.73 L14.06 60.98 L25.97 61.73 L26.39 61.67 L26.72 61.42 L27.32 60.11 L27.34 59.09 L27.86 58.47 L31.20 57.70 L33.38 57.02 L34.25 57.27 L38.17 59.80 L39.05 60.22 L43.84 60.26 L44.42 60.11 L44.96 59.53 L45.06 58.80 L44.55 57.99 L40.40 55.17 L39.81 54.01 L39.92 52.85 L43.09 48.63 L44.05 46.89 L44.98 44.57 L45.73 41.37 L45.87 39.63 L45.73 36.72 L45.94 36.14 L46.75 35.62 L49.80 35.19 L51.10 34.69 L51.79 34.17 L52.49 33.38 L53.20 32.07 L54.11 30.91 L54.30 30.33 L54.15 29.89 L52.72 28.00 L48.59 20.74 L47.76 20.04 L46.89 19.58 L46.16 19.37 L43.69 19.06 L42.97 18.83 L42.45 18.42 L42.24 17.69 L42.53 15.80 L42.53 14.49 L42.18 12.46 L39.15 4.03 Z"/></svg>';
     go.addEventListener('click', function () { if (PAGE.rabbit) follow(PAGE.rabbit); else enter(); });
     linesEl.appendChild(go);                                 // under the poem, centred beneath its last line
   }
  }
  buildPage();
  layoutScript();

  var clock = 0, playing = false, cur = -1, said = -1;
  var want = PAGE[0][1];     // what the picture should be right now

  // Reading and listening share one manuscript. While it plays, the page scrolls itself and the
  // words light up as they are spoken. While it is paused, the reader scrolls it by hand and the
  // picture follows whichever line they have reached.
  function anchorPx() { return scriptEl.clientHeight * (window.innerWidth <= window.innerHeight ? 0.17 : 0.3); }
  function layoutScript() {
    linesEl.style.paddingTop = anchorPx() + 'px'; linesEl.style.paddingBottom = '';
    var go = document.getElementById('enter');
    if (go && lineEls.length) {                 // home: scrolling stops with the last line in place and the way in below it
      var last = lineEls[lineEls.length - 1];
      var tail = go.offsetTop + go.offsetHeight - last.offsetTop;
      linesEl.style.paddingBottom = Math.max(24, scriptEl.clientHeight - anchorPx() - tail) + 'px';
    }
  }
  var steering = 0;            // until this time, the page is scrolling itself and the scroll is not the reader's
  function scrollToLine(i, instant) {
    var y = lineEls[i].offsetTop - anchorPx();
    if (!instant) steering = performance.now() + 900;
    if (instant || !scriptEl.scrollTo) scriptEl.scrollTop = y; else scriptEl.scrollTo({ top: y, behavior: 'smooth' });
  }
  scriptEl.addEventListener('scroll', function () {
    if (playing || performance.now() < steering) return;
    var y = scriptEl.scrollTop + anchorPx(), best = 0, bd = 1e9;
    for (var i = 0; i < lineEls.length; i++) { var d = Math.abs(lineEls[i].offsetTop + lineEls[i].offsetHeight * 0.3 - y - lineEls[i].offsetHeight * 0.3); if (d < bd) { bd = d; best = i; } }
    if (best !== cur) { clock = starts[best] + 0.01; updateText(); }
  });
  ['wheel', 'touchmove'].forEach(function (ev) { scriptEl.addEventListener(ev, function () { steering = 0; if (playing) setPlaying(false); }, { passive: true }); });   // a hand on the page takes over
  function showLine(i) {
    cur = i; said = -1;
    lineEls.forEach(function (p, k) { p.classList.toggle('now', k === i); p.classList.toggle('past', k < i); });
    wordEls[i].forEach(function (s) { s.classList.remove('said'); });
    if (playing) scrollToLine(i, false);
    var goBtn = document.getElementById('enter'); if (goBtn && i === PAGE.length - 1) goBtn.classList.add('on');      // the way in appears at the poem's last line
    if (typeof nextBtn !== 'undefined' && nextBtn) nextBtn.classList.toggle('ready', i === PAGE.length - 1 && !nextBtn.disabled && !playing);   // at the last line, the way on lights up
    want = PAGE[i][1];
  }
  // While it plays, a picture pinned to words waits for its first word. Reading by hand, a line shows the last picture on it.
  var wantKey = '';
  function pictureNow(i, k) {
    var list = PAGE.arrivals && PAGE.arrivals[i];
    if (!playing || !list || !list.length) { if (wantKey) { wantKey = ''; want = PAGE[i][1]; } return; }
    var key = i + ':' + k;
    if (key === wantKey) return;
    wantKey = key;
    var now = pictureAt(list, k, i > 0 && PAGE[i - 1][1].picture != null ? PAGE[i - 1][1].picture : null), on = now.picture;
    // how far the reading is through each picture's own words, for a behaviour that follows them
    if (picture && picture.setProgress) Object.keys(now.progress).forEach(function (id) { picture.setProgress(id, now.progress[id]); });
    var cue = {}, base = PAGE[i][1]; Object.keys(base).forEach(function (n) { cue[n] = base[n]; });
    cue.picture = on; want = cue;
  }
  function updateText() {
    var i = 0;
    while (i < PAGE.length - 1 && clock >= starts[i + 1]) i++;
    if (i !== cur) showLine(i);
    var n = wordEls[i].length;                       // words light up as they are spoken
    var k = Math.floor(((clock - starts[i]) / Math.max(durs[i] * 0.4, durs[i] - 0.9)) * n + 0.999);
    var spoken = wordTimes && wordTimes[i];
    if (spoken && spoken.length === n) { k = 0; while (k < n && spoken[k] <= clock + 0.05) k++; }      // timed: a word lights as it is spoken
    if (!playing) k = n;                              // reading: the whole line is lit
    k = Math.max(0, Math.min(n, k));
    if (k !== said) { for (var j = 0; j < n; j++) wordEls[i][j].classList.toggle('said', j < k); said = k; }
    pictureNow(i, k);
    progEl.style.strokeDashoffset = RING * (1 - clock / total);
  }
  function setPlaying(on) {
    if (on && clock >= total - 0.05) clock = 0;
    if (!on && clock >= total - 0.05 && nextBtn && !nextBtn.disabled) nextBtn.classList.add('ready');   // the page is over: point to the next one
    else if (on && nextBtn) nextBtn.classList.remove('ready');
    playing = on; said = -1;
    if (audio) {
      if (on) { if (Math.abs(audio.currentTime - clock) > 0.25) audio.currentTime = clock; var went = audio.play(); if (went && went.catch) went.catch(function () {}); }
      else audio.pause();
    }
    document.body.classList.toggle('reading', !on);
    if (on && cur >= 0) scrollToLine(cur, false);
    playBtn.classList.toggle('playing', on);
    playBtn.setAttribute('aria-label', on ? 'Pause' : 'Play');
  }
  function seek(sec) { clock = Math.max(0, Math.min(total, sec)); if (audio) audio.currentTime = clock; updateText(); if (cur >= 0) scrollToLine(cur, false); }
  playBtn.addEventListener('click', function () { setPlaying(!playing); });

  // ---------- paging ----------
  var prevBtn = document.getElementById('prev'), nextBtn = document.getElementById('next');
  function goPage(i) {
    if (i < 0 && !atHome) { goHome(); return; }
    if (i < 0 || i >= PAGES.length || i === pageIdx) return;
    setPlaying(false);
    scriptEl.style.opacity = 0;
    setTimeout(function () {
      atHome = false; pageIdx = i; PAGE = PAGES[i]; buildPage(); layoutScript(); scriptEl.scrollTop = 0; clock = 0; cur = -1; said = -1; updateText(); updatePager(); savePlace();
      scriptEl.style.opacity = 1;
    }, 800);
  }
  function goHome() {
    setPlaying(false); scriptEl.style.opacity = 0;
    try { history.replaceState(null, '', location.pathname + location.search); } catch (e) {}
    setTimeout(function () {
      atHome = true; pageIdx = -1; PAGE = PAGEK; buildPage(); layoutScript(); scriptEl.scrollTop = 0; clock = 0; cur = -1; said = -1; updateText(); updatePager();
      scriptEl.style.opacity = 1;
    }, 800);
  }
  // Going in: the picture carries you into the orb, and the book opens where you left it (or at its first page).
  var resume = { ci: 0, i: 0 }, diving = false;
  function enter(to) {
    if (diving || !atHome) return;
    diving = true; setPlaying(false); if (picture) picture.setDive(1); scriptEl.style.opacity = 0; var g0 = document.getElementById('enter'); if (g0) g0.classList.remove('on'); if (want.stage < 1) want = { field: 1, stage: 1 };
    setTimeout(function () { if (to) to(); else openPage(resume.ci, resume.i); }, 900);
    setTimeout(function () { if (picture) picture.setDive(0); diving = false; }, 1800);
  }
  // A link or a rabbit leads somewhere: a web address, a collection, a page, or the library.
  function follow(to) {
    if (/^https?:/i.test(to)) { window.open(to, '_blank', 'noopener'); return; }
    var path = to.replace(/^\/+/, '').replace(/\/+$/, ''), parts = path.split('/');
    if (path === 'collections') { setShelf(true); showLibrary(); return; }
    var spot = parts.length > 1 ? placeOf(path) : null;
    if (!spot && parts.length === 1) {
      // a collection opens where the reader left it, or at its first page
      LIBRARY.forEach(function (col, ci) { var n = pagesOf(col).length; if (!col.hidden && col.id === parts[0] && n) spot = { ci: ci, i: resume.ci === ci ? Math.min(resume.i, n - 1) : 0 }; });
      if (!spot) spot = placeOf('-/' + parts[0]);
    }
    if (!spot) return;
    if (atHome) enter(function () { openPage(spot.ci, spot.i); }); else openPage(spot.ci, spot.i);
  }
  function updatePager() {
    document.body.classList.toggle('home', atHome);
    prevBtn.disabled = false; nextBtn.disabled = pageIdx === PAGES.length - 1;
    nextBtn.classList.remove('ready');
  }
  // ---------- the library and each collection's contents ----------
  var shelf = document.getElementById('shelf'), shelfBody = document.getElementById('shelfBody'), logoEl = document.getElementById('logo');
  function el(tag, cls, text) { var e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
  function swap(fn) {                           // fade the old list out, then the new one in
    shelfBody.classList.add('out');
    setTimeout(function () { fn(); shelfBody.classList.remove('out'); }, 600);
  }
  function showLibrary() {
    shelfBody.innerHTML = '';
    shelfBody.appendChild(el('span', 'lab', 'Library'));
    LIBRARY.forEach(function (col, ci) {
      if (col.hidden) return;
      var n = pagesOf(col).length, b = el('button', 'item' + (ci === colIdx ? ' here' : ''), col.title);
      b.type = 'button';
      b.appendChild(el('span', 'sub', n === 0 ? 'Nothing here yet' : n === 1 ? '1 page' : n + ' pages'));
      b.addEventListener('click', function () { swap(function () { showContents(ci); }); });
      shelfBody.appendChild(b);
    });
  }
  function showContents(ci) {
    var col = LIBRARY[ci], k = 0;
    shelfBody.innerHTML = '';
    var back = el('button', 'lab', '\u2039 Library'); back.type = 'button'; back.addEventListener('click', function () { swap(showLibrary); }); shelfBody.appendChild(back);
    shelfBody.appendChild(el('div', 'head', col.title));
    if (!pagesOf(col).length) shelfBody.appendChild(el('p', 'empty', 'Nothing here yet.'));
    col.chapters.forEach(function (ch) {
      if (ch.title) shelfBody.appendChild(el('h3', '', ch.title));
      ch.pages.forEach(function (pg) {
        var i = k++, b = el('button', 'item page' + (ci === colIdx && i === pageIdx ? ' here' : ''), pg.title);
        b.type = 'button';
        b.addEventListener('click', function () { openPage(ci, i); setShelf(false); });
        shelfBody.appendChild(b);
      });
    });
  }
  function setShelf(on) {
    shelf.classList.toggle('on', on); document.body.classList.toggle('shelved', on); logoEl.setAttribute('aria-expanded', on ? 'true' : 'false');
    if (on) { setPlaying(false); if (LIBRARY[colIdx].hidden) showLibrary(); else showContents(colIdx); }
  }
  function openPage(ci, i) {
    if (ci !== colIdx || atHome) { colIdx = ci; META = pagesOf(LIBRARY[ci]); PAGES = META.map(function (m) { return m.lines; }); pageIdx = -1; }
    goPage(i);
  }
  // every page has an address, #/book/page, so it can be linked to and so reloading stays put
  function savePlace() {
    var place = LIBRARY[colIdx].id + '/' + META[pageIdx].id;
    if (!LIBRARY[colIdx].hidden) try { localStorage.setItem('fl-place', place); } catch (e) {}
    try { history.replaceState(null, '', '#/' + place); } catch (e) {}
  }
  function placeOf(text) {
    var parts = (text || '').split('/'), found = null;
    LIBRARY.forEach(function (col, ci) { if (col.id === parts[0]) pagesOf(col).forEach(function (pg, i) { if (pg.id === parts[1]) found = { ci: ci, i: i }; }); });
    return found;
  }
  logoEl.addEventListener('click', function () { setShelf(!shelf.classList.contains('on')); if (logoEl.blur) logoEl.blur(); });   // no focus ring left behind after a tap
  logoEl.addEventListener('keydown', function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setShelf(!shelf.classList.contains('on')); } });
  shelf.addEventListener('click', function (e) { if (e.target === shelf) setShelf(false); });

  prevBtn.addEventListener('click', function () { goPage(pageIdx - 1); });
  nextBtn.addEventListener('click', function () { goPage(pageIdx + 1); });
  updatePager();
  // remember the page you were last on: stepping inside from home returns you there
  try { resume = placeOf(localStorage.getItem('fl-place')) || resume; } catch (e) {}
  // arriving by a page's address opens that page, skipping the home poem
  var linked = location.hash.indexOf('#/') === 0 ? placeOf(location.hash.slice(2)) : null;
  if (linked) openPage(linked.ci, linked.i);

  window.addEventListener('keydown', function (e) {
    if (e.key === ' ') { e.preventDefault(); if (!atHome) setPlaying(!playing); }
    else if (e.key === 'ArrowDown' && cur < PAGE.length - 1) seek(starts[cur + 1] + 0.01);
    else if (e.key === 'ArrowUp' && cur > 0) seek(starts[cur - 1] + 0.01);
    else if (e.key === 'ArrowRight' || e.key === 'PageDown') goPage(pageIdx + 1);
    else if (e.key === 'ArrowLeft' || e.key === 'PageUp') goPage(pageIdx - 1);
    else if ((e.key === 'f' || e.key === 'F') && picture) picture.setFull(!picture.isFull());
    else if (e.key === 'Escape' && shelf.classList.contains('on')) setShelf(false);
    else if (e.key === 'Escape' && picture && picture.isFull()) picture.setFull(false);
    else if (e.key === 'l' || e.key === 'L') setShelf(!shelf.classList.contains('on'));
    else if (e.key === 'v' || e.key === 'V') picker.classList.toggle('on');
    else if ((e.key === 's' || e.key === 'S') && picker.classList.contains('on') && picture) picture.shuffle();
  });

  // =====================================================================
  // The picture
  // =====================================================================
  var cur0 = -1;
  function curLine() { var i = 0; while (i < PAGE.length - 1 && clock >= starts[i + 1]) i++; return i; }
  // Playing, every picture is held at its exact moment on the page's clock: seeking back or forward lands on what the
  // picture was doing then. Reading by hand there is no clock to follow, so each picture runs by itself from where it was.
  function conduct() {
    if (!picture || !picture.setTime || !schedule.length) return;
    if (playing) { playingAt(schedule, clock).forEach(function (p) { picture.setTime(p.picture, p.t, p.left); }); driven = true; }
    else if (driven) { schedule.forEach(function (cue) { picture.setTime(cue.picture); }); driven = false; }
  }
  function advance(dt) {
    if (playing) {
      if (audio && !audio.paused) clock = audio.currentTime;        // the voice keeps the time
      else clock += dt;
      if (clock >= total) { clock = total; setPlaying(false); }
    }
    updateText();
    conduct();
  }
  picture = createPicture({
    canvas: document.getElementById('stage'),
    picker: picker,
    frame: function (dt) { advance(dt); return want; },          // the picture follows the manuscript
    onTap: function () { if (atHome) { if (PAGE.rabbit) follow(PAGE.rabbit); else enter(); } else picture.setFull(!picture.isFull()); },
    onFull: function (on) { document.body.classList.toggle('full', on); },
    onBeforeResize: function () { cur0 = curLine(); },
    onResize: function () { layoutScript(); if (cur0 >= 0) { showLine(cur0); scrollToLine(cur0, true); } }
  });
  if (!picture) {
    document.getElementById('fallback').style.display = 'flex';
    // the manuscript still works without the picture
    var lastT = performance.now();
    (function tick(now) { var dt = Math.min(0.1, (now - lastT) / 1000); lastT = now; advance(dt); requestAnimationFrame(tick); })(lastT);
    return;
  }
  picture.setScenes(PAGE.scenes || []);
  updateText();
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { layoutScript(); scrollToLine(curLine(), true); });

  // Hooks for the recording: the loudness of the voice (0..1), and a way to jump in time.
  window.setVoiceEnergy = picture.setVoice;
  plan();
  window.__want = function () { return want; };
  window.__pictures = function () { return playingAt(schedule, clock); };      // where each picture is on its own clock right now
  window.__seek = seek; window.__play = setPlaying; window.__starts = starts; window.__edge = picture.edge;
}
