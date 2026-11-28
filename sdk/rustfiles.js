import { filesRequest } from './fileshost.js';
export { filesRequest } from './fileshost.js';
// The file dialogs' frame, and the React host of Rust widget trees that the transfer window (and a
// few panels) still use. The browser and the dialogs are native views; see docs/ROADMAP-SHELL-RUST.md.
import { createElement as h, createContext, useContext, Fragment, memo, useEffect, useMemo, useRef, useState } from 'react';
import { View, Text, Image, MediaView, mainBox, addListener, screen } from '@lordos/runtime';
import { Button, TextInput, ScrollView, useAppWindow } from './components.jsx';
import { useTheme, ThemeScope } from './theme.js';
import { Toolbar, ToolbarButton, ToolbarGroup } from './controls.jsx';
import { t, locale, formatDate, formatTime, useLocale } from './i18n.js';
import { settings } from './settings.js';
import { errorText } from './errors.js';
import { wm } from './windows.js';
import { Layer } from './layers.js';
import { DocImage } from './doc.js';
import { media } from './media.js';
import { useFileDrop } from './filedrag.js';
import { Menu } from './menu.jsx';
import { NativeView } from './nativeview.js';
import { NATIVE_FILES } from './nativefiles.js';
const appHost = typeof __AXIA_APP_HOST__ !== 'undefined' && __AXIA_APP_HOST__;
const FilesRootContext = createContext(null);

// Catalogs belong to the shell, not app styling. Keep them out of the request,
// Rust's appearance replies and the frame metadata saved with a window.
function appearanceContext(theme) {
  const { wallpapers, accents, ...tokens } = theme;
  return { ...tokens, nativeAppearance: settings.get().nativeAppearance || 'adwaita' };
}

const caption = (value) => {
  if (value == null) return '';
  if (typeof value !== 'object') return String(value);
  if (value.error) return errorText(value.error);
  if (value.format === 'date') {
    if (!value.value) return '';
    const date = new Date(value.value);
    return `${formatDate(date)} ${formatTime(date)}`;
  }
  return (value.prefix || '') + t(value.key, value.params);
};
const EVENT_NAMES = ['onClick', 'onDoubleClick', 'onContextMenu', 'onMouseDown', 'onMouseUp', 'onMouseMove', 'onWheel'];

// Shared toolbar buttons use a parameterless callback. Anchor Rust menus to
// the rendered control without changing that API for the other desktop apps.
function ToolWidget({ node, send }) {
  const ref = useRef(null);
  const press = () => {
    const [x, y, width, height] = lord.getLayout(ref.current.id);
    send(node.action, { type: 'click', x: x + width / 2, y: y + height });
  };
  return h(View, { ref, style: { flexShrink: 0 } }, h(ToolbarButton, { small: true, icon: node.icon,
    title: caption(node.title), active: node.active, disabled: node.disabled, style: node.style, onClick: press }));
}

// A file cell repeats the same few vector icons, so the tree only names them.
const iconTrees = new Map();
function iconTree(name, size) {
  const id = `${name}:${size}`;
  let tree = iconTrees.get(id);
  if (!tree) {
    if (iconTrees.size >= 64) iconTrees.clear();
    tree = filesRequest({ op: 'icon', name, size });
    iconTrees.set(id, tree);
  }
  return tree;
}

// Rust sends only what changed: {$: 1} stands for the previous node at that
// place (same key, or same position), so memo() below skips it. Matches delta()
// in apps/files/ffi.rs. Every reply must pass through here, in order.
function expand(prev, node) {
  if (node.$) return prev;
  const children = node.children;
  if (children?.length) {
    const before = prev?.children || [];
    let keyed = null;
    for (const child of before) if (child.key) (keyed ||= new Map()).set(child.key, child);
    for (let i = 0; i < children.length; i++) {
      const child = children[i];
      children[i] = expand(child.key && keyed ? keyed.get(child.key) : before[i], child);
    }
  }
  return node;
}
// Captions are resolved here, so anything that formats them differently must
// render every node again even though Rust's description did not change.
const FORMAT_SAMPLE = new Date(2001, 11, 31, 23, 59);
const captionFormat = () => { const { lang, region } = locale.get(); return `${lang}|${region}|${formatDate(FORMAT_SAMPLE)}|${formatTime(FORMAT_SAMPLE)}`; };

function FilesContextMenu({ node, send }) {
  const root = useContext(FilesRootContext);
  const origin = useRef(null), [position, setPosition] = useState(null);
  useEffect(() => {
    // The app root has already been laid out when a menu opens. A freshly
    // mounted anchor still reports (0,0) during this effect, shifting the menu.
    const [x, y] = node.absolute ? [0, 0] : lord.getLayout((root?.current || origin.current).id);
    setPosition({ x: x + node.x, y: y + node.y });
  }, [node.x, node.y, node.absolute, root]);
  const convert = (item) => item === '-' ? item : ({ ...item, label: caption(item.label),
    submenu: item.submenu?.map(convert), onClick: item.action ? () => send(item.action) : undefined });
  return h(View, { ref: origin, style: { position: 'absolute', left: 0, top: 0, width: 1, height: 1 } },
    position ? h(Menu, { ...position, layer: node.layer || 'popover', items: node.items.map(convert), onClose: () => send(['closeContext']) }) : null);
}

