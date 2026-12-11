// Perch for Mac. Plain JS on top of Tauri commands (see src-tauri/src/lib.rs).
const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args || {});
const main = document.getElementById('main');

// ------------------------------------------------------------------ helpers
function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'class') el.className = v;
    else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat()) {
    if (kid == null || kid === false) continue;
    el.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  }
  return el;
}
let toastTimer;
function toast(msg, err) {
  const t = document.getElementById('toast');
  t.textContent = String(msg);
  t.className = 'toast on' + (err ? ' err' : '');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.className = 'toast'), 3200);
}
const pill = (text, tone) => h('span', { class: 'pill ' + (tone || '') }, text);
function sw(checked, onchange) {
  const i = h('input', { type: 'checkbox' });
  i.checked = !!checked;
  i.addEventListener('change', () => onchange(i.checked));
  return h('label', { class: 'switch' }, i, h('span'));
}
async function attempt(fn, okMsg) {
  try {
    const r = await fn();
    if (okMsg) toast(okMsg);
    return r;
  } catch (e) {
    toast(e, true);
  }
}
const outline = () => localStorage.getItem('perch.outline') === '1';

// background jobs stream into <pre class="log">
const jobs = {};
T.event.listen('job', (e) => {
  const j = e.payload, t = jobs[j.id];
  if (!t) return;
  if (j.line != null) {
    t.el.textContent += j.line + '\n';
    t.el.scrollTop = t.el.scrollHeight;
  }
  if (j.done) {
    delete jobs[j.id];
    t.done && t.done(j.ok);
  }
});
function runJob(id, logEl, arg, done) {
  logEl.textContent = '';
  jobs[id] = { el: logEl, done };
  invoke('job', { id, arg: arg || null }).catch((e) => {
    logEl.textContent += String(e) + '\n';
    delete jobs[id];
    done && done(false);
  });
}

// the Car Thing, with its knob over the screen's top-right corner
function deviceFrame(scale) {
  const img = h('img', { width: 800 * scale, height: 480 * scale, alt: '' });
  const r = 174 * scale;
  const knob = h('div', { class: 'knob', style: { width: 2 * r + 'px', height: 2 * r + 'px', left: 22 + 912 * scale - r + 'px', top: 22 + 148 * scale - r + 'px' } });
  const back = h('div', { class: 'back', style: { right: 22 + 60 * scale + 'px', bottom: 22 + 40 * scale + 'px', width: 120 * scale + 'px', height: 120 * scale + 'px' } });
  const wrap = h('div', { class: 'device', style: { paddingRight: 22 + 300 * scale + 'px' } }, img, knob, back);
  return { wrap, img, knob };
}

// ------------------------------------------------------------------ router
let timers = [];
const every = (ms, fn) => timers.push(setInterval(fn, ms));
const pages = {};
function go(p) {
  dropHandler = null;
  timers.forEach(clearInterval);
  timers = [];
  document.querySelectorAll('#nav a').forEach((a) => a.classList.toggle('on', a.dataset.page === p));
  main.innerHTML = '';
  main.scrollTop = 0;
  pages[p]();
}
document.querySelectorAll('#nav a').forEach((a) => a.addEventListener('click', () => go(a.dataset.page)));

let last = null;
async function pollStatus() {
  try {
    last = await invoke('overview');
  } catch (e) {
    return;
  }
  const hub = document.getElementById('st-hub'), dev = document.getElementById('st-dev');
  hub.className = 'dot ' + (last.connected ? 'ok' : 'err');
  document.getElementById('st-hub-t').textContent = last.connected ? 'Hub running' : 'Hub not running';
  dev.className = 'dot ' + (last.device ? 'ok' : last.connected ? 'warn' : '');
  document.getElementById('st-dev-t').textContent = last.device ? 'Car Thing connected' : 'Car Thing not connected';
}
setInterval(pollStatus, 4000);

// ------------------------------------------------------------------ overview
pages.overview = async () => {
  const { wrap, img } = deviceFrame(0.62);
  const stats = h('div', { class: 'stats' });
  main.append(
    h('h1', {}, 'Your Car Thing'),
    h('p', { class: 'lede' }, 'This is what the device is showing right now, drawn by the same code that runs on it.'),
    h('div', { class: 'overview' }, wrap, stats)
  );
  const refresh = async () => {
    try {
      img.src = await invoke('live', { outline: outline() });
    } catch (e) {
      img.removeAttribute('src');
    }
  };
  const draw = () => {
    const o = last;
    stats.innerHTML = '';
    if (!o) return;
    stats.append(
      h('div', { class: 'card' },
        h('div', { class: 'spread' }, h('h2', {}, 'Hub'), pill(o.connected ? 'running' : 'stopped', o.connected ? 'ok' : 'err')),
        h('p', {}, o.connected ? `perch-hub ${o.version} · ${o.screens} screens · ${o.sources.join(', ')}` : o.error),
        h('div', { class: 'row' },
          h('button', { onclick: () => attempt(() => invoke('hub', { action: 'restart' }), 'Hub restarted') }, 'Restart'),
          !o.hub.installed && h('button', { class: 'primary', onclick: () => attempt(() => invoke('hub', { action: 'install' }), 'Hub starts at login') }, 'Start at login'))),
      h('div', { class: 'card' },
        h('div', { class: 'spread' }, h('h2', {}, 'Car Thing'), pill(o.device ? 'connected' : 'not connected', o.device ? 'ok' : '')),
        h('p', {}, o.device ? `Showing ${o.visible || '—'}` : 'Plug it in over USB. First time? Open Device setup.'),
        h('div', { class: 'row' },
          h('button', { onclick: () => attempt(() => invoke('test_notify'), 'Sent') }, 'Send a test notification'),
          !o.device && h('button', { onclick: () => go('setup') }, 'Device setup')))
    );
  };
  await pollStatus();
  draw();
  refresh();
  every(1500, refresh);
  every(4000, draw);
};

// ------------------------------------------------------------------ screens (builder)
const B = { id: null, pv: null, sel: null, scale: 0.75, list: [] };
pages.screens = async () => {
  const listEl = h('div', { class: 'slist' });
  const right = h('div', {});
  main.append(
    h('h1', {}, 'Screens'),
    h('p', { class: 'lede' }, 'Drag widgets to move them, drag the corner to resize, hover to hide. Changes reach the Car Thing within two seconds. Modules keep sending data; your arrangement wins.'),
    h('div', { class: 'builder' }, listEl, right)
  );
  try {
    B.list = await invoke('screens');
  } catch (e) {
    right.append(h('div', { class: 'card' }, h('h2', {}, 'No hub'), h('p', {}, String(e))));
    return;
  }
  const drawList = () => {
    listEl.innerHTML = '';
    for (const s of B.list) {
      listEl.append(h('a', { class: s.id === B.id ? 'on' : '', onclick: () => { B.id = s.id; B.sel = null; drawList(); load(); } },
        h('span', { class: 't' }, s.title),
        h('span', { class: 'o' }, s.id, s.hidden ? ' · hidden' : '', s.customised ? ' · customised' : '')));
    }
  };
  if (!B.id || !B.list.some((s) => s.id === B.id)) B.id = (B.list.find((s) => !s.hidden) || B.list[0] || {}).id;
  drawList();
  const load = async () => {
    try {
      B.pv = await invoke('preview', { id: B.id, outline: outline() });
      drawBuilder(right);
    } catch (e) {
      right.innerHTML = '';
      right.append(h('div', { class: 'card' }, String(e)));
    }
  };
  B.reload = load;
  await load();
  // keep live data flowing into the preview while nothing is being dragged
  every(3000, async () => {
    if (B.dragging || !B.id) return;
    try {
      const pv = await invoke('preview', { id: B.id, outline: outline() });
      if (!B.dragging) {
        B.pv = pv;
        const img = right.querySelector('.device img');
        if (img) img.src = pv.png;
      }
    } catch (e) {}
  });
};

