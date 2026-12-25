//! Native document formatting through Zed's manual and on-save transactions.
use anyhow::Result;
use dprint_plugin_markdown::configuration::{ConfigurationBuilder, HardBreakKind};
use gpui::App;
use project::lsp_store::{NativeDocumentFormatters, NativeFormat};
use settings::{FormatOnSave, Settings};
use std::ops::Range;

gpui::actions!(
    monapad,
    [ToggleMarkdownFormatOnSave, ToggleMonapadFormatOnSave]
);

pub fn init(cx: &mut App) {
    cx.set_global(NativeDocumentFormatters(
        [
            ("Markdown".into(), markdown as NativeFormat),
            ("Monapad".into(), notebook as NativeFormat),
        ]
        .into_iter()
        .collect(),
    ));
}

pub fn enabled(language: &'static str, cx: &App) -> bool {
    let all = language::language_settings::AllLanguageSettings::get_global(cx);
    !matches!(
        all.language(None, Some(&language.into()), cx)
            .format_on_save,
        FormatOnSave::Off
    )
}

pub fn enabled_for_buffer(buffer: &language::Buffer, cx: &App) -> bool {
    buffer
        .language()
        .is_some_and(|lang| matches!(lang.name().as_ref(), "Monapad" | "Markdown"))
        && !matches!(
            language::language_settings::LanguageSettings::for_buffer(buffer, cx).format_on_save,
            FormatOnSave::Off
        )
}

fn toggle(language: &'static str, cx: &mut App) {
    let value = if enabled(language, cx) {
        FormatOnSave::Off
    } else {
        FormatOnSave::On
    };
    settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
        file.project
            .all_languages
            .languages
            .0
            .entry(language.into())
            .or_default()
            .format_on_save = Some(value.clone());
    });
}

pub fn install(ws: &mut workspace::Workspace) {
    ws.register_action(|_, _: &ToggleMarkdownFormatOnSave, _, cx| toggle("Markdown", cx));
    ws.register_action(|_, _: &ToggleMonapadFormatOnSave, _, cx| toggle("Monapad", cx));
}

fn markdown(text: &str, ranges: &[Range<usize>]) -> Result<Option<String>> {
    // dprint normalizes hard breaks to one style. Protect explicit backslashes
    // as well as the whitespace after a Windows path in mixed-style documents.
    let mut protected = String::new();
    let mut replacements = Vec::new();
    let mut prefix = String::from("MonapadTrailingSpace");
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let end = offset + body.len();
        let trimmed = body.trim_end_matches([' ', '\t']);
        if trimmed.ends_with('\\') && (trimmed.len() < body.len() || line.ends_with('\n')) {
            if replacements.is_empty() {
                while text.contains(&prefix) {
                    prefix.push('Z');
                }
            }
            let start = offset + trimmed.len();
            let last = replacements
                .last()
                .map_or(0, |(r, _): &(Range<usize>, String)| r.end);
            protected.push_str(&text[last..start]);
            let token = format!("{prefix}{}Z", replacements.len());
            protected.push_str(&token);
            replacements.push((start..end, token));
        }
        offset += line.len();
    }
    if replacements.is_empty() {
        return markdown_unprotected(text, ranges);
    }
    protected.push_str(&text[replacements.last().unwrap().0.end..]);
    let translate = |offset: usize| {
        let mut shifted = offset;
        for (original, token) in &replacements {
            if offset <= original.start {
                break;
            }
            shifted -= offset.min(original.end) - original.start;
            shifted += token.len();
        }
        shifted
    };
    let ranges: Vec<_> = ranges
        .iter()
        .map(|r| translate(r.start)..translate(r.end))
        .collect();
    let Some(formatted) = markdown_unprotected(&protected, &ranges)? else {
        return Ok(None);
    };
    let mut parts = formatted.split(&prefix);
    let mut restored = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (index, rest) = part
            .split_once('Z')
            .ok_or_else(|| anyhow::anyhow!("Incomplete whitespace marker"))?;
        let (original, _) = replacements
            .get(index.parse::<usize>()?)
            .ok_or_else(|| anyhow::anyhow!("Unknown whitespace marker"))?;
        restored.push_str(&text[original.clone()]);
        restored.push_str(rest);
    }
    Ok((restored != text).then_some(restored))
}

