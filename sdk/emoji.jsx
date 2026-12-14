// emoji.jsx — emoji and symbols for the whole system.
//
//   ❖. (or Ctrl+❖Space) opens a small picker where the cursor is: search by words in
//   Spanish, English and Portuguese (CLDR), categories, recents and skin tone. The picker is a Rust
//   scene view of the session (rust/axia-shell/src/native_view/emoji_panel.rs, over the same data and
//   search as the "Emoji & Symbols" app, apps/characters); what stays here is what only JS can do:
//   choosing one types it into the focused field the same way the input method does (a key that types
//   that text); in a Linux app it pastes it through the clipboard; if there is no field, it copies it.
//
//   emoji.groups() → [{ id, list: [character…] }]   emoji.search(text) → [character…]
//   emoji.name(character) → name in the UI language
//   emoji.withTone(character, tone 0..5)             emoji.insert(text)   emoji.open() / close()
import { createElement as h } from 'react';
import { View, Text, mainDisplay, displayAt } from '@lordos/runtime';
import { settings } from './settings.js';
import { t, locale } from './i18n.js';
import { ime } from './ime.js';
import { focusToken, restoreFocus } from './components.jsx';
import { clipboard, toast } from './clipboard.js';
import { wm } from './windows.js';
import { nativeAppRequest } from './nativeappmodel.js';
import { emojiBridge } from './nativeemoji.js';
import { EMOJI_GROUPS, TONED } from './emojidata.js';
import './nativeview.js';

const TONE_CP = [null, 0x1f3fb, 0x1f3fc, 0x1f3fd, 0x1f3fe, 0x1f3ff];
let groupsCache = null;
const groups = () => groupsCache || (groupsCache = EMOJI_GROUPS.map(([id, s]) => ({ id, list: s.split(' ') })));
const keyOf = (ch) => [...ch].map((c) => c.codePointAt(0).toString(16)).filter((x) => x !== 'fe0f').join('_');

// keywords: the UI language's first, and those of the other two for searching
const kwCache = new Map();
function keywords(lang) {
  if (!kwCache.has(lang)) {
    let cat = {};
    try { const txt = lord.locale.catalog(lang, 'emojikw'); cat = txt ? JSON.parse(txt) : {}; } catch (e) { cat = {}; }
    const norm = {};
    for (const [k, v] of Object.entries(cat)) norm[k] = v;
    kwCache.set(lang, norm);
  }
  return kwCache.get(lang);
}
const fold = (s) => String(s).toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
let index = null;              // [{ ch, text }] with all words folded
function buildIndex() {
  if (index) return index;
  const langs = ['es', 'en', 'pt'];
  const cats = langs.map(keywords);
  index = [];
  for (const g of groups()) for (const ch of g.list) {
    const k = keyOf(ch);
    index.push({ ch, text: fold(cats.map((c) => c[k] || '').join(' | ')) });
  }
  return index;
}

const uiLang = () => String(locale.get().lang || 'en').split(/[-_]/)[0];

export const emoji = {
  groups,
  name(ch) {
    const k = keyOf(ch.replace(/[\u{1F3FB}-\u{1F3FF}]/gu, ''));      // without the skin tone
    const own = keywords(uiLang())[k] || keywords('en')[k] || '';
    return own.split(' | ')[0];
  },
  search(q, limit = 200) {
    const words = fold(q).split(/\s+/).filter(Boolean);
    if (!words.length) return [];
    const out = [];
    // first those that start a word with what was typed, then those that contain it
    const scored = [];
    for (const e of buildIndex()) {
      if (!words.every((w) => e.text.includes(w))) continue;
      const starts = words.every((w) => e.text.startsWith(w) || e.text.includes(` ${w}`) || e.text.includes(`|${w}`));
      scored.push([starts ? 0 : 1, e.ch]);
    }
    scored.sort((a, b) => a[0] - b[0]);
    for (const [, ch] of scored) { out.push(ch); if (out.length >= limit) break; }
    return out;
  },
  toned: (ch) => TONED.has(ch),
  withTone(ch, tone) {
    if (!tone || !TONED.has(ch)) return ch;
    const cps = [...ch].map((c) => c.codePointAt(0));
    const rest = cps.slice(1).filter((c, i) => !(i === 0 && c === 0xfe0f));
    return String.fromCodePoint(cps[0], TONE_CP[tone], ...rest);
  },
  recents: () => settings.get().emojiRecent || [],
  remember(ch) {
    const list = [ch, ...(settings.get().emojiRecent || []).filter((x) => x !== ch)].slice(0, 32);
    settings.set({ emojiRecent: list });
  },
  tone: () => settings.get().emojiTone || 0,
  setTone: (n) => settings.set({ emojiTone: n }),
  // Types the text where the focus was before opening the picker.
  insert(text, to = target) {
    const tok = to?.text;
    if (tok) restoreFocus(tok);
    // a native view's field or editor, held since the picker opened: this call is its only use
    const view = to?.view;
    if (view) to.view = 0;
    setTimeout(() => {
      if (view && lord.nativeViews.insertText(view, text)) { globalThis.__lordNativeView?.(); return; }
      if (to?.text || to?.ime) {
        // same as what an input method commits (js.c ime_commit): a key with that text
        globalThis.__lordKey(0, 1, text, text, '', 0);
        globalThis.__lordKey(0, 0, text, text, '', 0);
        return;
      }
      if (to?.linux && typeof lord.wayland !== 'undefined' && lord.wayland.hasKeyboard()) {
        clipboard.set(text);
        if (lord.wayland.paste()) return;
      }
      clipboard.set(text);
      toast.set(t('emoji.copied', { text }));
    }, 0);
  },
  open: () => openPanel(),
  close: () => closePanel(),
};