async function edit(e) {
  try {
    B.pv = await invoke('edit_layout', { id: B.id, edit: e, outline: outline() });
    const s = B.list.find((x) => x.id === B.id);
    if (s) s.customised = B.pv.customised;
    drawBuilder(document.querySelector('.builder > div:last-child'));
  } catch (err) {
    toast(err, true);
  }
}

function cellAt(pv, x, y) {
  // nearest cell centre to a point in device pixels
  let best = null, bd = 1e9;
  pv.cells.forEach((c, i) => {
    const cx = c[0] + c[2] / 2, cy = c[1] + c[3] / 2;
    const inside = x >= c[0] && x <= c[0] + c[2] && y >= c[1] && y <= c[1] + c[3];
    const d = inside ? -1 : Math.hypot(x - cx, y - cy);
    if (d < bd) { bd = d; best = { c: i % pv.cols, r: Math.floor(i / pv.cols), i }; }
  });
  return best;
}

function drawBuilder(root) {
  const pv = B.pv, s = B.scale;
  root.innerHTML = '';
  const title = h('input', { type: 'text', value: pv.title, style: { width: '220px' } });
  title.addEventListener('change', () => edit({ op: 'title', title: title.value }));
  const step = (label, val, min, max, fn) =>
    h('span', { class: 'stepper' }, h('span', { class: 'muted' }, label + ' '), h('b', {}, val),
      h('button', { onclick: () => val > min && fn(val - 1) }, '−'), h('button', { onclick: () => val < max && fn(val + 1) }, '+'));
  root.append(h('div', { class: 'toolbar' },
    title,
    step('Columns', pv.cols, 1, 8, (v) => edit({ op: 'grid', cols: v, rows: pv.rows })),
    step('Rows', pv.rows, 1, 6, (v) => edit({ op: 'grid', cols: pv.cols, rows: v })),
    h('label', { class: 'row muted' }, sw(outline(), (on) => { localStorage.setItem('perch.outline', on ? '1' : '0'); B.reload(); }), 'Knob zone'),
    pv.customised && h('button', { onclick: () => edit({ op: 'reset' }) }, 'Reset to default')));

  const { wrap, img } = deviceFrame(s);
  img.src = pv.png;
  const ov = h('div', { class: 'overlay', style: { left: '22px', top: '22px', width: 800 * s + 'px', height: 480 * s + 'px' } });
  wrap.insertBefore(ov, wrap.querySelector('.knob'));
  const px = (r) => ({ left: r[0] * s + 'px', top: r[1] * s + 'px', width: r[2] * s + 'px', height: r[3] * s + 'px' });
  const toDevice = (e) => {
    const b = ov.getBoundingClientRect();
    return [(e.clientX - b.left) / s, (e.clientY - b.top) / s];
  };
  const guides = () => pv.cells.map((c) => { const g = h('div', { class: 'cellguide', style: px(c) }); ov.append(g); return g; });

  for (const w of pv.widgets) {
    const box = h('div', { class: 'box' + (B.sel === w.id ? ' sel' : ''), style: px(w.rect) },
      h('span', { class: 'tag' }, w.label),
      h('span', { class: 'eye', onclick: (e) => { e.stopPropagation(); edit({ op: 'hide', id: w.id }); } }, 'Hide'),
      h('span', { class: 'grip' }));
    box.addEventListener('pointerdown', (ev) => {
      if (ev.target.classList.contains('eye')) return;
      ev.preventDefault();
      B.sel = w.id;
      ov.querySelectorAll('.box').forEach((b) => b.classList.toggle('sel', b === box));
      drawInspector(root, w);
      const resizing = ev.target.classList.contains('grip');
      const start = toDevice(ev);
      const startCell = cellAt(pv, ...start);
      const grab = { c: startCell.c - w.col, r: startCell.r - w.row };
      const gs = guides();
      const ghost = h('div', { class: 'ghost', style: px(w.rect) });
      ov.append(ghost);
      B.dragging = true;
      let target = null;
      const move = (e) => {
        const p = toDevice(e);
        const cell = cellAt(pv, ...p);
        gs.forEach((g) => g.classList.remove('hot'));
        if (resizing) {
          const nw = Math.max(1, Math.min(pv.cols - w.col, cell.c - w.col + 1));
          const nh = Math.max(1, Math.min(pv.rows - w.row, cell.r - w.row + 1));
          target = { w: nw, h: nh };
          const a = pv.cells[w.row * pv.cols + w.col], b = pv.cells[(w.row + nh - 1) * pv.cols + (w.col + nw - 1)];
          Object.assign(ghost.style, px([a[0], a[1], b[0] + b[2] - a[0], b[1] + b[3] - a[1]]));
        } else {
          const c = Math.max(0, Math.min(pv.cols - w.w, cell.c - grab.c));
          const r = Math.max(0, Math.min(pv.rows - w.h, cell.r - grab.r));
          target = { c, r };
          const a = pv.cells[r * pv.cols + c], b = pv.cells[(r + w.h - 1) * pv.cols + (c + w.w - 1)];
          Object.assign(ghost.style, px([a[0], a[1], b[0] + b[2] - a[0], b[1] + b[3] - a[1]]));
          for (let rr = r; rr < r + w.h; rr++) for (let cc = c; cc < c + w.w; cc++) gs[rr * pv.cols + cc].classList.add('hot');
        }
      };
      const up = () => {
        window.removeEventListener('pointermove', move);
        B.dragging = false;
        gs.forEach((g) => g.remove());
        ghost.remove();
        if (!target) return;
        if (resizing && (target.w !== w.w || target.h !== w.h)) edit({ op: 'resize', id: w.id, w: target.w, h: target.h });
        if (!resizing && (target.c !== w.col || target.r !== w.row)) edit({ op: 'move', id: w.id, col: target.c, row: target.r });
      };
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up, { once: true });
    });
    ov.append(box);
  }
  root.append(h('div', { class: 'stage' }, wrap));

  if (pv.unplaced.length)
    root.append(h('p', { class: 'muted', style: { color: 'var(--warn)' } }, `Doesn't fit on the grid: ${pv.unplaced.map((w) => w.label).join(', ')}. Add a row or column, or make something smaller.`));
  if (pv.hidden.length)
    root.append(h('div', { style: { marginTop: '14px' } }, h('h3', {}, 'Hidden'),
      h('div', { class: 'chips' }, pv.hidden.map((w) => h('span', { class: 'chip' }, w.label, h('button', { onclick: () => edit({ op: 'show', id: w.id }) }, 'Show'))))));
  const bottom = h('div', { class: 'builder-bottom' }, h('div', { class: 'inspector', id: 'inspector' },
    h('div', { class: 'card muted' }, 'Select a widget to rename it, change its style or hide it.')), orderCard());
  root.append(bottom);
  const sel = pv.widgets.find((w) => w.id === B.sel);
  if (sel) drawInspector(root, sel);
}

