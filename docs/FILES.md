# Arquivos

Pending work is tracked in [ROADMAP-FILES.md](ROADMAP-FILES.md).

The launcher name remains **Arquivos** in Portuguese (**Files** in English).
Its description is “Axia file explorer”. The app and native open/save/folder
choosers share one Rust implementation in `apps/files/`.

## Shared traditional appearance

`native_style.rs` owns the Adwaita/GTK 3-inspired palette, control metrics and
frame plan in Rust. All native app content receives the shared style through
`AppHost`, including fullscreen/PiP and auxiliary app windows. Published app
tokens carry it to isolated native apps as well. The default shell uses the
same Rust plan for all server-decorated frames; app-owned title bars keep their
own structure.

Settings → Appearance → Traditional style in native applications restores the
previous style live when disabled, preserving app state. `nativeAppearance` is
the shared preference; `filesAppearance` is retained for old settings compatibility.
External apps default to GTK/Adwaita and their own controls. The old browser CSS
and VS Code icon adapter are opt-in; schema 2 retires their managed overrides
once on upgrade without removing personal CSS, editor themes or other settings.
Reopen external apps to clear their cached title-bar styling.

The Rust plan uses smaller shadows and the existing 40 px frame/content geometry.
App colors and control geometry change; existing glass, effect preferences and
backdrop caches are preserved. The compositor, renderer, drag/resize/input paths
and shell/Dock styling remain unchanged. This does not replace the renderer with
GTK or migrate all app logic to Rust; no GTK dependency is added.

`lord.appearance.request` is a pure Rust style transport, independent of Files
sessions and workers. Only mode, accent and glass-related scalar values cross
it. The SDK caches one plan per current appearance, compares scalar inputs
before serialization and reuses merged token objects with a WeakMap. Opening
or repainting another window does not invoke Rust again for the same appearance.
Wallpaper catalogs, app state and large lists never enter this cache.
`ThemeScope` only provides context and never changes shell tokens or the portal.

Files and all native file pickers use this same Rust palette and frame. Their
unchanged appearance/frame metadata is omitted from poll replies, so scrolling
does not repeatedly update the frame or trigger directory scans.

## Architecture

- `model.rs` owns each window's tabs, location/history, selection, search,
  clipboard actions, preferences and auxiliary dialogs. A browser and its file
  chooser have separate handles and cannot change each other's selection.
- `ui.rs` describes the complete interface as compositor widgets: sidebar,
  toolbars, file views, menus, information, previews and confirmations.
- `operations.rs`, `policy.rs` and `trash.rs` implement copy/move/rename,
  permissions, bounded directory walks and freedesktop Trash. `compat.rs`
  retains `fsops.h`'s C ABI for existing desktop consumers such as
  backup. The previous `server/src/fsops.c` implementation was removed.
- `thumbnails.rs` generates image thumbnails lazily, outside the interface thread.
  `video_thumbnails.rs` schedules visible video posters through the confined media
  helper and its disk cache, with at most two requests per window.
- `udisks.rs` implements bounded, asynchronous mount/unmount/safe removal over
  the system UDisks2 D-Bus service, with polkit authorization. It unmounts all
  mounted partitions before powering off a removable drive, never forces a busy
  unmount and never powers off an internal drive. No LordOS root helper or shell
  command is used. `volumes.rs` maps native device facts into the sidebar.
- `network.rs` uses Fedora's GIO/GVfs and a private worker context to connect
  to network folders. Authentication and trust questions use the same Rust
  dialog system. Passwords are not put in command arguments or preferences.
- The browser, the open, save and folder dialogs and the transfer window are
  the native view in `native_app.rs`; `sdk/nativefiles.js` carries out the
  desktop service effects they ask for (opening apps, media/document/archive
  helpers). A dialog is that view in a modal frame (`sdk/rustfiles.js`): it
  leaves the title, menus and frame of the window underneath alone, and answers
  with the `choose`, `cancel` and `close` effects.
- The transfer window attaches to the session that started the copy
  (`transferOwner`): there is no second browser or copy worker. It can only
  cancel or dismiss jobs, keeps the session alive after the browser closes, and
  closes itself when the session is gone.
