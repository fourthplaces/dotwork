'use strict';
/* SET ASIDE (24 November).

   Craig: "let's park the old engine, put it into place so we don't get mixed up with it again. I don't want it
   deleted, I just want it set aside. So that we're focusing purely on the new engine."

   A page that the new engine does not draw loads this (all but film/frame.html, which is a frame inside another
   page). It says so on the page itself, in a corner, with the way to the new engine. Nothing about the page is
   changed: it plays as it did.

   The new engine is packages/particle-engine; its pages are in transition-room/, and they do not load this. */
(() => {
  const tag = document.createElement('div');
  tag.innerHTML = 'SET ASIDE &nbsp;·&nbsp; not the new engine &nbsp;·&nbsp; <a href="../transition-room/book.html" style="color:inherit">the new engine is here</a>';
  tag.style.cssText = 'position:fixed;left:0;top:0;z-index:99999;font:600 12px/1.4 ui-monospace,Menlo,monospace;color:#0b0c0f;background:#f2c53d;padding:4px 10px;border-bottom-right-radius:6px';
  const put = () => document.body.appendChild(tag);
  if (document.body) put(); else addEventListener('DOMContentLoaded', put);
})();
