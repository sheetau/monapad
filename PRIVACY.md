# Privacy

Monapad stores Notes, settings, the session database and recovery copies on your device. In the native Windows version the default data directory is `%APPDATA%\monapad\native`. Session records can contain unsaved document text, file paths and the last saved text of edited files. Opening a file in another Monapad process for the same profile forwards its path over the local loopback interface.

## Sharing a note

Choosing **Share to other devices** starts a temporary HTTP listener on a local network address. Anyone who can reach that address and has the link or QR code can read the selected text. The response contains a snapshot taken when you start sharing. Closing the sharing view revokes the link. An unused link expires after five minutes, with a two-minute lifetime after the first read.

## Settings and contact

The installed Windows app checks the project's GitHub Releases for updates. It requests release metadata and downloads an available installer over HTTPS. The update check sends the app version in its user agent. You can disable automatic checks with `"auto_update": false` in settings. Portable builds check when you choose **Check for Updates**.

The default settings turn off metrics and diagnostic telemetry. Themes and Japanese word segmentation use local resources. You can inspect the full source code in the repository.
