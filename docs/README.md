# Axia DE documentation

Axia DE is a Wayland desktop for Fedora with its own compositor, shell and native apps, being rewritten
in Rust. This folder documents how it works and how the migration is going. Some pages were written
for the earlier LordOS distribution (C server, React/JS shell) and still describe that design; the
Rust pages and the roadmap say what has already replaced it.

## Start here

| Document | What it covers |
|---|---|
| [STANDALONE.md](STANDALONE.md) | Axia DE as an independent desktop on Fedora |
| [ROADMAP-SHELL-RUST.md](ROADMAP-SHELL-RUST.md) | The Rust migration: phases, what is done and what is next |
| [RUST.md](RUST.md) | Rust in Axia DE: crates, boundaries and decisions |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Components and processes (historical: written before the Rust migration) |
| [SHORTCUTS.md](SHORTCUTS.md) | The shortcut dispatcher and the app switcher |
| [DESIGN.md](DESIGN.md) | Design guide for apps |
| [TROUBLESHOOTING.md](TROUBLESHOOTING.md) | Known problems and fixes |

## Build, release and tooling

| Document | What it covers |
|---|---|
| [RUST-BUILD.md](RUST-BUILD.md) | Build boundaries and memory |
| [XTASK.md](XTASK.md) | Development tools: `cargo xtask` |
| [REPOSITORY.md](REPOSITORY.md) | The independent repository |
| [COPR-UPDATES.md](COPR-UPDATES.md) | Updates through Copr |
| [FEDORA-LIVE.md](FEDORA-LIVE.md) | Fedora Live image with Axia DE |
| [RELEASING.md](RELEASING.md) | How a release is made |
| [COMPLIANCE.md](COMPLIANCE.md) | Licence compliance and the SBOM |
| [RESULTS.md](RESULTS.md) | Versioned measurements |
| [../CHANGELOG.md](../CHANGELOG.md) | What changed in each version |

## Rust migration

| Document | What it covers |
|---|---|
| [NATIVE-SHELL.md](NATIVE-SHELL.md) | The native shell |
| [NATIVE-APP-MIGRATION.md](NATIVE-APP-MIGRATION.md) | Migrating apps from JSX/JS to compiled Rust apps |
| [NATIVE-VIEW-PERFORMANCE.md](NATIVE-VIEW-PERFORMANCE.md) | Native view updates |
| [ROADMAP-AXIA-LIBS.md](ROADMAP-AXIA-LIBS.md) | `axia-libs`, the common interface of native apps |
| [RUST-APP-MODELS.md](RUST-APP-MODELS.md), [RUST-APP-MODE.md](RUST-APP-MODE.md) | App models and the isolated app mode |
| [STATE-RUST.md](STATE-RUST.md), [RUNTIME-MEMORY.md](RUNTIME-MEMORY.md) | Observable state and runtime caches |
| [SERVER-RUST-MIGRATION.md](SERVER-RUST-MIGRATION.md) | Server (C) to Rust |
| [SHELL-RUST-BASELINE.md](SHELL-RUST-BASELINE.md), [SHELL-RUST-API-INVENTORY.md](SHELL-RUST-API-INVENTORY.md), [SDK-RUST-ASSESSMENT.md](SDK-RUST-ASSESSMENT.md), [RUST-PROFILE-COMPARISON.md](RUST-PROFILE-COMPARISON.md), [LPK-SDK-BOUNDARY.md](LPK-SDK-BOUNDARY.md) | Phase 0 reports of the shell migration |
| [PLANO-DIVISAO-AXIA-SHELL.md](PLANO-DIVISAO-AXIA-SHELL.md) | Plan to split `axia-shell` and stop the build running out of memory |
| [WLROOTS.md](WLROOTS.md) | Decision on wlroots |

