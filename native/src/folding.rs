use std::ops::Range;

/// Zed normalizes buffer line endings to LF. All returned offsets are UTF-8 bytes.
pub fn fold_ranges(text: &str, tab_size: usize) -> Vec<Range<usize>> {
    let tab_size = tab_size.max(1);
    let mut headings = Vec::new();
    let mut indents = Vec::new();
    let mut previous_body = None;
    let mut previous_end = 0;
    let mut ranges = Vec::new();
    let mut offset = 0;
    let mut lines = text.split_inclusive('\n');
    while let Some(line) = lines.next() {
        offset += line.len();
        let body = line
            .trim_end_matches('\n')
            .trim_start_matches([' ', '\t', '\u{00a0}', '\u{3000}']);
        if body.trim().is_empty() {
            continue;
        }
        let header_end = offset - usize::from(line.ends_with('\n'));
        let columns = line
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t' | '\u{00a0}' | '\u{3000}'))
            .fold(0, |column, c| {
                column
                    + if c == '\t' {
                        tab_size - column % tab_size
                    } else if c == '\u{3000}' {
                        2
                    } else {
                        1
                    }
            });
        let indent = columns / tab_size;
        let title = body.trim_start_matches('#');
        let hashes = body.len() - title.len();
        if (1..=6).contains(&hashes) && title.starts_with([' ', '\t', '\u{00a0}', '\u{3000}']) {
            finish_sections(&mut headings, indent + hashes, previous_end, &mut ranges);
            headings.push((indent + hashes, header_end));
            finish_sections(&mut indents, 0, previous_end, &mut ranges);
            previous_body = None;
            previous_end = header_end;
            continue;
        }

        finish_sections(&mut indents, indent, previous_end, &mut ranges);
        if let Some((parent_indent, parent_end)) = previous_body.take()
            && indent > parent_indent
        {
            indents.push((parent_indent, parent_end));
        }
        if body.starts_with("```") {
            // A fence is one entry for indentation and cannot parent a second indent fold.
            let mut end = text.len();
            for inner in lines.by_ref() {
                offset += inner.len();
                if inner
                    .trim_end_matches('\n')
                    .trim_matches([' ', '\t', '\u{00a0}', '\u{3000}'])
                    == "```"
                {
                    end = offset - usize::from(inner.ends_with('\n'));
                    break;
                }
            }
            if header_end < end {
                ranges.push(header_end..end);
            }
            previous_end = end;
        } else {
            previous_body = Some((indent, header_end));
            previous_end = header_end;
        }
    }
    finish_sections(&mut headings, 0, previous_end, &mut ranges);
    finish_sections(&mut indents, 0, previous_end, &mut ranges);
    ranges.sort_by_key(|range| range.start);
    ranges
}

/// Use CommonMark's block boundaries so headings inside fences cannot close a section.
pub fn markdown_sections(text: &str) -> Vec<Range<usize>> {
    use pulldown_cmark::{Event, Parser, Tag};
    let mut headings = Vec::new();
    let mut ranges = Vec::new();
    for (event, span) in Parser::new(text).into_offset_iter() {
        if let Event::Start(Tag::Heading { level, .. }) = event {
            let previous_end = text[..span.start].trim_end_matches(['\r', '\n']).len();
            finish_sections(&mut headings, level as usize, previous_end, &mut ranges);
            let heading_end = span.start + text[span.clone()].trim_end_matches(['\r', '\n']).len();
            headings.push((level as usize, heading_end));
        }
    }
    finish_sections(
        &mut headings,
        0,
        text.trim_end_matches(['\r', '\n']).len(),
        &mut ranges,
    );
    ranges.sort_by_key(|range| range.start);
    ranges
}

fn finish_sections(
    stack: &mut Vec<(usize, usize)>,
    level: usize,
    end: usize,
    ranges: &mut Vec<Range<usize>>,
) {
    while stack.last().is_some_and(|(depth, _)| *depth >= level) {
        let (_, start) = stack.pop().expect("open section");
        if start < end {
            ranges.push(start..end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folded(text: &str) -> Vec<&str> {
        fold_ranges(text, 4)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn japanese_headings_and_configured_indent_are_foldable() {
        let text = "#　章\n項目\n  - 下位\n　##　次節\n本文";
        let slices: Vec<_> = fold_ranges(text, 2).into_iter().map(|r| &text[r]).collect();
        assert_eq!(
            slices,
            ["\n項目\n  - 下位\n　##　次節\n本文", "\n  - 下位", "\n本文"]
        );
    }

    #[test]
    fn nests_headings_and_treats_code_fences_as_one_body_entry() {
        let text = "# 親\n本文\n\t# 子\n```言語\n# literal\n```\n\n# 次\n";
        assert_eq!(
            folded(text),
            [
                "\n本文\n\t# 子\n```言語\n# literal\n```",
                "\n```言語\n# literal\n```",
                "\n# literal\n```"
            ]
        );
    }

    #[test]
    fn keeps_trailing_blank_lines_inside_an_open_fence() {
        let text = "###\t見出し\n``` rust\n# text\n\n";
        assert_eq!(folded(text), ["\n``` rust\n# text\n\n", "\n# text\n\n"]);
    }

    #[test]
    fn indents_stop_at_siblings_and_headings() {
        let text = "予定\n    子\n        孫\n\n    次\n# 新\n本文\n";
        assert_eq!(
            folded(text),
            ["\n    子\n        孫\n\n    次", "\n        孫", "\n本文"]
        );
    }
}