function drawInspector(root, w) {
  const el = root.querySelector('#inspector');
  if (!el) return;
  el.innerHTML = '';
  const label = h('input', { type: 'text', value: w.label });
  label.addEventListener('change', () => edit({ op: 'label', id: w.id, label: label.value }));
  const parts = [h('h3', {}, `${w.kind || 'widget'} · ${w.id}`),
    h('div', { class: 'row' }, h('span', { class: 'muted' }, 'Label'), label,
      h('span', { class: 'muted' }, `${w.w}×${w.h} at column ${w.col + 1}, row ${w.row + 1}`),
      h('button', { onclick: () => edit({ op: 'hide', id: w.id }) }, 'Hide'))];
  if (w.kind === 'nowplaying') {
    const st = h('select', {}, h('option', { value: '' }, 'Modern'), h('option', { value: 'retro' }, 'Retro'));
    st.value = w.style === 'retro' ? 'retro' : '';
    st.addEventListener('change', () => edit({ op: 'style', id: w.id, style: st.value }));
    parts.push(h('div', { class: 'row', style: { marginTop: '10px' } }, h('span', { class: 'muted' }, 'Player style'), st));
  }
  el.append(h('div', { class: 'card' }, parts));
}

function orderCard() {
  const card = h('div', { class: 'card' }, h('h3', {}, 'Order & preset buttons'));
  (async () => {
    const st = await invoke('settings');
    let screens = B.list.filter((s) => !s.hidden).map((s) => s.id);
    let order = (st.order.length ? st.order : screens).filter((id) => screens.includes(id));
    screens.forEach((id) => !order.includes(id) && order.push(id));
    let presets = [0, 1, 2, 3].map((i) => st.presets[i] || '');
    const save = () => attempt(() => invoke('set_order', { order, presets }), 'Saved');
    const draw = () => {
      card.querySelectorAll('.ord').forEach((n) => n.remove());
      order.forEach((id, i) => card.append(h('div', { class: 'row ord small', style: { margin: '3px 0' } },
        h('span', { style: { flex: 1 } }, id),
        h('button', { onclick: () => { if (i) { [order[i - 1], order[i]] = [order[i], order[i - 1]]; draw(); save(); } } }, '↑'),
        h('button', { onclick: () => { if (i < order.length - 1) { [order[i + 1], order[i]] = [order[i], order[i + 1]]; draw(); save(); } } }, '↓'))));
      presets.forEach((p, i) => {
        const sel = h('select', { style: { flex: 1 } }, h('option', { value: '' }, '—'),
          h('option', { value: 'prev' }, '◀ Previous screen'), h('option', { value: 'next' }, 'Next screen ▶'), order.map((id) => h('option', { value: id }, id)));
        sel.value = p;
        sel.addEventListener('change', () => { presets[i] = sel.value; save(); });
        card.append(h('div', { class: 'row ord small', style: { marginTop: i ? '4px' : '12px' } }, h('span', { class: 'muted' }, `Button ${i + 1}`), sel));
      });
    };
    draw();
  })();
  return card;
}

// ------------------------------------------------------------------ buttons & quick menu
// The Car Thing drawn as in the quick-menu mockup: click a control to choose what it does.
const ICONS = {
  brightness: 'M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8z M12 2v2 M12 20v2 M4.9 4.9l1.4 1.4 M17.7 17.7l1.4 1.4 M2 12h2 M20 12h2 M4.9 19.1l1.4-1.4 M17.7 6.3l1.4-1.4',
  notifications: 'M6 16v-5a6 6 0 0 1 12 0v5l2 2H4z M10 20a2 2 0 0 0 4 0',
  quiet: 'M12 7v5l3 2 M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z',
  inbox: 'M3 13l3-8h12l3 8v6H3z M3 13h5l1 3h6l1-3h5',
  dictate: 'M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0z M5 11a7 7 0 0 0 14 0 M12 18v3',
  nowplaying: 'M9 18V5l11-2v13 M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0z M20 16a3 3 0 1 1-6 0a3 3 0 1 1 6 0z',
  screenoff: 'M12 3v8 M6.3 6.3a8 8 0 1 0 11.4 0',
  settings: 'M4 7h10 M18 7h2 M4 17h4 M12 17h8 M16 5v4 M10 15v4',
};
const MENU_ITEMS = [
  ['brightness', 'Brightness', 'A dial: turn to change it, press to keep, Back to undo'],
  ['notifications', 'Notifications', 'A second ring: All, Important only, Quiet 1 h, Do not disturb'],
  ['quiet', 'Quiet 1 h', 'Do not disturb for an hour, then back to normal'],
  ['inbox', 'Inbox', 'Opens the Notification Center'],
  ['dictate', 'Dictate', 'Mic on until you press Back'],
  ['nowplaying', 'Now Playing', 'Jumps to the player'],
  ['screenoff', 'Screen off', 'Dark now; any touch or button wakes it'],
  ['settings', 'Settings', 'The Settings screen on the Car Thing'],
];
const SVGNS = 'http://www.w3.org/2000/svg';
function svg(tag, attrs, ...kids) {
  const el = document.createElementNS(SVGNS, tag);
  for (const [k, v] of Object.entries(attrs || {})) el.setAttribute(k, v);
  kids.flat().forEach((k) => k != null && el.append(k));
  return el;
}
const icon = (id, size, color) => {
  const s = h('span', { class: 'ico' });
  s.append(svg('svg', { width: size, height: size, viewBox: '0 0 24 24', 'aria-hidden': 'true' },
    svg('path', { d: ICONS[id], fill: 'none', stroke: color || 'currentColor', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })));
  return s;
};

// the quick menu as the Car Thing draws it: a wheel round the knob, the first item picked
function wheelPreview(ids) {
  const kx = 912, ky = 148, R = 300, STEP = 26, n = ids.length;
  const root = svg('svg', { viewBox: '0 0 800 480', class: 'wheel', 'aria-hidden': 'true' });
  root.append(svg('rect', { width: 800, height: 480, fill: '#0b0c0f' }));
  root.append(svg('circle', { cx: kx, cy: ky, r: R, fill: 'none', stroke: '#23262d', 'stroke-width': 2 }));
  const label = (MENU_ITEMS.find((m) => m[0] === ids[0]) || [])[1] || '';
  root.append(svg('text', { x: 24, y: 34, fill: '#8d909c', 'font-size': 14, 'font-weight': 700 }, 'QUICK MENU'));
  root.append(svg('text', { x: 24, y: 152, fill: '#eeeef4', 'font-size': 50, 'font-weight': 700 }, label));
  for (let i = 0; i < n; i++) {
    let k = i % n; if (k > n / 2) k -= n;
    const a = (180 - k * STEP) * Math.PI / 180;
    const x = kx + R * Math.cos(a), y = ky + R * Math.sin(a);
    if (y < -40 || y > 520 || x > 840) continue;
    const sel = k === 0, r = sel ? 42 : 28, s = sel ? 34 : 22;
    if (sel) root.append(svg('circle', { cx: x, cy: y, r: r + 7, fill: 'rgba(255,168,56,0.22)' }));
    root.append(svg('circle', { cx: x, cy: y, r, fill: sel ? '#ffa838' : '#16181d', stroke: sel ? 'none' : '#2a2d35' }));
    root.append(svg('svg', { x: x - s / 2, y: y - s / 2, width: s, height: s, viewBox: '0 0 24 24' },
      svg('path', { d: ICONS[ids[i]], fill: 'none', stroke: sel ? '#0b0c0f' : '#c9cbd3', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })));
    if (!sel) {
      const t = (MENU_ITEMS.find((m) => m[0] === ids[i]) || [])[1];
      root.append(svg('text', { x: x - r - 14, y: y + 5, fill: '#8d909c', 'font-size': 15, 'text-anchor': 'end' }, t));
    }
  }
  return root;
}