- `server/src/ui/js_files.c` transports JSON between QuickJS and Rust for the
  shell's few service calls (the portal's request and answer, mounting disks).
  These adapters contain no file navigation or selection model.

`apps/files/manifest.rs` registers the compiled app through `rust/native_apps.rs`.
All application sources are Rust; `apps/files` has no JSX or JSON manifest. `sdk/filepicker.jsx` preserves
callers' existing component API. Notes, Editor, Contacts, Settings, Mail and
Passwords use this shared chooser. Isolated apps retain their descriptor
broker: they receive the selected file descriptor, never the desktop's
filesystem API, and `FilePicker` there answers as cancelled (use `openFile` or
`saveFile`). `sdk/powerbox.jsx` only queues requests and returns results.

External host applications using `org.freedesktop.portal.FileChooser` are routed
through the same Rust open/save/folder chooser. The session's existing public
portal now implements OpenFile, SaveFile, SaveFiles, request responses and Close.
`portal_files.c` only transports D-Bus messages; `external.rs` validates folders,
normalizes filters and escapes file URIs, and `Powerbox` queues the native dialogs.
Requests are bounded, bound to their caller and cancelled when the caller exits.
The Fedora session sets GTK_USE_PORTAL=1 for compatible GTK/Electron apps.

This is a host-session portal implementation, not a replacement for Flatpak's
document-export/grant service. Application-specific extra `choices` are explicitly
rejected instead of silently accepting defaults. Standard glob/current filters,
common MIME filters, multiple files, suggested folders/names and multi-file save
locations are handled. Dialogs implemented directly by an application do not use
this interface and retain that application's UI. Activating the session environment
change requires a new login and restarting external applications.

## Window design

The browser keeps the theme's existing window frame, rounded corners and traffic
light controls. Rust supplies the content through the same Axia toolbar, controls,
fonts and theme colors: a compact toolbar, neutral sidebar selection, folder path
bar and a tab strip shown only with multiple tabs. Narrow windows use one view
switcher; all four modes remain available in the View menu. Long tab strips keep
the active tab visible and provide buttons to reach the remaining tabs.

Context menus use the exact shared popover component used by the default theme's
menu bar, including backdrop blur, tint, separators, hover, keyboard navigation and
submenus. Rust only supplies applicable actions; unavailable commands are omitted.
Open With, tags and view choices are grouped in submenus rather than a long list.

File choosers use this same content inside a modal sheet; they keep their own
Open/Save and Cancel actions. Information, previews and confirmations stay within
the owning window, with scrollable content and actions accessible after resizing.
Icon columns share the available width evenly, reserving 12 pixels for the
scrollbar. At the default zoom, columns target at least 104 pixels, icons and
thumbnails are 80 pixels, and rows are 124 pixels in short windows or 132 pixels
in taller views. Filenames keep two lines; the icon shrinks if a window is too
narrow. Rendering, keyboard movement, scrolling and PDF requests use the same
grid geometry.
Rust response effects are queued independently of React rendering, so batched
snapshots cannot drop an open, preview, mount or resource-release operation.
Visible file rows, keyboard navigation and scrollbar movement share one Rust
layout calculation, including gallery previews, search, errors and tab height.
Ancestor columns are virtualized too, so large folders remain fully reachable.

Long file names use a two-line ellipsis in Icons and a single-line ellipsis in List,
columns and the sidebar. Hovering a file tile (including the icon) or sidebar row
shows its complete name after a short delay. Tooltips are drawn outside clipped
rows, remain inside the screen and are cleared on input, resizing or unmount.

## Content panel, details and list columns

The sidebar sits on the window's background and the rest of Files in one rounded
panel. `skin.rs` gives Files its own surfaces for light and dark; the shared
tokens still choose the mode and the accent, which tints selections. Other native
apps, the window frame, menus and dialog buttons keep the shared style. `art.rs`
draws the toolbar and sidebar symbols from compositor views, without an icon
theme or emoji font.

The sidebar shows Home and a grid of the XDG folders (two columns, or three from
232 px). Breadcrumbs are in the toolbar; a double click on them opens “Go to
folder”. The toolbar drops Refresh below 640 px of panel width, and below 470 px
also drops Up and shows a single view button; both stay in the shortcuts.