Per-area Rust pages: [RUST-CODECS.md](RUST-CODECS.md), [RUST-CRYPTO.md](RUST-CRYPTO.md),
[RUST-DESKTOP-MATERIALS.md](RUST-DESKTOP-MATERIALS.md), [RUST-DISK.md](RUST-DISK.md),
[RUST-MAIL.md](RUST-MAIL.md), [RUST-NETPERM.md](RUST-NETPERM.md), [RUST-PDF.md](RUST-PDF.md),
[RUST-PHOTOS.md](RUST-PHOTOS.md), [RUST-PLAYER.md](RUST-PLAYER.md), [RUST-REMINDERS.md](RUST-REMINDERS.md),
[RUST-SCREENSHOTS.md](RUST-SCREENSHOTS.md), [RUST-SESSION.md](RUST-SESSION.md),
[RUST-SETTINGS.md](RUST-SETTINGS.md), [RUST-SYSINFO.md](RUST-SYSINFO.md),
[RUST-TERMINAL.md](RUST-TERMINAL.md), [RUST-VT.md](RUST-VT.md), [RUST-WASM.md](RUST-WASM.md).

## Desktop and display

| Document | What it covers |
|---|---|
| [WAYLAND.md](WAYLAND.md) | Linux apps on the compositor |
| [WINDOWS.md](WINDOWS.md) | Moving and resizing windows, cursors |
| [DISPLAYS.md](DISPLAYS.md) | Several displays and HiDPI |
| [GPU.md](GPU.md) | GPU composition, dmabuf and the CPU path |
| [DOCK.md](DOCK.md), [DOCK-PREVIEWS.md](DOCK-PREVIEWS.md) | Dock, taskbar and live previews |
| [DESKTOPS.md](DESKTOPS.md) | Desktops and Overview |
| [LAYERS.md](LAYERS.md) | The stacking order |
| [ON-SCREEN-KEYBOARD.md](ON-SCREEN-KEYBOARD.md) | The on-screen keyboard |
| [THEMES-GUIDE.md](THEMES-GUIDE.md) | How to build a theme |
| [SPOTLIGHT.md](SPOTLIGHT.md), [CLIPBOARD.md](CLIPBOARD.md) | Search and the clipboard |
| [FILE-DRAG.md](FILE-DRAG.md) | File drag and drop |
| [TRACKPAD.md](TRACKPAD.md) | Touchpads, gestures and touchscreens |
| [SESSIONS.md](SESSIONS.md) | Login screen and sessions |
| [LANGUAGES.md](LANGUAGES.md) | Languages, regions and input methods |

## Privacy and security

| Document | What it covers |
|---|---|
| [PRIVACY.md](PRIVACY.md) | App isolation and permissions |
| [FIREWALL.md](FIREWALL.md) | The per-app firewall |
| [SIGNING.md](SIGNING.md) | Package and release signing |
| [PASSWORDS.md](PASSWORDS.md) | Passwords and the keyring |
| [../SECURITY.md](../SECURITY.md) | How to report a vulnerability |

## Apps

| Document | What it covers |
|---|---|
| [NATIVE-APPS.md](NATIVE-APPS.md) | Installable native apps (`.lpk`) |
| [APP-AUDIT.md](APP-AUDIT.md) | Which Fedora apps can stand in for ours |
| [WASM.md](WASM.md) | WebAssembly apps |
| [FILES.md](FILES.md), [ROADMAP-FILES.md](ROADMAP-FILES.md) | Files |
| [TERMINAL.md](TERMINAL.md) | Terminal |
| [EDITOR.md](EDITOR.md) | Text Editor |
| [NOTES.md](NOTES.md) | Notes |
| [DOCUMENTS.md](DOCUMENTS.md) | PDFs, archives, fonts and emoji |
| [PRINTING.md](PRINTING.md) | Printing and scanning |
| [MEDIA.md](MEDIA.md) | Photos, Player, Screenshots, Camera and Recorder |
| [MAIL.md](MAIL.md) | Mail, Calendar, Contacts and Reminders |
| [MONITOR.md](MONITOR.md) | Monitor |
| [SYSTEM.md](SYSTEM.md) | Disks, Backups, Logs, Clock and Help |
| [STORE.md](STORE.md) | Axia Store |

## System and hardware

| Document | What it covers |
|---|---|
| [SETTINGS.md](SETTINGS.md) | Settings hardware pages |
| [SOUND.md](SOUND.md) | Sound (PipeWire) |
| [FANS.md](FANS.md) | Fan control |
| [FEDORA-NETWORK-TRAY.md](FEDORA-NETWORK-TRAY.md) | Network and background applications on Fedora |
| [BENCHMARK.md](BENCHMARK.md) | System Information, LordBench and hardware reports |

## Assets

[screenshots/](screenshots/) holds the two screenshots shown in the repository README;
[packs/](packs/) holds a sample language pack and script test text.