fn markdown_unprotected(text: &str, ranges: &[Range<usize>]) -> Result<Option<String>> {
    let config = ConfigurationBuilder::new()
        .hard_break_kind(HardBreakKind::DoubleSpace)
        .build();
    if ranges.is_empty() {
        return Ok(dprint_plugin_markdown::format_text(
            text,
            &config,
            |_, _, _| Ok(None),
        )?);
    }
    let mut output = text.to_owned();
    let mut ranges = ranges.to_vec();
    ranges.sort_by_key(|range| range.start);
    for range in ranges.into_iter().rev() {
        if let Some(formatted) =
            dprint_plugin_markdown::format_text_range(&output, range, &config, |_, _, _| Ok(None))?
        {
            output = formatted;
        }
    }
    Ok((output != text).then_some(output))
}

/// Notebook indentation describes an outline. Format consecutive Markdown lines
/// at the same outline depth as one document so lists, quotes and tables retain
/// their block context. Reattach the exact prefix to every formatted content line.
pub(crate) fn notebook(text: &str, ranges: &[Range<usize>]) -> Result<Option<String>> {
    if !text.lines().any(|line| {
        let body = line.trim_start_matches([' ', '\t', '\u{a0}', '\u{3000}']);
        body.len() != line.len() || notebook_marker(body).is_some() || body.starts_with('>')
    }) {
        return Ok(markdown(text, ranges)?.and_then(|mut new| {
            if !text.ends_with('\n') {
                new.truncate(new.trim_end_matches('\n').len());
            }
            (new != text).then_some(new)
        }));
    }
    let mut output = String::with_capacity(text.len());
    let mut run = Vec::new();
    let mut prefix = "";
    let mut offset = 0;
    let (literals, lists) = markdown_blocks(text);
    let mut protected = literals.into_iter().peekable();
    let mut lists = lists.into_iter().peekable();
    #[derive(Clone, Copy, PartialEq)]
    enum Block {
        Text,
        Subtext,
        Quote,
    }
    let mut previous: Option<Block> = None;
    let mut fence: Option<(char, usize)> = None;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        let body = line.trim_start_matches([' ', '\t', '\u{a0}', '\u{3000}']);
        let indent = &line[..line.len() - body.len()];
        while lists.next_if(|span| span.end <= offset).is_some() {}
        let nested_list = lists
            .peek()
            .is_some_and(|span| span.start < offset && offset < span.end);
        let depth = if nested_list && indent.bytes().all(|c| c == b' ') {
            ""
        } else {
            indent
        };
        while protected.next_if(|span| span.end <= offset).is_some() {}
        let literal = protected.peek().is_some_and(|span| span.start < end);
        let selected = ranges.is_empty() || ranges.iter().any(|r| r.start < end && offset < r.end);
        let marker = if literal && fence.is_none() {
            None
        } else {
            fence_marker(body)
        };
        let fenced = fence.is_some() || marker.is_some();
        if let Some((kind, len)) = fence {
            if marker.is_some_and(|(c, n)| c == kind && n >= len && body[n..].trim().is_empty()) {
                fence = None;
            }
        } else if let Some(marker) = marker {
            fence = Some(marker);
        }
        let special = notebook_marker(body);
        // Notebook quote lines end where their explicit markers end. CommonMark's
        // lazy continuation would otherwise pull the next notebook line into a quote.
        let block = if literal || fenced {
            Block::Text
        } else if special.is_some_and(|(marker, _, _)| marker == "-#") {
            Block::Subtext
        } else if body.starts_with('>') {
            Block::Quote
        } else {
            Block::Text
        };
        let current = (selected && !body.trim().is_empty()).then_some(block);
        let boundary = previous
            .zip(current)
            .is_some_and(|(last, next)| last != next || next == Block::Subtext);
        previous = current;
        if boundary {
            flush_markdown(&mut output, prefix, &mut run)?;
            output.push('\n');
        }
        if literal || fenced || !selected || special.is_some() || prefix != depth {
            flush_markdown(&mut output, prefix, &mut run)?;
        }
        if literal || fenced || !selected {
            output.push_str(line);
        } else if let Some((marker, spacing, content)) = special {
            output.push_str(indent);
            output.push_str(marker);
            output.push_str(if spacing.bytes().all(|c| c == b' ') {
                " "
            } else {
                spacing
            });
            // Heading text has inline Markdown semantics even if its first
            // character would otherwise start a new list or a quoted block.
            let inline = format!("###### {}", content.trim_end_matches('\n'));
            let formatted = markdown(&inline, &[])?.unwrap_or(inline);
            output.push_str(
                formatted
                    .strip_prefix("###### ")
                    .unwrap_or(content)
                    .trim_end_matches('\n'),
            );
            if line.ends_with('\n') {
                output.push('\n');
            }
        } else {
            prefix = depth;
            run.push(&line[depth.len()..]);
        }
        offset = end;
    }
    flush_markdown(&mut output, prefix, &mut run)?;
    Ok((output != text).then_some(output))
}