The **details panel** (`details.rs`) is on the right of the browser. Alt+P, the
toolbar button or View → Details Panel toggles it, and `detailsPanel` in the
Files preferences keeps the choice for new windows. It hides itself when the
listing would get less than 380 px, and file dialogs never show it. It lists the
selection's type, size, modification time and folder, with a preview; pictures
also show their dimensions. Several items show their count and file sizes, and no
selection summarizes the folder. Rendering it reads only the listing and the
thumbnail caches. PDF previews reuse the small first-page image at its own size.

The list view has Name, Modified, Type and Size titles that sort on click; the
narrower the listing, the fewer columns it keeps. Column widths are fixed.

## Everyday use

- Home, Downloads, Documents, Desktop, Pictures, Music and Videos follow
  `user-dirs.dirs`, including translated/custom Fedora folder names. Setting
  an XDG folder to HOME disables its shortcut; missing configured folders
  are not silently substituted.
- Independent tabs, back/forward/up, direct folder navigation, favorites,
  hidden files, natural sorting and per-folder view preferences.
- Ctrl+wheel changes content zoom from 75% to 200%; forward/up enlarges it.
  Ctrl+0 restores 100%, and Ctrl++/Ctrl+- also adjust it. Icons, names, list rows
  and ancestor columns scale together while the sidebar, toolbar and frame keep
  their size. Touchpad deltas accumulate into steps, scroll positions are clamped
  using the same layout as keyboard navigation, and thumbnails are reused.
  Zoom is independent in existing windows and becomes the default for new ones.
  Preferences are saved after a 700 ms quiet period or when closing a window,
  rather than on every wheel event.
- Icons, list, Miller columns and gallery views. Large directories materialize
  only visible rows plus an overscan buffer, rather than thousands of widgets.
- Search filters the current listing while typing; Enter searches recursively.
  The scope button switches between the current folder and Home. Traversals
  have depth, entry and time limits.
- Copy/cut/paste, duplication, rename, new folder and drag/drop. Drag normally
  moves; Alt copies. A destination that exists is never overwritten by a copy
  or move. Save dialogs separately ask before choosing an existing target.
  [Cross-application pointer drags](FILE-DRAG.md) use Rust's Wayland controller:
  external drops copy, native Files drops retain move/Alt-copy behavior, and
  transfers use the same progress window. X11 XDND is separate work.
- Trash/restore/permanent deletion, information/comments/color tags,
  bounded text/image previews, document/media previews and archive browsing,
  extraction and creation through the existing confined helpers.
- The sidebar follows the native udev/mountinfo notifications. USB drives and
  secondary disks appear without reopening Files. Click a recognized unmounted
  file system to mount it through Fedora's UDisks2 service in a Rust worker;
  the existing Fedora polkit agent handles authorization. Eject safely with
  the sidebar control. Unformatted/locked/unsupported devices open Disks for
  management. Formatting is never inferred from clicking a device. An internal
  disk can require administrator authorization. System disks are excluded.
- Mounted secondary disks outside the usual `/media` roots become accessible
  through validated native disk facts; roots are revoked after removal. All tabs
  and windows leave removed volumes and prune those entries from history.
- PDF icons show their first page using the existing confined document helper.
  Rust queues at most two jobs per window and retains 32 small 128×176 images
  (at most 2.75 MiB of pixels); errors fall back to the document icon. Eviction,
  changed files, closing previews and closing a window release document handles.
- Folder addresses accept absolute paths, `~`, paths relative to the current
  folder and local `file://` URLs. Network URLs use the connection flow.
- Network folders use Fedora's GVfs backends. Install the appropriate backend
  for the protocol, such as `gvfs-smb` or `gvfs-nfs`; `gvfs-fuse` exposes mounted
  folders to ordinary filesystem operations. Web addresses are handed to the
  existing desktop application integration.

