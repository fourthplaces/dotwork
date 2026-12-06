fn main() {
    let a: Vec<String> = std::env::args().collect();
    let graph = paperclip::PcGraph::load_fs(std::path::Path::new(&a[1])).expect("load");
    let out = paperclip_html::lower_html_css(&graph).expect("lower");
    let html = paperclip_html::emit_html_preview(&out, "preview");
    std::fs::write(&a[2], html).unwrap();
}
