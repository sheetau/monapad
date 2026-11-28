use anyhow::{Context, Result};
use std::collections::HashMap;
use std::fmt::Write;

/// diffy emits a textual conflict format. Give each distinct original line an ID
/// so literal conflict markers and unterminated final lines round-trip exactly.
pub fn keep_both(base: &str, local: &str, disk: &str) -> Result<String> {
    if let Ok(text) = diffy::merge(base, local, disk) {
        return Ok(text);
    }
    let mut ids = HashMap::new();
    let mut lines = Vec::new();
    let [base, local, disk] = [base, local, disk].map(|text| {
        let mut encoded = String::new();
        for line in text.split_inclusive('\n') {
            let id = ids.entry(line).or_insert_with(|| {
                lines.push(line);
                lines.len() - 1
            });
            writeln!(encoded, "{id}").expect("writing to String");
        }
        encoded
    });
    let mut options = diffy::MergeOptions::new();
    options.set_conflict_style(diffy::ConflictStyle::Merge);
    let encoded = options
        .merge(&base, &local, &disk)
        .unwrap_or_else(|conflicts| conflicts);
    let decode = |id: &str| -> Result<&str> {
        lines
            .get(id.parse::<usize>()?)
            .copied()
            .context("Invalid merge line")
    };
    let mut merged = String::new();
    let mut tokens = encoded.lines();
    while let Some(id) = tokens.next() {
        if id != "<<<<<<< ours" {
            merged.push_str(decode(id)?);
            continue;
        }
        let mut side = |end: &str| -> Result<String> {
            let mut content = String::new();
            for id in tokens.by_ref() {
                if id == end {
                    return Ok(content);
                }
                content.push_str(decode(id)?);
            }
            anyhow::bail!("Incomplete merge region")
        };
        let local = side("=======")?;
        let disk = side(">>>>>>> theirs")?;
        merged.push_str(&local);
        if !local.is_empty() && !local.ends_with('\n') && !disk.is_empty() {
            merged.push('\n');
        }
        merged.push_str(&disk);
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_both_preserves_literal_markers_and_final_newline() {
        let prefix = "<<<<<<< ours\n=======\n>>>>>>> theirs\n";
        let result = keep_both(
            &format!("{prefix}base"),
            &format!("{prefix}編集"),
            &format!("{prefix}disk"),
        )
        .unwrap();
        assert_eq!(result, format!("{prefix}編集\ndisk"));
        assert_eq!(
            keep_both("one\ntwo\nthree", "ONE\ntwo\nthree", "one\ntwo\nTHREE").unwrap(),
            "ONE\ntwo\nTHREE"
        );
        assert_eq!(keep_both("old", "same", "same").unwrap(), "same");
    }
}
