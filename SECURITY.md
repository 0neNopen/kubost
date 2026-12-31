# Security

Security fixes target the latest 1.x release. Use the repository’s private vulnerability reporting channel when available. If it is unavailable, open an issue requesting a private contact method. Leave exploit details, personal paths, media names and configuration files out of public issues.

Include the affected version, Windows build, impact, reproduction steps with disposable files and any proposed fix in the private report.

## Local trust boundaries

Kubost runs in the interactive user session. It observes the last input timestamp and foreground window geometry. It does not record keys or pointer history. Media metadata and decoded thumbnails stay in memory.

The shelf JSON contains full paths in plain text. Treat it as private. Opening a card asks the Windows Shell to use the associated application. Only open files you trust. Dragging out makes paths available to the receiving application. Filesystem paths, thumbnails and associated handlers may cause Windows to contact a file provider independently of Kubost.

Enabling startup writes the quoted executable path to the current user’s Run key under the value `Kubost`. Disable startup before moving or deleting that executable.
