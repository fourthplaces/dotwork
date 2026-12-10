use std::path::Path;

use paperclip::{DotworkProjectConfig, FsAssetResolver, PcGraph};
use paperclip_html::{emit_html_preview, lower_html_css_with_options, HtmlLowerOptions};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pc_path = Path::new(&args[1]);
    let graph = PcGraph::load_fs(pc_path).expect("load");
    let cfg = DotworkProjectConfig::load(pc_path);
    let resolver = FsAssetResolver::inline_all(&cfg.root_dir);
    let global_styles: Vec<String> = cfg
        .paperclip
        .global_styles
        .iter()
        .map(|entry| {
            if paperclip::is_external_or_data_url(entry) {
                entry.clone()
            } else {
                let p = cfg.resolve_path(entry);
                std::fs::read_to_string(&p).unwrap_or_else(|_| entry.clone())
            }
        })
        .collect();
    let opts = HtmlLowerOptions {
        asset_resolver: &resolver,
        extra_fonts: &cfg.paperclip.fonts,
        global_styles: &global_styles,
        token_prefix: cfg.paperclip.token_prefix.as_deref(),
        emit_imported_tokens: true,
        emit_imported_component_css: true,
        css_mode: cfg.paperclip.css_mode,
        ..HtmlLowerOptions::default()
    };
    let out = lower_html_css_with_options(&graph, &opts).expect("lower");
    let html = emit_html_preview(&out, "preview");
    std::fs::write(&args[2], html).unwrap();
}
