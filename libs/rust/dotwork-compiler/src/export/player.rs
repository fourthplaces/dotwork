//! `dotwork export --target web` (docs/export-and-player-api.md, sections 1.3 and 3.4): a static
//! folder of sibling files. `index.html` mounts one `<dotwork-canvas>` per artwork, `dotwork-player.js`
//! is the player (written once, shared by every artwork), and each artwork is its own `<name>.dotwork`
//! of pure data. The player is never put inside a bundle. Its bytes come from the caller (the
//! `@dotwork/player` build): this crate has no player of its own to write.

use std::path::Path;

use crate::export::container::{Container, PackedBundle};
use crate::export::error::{ExportError, Result};
use crate::export::files::Staging;
use crate::export::hash::content_hash;

/// The player's file name in a web export.
pub const PLAYER_FILE: &str = "dotwork-player.js";

/// One artwork of a web export.
pub struct Artwork<'a> {
    /// The file stem: `currents` -> `currents.dotwork`. Letters, digits, `-`, `_` and `.`, not starting
    /// with `.`.
    pub name: &'a str,
    pub bundle: &'a PackedBundle,
    pub container: Container,
}

fn is_file_stem(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Text for an HTML attribute value or element content.
pub fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The page: the player as a module script, then one canvas per artwork.
pub fn index_html(title: &str, artworks: &[Artwork<'_>]) -> String {
    let mut canvases = String::new();
    for art in artworks {
        canvases.push_str(&format!(
            "  <dotwork-canvas src=\"./{}.dotwork\"></dotwork-canvas>\n",
            html_escape(art.name)
        ));
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n  <title>{}</title>\n  <script type=\"module\" src=\"./{PLAYER_FILE}\"></script>\n</head>\n<body>\n{canvases}</body>\n</html>\n",
        html_escape(title)
    )
}

/// Writes `index.html`, `dotwork-player.js` and each `<name>.dotwork` into a new or empty folder,
/// atomically. Returns the files, sorted.
pub fn web_player(destination: &Path, title: &str, player_js: &[u8], artworks: &[Artwork<'_>]) -> Result<Vec<String>> {
    if artworks.is_empty() {
        return Err(ExportError::Refused("A web export needs at least one artwork.".to_string()));
    }
    if player_js.is_empty() {
        return Err(ExportError::Refused(format!("{PLAYER_FILE} is empty; give the built @dotwork/player.")));
    }
    let player_hash = content_hash(player_js);
    let mut staging = Staging::new(destination)?;
    for art in artworks {
        if !is_file_stem(art.name) {
            return Err(ExportError::Refused(format!(
                "\"{}\" isn't an artwork file name: use letters, digits, -, _ and . (not first).",
                art.name.escape_debug()
            )));
        }
        let file = format!("{}.dotwork", art.name);
        if staging.has(&file) {
            return Err(ExportError::Refused(format!("Two artworks are both named \"{}\".", art.name)));
        }
        if art.bundle.bundle.baked.assets.values().any(|asset| asset.hash == player_hash) {
            return Err(ExportError::Refused(format!(
                "{file} carries the player as an asset; a .dotwork is data only."
            )));
        }
        staging.write(&file, &art.bundle.to_bytes(art.container)?)?;
    }
    staging.write(PLAYER_FILE, player_js)?;
    staging.write("index.html", index_html(title, artworks).as_bytes())?;
    staging.commit()
}
