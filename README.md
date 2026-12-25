![Monapad product preview](screenshots/monapad_product_preview.png)

<p align="center">
  <a href="https://sheetau.github.io/monapad/">Website</a>
  ·
  <a href="https://github.com/sheetau/monapad/releases">Releases</a>
  ·
  <a href="https://github.com/sheetau/monapad/blob/main/CONTRIBUTING.md">Contributing</a>
</p>

<div align="center">

|               | Windows 11 x64                                                                                     |
| ------------- | -------------------------------------------------------------------------------------------------- |
| **Installer** | [Monapad-Setup.exe](https://github.com/sheetau/monapad/releases/latest/download/Monapad-Setup.exe) |

</div>

<h1></h1>

**The text editor that thinks like a code editor**

Monapad is a fast Windows text editor for writers, built in Rust with GPUI. Fold a chapter by its heading, keep a second draft open beside it, and edit repeated phrases with multiple cursors. Your document stays in plain text.

If Monapad fits your writing workflow, [give it a star](https://github.com/sheetau/monapad).

## Features

- The native editor used 83% less memory on average than Monapad 1.5 across five editing scenarios in [our comparison with the Electron version](https://github.com/sheetau/monapad/releases/tag/v2.0.0).
- Drag tabs between windows, or split a pane to work on two passages side by side.
- Edit with multiple cursors, find and replace text, or jump to a file with the keyboard.
- Write headings with `#`, `##` and `###`. Fold a section, mark a list, or start a line with `-# ` for quieter subtext.
- Keep notes in the sidebar. Monapad names a new note from its first line and saves it as you type.
- Preview Markdown as you write and format lists and tables on demand.
- Compare your working copy with the file on disk. When both have changed, merge the edits and review the result before saving.
- Share the current note with a phone on the same network. Scan the temporary QR code to read the note, follow a link, or copy the full text.
- Use Japanese word selection and choose from five built-in color themes.

<p align="center">
  <img src="screenshots/monapad_ss_onyx.png" alt="Onyx" width="49%">
  <img src="screenshots/monapad_ss_dark.png" alt="Dark" width="49%"><br>
  <img src="screenshots/monapad_ss_ash.png" alt="Ash" width="49%">
  <img src="screenshots/monapad_ss_ayu.png" alt="Ayu" width="49%">
</p>

## Shortcuts

| Operation                                                       | Shortcut                       |
| --------------------------------------------------------------- | ------------------------------ |
| New tab / window                                                | Ctrl+T / Ctrl+N                |
| Open / save / save as                                           | Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| New Note (or draft when Notes are the default) / save as a Note | Ctrl+Alt+T / Ctrl+Alt+S        |
| Reopen the last closed tab                                      | Ctrl+Shift+T                   |
| Split right / above                                             | Ctrl+\ / Ctrl+K then Ctrl+\    |
| Move the active tab into its own window                         | Ctrl+Alt+N                     |
| Search / replace / project search                               | Ctrl+F / Ctrl+H / Ctrl+Shift+F |
| File finder / command palette                                   | Ctrl+P / Ctrl+Shift+P          |
| Compare the working copy with disk                              | Ctrl+Alt+D                     |
| Toggle heading levels 1–3 / subtext                             | Ctrl+Shift+1–3 / Ctrl+/        |
| Show or hide the sidebar                                        | Ctrl+B                         |
| Open settings in the sidebar                                    | Ctrl+,                         |

## Custom Themes

Choose a built-in theme in Settings, or select **Open themes folder** and add your own theme JSON there. Each entry in `themes` appears in the picker under its own `name`. See the [theme guide](CONTRIBUTING.md#themes) and the [built-in theme sources](native/assets/themes/) for examples.

## Contributing

We welcome theme and translation contributions. See the [contributing guide](CONTRIBUTING.md), or [open an issue](https://github.com/sheetau/monapad/issues) to report a bug or request a feature.

- Localization Contributors:
  - [zh-CN][Chinese]: [kazepu](https://github.com/kazepu)
  - [de-DE][German]: [Undertaker-afk](https://github.com/Undertaker-afk)
  - [pt-BR][Brazilian Portuguese]: [akaimxntis](https://github.com/akaimxntis)
  - [it-IT][Italian]: [Dikaios](https://github.com/zDikaios)
  - [es-ES][Spanish]: [Dikaios](https://github.com/zDikaios)

## License

Monapad is licensed under [GPL-3.0-or-later](LICENSE). The [development guide](docs/DEVELOPMENT.md) explains how to build and test the Windows release from source.