Keyboard controls accept both Ctrl and Super/Command for common actions:
A/C/X/V, T/W/N, Shift+N (new folder), I (information), D (duplicate),
Shift+G (go to folder), K (connect), and period (hidden files). Alt+arrows
navigate history/up. Arrow/Page/Home/End keys navigate files; F2 renames,
F5 refreshes, Delete uses Trash, Space previews, Enter opens/chooses and
Escape closes the current dialog or cancels a chooser.

## Resource and data protection

The interface polls lightweight snapshots; unchanged windows return `null`.
Inotify refreshes local directory changes. Listing, recursive search, copy,
size calculation and thumbnails run on bounded workers. One image
thumbnail decoder runs at a time, with a 192 MiB decoded-pixel limit and a
64 MiB encoded-file limit, enough for a 48-megapixel RGBA photograph. Besides
the 320×240 grid thumbnail, the details panel and the quick preview ask for one
of at most 1024×1024 for the selected picture, which also reports its size.
PNG, JPEG, WebP, GIF and BMP thumbnails preserve orientation and never enlarge
a small source. Other formats, oversized sources and damaged images retain an
ordinary file icon. A FIFO or special file cannot stall the decoder.
The thumbnail disk cache is bounded to 128 MiB and memory metadata to 1,024
entries. Full-size images are not decoded by the UI while scrolling.

Each browser owns the results of its own copy/move jobs. Another window cannot
consume those results or forget jobs owned by a C consumer such as backup.
Copies and moves open a separate Files window, grouped with the browser. Each
transfer shows the current file, source/destination, bytes, file count, percentage,
average speed and Cancel. The full selection is counted before copying starts;
symlinks are counted without following them. Files that change during copying
are rejected without deleting the original. Cancelled staging trees are cleaned
even when copied subfolders have read-only permissions. While data is being flushed to disk,
the window says it is finishing the write and stays below 100%. Completion is
retained for dismissal while worker slots are released immediately.

Closing the transfer window keeps copying; the browser footer reopens it.
Closing the browser while its transfer window remains open preserves monitoring
and cancellation. Once both windows close, unfinished copies are detached and
their records are reclaimed after completion. Transfer windows use dialog metadata
so session restore does not recreate a window with an expired owner handle.

Copying writes a uniquely named staging entry and publishes it with
`renameat2(RENAME_NOREPLACE)`. Failed/cancelled copies clean up their staging
entry and preserve an existing destination. Recursive operations use open
directory handles and do not follow symlink entries. Moves never strip a
protected directory's contents by renaming an ancestor. Trash restore also
refuses an existing destination. Filesystems that reject atomic no-replace
renames return an error rather than using a check-then-overwrite fallback.

Preferences migrate from the legacy `files` settings into
`~/.config/axia/files.json` on first use. Tags and comments keep their existing
locations under `~/.local/share/axia/`. Preferences are written atomically;
replacing the implementation does not move the person's documents.

## Validation

```sh
cargo test --manifest-path rust/Cargo.toml --locked --offline
make -C server build/fsops-test
server/build/fsops-test
make check
python3 -m unittest discover -s tools/desktop/tests -v
```

The Rust tests use private temporary homes and cover XDG directories,
independent windows/tabs, open/save/folder modes, selection/filtering,
confirmation, folder watches, search, virtualization, protected paths,
non-UTF8 filenames in filesystem operations, copy conflicts, symlinks and
Trash. The existing C regression tests exercise the unchanged consumer ABI.
The headless Files fixture exercises actual PDF rendering/binding/release and
hotplug/mount/eject across React, QuickJS and Rust. Disk facts and privileged
volume transport replies are simulated: it never mounts, ejects or formats a host device.
Rust regression tests cover resize cycles, mouse/keyboard selection, folder
creation/rename conflicts, links, address/history navigation and removal in
multiple tabs/windows. Headless tests do not validate physical hotplug/input,
DRM/KMS or remote servers; those still require hardware/session testing.

To verify the typed UDisks2 connection against an existing device without changing
it, run the ignored `files::udisks::integration::read_only_system_bus_probe` test
with `AXIA_UDISKS_PROBE` set to a kernel device name. That test only reads the
Block.Drive property and never mounts, unmounts, powers off or formats a device.