pages.buttons = async () => {
  main.append(h('h1', {}, 'Buttons & quick menu'), h('p', { class: 'lede' },
    'Click a control on the Car Thing to choose what it does. Hold the quick-menu button and a wheel of actions opens round the knob; pick what it shows on the right.'));
  const box = h('div', { class: 'btnpage' });
  main.append(box);
  let sel = null;
  let d = null, st = null, vs = null, screens = [];
  const load = async () => {
    [d, st, vs] = await Promise.all([deviceSettings(), invoke('settings').catch(() => null), invoke('voice_setup').catch(() => null)]);
    try { screens = (await invoke('screens')).filter((s) => !s.hidden); } catch (e) { screens = []; }
    if (sel == null) sel = 'b' + ((d && d.menu_button) || 5);
  };
  const menuIds = () => ((d && d.menu && d.menu.length) ? d.menu : MENU_ITEMS.map((m) => m[0]));
  const holdBtn = () => (d && d.menu_button != null ? d.menu_button : 5);
  const setDev = async (patch, msg) => {
    if (!d) return toast('Connect the Car Thing to change this', true);
    Object.assign(d, patch);
    draw();
    await setDevice(patch, msg);
  };

  const draw = () => {
    box.innerHTML = '';
    const hold = holdBtn();
    const ids = menuIds();

    // 1 · 2 · 3, as on the device
    const step = (n, text) => h('div', { class: 'step' }, h('span', { class: 'n' }, n), h('span', {}, text));
    box.append(h('div', { class: 'steps' },
      step(1, hold === 5 ? 'Hold button 5 (above the knob) for half a second' : hold ? `Hold button ${hold} for half a second` : 'No button opens it (see the top buttons)'),
      step(2, 'Turn the knob to move round the wheel'),
      step(3, 'Press the knob to choose; Back closes')));

    // the Car Thing
    const S = 0.74;
    const at = (x, y, w, hgt) => ({ left: (x - 40) * S + 'px', top: (y - 96) * S + 'px', width: w * S + 'px', height: hgt * S + 'px' });
    const thing = h('div', { class: 'cthing', style: { width: 800 * S + 'px', height: 420 * S + 'px' } });
    thing.append(h('div', { class: 'body', style: at(40, 144, 800, 360) }));
    const screen = h('div', { class: 'scr', style: at(64, 168, 520, 312) });
    screen.append(wheelPreview(ids));
    thing.append(screen);
    const ctl = (id, cls, style, text, title) => h('button', { class: cls + (sel === id ? ' sel' : ''), style, title,
      onclick: () => { sel = id; draw(); } }, text);
    // four presets along the top, and button 5 at the top right, above the knob
    [[1, 84, 80], [2, 204, 80], [3, 324, 80], [4, 444, 80], [5, 627, 60]].forEach(([n, x, w]) => {
      thing.append(ctl('b' + n, 'hbtn' + (n === hold ? ' hold' : ''), at(x, 124, w, 22), String(n),
        n === 5 ? 'Button 5 (top right, above the knob)' : `Button ${n}`));
      if (n === hold) thing.append(h('span', { class: 'holdtag', style: at(x + w / 2 - 70, 100, 140, 18) }, 'hold ½ s'));
    });
    thing.append(ctl('knob', 'hknob', at(543, 150, 228, 228), h('span', {}, 'TURN', h('small', {}, 'press')), 'The knob'));
    thing.append(ctl('back', 'hback', at(680, 418, 40, 40), '', 'Back'));
    thing.append(h('span', { class: 'backtag', style: at(730, 428, 120, 20) }, 'Back'));

    // what the picked control does
    const panel = h('div', { class: 'card ctlpanel' });
    const line = (label, note, control) => h('div', { class: 'spread', style: { margin: '12px 0' } },
      h('div', {}, h('b', {}, label), note ? h('div', { class: 'small muted' }, note) : null), control);
    if (sel && sel[0] === 'b') {
      const n = Number(sel.slice(1));
      const presets = st ? [0, 1, 2, 3].map((i) => st.presets[i] || '') : ['', '', '', ''];
      const holdLine = line('Hold for the quick menu', n === hold ? 'Hold it half a second to open the wheel, hold again (or press Back) to close it.'
          : hold ? `Button ${hold} opens it now. Turn this on to move it here.` : 'No button opens the quick menu.',
          sw(n === hold, (on) => setDev({ menu_button: on ? n : 0 }, on ? `Hold button ${n} for the quick menu` : 'No button opens the quick menu')));
      if (n === 5) {
        panel.append(h('h2', {}, 'Button 5'),
          h('p', {}, 'The top-right button, above the knob. It has no screen of its own; it’s the quick-menu button.'),
          holdLine);
      } else {
      const order = st && st.order.length ? st.order : screens.map((s) => s.id);
      const pick = h('select', {}, h('option', { value: '' }, 'Nothing'),
        h('option', { value: 'prev' }, '◀  Previous screen'), h('option', { value: 'next' }, 'Next screen  ▶'),
        screens.map((s) => h('option', { value: s.id }, `${s.title}  (${s.id})`)));
      pick.value = presets[n - 1];
      pick.addEventListener('change', () => {
        presets[n - 1] = pick.value;
        // keep the button numbers: set_order takes the four in order, blanks included
        const what = { prev: 'goes to the previous screen', next: 'goes to the next screen', '': 'does nothing' }[pick.value] || `opens ${pick.value}`;
        attempt(() => invoke('set_order', { order, presets }), `Button ${n} ${what}`)
          .then(load).then(draw);
      });
      panel.append(h('h2', {}, `Button ${n}`),
        line('Press', n === hold ? 'A quick press does this; holding it opens the quick menu.' : 'Open a screen, or page left or right like the knob.', pick),
        holdLine);
      }
    } else if (sel === 'knob') {
      panel.append(h('h2', {}, 'The knob'),
        h('p', {}, 'Turn: the next or previous screen (or what the screen uses it for, like volume or a list). Press: the screen’s action. In the quick menu: turn to move round the wheel, press to choose.'),
        line('Reverse direction', 'Turn the other way, everywhere.', sw(d && d.knob_reverse, (on) => setDev({ knob_reverse: on }, on ? 'Knob reversed' : 'Knob normal'))));
    } else if (sel === 'back') {
      const enabled = vs && vs.settings ? vs.settings.enabled : false;
      panel.append(h('h2', {}, 'Back'),
        h('p', {}, 'Press: back to the last screen, or up a level in the quick menu.'),
        line('Hold to talk', 'Hold Back and speak; double-press keeps the mic on until the next press. Set up on the Voice page.',
          sw(enabled, (on) => attempt(() => invoke('set_voice', { on }), on ? 'Push-to-talk on' : 'Push-to-talk off').then(load).then(draw))));
    }
    if (!d) panel.append(h('p', { class: 'small' }, 'The Car Thing isn’t connected: button presses still save, the rest needs the device.'));

    // the quick menu's items
    const menu = h('div', { class: 'card' }, h('h2', {}, 'Quick menu'),
      h('p', {}, 'On the wheel in this order. The first one is picked when it opens the first time.'));
    const rows = ids.map((id) => [id, true]).concat(MENU_ITEMS.map((m) => m[0]).filter((id) => !ids.includes(id)).map((id) => [id, false]));
    rows.forEach(([id, on], i) => {
      const [, label, note] = MENU_ITEMS.find((m) => m[0] === id);
      const move = (dir) => {
        const next = ids.slice();
        const j = i + dir;
        if (j < 0 || j >= next.length) return;
        [next[i], next[j]] = [next[j], next[i]];
        setDev({ menu: next });
      };
      menu.append(h('div', { class: 'mrow' + (on ? '' : ' off') },
        sw(on, (v) => {
          if (!v && ids.length === 1) { toast('The quick menu needs at least one item', true); draw(); return; }
          setDev({ menu: v ? ids.concat(id) : ids.filter((x) => x !== id) }, v ? `${label} added` : `${label} removed`);
        }),
        icon(id, 20),
        h('div', { class: 'grow' }, h('b', {}, label), h('div', { class: 'small muted' }, note)),
        on ? h('div', { class: 'row' },
          h('button', { class: 'mini', disabled: i === 0, onclick: () => move(-1), title: 'Earlier' }, '↑'),
          h('button', { class: 'mini', disabled: i === ids.length - 1, onclick: () => move(1), title: 'Later' }, '↓')) : null));
    });
    menu.append(h('p', { class: 'small', style: { marginTop: '12px' } }, 'perch show menu opens it from a script.'));

    box.append(h('div', { class: 'btncols' }, h('div', {}, thing, panel), menu));
  };
  await load();
  draw();
};

