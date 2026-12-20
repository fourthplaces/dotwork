use super::*;

/// Emit a self-contained HTML preview document with default [`MountCodegen`].
pub fn emit_html_preview(output: &HtmlCssOutput, title: &str) -> String {
    emit_html_preview_with(output, title, &MountCodegen::default())
}

/// Emit a self-contained HTML preview document with custom cross-target [`MountCodegen`].
pub fn emit_html_preview_with(
    output: &HtmlCssOutput,
    title: &str,
    mount: &MountCodegen,
) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(title)));
    let mut needs_google_preconnect = false;
    for font in &output.fonts {
        if let Some(ref href) = font.stylesheet {
            if href.contains("fonts.googleapis.com") {
                needs_google_preconnect = true;
            }
        }
    }
    if needs_google_preconnect {
        out.push_str("  <link rel=\"preconnect\" href=\"https://fonts.googleapis.com\" />\n");
        out.push_str("  <link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin />\n");
    }
    for font in &output.fonts {
        if let Some(ref href) = font.stylesheet {
            out.push_str(&format!(
                "  <link rel=\"stylesheet\" href=\"{}\" />\n",
                escape_html(href)
            ));
        }
    }
    for gs in &output.global_styles {
        if is_external_or_data_url(gs) {
            out.push_str(&format!(
                "  <link rel=\"stylesheet\" href=\"{}\" />\n",
                escape_html(gs)
            ));
        }
    }
    out.push_str("  <style>\n");
    for font in &output.fonts {
        if let Some(ref rule) = font.css_rule {
            if !output.css.contains(rule.as_str()) {
                out.push_str(&escape_style_text(rule));
                out.push('\n');
            }
        }
    }
    for gs in &output.global_styles {
        if !is_external_or_data_url(gs) {
            out.push_str(&escape_style_text(gs));
            out.push('\n');
        }
    }
    out.push_str("    body { margin: 0; background: #0a0a0c; color: #f5f5f7; font-family: system-ui, sans-serif; padding: 32px; display: flex; flex-wrap: wrap; gap: 24px; }\n");
    out.push_str(&escape_style_text(&output.css));
    out.push_str("  </style>\n</head>\n<body>\n");
    if output.frames.is_empty() {
        for comp in &output.components {
            write_html_node(&mut out, &comp.root, 1, mount);
        }
    } else {
        for (_, node) in &output.frames {
            write_html_node(&mut out, node, 1, mount);
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

/// Render a self-contained, zero-network HTML variant-matrix contact sheet for headless Chrome
/// visual verification (`T61`): every [`paperclip::MatrixCase`] renders inside an exact-width
/// `<iframe srcdoc="...">` so real `@media` / `@container` queries, `[data-pc-variant~="..."]`
/// themes, component variant classes (`v-<state>`), and `dir="rtl"` evaluate faithfully.
///
/// An inline measurement script audits every tile's real browser layout (`horizontalOverflow`,
/// `clippedNodes`, `smallTouchTargets`, `zeroSize`, `contentHeight`) and writes structured JSON
/// into `<script id="dw-matrix-report" type="application/json">`.
pub fn emit_html_matrix_sheet(
    output: &HtmlCssOutput,
    cases: &[paperclip::MatrixCase],
    title: &str,
) -> (String, u32, u32) {
    let mount = MountCodegen::default();
    let max_tile_w = cases
        .iter()
        .map(|c| c.viewport_width)
        .max()
        .unwrap_or(720)
        .clamp(390, 1400);
    let cols: u32 = if cases.len() <= 1 || max_tile_w >= 1100 { 1 } else { 2 };
    let sheet_w = (cols * (max_tile_w + 24) + 32).min(2200);
    let max_tile_h = cases
        .iter()
        .map(|c| c.viewport_height)
        .max()
        .unwrap_or(420)
        .clamp(320, 1000);
    let rows = (cases.len() as u32).div_ceil(cols).max(1);
    let sheet_h = (rows * (max_tile_h + 64) + 96).clamp(480, 4200);

    let mut out = String::with_capacity(16_384);
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(title)));
    out.push_str(
        r#"  <style>
    * { box-sizing: border-box; }
    body { margin: 0; padding: 16px; background: #090b10; color: #e2e8f0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }
    .dw-header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 14px; padding-bottom: 10px; border-bottom: 1px solid #1e293b; }
    .dw-title { font-size: 14px; font-weight: 600; letter-spacing: 0.01em; color: #f8fafc; }
    .dw-meta { font-size: 12px; color: #94a3b8; }
    .dw-grid { display: flex; flex-wrap: wrap; gap: 16px; align-items: flex-start; }
    .dw-tile { background: #111520; border: 1px solid #1e293b; border-radius: 10px; overflow: hidden; display: inline-flex; flex-direction: column; }
    .dw-tile-bar { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 7px 10px; background: #161b28; border-bottom: 1px solid #1e293b; font-size: 11px; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; color: #cbd5e1; }
    .dw-badge { padding: 2px 6px; border-radius: 999px; font-size: 10px; font-weight: 700; letter-spacing: 0.03em; }
    .dw-badge-ok { background: #064e3b; color: #6ee7b7; }
    .dw-badge-warn { background: #7f1d1d; color: #fecaca; }
    .dw-frame { border: 0; display: block; background: transparent; }
  </style>
</head>
<body>
"#,
    );
    out.push_str(&format!(
        "  <header class=\"dw-header\"><span class=\"dw-title\">{}</span><span class=\"dw-meta\">{} state(s)</span></header>\n  <main class=\"dw-grid\">\n",
        escape_html(title),
        cases.len()
    ));

    for case in cases {
        let Some(comp) = output
            .components
            .iter()
            .find(|c| c.name == case.component)
            .or_else(|| output.components.first())
        else {
            continue;
        };
        let is_light = case.theme_variants.iter().any(|v| v == "light");
        let tile_bg = if is_light { "#eef2f6" } else { "#0b0f17" };
        let tile_fg = if is_light { "#0f172a" } else { "#f8fafc" };
        let variant_attr = if case.theme_variants.is_empty() {
            String::new()
        } else {
            format!(
                " data-pc-variant=\"{}\"",
                escape_html(&case.theme_variants.join(" "))
            )
        };
        let dir_attr = if case.rtl { " dir=\"rtl\"" } else { "" };

        let mut extra_classes: Vec<String> = case
            .component_variants
            .iter()
            .map(|v| format!("v-{v}"))
            .collect();
        if case.high_contrast {
            extra_classes.push("v-highContrast".to_string());
        }
        let force_dialog_open = case.component_variants.iter().any(|v| v == "open");

        let zoom_css = if case.font_scale_percent != 100 && case.font_scale_percent > 0 {
            format!("zoom:{:.2};", case.font_scale_percent as f64 / 100.0)
        } else {
            String::new()
        };
        let fuzz_attr = match case.text_fuzz_mode.as_deref() {
            Some(mode) => format!(" data-fuzz=\"{}\"", escape_html(mode)),
            None => String::new(),
        };

        let body_pad = if case.has_explicit_frame { "0" } else { "16px" };
        let mut inner = String::with_capacity(4_096);
        inner.push_str(&format!(
            "<!doctype html><html lang=\"en\"{variant_attr}{dir_attr}><head><meta charset=\"utf-8\" /><style>*{{box-sizing:border-box;}}html,body{{margin:0;padding:{body_pad};background:{tile_bg};color:{tile_fg};font-family:-apple-system,BlinkMacSystemFont,sans-serif;overflow-x:visible;{zoom_css}}}dialog[open]{{position:static;margin:0;}}</style><style>"
        ));
        for font in &output.fonts {
            if let Some(ref rule) = font.css_rule {
                if !output.css.contains(rule.as_str()) {
                    inner.push_str(&escape_style_text(rule));
                }
            }
        }
        for gs in &output.global_styles {
            if !is_external_or_data_url(gs) {
                inner.push_str(&escape_style_text(gs));
            }
        }
        inner.push_str(&escape_style_text(&output.css));
        inner.push_str("</style></head><body><div id=\"dw-root\">");
        write_html_node_with_root_overrides(
            &mut inner,
            &comp.root,
            0,
            &mount,
            &extra_classes,
            force_dialog_open,
        );
        inner.push_str("</div></body></html>");

        out.push_str(&format!(
            "    <section class=\"dw-tile\" data-case-id=\"{}\" data-component=\"{}\" data-label=\"{}\" data-width=\"{}\" data-height=\"{}\"{fuzz_attr}>\n",
            escape_html(&case.id),
            escape_html(&case.component),
            escape_html(&case.label),
            case.viewport_width,
            case.viewport_height
        ));
        out.push_str(&format!(
            "      <div class=\"dw-tile-bar\"><span>{}</span><span class=\"dw-badge dw-badge-ok\" data-badge>OK</span></div>\n",
            escape_html(&case.label)
        ));
        out.push_str(&format!(
            "      <iframe class=\"dw-frame\" width=\"{}\" height=\"{}\" srcdoc=\"{}\"></iframe>\n    </section>\n",
            case.viewport_width,
            case.viewport_height.clamp(240, 1000),
            escape_html(&inner)
        ));
    }

    out.push_str(
        r#"  </main>
  <script>
  (function() {
    function auditAll() {
      var tiles = Array.prototype.slice.call(document.querySelectorAll('.dw-tile'));
      var results = [];
      for (var i = 0; i < tiles.length; i++) {
        var tile = tiles[i];
        var iframe = tile.querySelector('iframe');
        var badge = tile.querySelector('[data-badge]');
        var id = tile.getAttribute('data-case-id') || '';
        var comp = tile.getAttribute('data-component') || '';
        var label = tile.getAttribute('data-label') || '';
        var vw = parseInt(tile.getAttribute('data-width') || '720', 10);
        var vh = parseInt(tile.getAttribute('data-height') || '420', 10);
        var item = {
          id: id,
          component: comp,
          label: label,
          viewportWidth: vw,
          contentHeight: 0,
          horizontalOverflow: false,
          overflowPx: 0,
          verticalClipped: false,
          zeroSize: false,
          clippedNodes: [],
          smallTouchTargets: [],
          overflowNodeIds: [],
          smallTouchNodeIds: [],
          lowContrastNodes: [],
          missingAccessibleNames: [],
          complexBgTextNodes: [],
          passed: true
        };
        try {
          var doc = iframe && iframe.contentDocument;
          if (doc && doc.body) {
            var fuzzMode = tile.getAttribute('data-fuzz') || '';
            var root = doc.getElementById('dw-root') || doc.body;
            if (fuzzMode) {
              var walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT, null);
              var tn;
              var tIdx = 0;
              var deWords = [
                'Geschwindigkeitsbegrenzungsüberschreitung',
                'Echtzeit-Sprachstudio-Telemetrieüberwachung',
                'Systemkonfigurationsaktualisierung erforderlich',
                'Verbindungswiederherstellungsmechanismus aktiv',
                'Sitzungsprotokoll-Exportbestätigung'
              ];
              var arWords = [
                'وحدة التحكم الصوتية الفورية',
                'مراقبة زمن الاستجابة المباشر',
                'تحديث إعدادات النظام النشط',
                'تصدير السجل الكامل للجلسة',
                'إيقاف الجلسة مؤقتاً'
              ];
              while ((tn = walker.nextNode())) {
                var cur = (tn.nodeValue || '').trim();
                if (!cur) continue;
                if (fuzzMode === 'german_2x') {
                  tn.nodeValue = cur.length > 14 ? deWords[tIdx % deWords.length] + ' · ' + cur : deWords[tIdx % deWords.length];
                } else if (fuzzMode === 'arabic_rtl') {
                  tn.nodeValue = arWords[tIdx % arWords.length];
                }
                tIdx++;
              }
            }
            var first = root.firstElementChild;
            var rootRect = root.getBoundingClientRect();
            var h = Math.ceil(Math.max(rootRect.height + (vh >= 500 ? 0 : 32), 96));
            iframe.style.height = Math.min(Math.max(h, vh, 96), 1100) + 'px';
            item.contentHeight = h;

            var sw = doc.documentElement.scrollWidth;
            if (sw > vw + 2) {
              item.horizontalOverflow = true;
              item.overflowPx = sw - vw;
            }
            if (first) {
              var fr = first.getBoundingClientRect();
              if (fr.width < 1 || fr.height < 1) {
                item.zeroSize = true;
              }
              var fcs = doc.defaultView.getComputedStyle(first);
              if ((fcs.overflowY === 'hidden' || fcs.overflowY === 'clip') && first.scrollHeight > first.clientHeight + 4 && first.clientHeight > 0) {
                item.verticalClipped = true;
              }
            } else {
              item.zeroSize = true;
            }

            var minHit = vw >= 960 ? 24 : 43.5;
            var all = root.querySelectorAll('*');
            for (var j = 0; j < all.length; j++) {
              var el = all[j];
              var cs = doc.defaultView.getComputedStyle(el);
              if (cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity || '1') === 0) continue;
              var r = el.getBoundingClientRect();
              var pcId = el.getAttribute('data-pc-id') || '';
              if (r.right > vw + 2 && r.width > 0) {
                item.horizontalOverflow = true;
                item.overflowPx = Math.max(item.overflowPx, Math.ceil(r.right - vw));
                if (pcId && item.overflowNodeIds.indexOf(pcId) === -1 && item.overflowNodeIds.length < 32) {
                  item.overflowNodeIds.push(pcId);
                }
              }
              if ((cs.overflowX === 'hidden' || cs.overflowX === 'clip') && el.scrollWidth > el.clientWidth + 3 && el.clientWidth > 0) {
                if (item.clippedNodes.length < 5) {
                  item.clippedNodes.push(el.tagName.toLowerCase() + ': "' + (el.textContent || '').trim().slice(0, 32) + '"');
                }
                if (pcId && item.overflowNodeIds.indexOf(pcId) === -1 && item.overflowNodeIds.length < 32) {
                  item.overflowNodeIds.push(pcId);
                }
              }
              var tag = el.tagName.toLowerCase();
              var role = el.getAttribute('role') || '';
              var interactive = tag === 'button' || tag === 'input' || tag === 'select' || tag === 'textarea' || (tag === 'a' && el.hasAttribute('href')) || role === 'button' || role === 'tab' || role === 'menuitem';
              if (interactive && r.width > 0 && r.height > 0 && (r.width < minHit || r.height < minHit)) {
                if (item.smallTouchTargets.length < 5) {
                  item.smallTouchTargets.push({
                    tag: tag,
                    text: (el.textContent || el.getAttribute('aria-label') || '').trim().slice(0, 28),
                    width: Math.round(r.width),
                    height: Math.round(r.height)
                  });
                }
                if (pcId && item.smallTouchNodeIds.indexOf(pcId) === -1 && item.smallTouchNodeIds.length < 32) {
                  item.smallTouchNodeIds.push(pcId);
                }
              }
              if (interactive && !el.disabled && el.getAttribute('aria-disabled') !== 'true' && el.getAttribute('aria-hidden') !== 'true' && r.width > 0 && r.height > 0) {
                var aName = (el.getAttribute('aria-label') || el.getAttribute('title') || el.textContent || '').trim();
                if (!aName && (tag === 'input' || tag === 'textarea')) {
                  aName = (el.getAttribute('placeholder') || '').trim();
                }
                if (!aName && item.missingAccessibleNames.length < 5) {
                  item.missingAccessibleNames.push({ tag: tag, pcId: pcId });
                }
              }
              // Rendered text readability audit (cross-component slots, translucent layers & complex media surfaces)
              if (r.width > 2 && r.height > 2 && !el.disabled && el.getAttribute('aria-disabled') !== 'true' && el.getAttribute('aria-hidden') !== 'true') {
                var directText = '';
                for (var cn = 0; cn < el.childNodes.length; cn++) {
                  if (el.childNodes[cn].nodeType === 3) directText += el.childNodes[cn].nodeValue || '';
                }
                directText = directText.trim();
                if (directText.length > 0 && (item.lowContrastNodes.length < 8 || item.complexBgTextNodes.length < 16)) {
                  var parseRgba = function(str) {
                    var m = (str || '').match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/);
                    if (!m) return null;
                    return [parseFloat(m[1]) / 255, parseFloat(m[2]) / 255, parseFloat(m[3]) / 255, m[4] !== undefined ? parseFloat(m[4]) : 1];
                  };
                  var over = function(f, b) {
                    var oa = f[3] + b[3] * (1 - f[3]);
                    if (oa <= 1e-6) return [0, 0, 0, 0];
                    return [(f[0]*f[3] + b[0]*b[3]*(1-f[3]))/oa, (f[1]*f[3] + b[1]*b[3]*(1-f[3]))/oa, (f[2]*f[3] + b[2]*b[3]*(1-f[3]))/oa, oa];
                  };
                  var fg = parseRgba(cs.color);
                  if (fg && fg[3] > 0.01) {
                    var effOpacity = 1;
                    var layers = [];
                    var complexBg = false;
                    var cur = el;
                    while (cur && cur.nodeType === 1) {
                      var ccs = doc.defaultView.getComputedStyle(cur);
                      effOpacity *= parseFloat(ccs.opacity || '1');
                      if (ccs.backgroundImage && ccs.backgroundImage !== 'none') complexBg = true;
                      if ((ccs.backdropFilter && ccs.backdropFilter !== 'none') || (ccs.mixBlendMode && ccs.mixBlendMode !== 'normal')) complexBg = true;
                      var bgc = parseRgba(ccs.backgroundColor);
                      if (bgc && bgc[3] > 0.005) layers.push(bgc);
                      if (bgc && bgc[3] >= 0.995) break;
                      cur = cur.parentElement;
                    }
                    if (effOpacity > 0.05) {
                      var effFg = [fg[0], fg[1], fg[2], fg[3] * effOpacity];
                      var fpx = parseFloat(cs.fontSize || '14') || 14;
                      var fw = parseInt(cs.fontWeight || '400', 10) || 400;
                      if (complexBg) {
                        if (item.complexBgTextNodes.length < 16) {
                          var ifr = iframe.getBoundingClientRect();
                          item.complexBgTextNodes.push({
                            pcId: pcId,
                            text: directText.slice(0, 32),
                            fg: [Math.round(effFg[0]*255), Math.round(effFg[1]*255), Math.round(effFg[2]*255), Math.round(effFg[3]*1000)/1000],
                            fontSize: Math.round(fpx * 10) / 10,
                            fontWeight: fw,
                            rect: {
                              x: Math.round(ifr.left + r.left),
                              y: Math.round(ifr.top + r.top),
                              w: Math.round(r.width),
                              h: Math.round(r.height)
                            }
                          });
                        }
                      } else if (layers.length > 0) {
                        var bgAcc = [1, 1, 1, 1];
                        for (var li = layers.length - 1; li >= 0; li--) bgAcc = over(layers[li], bgAcc);
                        var cf = over(effFg, bgAcc);
                        var lin = function(c) { return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
                        var l1 = 0.2126*lin(cf[0]) + 0.7152*lin(cf[1]) + 0.0722*lin(cf[2]);
                        var l2 = 0.2126*lin(bgAcc[0]) + 0.7152*lin(bgAcc[1]) + 0.0722*lin(bgAcc[2]);
                        var ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
                        var isLarge = fpx >= 18.66 || (fpx >= 14 && fw >= 700);
                        var minRatio = isLarge ? 3.0 : 4.5;
                        if (ratio < minRatio && item.lowContrastNodes.length < 8) {
                          item.lowContrastNodes.push({
                            pcId: pcId,
                            text: directText.slice(0, 32),
                            contrastRatio: Math.round(ratio * 100) / 100,
                            requiredRatio: minRatio,
                            fontSize: Math.round(fpx * 10) / 10,
                            fontWeight: fw
                          });
                        }
                      }
                    }
                  }
                }
              }
            }
          }
        } catch (e) {
          item.passed = false;
        }
        if (item.horizontalOverflow || item.verticalClipped || item.zeroSize || item.clippedNodes.length > 0 || item.smallTouchTargets.length > 0) {
          item.passed = false;
          if (badge) {
            badge.className = 'dw-badge dw-badge-warn';
            var tags = [];
            if (item.horizontalOverflow) tags.push('OVERFLOW +' + item.overflowPx + 'px');
            if (item.verticalClipped) tags.push('V-CLIP');
            if (item.zeroSize) tags.push('0x0');
            if (item.clippedNodes.length) tags.push('CLIPPED');
            if (item.smallTouchTargets.length) tags.push((vw >= 960 ? '<24px HIT' : '<44px HIT'));
            badge.textContent = tags.join(' · ');
          }
        }
        results.push(item);
      }
      var existing = document.getElementById('dw-matrix-report');
      if (existing) existing.remove();
      var script = document.createElement('script');
      script.id = 'dw-matrix-report';
      script.type = 'application/json';
      script.textContent = JSON.stringify({
        tileCount: results.length,
        passedCount: results.filter(function(r) { return r.passed; }).length,
        failedCount: results.filter(function(r) { return !r.passed; }).length,
        tiles: results
      });
      document.body.appendChild(script);
      document.documentElement.dataset.dwMatrixReady = 'true';
    }
    window.addEventListener('load', function() { setTimeout(auditAll, 60); });
  })();
  </script>
</body>
</html>
"#,
    );

    (out, sheet_w, sheet_h)
}

pub(super) fn write_html_node_with_root_overrides(
    out: &mut String,
    node: &HtmlNode,
    indent_lvl: usize,
    mount: &MountCodegen,
    extra_root_classes: &[String],
    force_dialog_open: bool,
) {
    if extra_root_classes.is_empty() && !force_dialog_open {
        write_html_node(out, node, indent_lvl, mount);
        return;
    }
    if let HtmlNode::Element {
        tag,
        class_name,
        attrs,
        children,
        source_id,
        ..
    } = node
    {
        if is_dangerous_html_tag(tag) || !is_safe_html_tag_name(tag) {
            return;
        }
        let mut merged_class = class_name.clone();
        for cls in extra_root_classes {
            if !merged_class.is_empty() {
                merged_class.push(' ');
            }
            merged_class.push_str(cls);
        }
        out.push_str(&format!("<{tag} class=\"{}\"", escape_html(&merged_class)));
        if !source_id.is_empty() {
            out.push_str(&format!(" data-pc-id=\"{}\"", escape_html(source_id)));
        }
        let mut has_open = false;
        for (k, v) in attrs {
            if !is_safe_html_attr_name(k) || is_dangerous_html_attr(k, v) {
                continue;
            }
            if k == "open" {
                has_open = true;
            }
            out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
        }
        if force_dialog_open && tag == "dialog" && !has_open {
            out.push_str(" open=\"\"");
        }
        out.push('>');
        for ch in children {
            write_html_node(out, ch, indent_lvl + 1, mount);
        }
        if !(children.is_empty() && is_void_html_tag(tag)) {
            out.push_str(&format!("</{tag}>"));
        }
    } else {
        write_html_node(out, node, indent_lvl, mount);
    }
}

pub(super) fn write_html_node(out: &mut String, node: &HtmlNode, indent_lvl: usize, mount: &MountCodegen) {
    // Whitespace between and inside elements is content in HTML (inline runs, `white-space: pre`,
    // textarea values), so nodes are written back to back: only top-level frames get a line each.
    let nl = if indent_lvl <= 1 { "\n" } else { "" };
    match node {
        HtmlNode::Element {
            tag,
            class_name,
            attrs,
            children,
            source_id,
            ..
        } => {
            if is_dangerous_html_tag(tag) || !is_safe_html_tag_name(tag) {
                return;
            }
            out.push_str(&format!("<{tag} class=\"{}\"", escape_html(class_name)));
            if !source_id.is_empty() {
                out.push_str(&format!(" data-pc-id=\"{}\"", escape_html(source_id)));
            }
            for (k, v) in attrs {
                if !is_safe_html_attr_name(k) || is_dangerous_html_attr(k, v) {
                    continue;
                }
                out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
            }
            out.push('>');
            for ch in children {
                write_html_node(out, ch, indent_lvl + 1, mount);
            }
            // Void elements take no end tag: `</br>` is read as a second `<br>`.
            if !(children.is_empty() && is_void_html_tag(tag)) {
                out.push_str(&format!("</{tag}>"));
            }
            out.push_str(nl);
        }
        HtmlNode::Text {
            value, class_name, ..
        } => {
            if let Some(cls) = class_name {
                out.push_str(&format!(
                    "<span class=\"{cls}\">{}</span>{nl}",
                    escape_html(value)
                ));
            } else {
                out.push_str(&format!("{}{nl}", escape_html(value)));
            }
        }
        HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } => {}
        HtmlNode::MountedTarget {
            target,
            component_name,
            source_file,
            class_name,
            params,
            bindings,
            variants,
            children,
            ..
        } => {
            let mc = mount.resolve_for_target(target);
            let iface = mount
                .interface_for(source_file, component_name)
                .or_else(|| mc.interface_for(source_file, component_name));
            let role_key = mc
                .role_constraint_key
                .as_deref()
                .or(mount.role_constraint_key.as_deref());

            if let Some(ref ext) = mc.bundle_extension {
                let stem = mount_bundle_stem(source_file, component_name);
                let mut role_pairs = Vec::new();
                for (raw_key, binding) in bindings {
                    let spec = iface.and_then(|mi| {
                        mi.params.iter().find(|p| {
                            p.name == *raw_key
                                || p.name.rsplit('.').next() == Some(raw_key.as_str())
                        })
                    });
                    if let Some(role_name) = role_key.and_then(|rk| {
                        spec.and_then(|s| s.constraints.get(rk))
                            .and_then(Value::as_str)
                    }) {
                        let val_str = match binding {
                            BindingSource::Token { id, .. } => {
                                format!("var(--{})", sanitize_css_var(id))
                            }
                            BindingSource::Literal { value }
                            | BindingSource::HostProp { fallback: value, .. } => {
                                value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string())
                            }
                        };
                        role_pairs.push(format!("{role_name}:{val_str}"));
                    }
                }
                let roles_attr = if role_pairs.is_empty() {
                    String::new()
                } else {
                    format!(" roles=\"{}\"", escape_html(&role_pairs.join(";")))
                };
                if children.is_empty() {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" src=\"./{stem}{ext}\"{roles_attr}></{}>{nl}",
                        mc.html_tag, mc.html_tag
                    ));
                } else {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" data-dw-wrapper=\"true\" src=\"./{stem}{ext}\"{roles_attr}><div data-dw-layer=\"content\" style=\"position:relative;z-index:1\">",
                        mc.html_tag
                    ));
                    for ch in children {
                        write_html_node(out, ch, indent_lvl + 1, mount);
                    }
                    out.push_str(&format!("</div></{}>{nl}", mc.html_tag));
                }
            } else {
                let params_attr =
                    escape_html(&serde_json::to_string(params).unwrap_or_else(|_| "{}".to_string()));
                let variants_attr = escape_html(
                    &serde_json::to_string(variants).unwrap_or_else(|_| "{}".to_string()),
                );
                if children.is_empty() {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" data-target=\"{target}\" data-design=\"{component_name}\" data-params=\"{params_attr}\" data-variants=\"{variants_attr}\"></{}>{nl}",
                        mc.html_tag, mc.html_tag
                    ));
                } else {
                    out.push_str(&format!(
                        "<{} class=\"{class_name}\" data-dw-wrapper=\"true\" data-target=\"{target}\" data-design=\"{component_name}\" data-params=\"{params_attr}\" data-variants=\"{variants_attr}\"><div data-dw-layer=\"content\" style=\"position:relative;z-index:1\">",
                        mc.html_tag
                    ));
                    for ch in children {
                        write_html_node(out, ch, indent_lvl + 1, mount);
                    }
                    out.push_str(&format!("</div></{}>{nl}", mc.html_tag));
                }
            }
        }
    }
}

