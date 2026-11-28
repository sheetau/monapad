//! Localized entries share the same actions as the notebook menus and settings.
use command_palette::MenuCommand;
use gpui::Action;

use crate::{
    appearance, disk, formatting, japanese, locale, note_actions, preferences, share, shell,
    updates, windows, writing,
};

fn entry(key: &'static str, action: impl Action) -> MenuCommand {
    MenuCommand {
        enabled: true,
        action: Box::new(action),
        key,
        label: locale::text(key).into(),
    }
}

fn qualified(key: &'static str, suffix: &str, action: impl Action) -> MenuCommand {
    let mut command = entry(key, action);
    command.label = format!("{} {}", command.label, suffix);
    command
}

pub fn commands(
    ws: &workspace::Workspace,
    window: &gpui::Window,
    cx: &gpui::App,
) -> Vec<MenuCommand> {
    let disk = disk::DiskActions::for_workspace(ws, cx);
    let pane = ws.active_pane().read(cx);
    let focus_label = if pane.is_zoomed() {
        "pane.zoomOut"
    } else {
        "pane.zoomIn"
    };
    let selected_note = note_actions::selected_note(ws, cx).is_some();
    vec![
        entry("menu.new", writing::NewDefaultDocument),
        entry("menu.newWindow", workspace::NewWindow),
        entry("menu.open", workspace::OpenFiles),
        entry("menu.recent", workspace::ToggleFileFinder::default()),
        entry("menu.quickOpen", workspace::ToggleFileFinder::default()),
        entry("menu.save", workspace::Save { save_intent: None }),
        entry("menu.saveAs", workspace::SaveAs),
        entry("menu.saveAsNote", writing::SaveAsNote),
        entry("tabMenu.openInNewWindow", windows::MoveTabToNewWindow),
        entry("shell.close", workspace::pane::CloseActiveItem::default()),
        entry("shell.undo", editor::actions::Undo),
        entry("shell.redo", editor::actions::Redo),
        entry("shell.cut", editor::actions::Cut),
        entry("shell.copy", editor::actions::Copy),
        entry("shell.paste", editor::actions::Paste),
        entry("shell.selectAll", editor::actions::SelectAll),
        entry(
            "shell.selectNext",
            editor::actions::SelectNext {
                replace_newest: false,
            },
        ),
        entry(
            "shell.expandSelection",
            editor::actions::SelectLargerSyntaxNode,
        ),
        entry(
            "shell.shrinkSelection",
            editor::actions::SelectSmallerSyntaxNode,
        ),
        entry(
            "shell.cursorAbove",
            editor::actions::AddSelectionAbove {
                skip_soft_wrap: true,
            },
        ),
        entry(
            "shell.cursorBelow",
            editor::actions::AddSelectionBelow {
                skip_soft_wrap: true,
            },
        ),
        entry("edit.moveLineUp", editor::actions::MoveLineUp),
        entry("edit.moveLineDown", editor::actions::MoveLineDown),
        entry("edit.copyLineUp", editor::actions::DuplicateLineUp),
        entry("edit.copyLineDown", editor::actions::DuplicateLineDown),
        entry("edit.deleteLine", editor::actions::DeleteLine),
        entry("edit.indentLine", editor::actions::Indent),
        entry("edit.outdentLine", editor::actions::Outdent),
        entry(
            "edit.selectAllOccurrencesOfFindMatch",
            editor::actions::SelectAllMatches,
        ),
        entry("shell.split", workspace::pane::SplitRight::default()),
        entry("split.left", workspace::pane::SplitLeft::default()),
        entry("split.top", workspace::pane::SplitUp::default()),
        entry("split.bottom", workspace::pane::SplitDown::default()),
        entry("tabMenu.reopenClosedTab", workspace::pane::ReopenClosedItem),
        entry("monaco.actions.toggleTabPin", workspace::pane::TogglePinTab),
        entry(
            "tabMenu.closeOthers",
            workspace::pane::CloseOtherItems::default(),
        ),
        entry(
            "tabMenu.closeSaved",
            workspace::pane::CloseCleanItems::default(),
        ),
        entry(
            "workspace.closeEditorsToTheLeftInGroup",
            workspace::pane::CloseItemsToTheLeft::default(),
        ),
        entry(
            "tabMenu.closeToRight",
            workspace::pane::CloseItemsToTheRight::default(),
        ),
        entry(
            "workspace.closeAll",
            workspace::pane::CloseAllItems::default(),
        ),
        entry(
            "workspace.focusNextEditorGroup",
            workspace::ActivateNextPane,
        ),
        entry("monaco.actions.toggleSubtext", writing::ToggleSubtext),
        entry("edit.foldHeadings", writing::FoldHeadings),
        entry(
            "edit.zoomIn",
            zed_actions::IncreaseBufferFontSize::default(),
        ),
        entry(
            "edit.zoomOut",
            zed_actions::DecreaseBufferFontSize::default(),
        ),
        entry(
            "edit.zoomReset",
            zed_actions::ResetBufferFontSize::default(),
        ),
        entry("edit.heading1", writing::HeadingOne),
        entry("edit.heading2", writing::HeadingTwo),
        entry("edit.heading3", writing::HeadingThree),
        entry(
            "encodingselector.reopenWithEncoding",
            encoding_selector::Toggle,
        ),
        entry(
            "lineendingselector.selectEndOfLineSequence",
            line_ending_selector::Toggle,
        ),
        entry(
            "languageselector.selectLanguageMode",
            language_selector::Toggle,
        ),
        entry("editor.formatSelection", editor::actions::FormatSelections),
        entry("format.document", editor::actions::Format),
        entry("menu.find", zed_actions::buffer_search::Deploy::find()),
        entry(
            "menu.replace",
            zed_actions::buffer_search::Deploy::replace(),
        ),
        entry("menu.findAll", workspace::pane::DeploySearch::default()),
        entry("menu.goToLine", editor::actions::ToggleGoToLine),
        entry("menu.outline", zed_actions::outline::ToggleOutline),
        entry("menu.notes", shell::ShowNotes),
        MenuCommand {
            action: writing::new_note_command(window).boxed_clone(),
            ..entry("menu.newNote", writing::NewNote)
        },
        entry("menu.recovery", writing::OpenRecoveryFolder),
        entry(
            "menu.preview",
            zed_actions::preview::markdown::OpenPreviewToTheSide,
        ),
        MenuCommand {
            enabled: disk.compare,
            ..entry(disk.compare_label(), disk::CompareWithDisk)
        },
        MenuCommand {
            enabled: disk.merge,
            ..entry("external.merge", disk::MergeFromDisk)
        },
        MenuCommand {
            enabled: disk.reload,
            ..entry("external.reload", disk::ReloadFromDisk)
        },
        entry("deviceShare.title", share::ShareNote),
        entry("shell.sidebar", shell::ToggleSidebar),
        entry("menu.settings", shell::ShowSettings),
        entry("menu.update", updates::CheckForUpdates),
        entry("menu.about", writing::About),
        entry("shell.status", shell::ToggleStatusBar),
        entry(
            "shell.lineHighlight",
            appearance::SetLineHighlightPreference,
        ),
        entry("shell.folding", appearance::SetFoldingPreference),
        entry("menu.wrap", preferences::SetWrapPreference),
        entry("menu.lineNumbers", preferences::SetLineNumberPreference),
        entry("menu.minimap", preferences::SetMinimapPreference),
        entry("shell.syntax", writing::ToggleSyntaxColors),
        entry("shell.fileIcons", preferences::ToggleFileIcons),
        entry("shell.paths", writing::ToggleTabPaths),
        entry("shell.defaultNote", writing::ToggleDefaultNote),
        entry("shell.font", appearance::ChooseEditorFont),
        entry("shell.restore", appearance::ChooseRestoreMode),
        entry("sort.mode", appearance::ChooseNoteSortMode),
        entry("sort.order", appearance::ChooseNoteSortOrder),
        entry("settings.language", locale::ChooseLanguage),
        entry(
            "settings.kuromoji",
            japanese::ToggleJapaneseWordSegmentation,
        ),
        entry("format.markdown", formatting::ToggleMarkdownFormatOnSave),
        entry("format.monapad", formatting::ToggleMonapadFormatOnSave),
        entry("shell.themeFolder", shell::OpenThemesFolder),
        entry("menu.theme", zed_actions::theme_selector::Toggle::default()),
        entry("menu.keymap", writing::OpenKeymap),
        entry("menu.settingsFile", writing::OpenPreferences),
        entry("shell.folder", shell::NewNoteFolder),
        entry("shell.refresh", shell::RefreshNotes),
        entry("shell.back", shell::HistoryBack),
        entry("shell.forward", shell::HistoryForward),
        MenuCommand {
            enabled: pane.is_zoomed() || pane.active_item().is_some(),
            action: crate::pane_zoom::command(pane.is_zoomed(), window).boxed_clone(),
            key: focus_label,
            label: locale::text(focus_label).into(),
        },
        MenuCommand {
            enabled: selected_note,
            ..entry("sidePanel.copyText", note_actions::CopyNoteText)
        },
        MenuCommand {
            enabled: selected_note,
            ..entry("sidePanel.duplicate", note_actions::DuplicateNote)
        },
        MenuCommand {
            enabled: selected_note,
            ..entry(
                "sidePanel.convertToUntitled",
                note_actions::ConvertNoteToUntitled,
            )
        },
        MenuCommand {
            enabled: selected_note,
            ..entry("sidePanel.convertToFile", note_actions::ConvertNoteToFile)
        },
        qualified("shell.fontSize", "+", appearance::IncreaseEditorFontSize),
        qualified("shell.fontSize", "−", appearance::DecreaseEditorFontSize),
        qualified("shell.tabSize", "+", appearance::IncreaseTabSize),
        qualified("shell.tabSize", "−", appearance::DecreaseTabSize),
        qualified(
            "settings.resetSection",
            locale::text("menu.view"),
            preferences::ResetDisplaySettings,
        ),
        qualified(
            "settings.resetSection",
            locale::text("shell.writing"),
            preferences::ResetWritingSettings,
        ),
        qualified(
            "settings.resetSection",
            locale::text("shell.advanced"),
            preferences::ResetAdvancedSettings,
        ),
    ]
}