fn flush_markdown(output: &mut String, prefix: &str, lines: &mut Vec<&str>) -> Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let first = lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(first, |i| i + 1);
    for line in &lines[..first] {
        output.push_str(prefix);
        output.push_str(line);
    }
    if first < end {
        let original = lines[first..end].concat();
        let formatted = markdown(&original, &[])?.unwrap_or_else(|| original.clone());
        for (index, line) in formatted.trim_end_matches('\n').split('\n').enumerate() {
            if index > 0 {
                output.push('\n');
            }
            if !line.is_empty() {
                output.push_str(prefix);
            }
            output.push_str(line);
        }
        if original.ends_with('\n') {
            output.push('\n');
        }
    }
    for line in &lines[end..] {
        output.push_str(prefix);
        output.push_str(line);
    }
    lines.clear();
    Ok(())
}

fn fence_marker(body: &str) -> Option<(char, usize)> {
    let kind = body.chars().next()?;
    if !matches!(kind, '`' | '~') {
        return None;
    }
    let count = body.bytes().take_while(|b| *b == kind as u8).count();
    (count >= 3).then_some((kind, count))
}

fn notebook_marker(body: &str) -> Option<(&str, &str, &str)> {
    let end = body.find(char::is_whitespace)?;
    let marker = &body[..end];
    let rest = &body[end..];
    let content = rest.trim_start_matches([' ', '\t', '\u{a0}', '\u{3000}']);
    let spacing = &rest[..rest.len() - content.len()];
    let is_marker = matches!(marker, "#" | "##" | "###" | ">" | "-" | "+" | "*")
        || marker
            .strip_suffix([')', '.'])
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if spacing.is_empty() || !(marker == "-#" || is_marker && !spacing.bytes().all(|b| b == b' ')) {
        return None;
    }
    Some((marker, spacing, content))
}

