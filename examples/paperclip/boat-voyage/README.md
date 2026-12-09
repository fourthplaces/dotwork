# The Boat & The Gull — Scroll-Bound Brushwork Showcase

A single-page interactive editorial site authored in Paperclip + Dotwork Brushwork:

- **`pc/site.pc`** (`target html`) — 6-chapter scrollable editorial narrative floating over a full-bleed Brushwork stage, with pinned glass navigation, scroll progress meter, and Scrub/Flow mode toggle.
- **`pc/brushwork.pc`** (`target dotwork/brushwork`) — 6 choreographed scenes (`boat`, `boat, near`, `gull, lifting`, `gull, gliding`, `gull, skimming`, `both`) painted with 42,000+ brushstrokes from `assets/paintings/`.
- **`pc/theme.pc`** — shared midnight/gold color tokens.
- **`code/voyage-scroll.ts`** — binds scroll position and momentum directly to the mounted Brushwork stage via `ctx.controlMount` (supporting both continuous reversible Scrub and live Flow transitions).

## Export a Standalone Web Bundle

```bash
dotwork export examples/paperclip/boat-voyage -o dist/boat-voyage
```

This produces a zero-dependency static directory (`index.html`, `styles.css`, `app.js`, `dotwork-player.js`, `brushwork.dotwork`, `code/voyage-scroll.js`) ready to serve from any static host (Netlify, Cloudflare Pages, Vercel, S3, or `npx serve dist/boat-voyage`).

## Open in Dotwork Studio

```bash
dotwork dev examples/paperclip/boat-voyage
```
