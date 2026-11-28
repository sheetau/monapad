use std::{borrow::Cow, cell::RefCell, ops::Range, sync::OnceLock};

use gpui::{Context, PromptLevel, Window};
use language::Bias;
use lindera_segmenter::{dictionary::load_dictionary, mode::Mode, segmenter::Segmenter};
use workspace::Workspace;

gpui::actions!(monapad, [ToggleJapaneseWordSegmentation]);
static DICTIONARY: OnceLock<Segmenter> = OnceLock::new();
thread_local! {
    static LAST_LINE: RefCell<(String, Vec<usize>)> = RefCell::default();
}

#[cfg(test)]
mod input_tests {
    use gpui::{AppContext, EntityInputHandler, TestAppContext};

    #[gpui::test]
    fn composing_japanese_replaces_the_marked_range_and_undoes_as_one_edit(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            assets::Assets.load_test_fonts(cx);
            let settings = settings::SettingsStore::test(cx);
            cx.set_global(settings);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            release_channel::init(semver::Version::new(2, 0, 0), cx);
            editor::init(cx);
        });
        let buffer = cx.new(|cx| language::Buffer::local("😀本文", cx));
        cx.add_window(|window, cx| {
            let mut editor = editor::Editor::for_buffer(buffer, None, window, cx);
            editor.replace_and_mark_text_in_range(Some(2..4), "にほん", Some(3..3), window, cx);
            assert_eq!(editor.text(cx), "😀にほん");
            let bounds = gpui::Bounds::default();
            let before = editor.bounds_for_range(2..5, bounds, window, cx).unwrap();
            for height in [
                0.,
                7.,
                crate::design::EDITOR_TOP_PADDING,
                crate::design::FOCUS_TOP_PADDING,
                83.,
            ] {
                let padding = gpui::px(height);
                cx.set_global(editor::EditorDisplayOptions {
                    top_padding: editor::DocumentTopPadding {
                        normal: padding,
                        ..Default::default()
                    },
                    ..Default::default()
                });
                let after = editor.bounds_for_range(2..5, bounds, window, cx).unwrap();
                let snapshot = editor.snapshot(window, cx);
                let line = editor
                    .display_to_pixel_point(editor::DisplayPoint::default(), &snapshot, window, cx)
                    .unwrap();
                assert_eq!(after.origin.y, before.origin.y + padding);
                assert_eq!(line.y, after.origin.y);
                assert_eq!(after.origin.x, before.origin.x);
                assert_eq!(after.size, before.size);
            }
            editor.replace_and_mark_text_in_range(None, "日本", Some(2..2), window, cx);
            assert_eq!(editor.text(cx), "😀日本");
            editor.replace_text_in_range(None, "日本語", window, cx);
            assert_eq!(editor.text(cx), "😀日本語");
            editor.undo(&editor::actions::Undo, window, cx);
            assert_eq!(editor.text(cx), "😀本文");
            editor
        });
    }
}

fn enabled_path() -> std::path::PathBuf {
    paths::config_dir().join("japanese-word-segmentation")
}

fn word(line: &str, column: usize, bias: Bias) -> Option<Range<usize>> {
    if line.is_ascii()
        || (bias == Bias::Left && column == 0)
        || (bias == Bias::Right && column >= line.len())
    {
        return None;
    }
    LAST_LINE.with_borrow_mut(|(previous, boundaries)| {
        if previous != line {
            let tokens = DICTIONARY.get()?.segment(Cow::Borrowed(line)).ok()?;
            boundaries.clear();
            boundaries.push(0);
            for token in tokens {
                boundaries.extend([token.byte_start, token.byte_end]);
            }
            boundaries.push(line.len());
            boundaries.dedup();
            previous.clear();
            previous.push_str(line);
        }
        let end = boundaries.partition_point(|&offset| {
            if bias == Bias::Left {
                offset < column
            } else {
                offset <= column
            }
        });
        Some(*boundaries.get(end.checked_sub(1)?)?..*boundaries.get(end)?)
    })
}

fn enable() -> anyhow::Result<()> {
    if DICTIONARY.get().is_none() {
        let dictionary = load_dictionary("embedded://ipadic")?;
        let _ = DICTIONARY.set(Segmenter::new(Mode::Normal, dictionary, None));
    }
    multi_buffer::set_word_segmenter(Some(word));
    Ok(())
}

pub fn initialize() {
    if enabled_path().is_file() {
        enable().expect("embedded IPADIC dictionary");
    }
}

pub fn install(workspace: &mut Workspace) {
    workspace.register_action(
        |_,
         _: &ToggleJapaneseWordSegmentation,
         window: &mut Window,
         cx: &mut Context<Workspace>| {
            let path = enabled_path();
            let result: anyhow::Result<&str> = (|| {
                if path.exists() {
                    std::fs::remove_file(path)?;
                    multi_buffer::set_word_segmenter(None);
                    Ok(crate::locale::text("language.segmentationOff"))
                } else {
                    enable()?;
                    std::fs::write(path, b"IPADIC\n")?;
                    Ok(crate::locale::text("language.segmentationOn"))
                }
            })();
            let message = result
                .unwrap_or_else(|_| crate::locale::text("language.segmentationError"));
            let _ = window.prompt(PromptLevel::Info, message, None, &[crate::locale::text("common.ok")], cx);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_are_utf8_byte_ranges_in_both_directions() {
        enable().unwrap();
        let line = "私は猫です";
        assert_eq!(word(line, 0, Bias::Right), Some(0..3));
        assert_eq!(word(line, 3, Bias::Left), Some(0..3));
        assert_eq!(word(line, 3, Bias::Right), Some(3..6));
    }
}