// ---- the picker ----

let target = null;
let shown = false;
const command = (extra) => {
  try { return nativeAppRequest(lord.nativeApps, { cmd: 'controlCenter', ...extra }) || {}; } catch (_) { return {}; }
};
// Where the focus was before the picker took the keyboard: what the choice is typed into.
function openPanel() {
  const top = wm.focused();
  // asked before the picker's own search field takes the focus
  const view = lord.nativeViews?.holdText?.() || 0;
  const caret = ime.caret();
  target = { text: focusToken(), ime: ime.owner(), linux: !!(top && String(top).startsWith('linux#')), caret, view };
  const d = caret ? displayAt(caret.x, caret.y) : mainDisplay();
  const opened = command({ action: 'open', panel: 'emoji', area: { x: d.x, y: d.y, w: d.w, h: d.h }, top: 0, caret: caret ? { x: caret.x, y: caret.y, h: caret.h } : null }).open;
  if (!opened) release();
  else shown = true;
  globalThis.__lordNativeView?.();
}
// Closing without a choice: once the focus is back where it was, a native view stops holding its text.
function release() {
  const view = target?.view;
  if (view) target.view = 0;
  if (view) setTimeout(() => lord.nativeViews.releaseText(view), 0);
}
function closePanel() {
  command({ action: 'close' });
  globalThis.__lordNativeView?.();
}
// What the picker says: it opened or closed, a choice, or "More…". A choice arrives while the panel
// still has the keyboard: it is typed when the session says the panel closed, which is also when the
// window gets its focus back (insert() itself waits for the rest of that batch of effects).
let picked = null;
emojiBridge.perform = (effect) => {
  if (effect.action === 'state') {
    shown = !!effect.open;
    if (shown) return;
    const text = picked;
    picked = null;
    if (text == null) release();
    else emoji.insert(text, target);
  } else if (effect.action === 'pick') picked = effect.text;
  else if (effect.action === 'more') wm.open('characters');
};
// ❖. and ❖⌃Space: the keys are in sdk/shortcuts.js.
export function toggleEmojiPanel() { if (shown) closePanel(); else openPanel(); }

const COLS = 9, CELL = 36;

// Emoji grid. cols: cells per row (default 9, the picker's width); wrap: fill the available width
// instead (the Characters window). picked: the chosen character, drawn selected.
export function Grid({ list, sel, onPick, onHover, tone, size = CELL, th, cols = COLS, wrap = false, picked }) {
  const cell = (ch, i) => {
    const shown = emoji.withTone(ch, tone);
    const on = sel === i || (picked != null && picked === shown);
    return h(View, {
      key: ch, onClick: () => onPick(shown), onMouseEnter: () => onHover?.(i),
      style: { width: size, height: size, borderRadius: 8, alignItems: 'center', justifyContent: 'center', backgroundColor: on ? `${th.accent}55` : 'transparent' },
    }, h(Text, { style: { fontSize: Math.round(size * 0.62), lineHeight: size } }, shown));
  };
  if (wrap) return h(View, { style: { flexDirection: 'row', flexWrap: 'wrap' } }, list.map(cell));
  const rows = [];
  for (let i = 0; i < list.length; i += cols) rows.push(list.slice(i, i + cols));
  return h(View, { style: { gap: 0 } }, rows.map((r, ri) => h(View, { key: ri, style: { flexDirection: 'row' } },
    r.map((ch, ci) => cell(ch, ri * cols + ci)))));
}

// Skin tone choice. size: the diameter of each swatch (22 by default; the picker uses a smaller one).
export function ToneBar({ tone, onTone, th, size = 22 }) {
  return h(View, { style: { flexDirection: 'row', gap: size < 22 ? 2 : 4 } }, TONE_CP.map((cp, i) => h(View, {
    key: i, onClick: () => onTone(i),
    style: { width: size, height: size, borderRadius: size / 2, alignItems: 'center', justifyContent: 'center', border: `2px solid ${tone === i ? th.accent : 'transparent'}` },
  }, h(Text, { style: { fontSize: Math.round(size * 0.62) } }, cp ? String.fromCodePoint(0x270b, cp) : '✋'))));
}
