use super::*;

mod multi_slot_tests {
    use super::*;
    use paperclip::MemoryFileLoader;

    #[test]
    fn compose_emits_distinct_composable_params_for_multi_named_slots() {
        let src = r#"
target compose
public component ModalShell {
  prop title: string = "Confirm"
  render Column root {
    slot header {
      Text { text title }
    }
    slot children {
      Text { text "Body" }
    }
    slot footer {
      Text { text "OK" }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("modal.pc", src);
        let graph = PcGraph::load("modal.pc", &loader).unwrap();
        let kt = compile_compose(&graph).unwrap().kotlin;
        assert!(kt.contains("header: @Composable () -> Unit = {}"), "missing header slot:\n{kt}");
        assert!(kt.contains("footer: @Composable () -> Unit = {}"), "missing footer slot:\n{kt}");
        assert!(kt.contains("content: @Composable () -> Unit = {}"), "missing content slot:\n{kt}");
        assert!(kt.contains("header()"));
        assert!(kt.contains("footer()"));
        assert!(kt.contains("content()"));
    }

    #[test]
    fn compose_wires_component_signals_into_button_textfield_and_containers() {
        let src = r#"
target compose

public component SearchRow {
  prop query: string = ""
  signal queryChanged(value: string)
  signal queryCommitted(value: string)
  signal deleted
  signal rowTapped

  render Row root {
    on press -> rowTapped
    TextField searchIn (placeholder: "Search...", value: query) {
      on input -> queryChanged
      on commit -> queryCommitted
    }
    Button delBtn (label: "Delete") {
      on press -> deleted
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("row.pc", src);
        let graph = PcGraph::load("row.pc", &loader).expect("load row.pc");
        let kt = compile_compose(&graph).expect("compile compose").kotlin;
        assert!(kt.contains("onQueryChanged: ((String) -> Unit)? = null"), "missing signal param:\n{kt}");
        assert!(kt.contains("onValueChange = { onQueryChanged?.invoke(it) }"), "TextField onValueChange missing:\n{kt}");
        assert!(kt.contains("keyboardActions = KeyboardActions(onAny = { onQueryCommitted?.invoke(query) })"), "TextField submit missing:\n{kt}");
        assert!(kt.contains("onClick = { onDeleted?.invoke() }"), "Button onClick missing:\n{kt}");
        assert!(kt.contains("enabled = !(deletedDisabled)"), "Button enabled missing:\n{kt}");
        assert!(kt.contains(".clickable(enabled = !(rowTappedDisabled)) { onRowTapped?.invoke() }"), "Container clickable missing:\n{kt}");
        assert!(!kt.contains("onDelBtnClick"), "must not emit duplicate legacy button callback:\n{kt}");
    }
}

