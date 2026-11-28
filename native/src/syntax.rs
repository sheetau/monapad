use editor::{Editor, EditorMode, display_map::Crease};
use gpui::{App, AppContext, Context};
use language::{Language, LanguageConfig, LanguageRegistry};
use multi_buffer::MultiBufferOffset;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

unsafe extern "C" {
    fn tree_sitter_monapad() -> *const ();
}

pub(crate) fn notebook_grammar() -> tree_sitter::Language {
    // The generated C entry point is linked by build.rs and has the Tree-sitter language ABI.
    let grammar = unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_monapad) };
    grammar.into()
}

fn notebook_language() -> Language {
    let config = LanguageConfig::from_toml(include_str!("../grammar/config.toml"))
        .expect("Monapad language config");
    Language::new(config, Some(notebook_grammar()))
        .with_highlights_query(include_str!("../grammar/highlights.scm"))
        .expect("Monapad highlights")
        .with_injection_query(include_str!("../grammar/injections.scm"))
        .expect("Monapad fenced languages")
        .with_outline_query(include_str!("../grammar/outline.scm"))
        .expect("Monapad outline")
}

pub fn initialize(languages: &LanguageRegistry, cx: &mut App) {
    let language = Arc::new(notebook_language());
    languages.add(language.clone());
    crate::languages::initialize(languages);
    cx.observe_new(move |editor: &mut Editor, _, cx| {
        if !matches!(editor.mode(), EditorMode::Full { .. }) {
            return;
        }
        let Some(buffer) = editor.document_buffer(cx) else {
            return;
        };
        let Some(project) = editor.project() else {
            return;
        };
        let project = project.read(cx);
        let unrecognized = buffer.read(cx).file().is_none_or(|file| {
            project
                .languages()
                .language_for_file(file, None, cx)
                .is_none()
        });
        if unrecognized
            && buffer
                .read(cx)
                .language()
                .is_none_or(|l| l.name().as_ref() == "Plain Text")
        {
            buffer.update(cx, |b, cx| b.set_language(Some(language.clone()), cx));
        }
        let creases = Rc::new(RefCell::new(Vec::new()));
        let pending = Rc::new(Cell::new(None));
        let schedule = move |editor: &Editor, cx: &mut Context<Editor>| {
            let Some(buffer) = editor.document_buffer(cx) else {
                return;
            };
            let ids = creases.clone();
            pending.set(Some(cx.spawn(async move |editor, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let Ok((snapshot, language_name, tab_size)) = editor.update(cx, |editor, cx| {
                    let current = buffer.read(cx);
                    let language_name = current.language().map(|language| language.name());
                    let tab_size =
                        language::language_settings::LanguageSettings::for_buffer(current, cx)
                            .tab_size
                            .get() as usize;
                    (
                        editor.buffer().read(cx).snapshot(cx),
                        language_name,
                        tab_size,
                    )
                }) else {
                    return;
                };
                // In a diff, removed lines and excerpt boundaries change byte offsets.
                // Read text and create anchors from the very same multibuffer snapshot.
                let (snapshot, ranges) = cx
                    .background_spawn(async move {
                        let ranges = match language_name.as_ref().map(|name| name.as_ref()) {
                            Some("Monapad") => {
                                crate::folding::fold_ranges(&snapshot.text(), tab_size)
                            }
                            Some("Markdown") => crate::folding::markdown_sections(&snapshot.text()),
                            _ => Default::default(),
                        };
                        (snapshot, ranges)
                    })
                    .await;
                let _ = editor.update(cx, |editor, cx| {
                    if editor.buffer().read(cx).snapshot(cx).edit_count() != snapshot.edit_count() {
                        return;
                    }
                    editor.remove_creases(ids.take(), cx);
                    let placeholder = editor.default_fold_placeholder(cx);
                    let new = ranges.into_iter().map(|r| {
                        Crease::simple(
                            snapshot.anchor_after(MultiBufferOffset(r.start))
                                ..snapshot.anchor_before(MultiBufferOffset(r.end)),
                            placeholder.clone(),
                        )
                    });
                    ids.replace(editor.insert_creases(new, cx));
                    cx.notify();
                });
            })));
        };
        schedule(editor, cx);
        let reschedule = schedule.clone();
        let mut indent =
            language::language_settings::LanguageSettings::for_buffer(buffer.read(cx), cx).tab_size;
        let observed = buffer.clone();
        cx.observe_global::<settings::SettingsStore>(move |editor, cx| {
            let next =
                language::language_settings::LanguageSettings::for_buffer(observed.read(cx), cx)
                    .tab_size;
            if next != indent {
                indent = next;
                reschedule(editor, cx);
            }
        })
        .detach();
        cx.subscribe(editor.buffer(), move |editor, _, event, cx| {
            if matches!(
                event,
                multi_buffer::Event::Edited { .. }
                    | multi_buffer::Event::LanguageChanged(..)
                    | multi_buffer::Event::BufferRangesUpdated { .. }
                    | multi_buffer::Event::DiffHunksToggled
                    | multi_buffer::Event::BufferDiffChanged
            ) {
                schedule(editor, cx);
            }
        })
        .detach();
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_japanese_spacing_list_markers_and_escaped_backticks() {
        let grammar = unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_monapad) };
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&grammar.into()).unwrap();
        let text = "　#　見出し\n　-#　注釈\n>　引用\n+　項目\n　1.　番号\n前 `a\\`b` 後";
        let tree = parser.parse(text, None).unwrap();
        for token in [
            "heading_one",
            "subtext",
            "quote",
            "bullet",
            "number",
            "inline_code",
        ] {
            assert!(tree.root_node().to_sexp().contains(&format!("({token}")));
        }
        let line = tree.root_node().named_child(5).unwrap();
        let code = line.named_child(0).unwrap();
        assert_eq!(code.utf8_text(text.as_bytes()).unwrap(), "`a\\`b`");
    }

    #[test]
    fn outlines_indented_headings_and_excludes_headings_inside_fences() {
        let grammar = unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_monapad) };
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&grammar.into()).unwrap();
        let text = "# 親\n    ## 子\n```rust\n# literal\n```\n-# 注釈\n1. `code`";
        let tree = parser.parse(text, None).unwrap();
        let root = tree.root_node();
        let shape = root.to_sexp();
        assert!(!root.has_error(), "{shape}");
        for token in [
            "heading_one",
            "heading_two",
            "code_body",
            "subtext",
            "number",
            "inline_code",
        ] {
            assert_eq!(
                shape.matches(&format!("({token} ")).count()
                    + shape.matches(&format!("({token})")).count(),
                1,
                "{shape}"
            );
        }
    }
}
