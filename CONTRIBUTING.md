# Contributing to Monapad

Use the [native development guide](native/README.md) to build and exercise the Windows app. Author changes under `native/`. The separate Zed checkout is generated from the pinned revision, the checked-in lockfile and the patches in `native/patches/`.

## Themes

Monapad embeds five themes in the Windows executable. Their [JSON source files](native/assets/themes/) show how to group colors by role and specify player and syntax styles. [Monapad Dark](native/assets/themes/monapad-dark.json) is a complete example.

To add a theme, open Settings and choose **Open themes folder**. Save your JSON directly in that folder. Development and installed builds share the same themes folder by default. Set the top-level `name` to the theme family and give each entry in `themes` a unique `name`. The picker displays those entry names.

A minimal custom theme can specify just the colors it changes.

```json
{
  "name": "Notebook",
  "author": "Example",
  "themes": [{
    "name": "Notebook Night",
    "appearance": "dark",
    "style": {
      "editor.background": "#181a20",
      "editor.foreground": "#e2e5ed",
      "syntax": { "comment": { "color": "#8493aa", "font_style": "italic" } }
    }
  }]
}
```

Select the theme by its name in Settings. Saving edits to the file reloads its colors. Set `link_text.hover` to change the Ctrl+hover link color, which defaults to `text.accent`. Use `title.markup.markdown` for Markdown headings and `title.markup.h1` through `title.markup.h3` for Monapad headings. The legacy CSS importer uses `legacy-css.json` to map recognized custom properties and syntax styles to these roles. Widget layout, spacing and interaction are defined in Rust/GPUI.


## Translations

Monapad menu translations are UTF-8 JSON files in `native/locales/`. Keep the dotted keys consistent across catalogs. Add new languages to the catalog list in `native/src/locale.rs`. See the [translation guide](native/locales/README.md) for upstream labels and catalog checks.

## License

Monapad 2.0 is distributed under [GPL-3.0-or-later](LICENSE). The editor and workspace components come from Zed. Code carried forward from the MIT-licensed releases retains its [original notice](native/LICENSE-MONAPAD-MIT).