// Full names live outside clipped/virtualized rows; inactive labels own no timers.
function FilenameBubble({ node, tip, full }) {
  const theme = useTheme(), win = useAppWindow();
  return h(Layer, { name: node.tooltipLayer || 'tooltip' },
    h(View, { protected: !!win?.protected, style: { position: 'absolute', left: tip.x, top: tip.y, width: tip.width,
      paddingHorizontal: 10, paddingVertical: 8, borderRadius: 7, pointerEvents: 'none',
      backgroundColor: theme.popupBg || (theme.mode === 'dark' ? '#34343a' : '#fafafa'),
      border: `1px solid ${theme.separator}`, boxShadow: '0 4px 14px rgba(0,0,0,0.25)' } },
      h(Text, { style: { fontSize: 12, lineHeight: 1.4, color: theme.text } }, full)));
}
function Filename({ node, props, children }) {
  const ref = useRef(null), timer = useRef(0);
  useFileDrop(ref, props.onFileDrop, node.dropPath === 'trash');
  const { onFileDrop, ...widgetProps } = props;
  const [tip, setTip] = useState(null);
  const full = caption(node.tooltip ?? node.text);
  const hide = () => { clearTimeout(timer.current); timer.current = 0; setTip(null); };
  useEffect(() => { hide(); return () => clearTimeout(timer.current); }, [full, node.style?.width, node.style?.fontSize]);
  useEffect(() => {
    if (!tip) return;
    const off = addListener('pointerdown', hide), keys = addListener('keydown', hide);
    return () => { off(); keys(); };
  }, [!!tip]);
  const enter = () => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      if (!ref.current || !full) return;
      const [x, y, , h] = lord.getLayout(ref.current.id);
      const measured = lord.measureText(full, 12, 400);
      const width = Math.min(440, screen.width - 16, Math.max(100, measured + 20));
      const lines = Math.max(1, Math.ceil(measured / (width - 20)));
      const height = Math.min(screen.height - 16, lines * 17 + 16);
      setTip({ x: Math.max(8, Math.min(x, screen.width - width - 8)),
        y: y + h + height + 8 < screen.height ? y + h + 6 : Math.max(8, y - height - 6), width });
    }, 550);
  };
  return h(Fragment, null,
    h(node.type === 'fileTile' ? View : Text, { ...widgetProps, ref, onMouseEnter: enter, onMouseLeave: hide,
      onMouseDown: (e) => { hide(); props.onMouseDown?.(e); }, onWheel: (e) => { hide(); props.onWheel?.(e); } },
      node.type === 'fileTile' ? children : caption(node.text)),
    tip ? h(FilenameBubble, { node, tip, full }) : null);

}

export const RustWidget = memo(function WidgetNode({ node, send }) {
  if (!node) return null;
  if (node.type === 'icon') return h(Widget, { node: iconTree(node.name, node.size), send });
  const props = { style: node.style };
  if (node.dropPath) props.onFileDrop = (drop) => send(['dropFiles', node.dropPath], null, { paths: drop.paths, internalMove: drop.internalMove });
  for (const event of EVENT_NAMES) if (node.events?.[event]) props[event] = (e) => send(node.events[event], e);
  const children = (node.children || []).map((child, i) => h(Widget, { key: child.key || i, node: child, send }));
  switch (node.type) {
    case 'contextMenu': return h(FilesContextMenu, { node, send });
    case 'toolbar': return h(Toolbar, props, ...children);
    case 'toolGroup': return h(ToolbarGroup, props, ...children);
    case 'tool': return h(ToolWidget, { node, send });
    case 'fileTile':
    case 'filename': return h(Filename, { node, props, children });
    case 'text': return h(Text, props, caption(node.text));
    case 'button': return h(Button, { ...props, primary: node.primary, disabled: node.disabled, small: true, label: caption(node.label), onClick: node.disabled ? undefined : (e) => send(node.action, e) });
    case 'input': return h(TextInput, { ...props, value: node.value, placeholder: caption(node.placeholder), autoFocus: node.autoFocus, secure: node.secure,
      selectAll: node.selectAll, select: node.select, onChange: (value) => send(node.action, null, { value }), onSubmit: node.submit ? () => send(node.submit) : undefined, onCancel: node.cancel ? () => send(node.cancel) : undefined });
    case 'image': return h(Image, { ...props, src: node.src });
    case 'media': return h(MediaView, { ...props, media: media.view(node.media, { fit: 'contain' }) });
    case 'documentImage': return h(DocImage, { ...props, image: node.image?.id || 0 });
    case 'scroll': return h(ScrollView, { ...props, horizontal: node.horizontal }, ...children);
    default: return h(View, props, ...children);
  }
});