fn markdown_blocks(text: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
    let mut literals = Vec::new();
    let mut lists = Vec::new();
    for (event, span) in Parser::new_ext(text, Options::all()).into_offset_iter() {
        match event {
            Event::Start(
                Tag::CodeBlock(CodeBlockKind::Fenced(_)) | Tag::MetadataBlock(_) | Tag::HtmlBlock,
            ) => literals.push(span),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => {
                // A leading tab is a notebook outline level. Ordinary Markdown
                // code indented with spaces keeps its contents byte for byte.
                let start = text[..span.start].rfind('\n').map_or(0, |i| i + 1);
                let mut offset = start;
                for line in text[start..span.end].split_inclusive('\n') {
                    let end = offset + line.len();
                    if line.starts_with("    ") && !line.trim_start_matches(' ').starts_with('\t') {
                        literals.push(offset..end);
                    }
                    offset = end;
                }
            }
            Event::Code(_) if text[span.clone()].contains('\n') => literals.push(span),
            Event::Start(Tag::List(_)) => lists.push(span),
            _ => {}
        }
    }
    (literals, lists)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notebook_preserves_structure_and_literal_bytes() {
        let input = concat!(
            "\t##   title\n\t\t-#   subtext\n\t1.   list\n\t-\t  aligned\n\n",
            "```md\n#   literal\n```\n~~~\n#   tilde\n~~~\n\tbody  `code`  ",
        );
        let expected = input
            .replace("##   title", "## title")
            .replace("\t\t-#   subtext\n", "\n\t\t-# subtext\n\n")
            .replace("1.   list", "1. list")
            .replace("body  `code`  ", "body `code`");
        assert_eq!(
            notebook(input, &[]).unwrap().as_deref(),
            Some(expected.as_str())
        );
        assert!(notebook(&expected, &[]).unwrap().is_none());
    }

    #[test]
    fn selection_leaves_other_paragraphs_and_literal_blocks_alone() {
        let source =
            "---\ntitle:  literal\n---\n\n<div>\n#   html\n</div>\n\n##   日本語\n\n>   other";
        let start = source.find("##").unwrap();
        let ranges = [start..source.find("\n\n>").unwrap()];
        assert_eq!(
            notebook(source, &ranges).unwrap(),
            Some(source.replace("##   ", "## "))
        );

        let source = "#   First\n\n#   Second\n\n```rust\nlet   y=2;\n```\n";
        let start = source.find("Second").unwrap();
        assert_eq!(
            markdown(source, &[start..start + 1]).unwrap(),
            Some(source.replace("#   Second", "# Second"))
        );
    }
    #[test]
    fn quote_and_subtext_are_separate_notebook_blocks() {
        let input = "intro\n-#   caption\n> first\n> second\nbody\n\t-# child";
        let expected = "intro\n\n-# caption\n\n> first\n> second\n\nbody\n\n\t-# child";
        assert_eq!(notebook(input, &[]).unwrap().as_deref(), Some(expected));
        assert!(notebook(expected, &[]).unwrap().is_none());
    }

    #[test]
    fn mixed_hard_breaks_survive_formatting_and_selection() {
        let source = "#   Title\n\n日本語  \nnext\\\nlast  \nline\n";
        let expected = source.replace("#   ", "# ");
        for formatter in [markdown, notebook] {
            assert_eq!(formatter(source, &[]).unwrap(), Some(expected.clone()));
            assert!(formatter(&expected, &[]).unwrap().is_none());
            assert!(formatter(&expected, &[0..expected.len()]).unwrap().is_none());
        }
        let outline = "\tfirst  \n\tsecond\\\n\tthird";
        assert!(notebook(outline, &[]).unwrap().is_none());
    }

    #[test]
    fn formatting_preserves_backslashes_before_trailing_whitespace() {
        let body = "日本語\\ \nnext\\\\  \nfinal\\\t\n";
        let input = format!("##   example\n\n{body}");
        let expected = input.replace("##   ", "## ");
        for formatter in [markdown, notebook] {
            assert_eq!(formatter(&input, &[]).unwrap(), Some(expected.clone()));
            assert!(formatter(&expected, &[]).unwrap().is_none());
            let i = input.find("example").unwrap();
            assert_eq!(
                formatter(&input, &[i..i + 2]).unwrap(),
                Some(expected.clone())
            );
        }
    }

    #[test]
    fn literal_fence_text_does_not_hide_the_following_outline() {
        let source = "---\ntitle: literal\n~~~\n---\n\n    #   raw code\n\n\t-#   next\n";
        assert_eq!(
            notebook(source, &[]).unwrap(),
            Some(source.replace("-#   next", "-# next"))
        );
    }

    #[test]
    fn outline_tables_lists_and_subtext_use_markdown_rules() {
        let source = "*   **hello**\n*   world\n\n| a | longer |\n|---|---|\n| entry | x |\n";
        let expected = markdown(source, &[]).unwrap().unwrap();
        assert_eq!(notebook(source, &[]).unwrap().unwrap(), expected);
        let input = "\t|a|bb|\n\t|---|---|\n\t|ccc|d|\n\t\t-#   Some    **text**\n";
        let formatted = notebook(input, &[]).unwrap().unwrap();
        assert!(formatted.starts_with("\t| a"));
        assert!(formatted.ends_with("\t\t-# Some **text**\n"));
        assert_eq!(notebook(&formatted, &[]).unwrap(), None);
    }
}
