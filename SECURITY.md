# Security

Security fixes target the latest 1.x release. Use the repository’s private vulnerability reporting channel when available. If it is unavailable, open an issue requesting a private contact method. Leave exploit details, personal paths, media names and configuration files out of public issues.

Include the affected version, Windows build, impact, reproduction steps with disposable files and any proposed fix in the private report.

## Glass and music in 1.4.0

The GPU clips the composition backdrop and foreground to the shell. No desktop image is read or saved. Tests only read the probe’s render targets and installed geometry.

When no Windows media session is playing, the music worker can inspect default-output audio sessions. It uses a process snapshot for executable names, a peak meter and eligible visible window captions. It does not record audio, open target processes, inject code or store raw captions. The caption filter rejects paths, URLs, controls and common non-player processes. Title detection is heuristic. A misidentified artist or track may reach the enabled online services. Turn off **Online album art fallback** and **Real-time synced lyrics** to keep all music metadata local.

Playback commands target the selected player after verifying its window owner. A failed post can fall back to a media key only if that player already has focus. Tests dispatch no real commands. Use synthetic captions and session transitions only.

## Live

The CLI sends a maximum 4 KiB message to a window on the interactive desktop using Windows same-logon memory protection. Other processes in the same logon can send or impersonate status updates. Treat on-screen text as untrusted. No Live message can request ejection, media control, file launch or command execution. This channel opens no socket. Command lines can be visible to other software and shell history. Keep prompts, tokens, paths and personal data out of titles, details and summaries.

Monitoring starts enabled. Only explicitly supplied status drops under `%APPDATA%\kubost\agents` are read. Producer-owned JSON files are plaintext and remain on disk after dismissal. Restrict writes to your account and disable the monitor to stop watching and clear cards. Kubost never needs an agent’s own profile, prompt history or credentials.

The optional raw keyboard sink inspects only the virtual key needed to recognize Caps Lock, discards other input immediately and unregisters on disable. No input history is kept. Hardware reads and safe ejection run on a worker. Close open files before using Eject. A busy result means removal was not confirmed. Check Windows before unplugging a device.

Use the isolated probe under `target/phase5-release` for review. It uses synthetic hardware, media and agent data with its own window and temporary directory.

## Local trust boundaries

Kubost runs in the interactive user session. It observes the last input timestamp and primary window geometry. It does not record keys or pointer history. Windows media controls work locally. Online album art fallback is enabled by default. Synced lyrics are opt-in. See [Music and privacy](README.md#music-and-privacy) for the metadata sent to each provider. Switch both features off to disable music requests. Treat the lyric and artwork caches as private listening history. Their hashed filenames are not encryption.

The shelf JSON contains full paths in plain text. Treat it as private. Opening a card asks the Windows Shell to use the associated application. Only open files you trust. Dragging out makes paths available to the receiving application. Filesystem paths, thumbnails and associated handlers may cause Windows to contact a file provider independently of Kubost.

Enabling startup writes the quoted executable path to the current user’s Run key under the value `Kubost`. Disable startup before moving or deleting that executable.


Automatic city detection and weather are on by default. IP geolocation exposes the request IP to its provider. Forecasts send coordinates and submitted city searches send the query. Treat the local caches as private. For offline prayer times select a built-in city and disable weather.

## Shelf transfer in 1.5.0

The QR contains a bearer secret generated from 128 random bits. Anyone with a reachable link can download offered files, upload untrusted files and replace the laptop clipboard. Network observers on the Wi-Fi route can see HTTP traffic and the secret. Internet mode exposes a public HTTPS endpoint through Cloudflare, which terminates TLS and can read paths and content. This is unsuitable for confidential transfers. Trust the helper installation and local PATH before enabling it.

The Internet listener binds exclusively to loopback. Kubost starts the helper directly under a kill-on-close job, accepts only an exact HTTPS Quick Tunnel origin, and discards the logs. Stop, mode change, leaving Shelf, expiry and shutdown invalidate the session. There is no automatic fallback from Internet to LAN. Neither the capability nor received text belongs in logs.

Downloads use only indices into opened regular files. HTML, SVG and unknown formats are attachment-only. The embedded page loads no remote assets. Previews use an allowlist, sandboxed PDFs and plain text up to 256 KiB. Uploads are capped at 64 files per request and 100 MiB each. Disk space and repeated requests remain the user's responsibility. Incoming files receive unique names and are never launched. Removing a reference leaves the received file in Downloads. Review the contents before opening files or pasting notes, especially into terminals. Windows clipboard history or synchronization can retain copied text.