// ------------------------------------------------------------------ modules
pages.modules = async () => {
  main.append(h('h1', {}, 'Modules'), h('p', { class: 'lede' }, 'Modules are small programs that put screens on the Car Thing. Turning one on or off restarts the hub.'));
  let grid = h('div', { class: 'grid2' });
  main.append(grid);
  let shown = '';
  const draw = async () => {
    const [mods, st] = await Promise.all([invoke('modules'), invoke('settings')]);
    const claude = mods.some((m) => m.kind === 'mcp' || m.kind === 'hook') ? await invoke('claude_state') : null;
    // redraw only when something changed, and swap the whole grid at once (no half-drawn page)
    const key = JSON.stringify([mods, st.sysmon, claude]);
    if (key === shown) return;
    shown = key;
    const next = h('div', { class: 'grid2' });
    const old = grid;
    grid = next;
    grid.append(h('div', { class: 'card' },
      h('div', { class: 'spread' }, h('h2', {}, 'System monitor'), sw(st.sysmon, (on) => attempt(() => invoke('set_module', { name: 'sysmon', on }), 'Restarting hub…').then(() => setTimeout(draw, 2500)))),
      h('p', {}, 'CPU, cores, memory, network, disk and top processes for this Mac. Built into the hub.')));
    const link = (label, on, target, note) => h('div', { class: 'spread', style: { margin: '8px 0' } },
      h('div', {}, h('b', {}, label), note && h('div', { class: 'small muted' }, note)),
      h('div', { class: 'row' }, on ? pill('connected', 'ok') : null,
        h('button', { class: on ? '' : 'primary', onclick: () => attempt(() => invoke('claude_connect', { target, on: !on }), on ? 'Disconnected' : 'Connected').then(draw) }, on ? 'Disconnect' : 'Connect')));
    for (const m of mods) {
      // Claude: one card for all three connections (the hook module joins the MCP one)
      if (m.kind === 'hook' && claude) continue;
      if (m.kind === 'mcp' && claude) {
        grid.append(h('div', { class: 'card' }, h('h2', {}, 'Claude'),
          h('p', {}, 'Claude can ask you things on the Car Thing, and Claude Code’s permission prompts can pop up there.'),
          claude.desktop_installed && link('Claude desktop app: questions', claude.desktop, 'desktop', 'Restart Claude after connecting.'),
          claude.code_cli && link('Claude Code: questions', claude.code, 'code', 'All projects (user scope).'),
          claude.code_cli ? link('Claude Code: permission prompts', claude.hooks, 'hooks', 'Approve / Deny / Always on the device; also notifications and “finished” toasts. Adds Perch to ~/.claude/settings.json hooks.')
            : h('p', { class: 'small' }, 'Claude Code isn’t installed on this Mac.'),
          h('p', { class: 'small' }, 'Each change backs up the file it edits first.')));
        continue;
      }
      const status = m.kind === 'hook' ? pill('hook') : m.running ? pill('running', 'ok') : m.enabled ? pill('starting…') : pill('off');
      grid.append(h('div', { class: 'card' },
        h('div', { class: 'spread' }, h('h2', {}, m.title), m.kind === 'module' ? sw(m.enabled, (on) => attempt(() => invoke('set_module', { name: m.name, on }), on ? `Starting ${m.title}…` : `Stopping ${m.title}…`).then(() => setTimeout(draw, 2500))) : status),
        h('p', {}, m.description),
        m.kind === 'module' && h('div', { class: 'row' }, status, m.platform && pill(m.platform)),
        m.setup && h('p', { class: 'small' }, m.setup)));
    }
    old.replaceWith(grid);
  };
  await draw();
  every(5000, draw);
};

// ------------------------------------------------------------------ accounts
pages.accounts = async () => {
  main.append(h('h1', {}, 'Accounts'), h('p', { class: 'lede' }, 'Playback control works without logging in. Spotify needs a login for your library, repeat-one and voice search.'));
  const grid = h('div', { class: 'grid2', style: { gridTemplateColumns: 'minmax(420px, 3fr) minmax(260px, 2fr)' } });
  main.append(grid);
  const draw = async () => {
    const sp = await invoke('spotify');
    grid.innerHTML = '';
    const log = h('pre', { class: 'log' });
    const redirect = 'http://127.0.0.1:7781/callback';
    let body;
    if (sp.connected) {
      body = [h('p', {}, `Connected with your app ${sp.client_id.slice(0, 6)}… · tokens in ~/.config/perch/spotify.json`),
        h('div', { class: 'row' },
          h('button', { onclick: () => runJob('spotify-status', log) }, 'Check connection'),
          h('button', { class: 'danger', onclick: () => runJob('spotify-logout', log, null, () => draw()) }, 'Disconnect')), log];
    } else {
      const cid = h('input', { type: 'text', placeholder: 'Client ID', style: { width: '300px' }, value: sp.client_id });
      body = [
        h('p', {}, 'Spotify only allows this through a free developer app on your own account (Premium required, one per account).'),
        h('ol', { class: 'muted' },
          h('li', {}, 'Open the dashboard and press Create app. ', h('button', { onclick: () => invoke('open', { target: 'https://developer.spotify.com/dashboard' }) }, 'Open dashboard')),
          h('li', {}, 'Name it Perch. Redirect URI: ', h('code', {}, redirect), ' ', h('button', { onclick: () => navigator.clipboard.writeText(redirect).then(() => toast('Copied')) }, 'Copy'), '. Tick Web API, save.'),
          h('li', {}, 'Copy its Client ID here and connect. Your browser opens once to approve.')),
        h('div', { class: 'row' }, cid, h('button', { class: 'primary', onclick: () => runJob('spotify-login', log, cid.value, (ok) => { toast(ok ? 'Spotify connected' : 'Spotify login failed', !ok); draw(); }) }, 'Connect')),
        log];
    }
    grid.append(
      h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'Spotify'), pill(sp.connected ? 'connected' : 'not connected', sp.connected ? 'ok' : '')), body),
      h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'Apple Music'), pill('no login needed', 'ok')),
        h('p', {}, 'Perch controls the Music app on this Mac: now playing, shuffle, repeat one/all, your playlists and voice search in your library. macOS asks once for permission (Privacy & Security → Automation → perch-hub).')));
  };
  await draw();
};

