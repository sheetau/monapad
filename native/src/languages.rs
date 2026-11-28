//! Load native grammars on demand for files and tagged Monapad code blocks.
use std::sync::Arc;

use futures::FutureExt;
use language::{
    LanguageConfig, LanguageMatcher, LanguageName, LanguageQueries, LanguageRegistry,
    LoadedLanguage,
};

pub fn initialize(registry: &LanguageRegistry) {
    let grammars = grammars::native_grammars();
    let names: Vec<_> = grammars
        .iter()
        .map(|(name, _)| *name)
        .chain(["javascript"])
        .collect();
    registry.register_native_grammars(grammars);
    for name in names {
        if grammars::get_file(&format!("{name}/config.toml")).is_some() {
            register(registry, grammars::load_config(name), move || {
                grammars::load_queries(name)
            });
        }
    }
    register(
        registry,
        LanguageConfig {
            name: LanguageName::new_static("Markdown HTML"),
            grammar: Some("html".into()),
            hidden: true,
            ..Default::default()
        },
        || LanguageQueries {
            highlights: Some(include_str!("../grammar/markdown-html.scm").into()),
            ..Default::default()
        },
    );
    for (name, extensions, grammar, highlights) in notebook_grammars() {
        let id = name.to_ascii_lowercase();
        registry.register_native_grammars([(id.clone(), grammar)]);
        let config = LanguageConfig {
            name: LanguageName::new_static(name),
            grammar: Some(id.into()),
            matcher: Arc::new(LanguageMatcher {
                path_suffixes: extensions
                    .split_ascii_whitespace()
                    .map(Into::into)
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        };
        register(registry, config, move || LanguageQueries {
            highlights: Some(highlights.into()),
            ..Default::default()
        });
    }
}

fn register(
    registry: &LanguageRegistry,
    config: LanguageConfig,
    queries: impl Fn() -> LanguageQueries + Send + Sync + 'static,
) {
    registry.register_language(
        config.name.clone(),
        config.grammar.clone(),
        config.matcher.clone(),
        config.hidden,
        None,
        Arc::new(move || {
            let language = LoadedLanguage {
                config: config.clone(),
                queries: queries(),
                context_provider: None,
                toolchain_provider: None,
                manifest_name: None,
            };
            futures::future::ready(Ok(language)).boxed()
        }),
    );
}

fn notebook_grammars() -> Vec<(
    &'static str,
    &'static str,
    tree_sitter::Language,
    &'static str,
)> {
    vec![
        (
            "HTML",
            "html htm",
            tree_sitter_html::LANGUAGE.into(),
            tree_sitter_html::HIGHLIGHTS_QUERY,
        ),
        (
            "SCSS",
            "scss sass",
            tree_sitter_scss_modern::LANGUAGE.into(),
            tree_sitter_scss_modern::HIGHLIGHTS_QUERY,
        ),
        (
            "Less",
            "less",
            tree_sitter_less::language(),
            tree_sitter_less::HIGHLIGHTS_QUERY,
        ),
        (
            "XML",
            "xml svg",
            tree_sitter_xml::LANGUAGE_XML.into(),
            tree_sitter_xml::XML_HIGHLIGHT_QUERY,
        ),
        (
            "PowerShell",
            "ps1 psm1 psd1",
            tree_sitter_powershell::LANGUAGE.into(),
            tree_sitter_powershell::HIGHLIGHTS_QUERY,
        ),
        (
            "Batch",
            "bat cmd",
            tree_sitter_batch::LANGUAGE.into(),
            tree_sitter_batch::HIGHLIGHTS_QUERY,
        ),
        (
            "SQL",
            "sql",
            tree_sitter_sequel::LANGUAGE.into(),
            tree_sitter_sequel::HIGHLIGHTS_QUERY,
        ),
        (
            "C#",
            "cs",
            tree_sitter_c_sharp::LANGUAGE.into(),
            tree_sitter_c_sharp::HIGHLIGHTS_QUERY,
        ),
        (
            "Java",
            "java",
            tree_sitter_java::LANGUAGE.into(),
            tree_sitter_java::HIGHLIGHTS_QUERY,
        ),
        (
            "PHP",
            "php",
            tree_sitter_php::LANGUAGE_PHP_ONLY.into(),
            tree_sitter_php::HIGHLIGHTS_QUERY,
        ),
        (
            "Ruby",
            "rb",
            tree_sitter_ruby::LANGUAGE.into(),
            tree_sitter_ruby::HIGHLIGHTS_QUERY,
        ),
        (
            "Dockerfile",
            "Dockerfile Containerfile",
            tree_sitter_containerfile::LANGUAGE.into(),
            tree_sitter_containerfile::HIGHLIGHTS_QUERY,
        ),
        (
            "INI",
            "ini properties",
            tree_sitter_ini::LANGUAGE.into(),
            tree_sitter_ini::HIGHLIGHTS_QUERY,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_fenced_language_loads_its_highlight_query() {
        for (name, _, grammar, highlights) in notebook_grammars() {
            tree_sitter::Query::new(&grammar, highlights)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        }
    }
}
