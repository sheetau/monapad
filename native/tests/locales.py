"""Validate the embedded catalogs and the localization keys used by the native UI."""
from collections import Counter
import json
from pathlib import Path
import re


NATIVE = Path(__file__).resolve().parents[1]
FIELD = re.compile(r"\{([a-zA-Z][a-zA-Z0-9_]*)\}")


def unique(pairs):
    values = {}
    for key, value in pairs:
        if key in values:
            raise ValueError(f"Duplicate key {key!r}")
        values[key] = value
    return values


def check():
    locale_rs = (NATIVE / "src/locale.rs").read_text(encoding="utf8")
    locales = re.findall(r'include_str!\("\.\./locales/([^"]+\.json)"\)', locale_rs)
    assert locales and locales[0] == "en-US.json"
    files_on_disk = {p.name for p in (NATIVE / "locales").glob("*.json")} - {"sources.json"}
    assert set(locales) == files_on_disk, set(locales) ^ files_on_disk
    catalogs = {}
    for name in locales:
        path = NATIVE / "locales" / name
        values = json.loads(path.read_text(encoding="utf8"), object_pairs_hook=unique)
        for key, value in values.items():
            assert isinstance(value, str) and value.strip() and "\ufffd" not in value, (name, key)
        catalogs[name] = values
    english = catalogs[locales[0]]
    for name, values in catalogs.items():
        assert values.keys() == english.keys(), (name, values.keys() ^ english.keys())
        for key, value in values.items():
            fields = Counter(FIELD.findall(value))
            assert fields == Counter(FIELD.findall(english[key])), (name, key, fields)
            literal = FIELD.sub("", value)
            assert "{" not in literal and "}" not in literal, (name, key)
    sources = json.loads((NATIVE / "locales/sources.json").read_text(encoding="utf8"), object_pairs_hook=unique)
    assert sources.keys() == english.keys(), sources.keys() ^ english.keys()
    pattern = re.compile(r'(?:\b(?:label|text|localized|entry|qualified)\s*\(\s*)"([A-Za-z][\w]*(?:\.[\w]+)+)"')
    files = list((NATIVE / "src").rglob("*.rs")) + list((NATIVE / "patches").rglob("*.patch"))
    for path in files:
        source = path.read_text(encoding="utf8")
        if path.suffix == ".patch":
            source = "\n".join(line[1:] for line in source.splitlines() if line.startswith("+"))
        else:
            production = source.split("#[cfg(test)]", 1)[0]
            raw_labels = re.findall(
                r'\b(?:Label::new|Tooltip::text|aria_label|set_placeholder_text|detach_and_prompt_err)'
                r'\s*\(\s*"([^"]*[A-Za-z][^"]*)"', production,
            )
            assert not raw_labels, (path.name, "UI text needs a catalog key", raw_labels)
        keys = set(pattern.findall(source))
        assert keys <= english.keys(), (path.name, keys - english.keys())
    print(f"PASS: {len(catalogs)} catalogs, {len(english)} keys, named fields, references and translation sources.")


if __name__ == "__main__":
    check()