A manual Fedora 44 hardware check on 2026-11-03 exercised a USB drive containing
an ISO9660 installation image with the newly built Files UI in a private headless
session. Native device notifications, UDisks2 mount, Rust directory listing,
safe whole-drive removal and return to Home all passed, without writing to the
device. Physical FAT/exFAT/NTFS disks and an additional internal disk still need
separate hardware checks; simulated facts cover those sidebar/control paths.
Real pointer/keyboard probes also exercised PDF tiles, rename collision feedback,
maximizing/restoring and manual resizing between 640×400 and larger windows.

## Interface performance

A large folder must cost about the same per frame as a small one, so:

- Only visible cells exist. They keep fixed positions inside one moving
  container, so a scroll changes one offset, and each has a stable `key`.
- `ffi.rs` compares each new tree with the last one its view was given: a reply
  with no change is `null`, and nothing is translated or laid out again.
- The filtered list is cached per tab until entries, search, or hidden files change.
- Window polling is 10 Hz, and 60 Hz only while a listing is loading.
- A watcher refresh is silent: an identical listing draws nothing, and rescans
  back off to four times the last scan's duration (up to 5 s).
- File-system questions stay off the interface thread: `can_write` is answered by
  the listing worker, because a stalled network mount would freeze the compositor.
  Actions still check with `write_dir()` when they run.

`cargo test --release --manifest-path rust/Cargo.toml large_folder -- --ignored
--nocapture` reports the Rust side for 20,000 files.

The file chooser portal was exercised on a private session bus with a real GTK 3
FileChooserNative client on 2026-11-03: the Rust image picker appeared, and GTK
received the selected filename. Independent GIO clients also verified OpenFile,
SaveFile, multiple selection, SaveFiles with distinct candidates and Request.Close.
No test installed packages or replaced the running desktop session.

CI checks the portal with a real `zenity` (`portal_chooser_runtime`): 35 filters
with 213 patterns in the first, as PhotoCraft sends, once to open and once to save.

## Native view rollout

Browser windows, their icons, the file dialogs and the transfer window always
mount `FilesView` in Rust. The `filesNativeView` preference and the React
widgets of Files have been removed. Old preferences cannot select the former
renderer. Asynchronous service effects
are shared through `sdk/fileshost.js`, independently of that widget adapter.

The native host binds video/audio previews to existing compositor media nodes.
PDF/font previews and PDF thumbnails copy their document image once per changed
handle, rather than per poll or frame. Rust owns returned handles, releases
replaced/closed previews, and discards resource-bearing results received after
unmounting. Media frames continue through the existing media renderer.

Writable folders, directory tiles and mounted volumes accept completed URI
file drops directly in Rust, using the existing transfer jobs. External drops
copy; an explicit internal move may move files or send them to Trash. Each
destination/action lifetime has its own token, so navigation, removal or closing
a window cannot redirect a delayed drop. No pointer-motion callback or new
polling worker is added for native drop receivers.

Volume notifications reach the native session through the shell's existing disk
watcher. Catalog changes refresh installed apps and their MIME/desktop metadata.
Context submenus support arrows, Home/End, Enter/Space and Escape/Left, skipping
disabled rows and separators; their pointer hover retains the parent submenu.
Rust tests cover these paths, including actual copy/move jobs in private homes.
Document images use `contain`: a portrait PDF must show its page edges inside
the wide preview instead of cropping away its heading and footer.

`rust/xtask/tests/files_runtime.rs` replaces the former JavaScript smoke fixture
and its Python runner section. Rust assertions exercise the actual compiled
manifest/mount, a false legacy preference, native icon, pointer navigation,
filtering, folders, rename with preserved bytes, list view, PDF thumbnail/cache
and preview, disk notifications/mount/eject and window menu stability. The
open/save/folder selectors remain covered through their existing UI adapter.
The PDF fixture has known colored marks; PNG pixels prove that its center,
top and bottom were painted. Axia/Adwaita, light/dark and 640/1000 px produce
eight captures, published by desktop CI as `axia-files`.

Visual spacing, physical hotplug and application-to-application dragging still
require validation in the owner's desktop session. The owner deferred physical
measurements and real-session validation until the shell roadmap is finished;
they do not block promoting this headless-tested browser.