/// Show every published command in the shortcut editor, including actions that
/// are currently unavailable in the active pane.
pub fn keymap_commands(
    ws: &workspace::Workspace,
    window: &gpui::Window,
    cx: &gpui::App,
) -> Vec<keymap_editor::PublishedCommand> {
    let mut items = commands(ws, window, cx);
    items.retain(|item| !matches!(item.key, "pane.zoomIn" | "pane.zoomOut"));
    items.extend([
        entry("pane.zoomIn", workspace::ZoomIn),
        entry("pane.zoomOut", workspace::ZoomOut),
        entry("keys.toggleFocus", workspace::ToggleZoom),
        entry("menu.newNote", writing::NewNote),
        entry(
            if writing::default_is_note() {
                "workspace.newFile"
            } else {
                "menu.newNote"
            },
            writing::NewAlternateDocument,
        ),
        entry("keys.fold", editor::actions::ToggleFold),
        entry("keys.bookmark", editor::actions::ToggleBookmark),
        entry("workspace.goBack", shell::HistoryBack),
        entry("workspace.goForward", shell::HistoryForward),
        entry("menu.showCommands", zed_actions::command_palette::Toggle),
    ]);
    let mut result: Vec<keymap_editor::PublishedCommand> = Vec::new();
    for item in items {
        if result
            .iter()
            .any(|other| other.action.partial_eq(&*item.action))
        {
            continue;
        }
        let id = item.action.name();
        let category = match item.key {
            "menu.new" | "menu.newWindow" | "menu.open" | "menu.recent" | "menu.save"
            | "menu.saveAs" | "menu.quickOpen" | "menu.recovery" => "keys.file",
            "menu.newNote" | "menu.saveAsNote" | "menu.notes" | "shell.folder"
            | "shell.refresh" => "menu.notes",
            "menu.find" | "menu.replace" | "menu.findAll" => "shell.search",
            "menu.keymap" | "menu.settings" | "menu.settingsFile" | "menu.theme" => "menu.settings",
            key if key.starts_with("sidePanel.") || key.starts_with("sort.") => "menu.notes",
            key if key.starts_with("edit.")
                || key.starts_with("editor.")
                || key.starts_with("format.")
                || id.starts_with("editor::") =>
            {
                "keys.editor"
            }
            key if key.starts_with("settings.") || key.starts_with("shell.font") => "menu.settings",
            _ => "keys.workspace",
        };
        let arguments = match item.key {
            "menu.replace" => Some(r#"{"replace_enabled":true}"#),
            "shell.cursorAbove" | "shell.cursorBelow" => Some(r#"{"skip_soft_wrap":true}"#),
            _ => None,
        };
        result.push(keymap_editor::PublishedCommand {
            label: format!("{}: {}", locale::text(category), item.label).into(),
            action: item.action,
            arguments,
        });
    }
    // Numbered tab shortcuts have the same action ID and distinct JSON inputs.
    for (index, argument) in ["0", "1", "2", "3", "4", "5", "6", "7", "8"]
        .into_iter()
        .enumerate()
    {
        let name = locale::text("keys.switchTab").replace("{number}", &(index + 1).to_string());
        result.push(keymap_editor::PublishedCommand {
            label: format!("{}: {}", locale::text("keys.workspace"), name).into(),
            action: Box::new(workspace::ActivateItem(index)),
            arguments: Some(argument),
        });
    }
    result
}
