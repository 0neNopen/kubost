# Security

Security fixes target the latest 1.x release. Use the repository’s private vulnerability reporting channel when available. If it is unavailable, open an issue requesting a private contact method. Leave exploit details, personal paths, media names and configuration files out of public issues.

Include the affected version, Windows build, impact, reproduction steps with disposable files and any proposed fix in the private report.

## Live in 1.3.0

The CLI sends a maximum 4 KiB message to a window on the interactive desktop using Windows same-logon memory protection. Other processes in the same logon can send or impersonate status updates. Treat on-screen text as untrusted. No Live message can request ejection, media control, file launch or command execution. This channel opens no socket. Command lines can be visible to other software and shell history. Keep prompts, tokens, paths and personal data out of titles, details and summaries.

Monitoring starts enabled. Only explicitly supplied status drops under `%APPDATA%\kubost\agents` are read. Producer-owned JSON files are plaintext and remain on disk after dismissal. Restrict writes to your account and disable the monitor to stop watching and clear cards. Kubost never needs an agent’s own profile, prompt history or credentials.

The optional raw keyboard sink inspects only the virtual key needed to recognize Caps Lock, discards other input immediately and unregisters on disable. No input history is kept. Hardware reads and safe ejection run on a worker. Close open files before using Eject. A busy result means removal was not confirmed. Check Windows before unplugging a device.

Use the isolated probe under `target/phase3b-release` for review. It uses synthetic hardware, media and agent data with its own window and temporary directory.

## Local trust boundaries

Kubost runs in the interactive user session. It observes the last input timestamp and primary window geometry. It does not record keys or pointer history. Windows media controls work locally. Online album art fallback is enabled by default. Synced lyrics are opt-in. See [Music and privacy](README.md#music-and-privacy) for the metadata sent to each provider. Switch both features off to disable music requests. Treat the lyric and artwork caches as private listening history. Their hashed filenames are not encryption.

The shelf JSON contains full paths in plain text. Treat it as private. Opening a card asks the Windows Shell to use the associated application. Only open files you trust. Dragging out makes paths available to the receiving application. Filesystem paths, thumbnails and associated handlers may cause Windows to contact a file provider independently of Kubost.

Enabling startup writes the quoted executable path to the current user’s Run key under the value `Kubost`. Disable startup before moving or deleting that executable.


Automatic city detection and weather are on by default. IP geolocation exposes the request IP to its provider. Forecasts send coordinates and submitted city searches send the query. Treat the local caches as private. For offline prayer times select a built-in city and disable weather.

QR sharing starts a temporary listener on all IPv4 interfaces with a fresh 128-bit URL secret. It uses HTTP, so network observers can read both content and the secret. Only use it on a trusted network. Stop sharing to invalidate the URL. The listener offers a fixed set of file handles by index. Incoming files are untrusted. Kubost saves them with new names and never launches an upload automatically. Removing a Shelf reference leaves the received file in Downloads.
