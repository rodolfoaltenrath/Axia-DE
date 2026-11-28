// Draws the widget trees Rust describes for the network panel and the tray (network.rs, tray.rs)
// with the shell's React components.
import { createElement as h, Fragment, memo, useEffect, useRef, useState } from 'react';
import { View, Text, Image, addListener, screen } from '@lordos/runtime';
import { Button, TextInput, ScrollView } from './components.jsx';
import { useTheme } from './theme.js';
import { t } from './i18n.js';
import { errorText } from './errors.js';
import { Layer } from './layers.js';
import { Menu } from './menu.jsx';

const caption = (value) => {
  if (value == null) return '';
  if (typeof value !== 'object') return String(value);
  if (value.error) return errorText(value.error);
  return (value.prefix || '') + t(value.key, value.params);
};
const EVENT_NAMES = ['onClick', 'onDoubleClick', 'onContextMenu', 'onMouseDown', 'onMouseUp', 'onMouseMove', 'onWheel'];

function ContextMenu({ node, send }) {
  const convert = (item) => item === '-' ? item : ({ ...item, label: caption(item.label),
    submenu: item.submenu?.map(convert), onClick: item.action ? () => send(item.action) : undefined });
  return h(Menu, { x: node.x, y: node.y, layer: node.layer || 'popover', items: node.items.map(convert),
    onClose: () => send(['closeContext']) });
}

// A tile with its full name beside it while the pointer rests there; idle tiles own no timers.
function Tile({ node, props, children }) {
  const theme = useTheme();
  const ref = useRef(null), timer = useRef(0);
  const [tip, setTip] = useState(null);
  const full = caption(node.tooltip);
  const hide = () => { clearTimeout(timer.current); timer.current = 0; setTip(null); };
  useEffect(() => { hide(); return () => clearTimeout(timer.current); }, [full]);
  useEffect(() => {
    if (!tip) return;
    const off = addListener('pointerdown', hide), keys = addListener('keydown', hide);
    return () => { off(); keys(); };
  }, [!!tip]);
  const enter = () => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      if (!ref.current || !full) return;
      const [x, y, , height] = lord.getLayout(ref.current.id);
      const measured = lord.measureText(full, 12, 400);
      const width = Math.min(440, screen.width - 16, Math.max(100, measured + 20));
      const tall = Math.min(screen.height - 16, Math.max(1, Math.ceil(measured / (width - 20))) * 17 + 16);
      setTip({ x: Math.max(8, Math.min(x, screen.width - width - 8)),
        y: y + height + tall + 8 < screen.height ? y + height + 6 : Math.max(8, y - tall - 6), width });
    }, 550);
  };
  return h(Fragment, null,
    h(View, { ...props, ref, onMouseEnter: enter, onMouseLeave: hide,
      onMouseDown: (e) => { hide(); props.onMouseDown?.(e); }, onWheel: (e) => { hide(); props.onWheel?.(e); } }, children),
    tip ? h(Layer, { name: 'tooltip' },
      h(View, { style: { position: 'absolute', left: tip.x, top: tip.y, width: tip.width,
        paddingHorizontal: 10, paddingVertical: 8, borderRadius: 7, pointerEvents: 'none',
        backgroundColor: theme.popupBg || (theme.mode === 'dark' ? '#34343a' : '#fafafa'),
        border: `1px solid ${theme.separator}`, boxShadow: '0 4px 14px rgba(0,0,0,0.25)' } },
        h(Text, { style: { fontSize: 12, lineHeight: 1.4, color: theme.text } }, full))) : null);
}

export const PanelWidget = memo(function WidgetNode({ node, send }) {
  if (!node) return null;
  const props = { style: node.style };
  for (const event of EVENT_NAMES) if (node.events?.[event]) props[event] = (e) => send(node.events[event], e);
  const children = (node.children || []).map((child, i) => h(PanelWidget, { key: child.key || i, node: child, send }));
  switch (node.type) {
    case 'contextMenu': return h(ContextMenu, { node, send });
    case 'fileTile': return h(Tile, { node, props }, ...children);
    case 'text': return h(Text, props, caption(node.text));
    case 'button': return h(Button, { ...props, primary: node.primary, disabled: node.disabled, small: true, label: caption(node.label), onClick: node.disabled ? undefined : (e) => send(node.action, e) });
    case 'input': return h(TextInput, { ...props, value: node.value, placeholder: caption(node.placeholder), autoFocus: node.autoFocus, secure: node.secure,
      onChange: (value) => send(node.action, null, { value }), onSubmit: node.submit ? () => send(node.submit) : undefined, onCancel: node.cancel ? () => send(node.cancel) : undefined });
    case 'image': return h(Image, { ...props, src: node.src });
    case 'scroll': return h(ScrollView, props, ...children);
    default: return h(View, props, ...children);
  }
});
