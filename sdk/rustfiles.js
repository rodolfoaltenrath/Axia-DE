// The frame of the file dialogs behind FilePicker and the file portal. What is inside is the native
// Files view (apps/files/native_app.rs): the browser and the transfer window are that view too.
import { createElement as h, useEffect, useRef, useState } from 'react';
import { View, mainBox } from '@lordos/runtime';
import { useAppWindow } from './components.jsx';
import { Layer } from './layers.js';
import { NativeView } from './nativeview.js';
import { NATIVE_FILES } from './nativefiles.js';
const appHost = typeof __AXIA_APP_HOST__ !== 'undefined' && __AXIA_APP_HOST__;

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