const Widget = RustWidget;

// A file dialog is the native Files window (apps/files/native_app.rs) in a modal frame: this places
// it and hands its answer back. Listing, keyboard, disks and previews are the view's own.
function FileDialogBody({ mode = 'open', args = {}, title = '', start = '', filter = null, multiple = false, name = '', onPick, onClose }) {
  const win = useAppWindow();
  const answer = useRef(null);
  answer.current = { multiple, onPick, onClose };
  // what a dialog was opened for does not change while it is open
  const [opened] = useState(() => ({
    // a dialog of no window (the portal's, an app's) is the shell's own: it has the keyboard
    manifest: { ...NATIVE_FILES, defaultArgs: undefined, shell: !win?.id },
    args: { mode, dialog: { args, title, start, name, multiple: !!multiple, filter: filter?.source || '', ignoreCase: !!filter?.ignoreCase } },
  }));
  const onEffect = useRef((effect) => {
    const { multiple: several, onPick: pick, onClose: close } = answer.current;
    if (effect.kind === 'choose') { pick?.(several ? effect.paths : effect.paths[0]); return true; }
    if (effect.kind === 'cancel' || effect.kind === 'close') { close?.(); return true; }
    return false;
  }).current;
  return h(NativeView, { manifest: opened.manifest, args: opened.args, onEffect });
}

// An isolated app has no view of the user's files (it may only mount its own view): it asks the
// system's dialog with openFile or saveFile. A frame that could never answer must not come up.
function Unavailable({ onClose }) {
  useEffect(() => { console.log('File dialog: not available in an isolated app; use openFile or saveFile'); onClose?.(); }, []);
  return null;
}

export function RustFileDialog(props) {
  return appHost ? h(Unavailable, props) : h(FileDialogFrame, props);
}
function FileDialogFrame(props) {
  const box = mainBox();
  const win = useAppWindow();
  return h(Layer, { name: 'system' }, h(View, { protected: !!win?.protected, onMouseDown: (e) => e.stopPropagation?.(), style: { position: 'absolute', ...box, alignItems: 'center', justifyContent: 'center', backgroundColor: 'rgba(0,0,0,0.3)' } },
    h(View, { style: { width: Math.min(920, box.width - 40), height: Math.min(620, box.height - 80), borderRadius: 12, overflow: 'hidden', boxShadow: '0 16px 40px rgba(0,0,0,0.45)' } }, h(FileDialogBody, props))));
}

// The secondary window shares the originating Rust session. No second browser,
// filesystem model, or copy worker is created. Its close button only hides it.
export function RustTransfers(props) {
  return appHost ? h(ThemedTransfers, props) : h(TransfersInputs, props);
}
function ThemedTransfers(props) {
  const theme = useTheme();
  return h(TransfersInputs, { ...props, theme });
}
function TransfersInputs({ owner, theme }) {
  const win = useAppWindow();
  const language = useLocale();
  const appearance = useRef(theme);
  appearance.current = theme;
  const live = useRef(true), root = useRef(null);
  const [snapshot, setSnapshot] = useState(() => filesRequest({ op: 'transferAttach', id: owner, ...(appHost ? { theme: appearanceContext(theme) } : {}) }));
  const send = useRef((action) => {
    if (!live.current) return;
    const next = filesRequest({ op: 'transferEvent', id: owner, action });
    if (next) setSnapshot(next);
  }).current;
  useEffect(() => {
    live.current = true;
    const timer = setInterval(() => {
      if (!live.current) return;
      try {
        const next = filesRequest({ op: 'transferPoll', id: owner, ...(appHost ? { theme: appearanceContext(appearance.current) } : {}) });
        if (next) setSnapshot(next);
      } catch (e) { console.error('Files transfers:', e); wm.close(win.id); }
    }, 200);
    return () => {
      live.current = false;
      clearInterval(timer);
      filesRequest({ op: 'transferClose', id: owner });
    };
  }, [owner]);
  const tree = useMemo(() => snapshot?.tree ? JSON.parse(JSON.stringify(snapshot.tree)) : null, [snapshot?.tree, language.lang, language.region]);
  const title = caption(snapshot?.title);
  const chromeKey = JSON.stringify(snapshot?.chrome);
  useEffect(() => {
    if (win?.id) { wm.setTitle(win.id, title); wm.setArgs(win.id, { nativeChrome: snapshot?.chrome || null }); }
  }, [title, chromeKey, win?.id]);
  return h(ThemeScope, { value: snapshot?.appearance || theme },
    h(FilesRootContext.Provider, { value: root },
      h(View, { ref: root, style: { flex: 1, minHeight: 0 } }, h(Widget, { node: tree, send }))));
}
