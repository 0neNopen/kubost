# Security

Security fixes target the latest 1.x release. Use the repository’s private vulnerability reporting channel when available. If it is unavailable, open an issue requesting a private contact method. Leave exploit details, personal paths, media names and configuration files out of public issues.

Include the affected version, Windows build, impact, reproduction steps with disposable files and any proposed fix in the private report.

## Local trust boundaries

Kubost runs in the interactive user session. It observes the last input timestamp and primary window geometry. It does not record keys or pointer history. Windows media controls work locally. Online album art fallback is enabled by default. Synced lyrics are opt-in. See [Music and privacy](README.md#music-and-privacy) for the metadata sent to each provider. Switch both features off to disable music requests. Treat the lyric and artwork caches as private listening history. Their hashed filenames are not encryption.

The shelf JSON contains full paths in plain text. Treat it as private. Opening a card asks the Windows Shell to use the associated application. Only open files you trust. Dragging out makes paths available to the receiving application. Filesystem paths, thumbnails and associated handlers may cause Windows to contact a file provider independently of Kubost.

Enabling startup writes the quoted executable path to the current user’s Run key under the value `Kubost`. Disable startup before moving or deleting that executable.


Automatic city detection and weather are on by default. IP geolocation exposes the request IP to its provider. Forecasts send coordinates and submitted city searches send the query. Treat the local caches as private. For offline prayer times select a built-in city and disable weather.

QR sharing starts a temporary listener on all IPv4 interfaces with a fresh 128-bit URL secret. It uses HTTP, so network observers can read both content and the secret. Only use it on a trusted network. Stop sharing to invalidate the URL. The listener offers a fixed set of file handles by index. Incoming files are untrusted. Kubost saves them with new names and never launches an upload automatically. Removing a Shelf reference leaves the received file in Downloads.
