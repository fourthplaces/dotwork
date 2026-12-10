    use super::*;

    const SAMPLE_TOKENS: &str = r#"
public token surface = #141820
public token surfaceAlt = #1e2433
public token ink = #f8fafc
public token inkMuted = #cbd5e1
public token border = #334155
public token accent = #38bdf8
public token accentInk = #0b1120
public token danger = #f87171
public token dangerInk = #0b1120
public token spaceXs = 4px
public token spaceSm = 8px
public token spaceMd = 16px
public token spaceLg = 24px
public token radiusSm = 6px
public token radiusMd = 10px
public token radiusPill = 999px
public token fontSm = 13px
public token fontMd = 15px
public token fontLg = 18px
public token focusWidth = 2px
public token opacityHover = 0.92
public token opacityDisabled = 0.5
"#;

    #[test]
    fn translates_constrained_tailwind_button_to_valid_tokenized_pc() {
        let html = r#"
        <button
          data-component="ActionButton"
          data-variant-tone="primary | secondary | danger"
          class="inline-flex items-center gap-2 px-4 py-2 rounded-lg bg-accent text-accent-ink font-semibold hover:opacity-90 disabled:opacity-50 tone-secondary:bg-surface-alt tone-secondary:text-ink tone-secondary:border tone-danger:bg-danger tone-danger:text-danger-ink">
          <slot name="icon" />
          <span>{label ?? "Deploy"}</span>
        </button>
        "#;
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("../tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert_eq!(res.component_name, "ActionButton");
        assert!(res.pc_source.contains("variant tone = primary | secondary | danger"), "{}", res.pc_source);
        assert!(res.pc_source.contains("prop label: string = \"Deploy\""), "{}", res.pc_source);
        assert!(res.pc_source.contains("background: t.accent"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant secondary"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant danger"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant hover"), "{}", res.pc_source);
        assert!(res.pc_source.contains("slot icon"), "{}", res.pc_source);
        // Must parse cleanly as Paperclip!
        let parsed = parse_document(&res.pc_source, "action-button.pc");
        assert!(parsed.is_ok(), "generated .pc failed to parse: {:?}\n{}", parsed.err(), res.pc_source);
    }

    #[test]
    fn translates_same_tailwind_card_to_valid_swiftui_and_compose_pc() {
        let html = r#"
        <article
          data-component="PricingCard"
          data-variant-featured
          class="flex flex-col gap-3 p-4 rounded-lg border bg-slate-900 text-white featured:border-sky-400">
          <h3 class="text-lg font-bold text-white">{title ?? "Pro Plan"}</h3>
          <p class="text-sm text-slate-300">{subtitle ?? "Everything for agentic teams."}</p>
          <button class="inline-flex items-center justify-center px-4 py-2 rounded-md bg-sky-400 text-slate-950 font-semibold">
            {ctaLabel ?? "Upgrade"}
          </button>
        </article>
        "#;
        let tokens = TokenCatalog::from_tokens_pc(SAMPLE_TOKENS);
        for target in [ImportTarget::Html, ImportTarget::SwiftUi, ImportTarget::Compose] {
            let opts = ImportOptions {
                target,
                token_import: Some("../tokens.pc".into()),
                tokens: tokens.clone(),
                ..Default::default()
            };
            let res = import_html_to_pc(html, &opts);
            assert!(!res.has_errors, "target {:?} diagnostics: {:?}", target, res.diagnostics);
            let parsed = parse_document(&res.pc_source, "pricing-card.pc");
            assert!(parsed.is_ok(), "target {:?} failed parse: {:?}\n{}", target, parsed.err(), res.pc_source);
            assert!(!res.snapped_tokens.is_empty(), "expected token snapping on {:?}", target);
        }
    }

    #[test]
    fn imports_css_root_vars_into_tokens_pc() {
        let css = r#"
        :root {
          --surface: #0f172a;
          --accent: #38bdf8;
          --space-md: 16px;
        }
        [data-theme="light"] {
          --surface: #ffffff;
          --accent: #0369a1;
        }
        "#;
        let pc = import_css_tokens_to_pc(css);
        assert!(pc.contains("public token surface = #0f172a"), "{pc}");
        assert!(pc.contains("public token spaceMd = 16px"), "{pc}");
        assert!(pc.contains("token variant light"), "{pc}");
        assert!(parse_document(&pc, "tokens.pc").is_ok(), "{pc}");
    }

    #[test]
    fn auto_extends_external_mixins_contracts_and_dedupes_local_styles() {
        let styles_pc = r#"
target html
import "./tokens.pc" as t

public style rowBar {
  display: flex
  alignItems: center
  justifyContent: space-between
  gap: t.spaceSm
}

public style borderedCard {
  background: t.surfaceAlt
  borderWidth: 1px
  borderStyle: solid
  borderColor: t.border
  borderRadius: t.radiusMd
  padding: t.spaceMd
}
"#;
        let html = r#"
        <section data-component="InvoicePanel" class="flex flex-col gap-4 p-4 bg-surface text-ink">
          <div class="flex items-center justify-between gap-2 bg-surface-alt border rounded-md p-4">
            <span>{title ?? "Invoices"}</span>
            <span class="px-2 py-1 rounded-full border text-sm text-ink-muted">Paid</span>
          </div>
          <div class="flex items-center justify-between gap-2">
            <span>Total</span>
            <span class="px-2 py-1 rounded-full border text-sm text-ink-muted">$4,200</span>
          </div>
        </section>
        "#;
        let catalog = StyleMixinCatalog::from_styles_pc(styles_pc, "s", "../styles.pc");
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("../tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            style_mixins: catalog,
            contract: Some(ContractBinding {
                import_path: "../contracts.pc".into(),
                namespace: "api".into(),
                contract_name: "InvoicePanelProps".into(),
                ..Default::default()
            }),
            auto_dedupe: true,
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert!(
            res.pc_source.contains("public component InvoicePanel implements api.InvoicePanelProps"),
            "{}",
            res.pc_source
        );
        assert!(res.pc_source.contains("import \"../contracts.pc\" as api"), "{}", res.pc_source);
        assert!(res.pc_source.contains("import \"../styles.pc\" as s"), "{}", res.pc_source);
        assert!(res.pc_source.contains("s.borderedCard"), "{}", res.pc_source);
        assert!(res.pc_source.contains("s.rowBar"), "{}", res.pc_source);
        assert!(
            parse_document(&res.pc_source, "invoice-panel.pc").is_ok(),
            "generated .pc failed to parse:\n{}",
            res.pc_source
        );
    }

    #[test]
    fn preserves_art_grade_glass_arbitrary_grid_svg_text_entities_and_variants() {
        let html = r#"
        <section
          data-component="StudioDeck"
          data-variant-mode="synth | drum"
          class="grid grid-cols-[240px_1fr_280px] bg-black text-ink p-4">
          <div class="bg-white/15 backdrop-blur-xl shadow-2xl relative">
            <span class="tracking-[0.18em] text-[10px]">{bpm ?? "124.0"} BPM &amp; Sync</span>
            <button class="py-1 px-2 text-ink mode-synth:bg-[#090a0d] mode-synth:text-[#ff5500] mode-drum:bg-[#2563eb]">SYNTH</button>
            <span class="absolute -bottom-6 left-1/2 -translate-x-1/2 w-[92%] rotate-45">Badge</span>
            <svg viewBox="0 0 100 40">
              <text x="10" y="20">SUNRISE</text>
            </svg>
          </div>
        </section>
        "#;
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("./tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert!(res.unmapped_classes.is_empty(), "unmapped: {:?}", res.unmapped_classes);
        assert!(res.pc_source.contains("gridTemplateColumns: 240px 1fr 280px"), "{}", res.pc_source);
        assert!(res.pc_source.contains("background: rgba(255, 255, 255, 0.15)"), "{}", res.pc_source);
        assert!(res.pc_source.contains("backdropFilter: blur(24px)"), "{}", res.pc_source);
        assert!(res.pc_source.contains("letterSpacing: 0.18em"), "{}", res.pc_source);
        assert!(res.pc_source.contains("fontSize: 10px"), "{}", res.pc_source);
        assert!(res.pc_source.contains("text \" BPM & Sync\""), "{}", res.pc_source);
        assert!(res.pc_source.contains("transform: translateX(-50%) rotate(45deg)"), "{}", res.pc_source);
        assert!(res.pc_source.contains("width: 92%"), "{}", res.pc_source);
        assert!(res.pc_source.contains("text(x: \"10\", y: \"20\")"), "{}", res.pc_source);
        assert!(
            parse_document(&res.pc_source, "studio-deck.pc").is_ok(),
            "generated .pc failed to parse:\n{}",
            res.pc_source
        );
    }

    #[test]
    fn lowers_css_keyframes_animate_classes_and_pc_mount_into_portable_pc() {
        let html = r#"
        <style>
          @keyframes orbitGlow {
            0% { transform: scale(1); opacity: 0.7; }
            50% { transform: scale(1.12); opacity: 1; }
            100% { transform: scale(1); opacity: 0.7; }
          }
          .orb { animation: orbitGlow 2.4s ease-in-out infinite alternate; }
        </style>
        <section data-component="SolsticeAnimated" class="relative w-[390px] h-[844px] bg-black text-white">
          <pc-mount src="./currents.pc" component="Currents" flow.lines="120" flow.speed="0.16" amberDusk="true" class="w-full h-full" />
          <div class="orb w-12 h-12 rounded-full bg-white/15 backdrop-blur-xl"></div>
          <span class="animate-pulse w-2 h-2 rounded-full bg-amber-300"></span>
        </section>
        "#;
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("./tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert!(res.pc_source.contains("import \"./currents.pc\" as currents"), "{}", res.pc_source);
        assert!(
            res.pc_source.contains("currents.Currents currents2(amberDusk: true, flow.lines: 120, flow.speed: 0.16)"),
            "{}",
            res.pc_source
        );
        assert!(res.pc_source.contains("blend time orbitGlow"), "{}", res.pc_source);
        assert!(res.pc_source.contains("loop: pingpong"), "{}", res.pc_source);
        assert!(res.pc_source.contains("blend time pulse"), "{}", res.pc_source);
        assert!(
            parse_document(&res.pc_source, "solstice-animated.pc").is_ok(),
            "generated .pc failed to parse:\n{}",
            res.pc_source
        );
    }

    #[test]
    fn normalizes_sized_inline_span_and_hoists_hidden_flex_to_variant_arm() {
        let html = r#"
        <button data-component="StatusRow" data-variant-status="paid | pending | overdue" class="flex items-center gap-2 p-4 bg-surface text-ink">
          <span class="w-2 h-2 rounded-full bg-accent"></span>
          <div class="hidden status-overdue:flex flex-col items-center gap-2">Overdue</div>
        </button>
        "#;
        let opts = ImportOptions {
            target: ImportTarget::Html,
            token_import: Some("../tokens.pc".into()),
            tokens: TokenCatalog::from_tokens_pc(SAMPLE_TOKENS),
            ..Default::default()
        };
        let res = import_html_to_pc(html, &opts);
        assert!(!res.has_errors, "diagnostics: {:?}", res.diagnostics);
        assert!(res.pc_source.contains("display: inline-block"), "{}", res.pc_source);
        assert!(res.pc_source.contains("style variant overdue"), "{}", res.pc_source);
        assert!(parse_document(&res.pc_source, "status-row.pc").is_ok(), "{}", res.pc_source);
    }