pub(super) fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr"
    )
}

pub(super) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn escape_jsx_text(s: &str) -> String {
    escape_html(s)
        .replace('{', "&#123;")
        .replace('}', "&#125;")
}

pub(super) fn is_safe_js_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

pub(super) fn is_dangerous_html_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "script" | "iframe" | "object" | "embed" | "base" | "meta" | "link" | "style"
    )
}

pub(super) fn is_safe_html_tag_name(tag: &str) -> bool {
    let mut chars = tag.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ':')
}

pub(super) fn is_safe_html_attr_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
}

pub(super) fn is_dangerous_html_attr(name: &str, value: &str) -> bool {
    let lower_name = name.to_ascii_lowercase();
    if lower_name.starts_with("on") {
        return true;
    }
    if matches!(
        lower_name.as_str(),
        "href" | "src" | "action" | "formaction" | "xlink:href" | "poster" | "srcdoc"
    ) {
        if lower_name == "srcdoc" {
            return true;
        }
        let cleaned: String = value
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
            .collect::<String>()
            .to_ascii_lowercase();
        if cleaned.starts_with("javascript:")
            || cleaned.starts_with("vbscript:")
            || cleaned.starts_with("data:text/html")
        {
            return true;
        }
    }
    false
}

pub(super) fn escape_style_text(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes
            .get(i..i + 7)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"</style"))
        {
            out.push_str("<\\/style");
            i += 7;
            continue;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