// ------------------------------------------------------------------ voice
pages.voice = async () => {
  main.append(h('h1', {}, 'Voice'), h('p', { class: 'lede' },
    'Hold the Back button (under the knob) and talk, or double-press it to keep listening until you press it again. Music pauses while the mic is on. With a popup open, your words answer it. Otherwise they go where you choose below.'));
  const box = h('div', { class: 'steps' });
  main.append(box);
  const draw = async () => {
    const [v, vs] = await Promise.all([invoke('voice'), invoke('voice_setup')]);
    const set = vs.settings;
    box.innerHTML = '';
    const l1 = h('pre', { class: 'log' }), l2 = h('pre', { class: 'log' }), l3 = h('pre', { class: 'log' });
    const step = (n, done, title, ...kids) => h('div', { class: 'step' + (done ? ' done' : '') }, h('div', { class: 'n' }, done ? '✓' : n), h('div', { class: 'card' }, h('h2', {}, title), ...kids));
    const save = (patch, msg) => attempt(() => invoke('save_voice', { settings: Object.assign({}, set, patch) }), msg).then(draw);

    // where words go
    const target = set.target === 'auto' ? (set.hotkey ? 'hotkey' : 'paste') : set.target;
    const choice = (val, title, sub) => h('label', { class: 'row', style: { alignItems: 'flex-start', margin: '8px 0' } },
      (() => { const r = h('input', { type: 'radio', name: 'target', value: val }); r.checked = target === val; r.addEventListener('change', () => save({ target: val }, 'Saved')); return r; })(),
      h('div', {}, h('b', {}, title), h('div', { class: 'small muted' }, sub)));
    const hotkey = h('input', { type: 'text', value: set.hotkey, placeholder: 'option+command', style: { width: '180px' } });
    const appSel = h('select', {}, h('option', { value: '' }, 'App…'), vs.apps.map(([n, running]) => h('option', { value: n }, n + (running ? '' : ' (not running)'))));
    appSel.value = set.hotkey_app;
    const ax = vs.accessibility;
    box.append(h('div', { class: 'card' }, h('h2', {}, 'When no popup is open'),
      choice('hotkey', 'Use my dictation app', vs.apps.length ? `Back holds its shortcut, so ${vs.apps.map((a) => a[0]).join(' / ')} listens with this Mac’s mic and types for you.` : 'Hex, Wispr Flow or superwhisper: Back holds its shortcut.'),
      target === 'hotkey' && h('div', { class: 'row', style: { margin: '0 0 8px 28px' } }, appSel, hotkey,
        h('button', { class: 'primary', onclick: () => save({ hotkey: hotkey.value, hotkey_app: appSel.value, target: 'hotkey' }, 'Shortcut saved') }, 'Save'),
        h('span', { class: 'small muted' }, 'Its hold-to-talk shortcut, e.g. option+command or fn')),
      choice('paste', 'Transcribe and paste', 'The Car Thing’s mics, Whisper on this Mac, typed into whatever app is in front.'),
      choice('perch', 'Perch only', 'Words go to the module on screen (and nowhere else).'),
      h('label', { class: 'row muted', style: { marginTop: '8px' } }, sw(set.music_commands, (on) => save({ music_commands: on }, on ? 'Music commands on' : 'Music commands off')),
        'On Now Playing, words are music commands (“play Strobe”, “next”, “shuffle on”)'),
      (target === 'hotkey' || target === 'paste') && h('p', { class: 'small', style: { color: ax ? 'var(--ok)' : 'var(--warn)' } },
        ax ? 'perch-hub can press keys on this Mac.' : 'perch-hub needs Accessibility permission to press keys or paste. macOS asks the first time; you can also add it in System Settings → Privacy & Security → Accessibility.',
        !ax && ' ', !ax && h('button', { onclick: () => invoke('open', { target: 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility' }).catch(() => {}) }, 'Open Accessibility settings'),
        !ax && ' ', !ax && h('button', { onclick: () => attempt(() => invoke('hub', { action: 'restart' }), 'Hub restarted').then(() => setTimeout(draw, 2500)) }, 'Allowed it? Restart the hub'))));

    box.append(
      step(1, !!v.whisper, 'whisper.cpp', h('p', {}, v.whisper ? `Installed: ${v.whisper}` : 'Speech recognition for popups, paste and music commands. Installs with Homebrew.'),
        !v.whisper && h('button', { class: 'primary', disabled: !v.brew, onclick: () => runJob('brew-whisper', l1, null, () => draw()) }, v.brew ? 'Install with Homebrew' : 'Homebrew not found'), l1),
      step(2, !!v.model, 'Speech model', h('p', {}, v.model ? `small.en, ${v.model_mb} MB` : 'Whisper small.en (quantised, about 190 MB). Good with names.'),
        !v.model && h('button', { class: 'primary', onclick: () => runJob('model', l2, null, () => draw()) }, 'Download'), l2),
      step(3, set.enabled && v.whisper && v.model, 'Push-to-talk',
        h('div', { class: 'row' }, sw(set.enabled, (on) => attempt(() => invoke('set_voice', { on }), on ? 'Push-to-talk on' : 'Push-to-talk off')), h('span', { class: 'muted' }, 'Hold Back = talk while held · double-press = talk until the next press')),
        h('div', { class: 'row', style: { marginTop: '10px' } }, h('button', { disabled: !(v.whisper && v.model), onclick: () => runJob('voice-test', l3) }, 'Test recognition on this Mac')), l3)
    );
  };
  await draw();
};

// ------------------------------------------------------------------ appearance
// Brightness, idle dimming and knob direction on the Car Thing.
function displaySettings(d) {
  const card = h('div', { class: 'card', style: { maxWidth: '700px', marginTop: '16px' } }, h('h2', {}, 'Car Thing display'));
  if (!d) {
    card.append(h('p', { class: 'small' }, 'Connect the Car Thing (and update Perch on it from Device setup) to change brightness and idle behaviour.'));
    return card;
  }
  const pct = h('span', { class: 'muted' }, d.auto_brightness ? 'Auto' : `${d.brightness}%`);
  const slider = h('input', { type: 'range', min: 5, max: 100, step: 5, value: d.brightness || 80, style: { flex: '1', accentColor: 'var(--accent)' } });
  let t = null;
  slider.addEventListener('input', () => {
    pct.textContent = `${slider.value}%`;
    autoSw.querySelector('input') && (autoSw.querySelector('input').checked = false);
    clearTimeout(t);
    t = setTimeout(() => setDevice({ brightness: +slider.value, auto_brightness: false }), 120);
  });
  const autoSw = sw(!!d.auto_brightness, (on) => { pct.textContent = on ? 'Auto' : `${slider.value}%`; setDevice({ auto_brightness: on }, on ? 'Light sensor on' : 'Light sensor off'); });
  const pick = (key, opts, cur) => {
    const s = h('select', {}, opts.map(([v, l]) => h('option', { value: v }, l)));
    s.value = String(cur || 0);
    s.addEventListener('change', () => setDevice({ [key]: +s.value }, 'Saved'));
    return s;
  };
  card.append(
    h('div', { class: 'row' }, h('b', { style: { width: '170px' } }, 'Brightness'), slider, h('span', { style: { width: '48px', textAlign: 'right' } }, pct)),
    h('label', { class: 'row muted', style: { marginTop: '8px' } }, autoSw, 'Automatic (the Car Thing’s light sensor)'),
    h('div', { class: 'spread', style: { marginTop: '10px' } }, h('span', {}, 'Dim when idle'),
      pick('dim_after_min', [[0, 'Never'], [1, 'After 1 min'], [5, 'After 5 min'], [15, 'After 15 min'], [30, 'After 30 min']], d.dim_after_min)),
    h('div', { class: 'spread', style: { marginTop: '8px' } }, h('span', {}, 'Screen off when idle'),
      pick('off_after_min', [[0, 'Never'], [15, 'After 15 min'], [30, 'After 30 min'], [60, 'After 1 hour'], [120, 'After 2 hours']], d.off_after_min)),
    h('label', { class: 'row muted', style: { marginTop: '10px' } }, sw(!!d.knob_reverse, (on) => setDevice({ knob_reverse: on }, 'Saved')), 'Reverse the knob'));
  return card;
}

pages.appearance = async () => {
  const st = await invoke('settings');
  const displayCard = displaySettings(await deviceSettings());
  const { wrap, img } = deviceFrame(0.6);
  const colours = ['#FFA838', '#1ED760', '#5AC8FA', '#BF5AF2', '#FF5A6E', '#FFD60A', '#64D2FF', '#EEEEF4'];
  const sw_ = h('div', { class: 'swatches' });
  const current = (st.accent || '').toUpperCase();
  const pick = async (hex) => {
    await attempt(() => invoke('set_accent', { hex }));
    sw_.querySelectorAll('.swatch').forEach((s) => s.classList.toggle('on', (s.dataset.c || '') === hex.toUpperCase()));
  };
  sw_.append(h('div', { class: 'swatch own' + (current ? '' : ' on'), 'data-c': '', title: 'The theme’s own accent', onclick: () => pick('') }, 'Theme'));
  colours.forEach((c) => sw_.append(h('div', { class: 'swatch' + (c === current ? ' on' : ''), 'data-c': c, style: { background: c }, onclick: () => pick(c) })));
  const custom = h('input', { type: 'color', value: (current || '#FFA838').toLowerCase(), style: { width: '44px', height: '38px', border: 'none', background: 'none' } });
  custom.addEventListener('change', () => pick(custom.value));
  sw_.append(custom);

  // themes: one tile each, drawn from what the Car Thing is showing now
  const grid = h('div', { class: 'themes' });
  let chosen = st.theme || 'perch';
  const themes = await invoke('themes').catch(() => []);
  const tiles = themes.map((t) => {
    const img = h('img', { alt: '' });
    const tile = h('div', { class: 'theme-tile' + (t.id === chosen ? ' on' : ''), 'data-id': t.id, onclick: async () => {
      await attempt(() => invoke('set_theme', { name: t.id }), t.title + ' on the Car Thing');
      chosen = t.id;
      grid.querySelectorAll('.theme-tile').forEach((x) => x.classList.toggle('on', x.dataset.id === chosen));
      sw_.querySelectorAll('.swatch').forEach((s) => s.classList.toggle('on', !s.dataset.c));
    } }, img, h('b', {}, t.title), h('small', {}, t.about));
    grid.append(tile);
    return { t, img };
  });
  (async () => { for (const { t, img } of tiles) { try { img.src = await invoke('theme_preview', { name: t.id }); } catch (e) {} } })();

  main.append(h('h1', {}, 'Appearance'), h('p', { class: 'lede' }, 'A theme sets the whole look: colours, type, panels and how questions arrive. The media player tints itself from the album art in every theme.'),
    h('div', { class: 'card' }, h('h2', {}, 'Theme'), grid,
      h('p', { class: 'hint' }, 'Make your own: copy a theme into ~/.config/perch/themes/<name>.toml and change what you like. It shows up here.')),
    h('div', { class: 'overview' }, wrap,
      h('div', { class: 'stats' },
        h('div', { class: 'card' }, h('h2', {}, 'Accent'), h('p', {}, 'Use the theme’s own, or pick one to override it.'), sw_),
        h('div', { class: 'card' }, h('h2', {}, 'Knob zone'),
          h('p', {}, 'The knob covers part of the screen’s top-right corner. Perch keeps everything readable out of it. Show the zone in previews:'),
          sw(outline(), (on) => localStorage.setItem('perch.outline', on ? '1' : '0'))),
        h('div', { class: 'card' }, h('h2', {}, 'Retro skins'), h('p', {}, 'Use a classic .wsz skin for the retro player.'), h('button', { onclick: () => go('skins') }, 'Skins…')))),
    displayCard);
  const refresh = async () => { try { img.src = await invoke('live', { outline: outline() }); } catch (e) {} };
  refresh();
  every(1500, refresh);
};

// ------------------------------------------------------------------ notifications
// Settings on the Car Thing itself (brightness, idle, do not disturb...), relayed by the hub.
async function deviceSettings() {
  try { return await invoke('device_settings'); } catch (e) { return null; }
}
const setDevice = (patch, msg) => attempt(() => invoke('set_device_settings', { settings: patch }), msg);

pages.notifications = async () => {
  main.append(h('h1', {}, 'Notifications'), h('p', { class: 'lede' },
    'Notifications from modules, scripts and agents show as a banner on the Car Thing and wait in its Notification Center. Questions you put off with “Later” wait there too.'));
  const box = h('div', { class: 'grid2' });
  main.append(box);
  const draw = async () => {
    const [n, d] = await Promise.all([invoke('notifications'), deviceSettings()]);
    box.innerHTML = '';
    const line = (label, note, on, onchange) => h('div', { class: 'spread', style: { margin: '10px 0' } },
      h('div', {}, h('b', {}, label), h('div', { class: 'small muted' }, note)), sw(on, onchange));
    const saveHub = (patch, msg) => attempt(() => invoke('set_notifications', { settings: Object.assign({}, n, patch) }), msg).then(draw);
    box.append(h('div', { class: 'card' }, h('h2', {}, 'On this Mac'),
      line('Notifications', 'From modules, scripts and perch notify. Off: the hub drops them.', n.enabled, (on) => saveHub({ enabled: on }, on ? 'Notifications on' : 'Notifications off')),
      line('Agent questions', 'Popups from Claude, Herdr and other agents. Off: they ask on the computer as usual.', n.requests, (on) => saveHub({ requests: on }, on ? 'Agent questions on' : 'Agent questions off')),
      h('div', { class: 'row', style: { marginTop: '12px' } }, h('button', { onclick: () => attempt(() => invoke('test_note'), 'Sent') }, 'Send a test notification'))));
    box.append(h('div', { class: 'card' }, h('h2', {}, 'On the Car Thing'),
      d ? [
        line('Do not disturb', 'No banners; agent questions wait in the Notification Center (moon in the header).', !!d.dnd, (on) => setDevice({ dnd: on }, on ? 'Do not disturb on' : 'Do not disturb off').then(() => setTimeout(draw, 400))),
        line('Important only', 'Banners only for agent questions, warnings and errors; the rest waits quietly.', !!d.important_only, (on) => setDevice({ important_only: on }, on ? 'Important only' : 'All banners').then(() => setTimeout(draw, 400))),
        line('Notification Center', 'The Notifications screen and the badge in the header. Tap the badge to open it.', d.center !== false, (on) => setDevice({ center: on }, on ? 'Notification Center on' : 'Notification Center off').then(() => setTimeout(draw, 400))),
        h('p', { class: 'small' }, 'Also on the device: Settings is the last screen (turn the knob left from the first one).'),
      ] : h('p', { class: 'small' }, 'Connect the Car Thing (and update Perch on it from Device setup) to change these.')));
    box.append(h('div', { class: 'card' }, h('h2', {}, 'From scripts'),
      h('pre', { class: 'log' }, 'perch notify "Backup finished" -d "412 GB" --tone ok\nperch notify "Disk 4 is warm" --tone warn --open https://nas.local\nperch settings --dnd on      # quiet hours from cron\nperch show inbox'),
      h('p', { class: 'small' }, 'perch is sdk/python/perch_cli.py in the Perch folder; alias it in your shell.')));
  };
  await draw();
};

// ------------------------------------------------------------------ skins
let dropHandler = null;
['tauri://drag-drop', 'tauri://drag-enter', 'tauri://drag-leave'].forEach((ev) =>
  T.event.listen(ev, (e) => dropHandler && dropHandler(ev, e.payload)));

pages.skins = async () => {
  const drop = h('div', { class: 'card drop' },
    h('h2', {}, 'Drop .wsz skins here'),
    h('p', {}, 'Classic Winamp 2.x skins work. They are other people’s artwork, so Perch doesn’t ship any; the Winamp Skin Museum has tens of thousands.'),
    h('div', { class: 'row' },
      h('button', { onclick: () => invoke('open', { target: 'https://skins.webamp.org' }) }, 'Open the Skin Museum'),
      (() => {
        const input = h('input', { type: 'file', accept: '.wsz,.zip', multiple: true, style: { display: 'none' } });
        input.addEventListener('change', async () => {
          for (const f of input.files) {
            const buf = new Uint8Array(await f.arrayBuffer());
            let bin = '';
            for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
            await attempt(() => invoke('skin_add', { path: null, name: f.name, data: btoa(bin) }), `Added ${f.name}`);
          }
          draw();
        });
        return h('span', {}, input, h('button', { onclick: () => input.click() }, 'Choose files…'));
      })()));
  const grid = h('div', { class: 'grid2', style: { marginTop: '14px', gridTemplateColumns: 'repeat(auto-fill, minmax(340px, 1fr))' } });
  main.append(h('h1', {}, 'Skins'), h('p', { class: 'lede' }, 'The retro player can wear a classic skin. The window stays left of the knob, with big touch buttons underneath.'), drop, grid);
  dropHandler = async (ev, p) => {
    if (ev === 'tauri://drag-enter') drop.classList.add('hot');
    else if (ev === 'tauri://drag-leave') drop.classList.remove('hot');
    else {
      drop.classList.remove('hot');
      for (const path of (p.paths || [])) await attempt(() => invoke('skin_add', { path, name: null, data: null }), 'Skin added');
      draw();
    }
  };
  const card = (name, title, active, sub) => {
    const img = h('img', { style: { width: '100%', borderRadius: '8px', display: 'block', background: '#000', aspectRatio: '5 / 3' } });
    invoke('skin_preview', { name }).then((src) => (img.src = src)).catch(() => {});
    return h('div', { class: 'card' + (active ? ' on' : '') }, img,
      h('div', { class: 'spread', style: { marginTop: '10px' } }, h('div', {}, h('b', {}, title), sub && h('div', { class: 'small muted' }, sub)),
        h('div', { class: 'row' },
          active ? pill('in use', 'ok') : h('button', { class: 'primary', onclick: () => attempt(() => invoke('skin_use', { name }), 'Sent to the Car Thing').then(draw) }, 'Use'),
          name && h('button', { class: 'danger', onclick: () => attempt(() => invoke('skin_remove', { name }), 'Removed').then(draw) }, 'Remove'))));
  };
  const draw = async () => {
    const list = await invoke('skins');
    grid.innerHTML = '';
    grid.append(card('', 'Perch Player (built-in)', !list.some((s) => s.active), 'The original retro look'));
    for (const s of list) grid.append(card(s.name, s.name, s.active, s.error || `${s.sheets} sprite sheets`));
  };
  await draw();
};

// ------------------------------------------------------------------ device setup
pages.setup = async () => {
  main.append(h('h1', {}, 'Device setup'), h('p', { class: 'lede' }, 'Perch replaces the Car Thing’s screen software with its own. The device needs adb access first (flashed with a community image such as Thing Labs / DeskThing). Every step here can be undone, and nothing is installed before a verified backup exists.'));
  const box = h('div', { class: 'steps' });
  main.append(box);
  const logs = {};
  const L = (k) => (logs[k] = logs[k] || h('pre', { class: 'log' }));
  const draw = async () => {
    const [d, hubSt] = await Promise.all([invoke('device'), invoke('hub', { action: 'status' })]);
    box.innerHTML = '';
    const step = (n, done, title, ...kids) => h('div', { class: 'step' + (done ? ' done' : '') }, h('div', { class: 'n' }, done ? '✓' : n), h('div', { class: 'card' }, h('h2', {}, title), ...kids));
    const busy = Object.keys(jobs).length > 0;
    box.append(
      step(1, !!d.adb, 'Android platform tools (adb)', h('p', {}, d.adb ? d.adb : 'Perch talks to the Car Thing over USB with adb.'),
        !d.adb && h('button', { class: 'primary', disabled: busy, onclick: () => runJob('brew-adb', L('adb'), null, () => draw()) }, 'Install with Homebrew'), L('adb')),
      step(2, d.car_thing, 'Connect the Car Thing',
        h('p', {}, d.serial ? `${d.car_thing ? 'Car Thing' : 'Device'} ${d.serial}${d.firmware ? ' · ' + d.firmware : ''}` : d.error === 'device unauthorized' ? 'Found a device but adb isn’t authorised.' : 'Plug it into this Mac with a USB-C data cable.'),
        !d.serial && h('p', { class: 'small' }, 'No adb yet? Flash the Thing Labs image (from thingify.tools) with Terbium, then plug it back in.'),
        !d.serial && h('button', { onclick: () => invoke('open', { target: 'https://terbium.app' }) }, 'Open Terbium')),
      step(3, d.backups.length > 0, 'Back it up',
        h('p', {}, d.backups.length ? `${d.backups.length} verified backup(s), newest: ${d.backups[d.backups.length - 1]}` : 'Reads every partition (about 330 MB, a few minutes) and checks each one against the device. Saved to ~/Perch Backups.'),
        h('div', { class: 'row' }, h('button', { class: d.backups.length ? '' : 'primary', disabled: !d.car_thing || busy, onclick: () => runJob('backup', L('backup'), null, (ok) => { toast(ok ? 'Backup verified' : 'Backup failed', !ok); draw(); }) }, d.backups.length ? 'Back up again' : 'Back up now'),
          d.backups.length > 0 && h('button', { onclick: () => invoke('open', { target: d.backups[d.backups.length - 1] }) }, 'Show in Finder')), L('backup')),
      step(4, d.perchd_installed && d.perchd_running, 'Install Perch on the device',
        h('p', {}, d.perchd_installed ? `Installed${d.perchd_running ? ' and running' : ' (not running)'}. The stock UI is switched off at boot, not removed.` : 'Copies perchd (3 MB) to the device and makes it the boot screen. Restoring the stock UI is one click.'),
        h('div', { class: 'row' },
          h('button', { class: 'primary', disabled: !d.car_thing || !d.backups.length || busy, onclick: () => runJob('install', L('install'), null, (ok) => { toast(ok ? 'Perch installed' : 'Install failed', !ok); draw(); }) }, d.perchd_installed ? 'Update Perch on device' : 'Install'),
          d.perchd_installed && h('button', { class: 'danger', disabled: busy, onclick: () => { if (confirm('Restore the stock Car Thing UI? Perch will be removed from the device.')) runJob('uninstall', L('install'), null, () => draw()); } }, 'Restore stock UI')), L('install')),
      step(5, hubSt.installed && hubSt.running, 'Run the hub at login',
        h('p', {}, hubSt.installed ? `${hubSt.running ? 'Running' : 'Installed, not running'} · ${hubSt.binary}` : 'The hub links the Car Thing to your modules. It starts with your Mac and restarts itself if it stops.'),
        h('div', { class: 'row' },
          !hubSt.installed && h('button', { class: 'primary', disabled: !hubSt.binary_exists, onclick: () => attempt(() => invoke('hub', { action: 'install' }), 'Hub starts at login').then(draw) }, 'Start at login'),
          hubSt.installed && h('button', { onclick: () => attempt(() => invoke('hub', { action: 'restart' }), 'Hub restarted').then(draw) }, 'Restart'),
          hubSt.installed && h('button', { onclick: () => invoke('hub_log').then((t) => { L('hub').textContent = t; }) }, 'Show log'),
          hubSt.installed && h('button', { class: 'danger', onclick: () => attempt(() => invoke('hub', { action: 'uninstall' }), 'Hub removed from login items').then(draw) }, 'Don’t start at login')), L('hub'))
    );
  };
  await draw();
  every(6000, () => { if (!Object.keys(jobs).length) draw(); });
};

pollStatus().then(() => invoke('start_page')).then((p) => go(pages[p] ? p : 'overview'));
