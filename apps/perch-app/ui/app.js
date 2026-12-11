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
    const save = () => attempt(() => invoke('set_order', { order, presets: presets.filter(Boolean) }), 'Saved');
    const draw = () => {
      card.querySelectorAll('.ord').forEach((n) => n.remove());
      order.forEach((id, i) => card.append(h('div', { class: 'row ord small', style: { margin: '3px 0' } },
        h('span', { style: { flex: 1 } }, id),
        h('button', { onclick: () => { if (i) { [order[i - 1], order[i]] = [order[i], order[i - 1]]; draw(); save(); } } }, '↑'),
        h('button', { onclick: () => { if (i < order.length - 1) { [order[i + 1], order[i]] = [order[i], order[i + 1]]; draw(); save(); } } }, '↓'))));
      presets.forEach((p, i) => {
        const sel = h('select', { style: { flex: 1 } }, h('option', { value: '' }, '—'), order.map((id) => h('option', { value: id }, id)));
        sel.value = p;
        sel.addEventListener('change', () => { presets[i] = sel.value; save(); });
        card.append(h('div', { class: 'row ord small', style: { marginTop: i ? '4px' : '12px' } }, h('span', { class: 'muted' }, `Button ${i + 1}`), sel));
      });
    };
    draw();
  })();
  return card;
}

// ------------------------------------------------------------------ modules
pages.modules = async () => {
  main.append(h('h1', {}, 'Modules'), h('p', { class: 'lede' }, 'Modules are small programs that put screens on the Car Thing. Turning one on or off restarts the hub.'));
  const grid = h('div', { class: 'grid2' });
  main.append(grid);
  const draw = async () => {
    const [mods, st] = await Promise.all([invoke('modules'), invoke('settings')]);
    grid.innerHTML = '';
    grid.append(h('div', { class: 'card' },
      h('div', { class: 'spread' }, h('h2', {}, 'System monitor'), sw(st.sysmon, (on) => attempt(() => invoke('set_module', { name: 'sysmon', on }), 'Restarting hub…').then(() => setTimeout(draw, 2500)))),
      h('p', {}, 'CPU, cores, memory, network, disk and top processes for this Mac. Built into the hub.')));
    for (const m of mods) {
      const status = m.kind === 'hook' ? pill('hook') : m.running ? pill('running', 'ok') : m.enabled ? pill('starting…') : pill('off');
      grid.append(h('div', { class: 'card' },
        h('div', { class: 'spread' }, h('h2', {}, m.title), m.kind === 'module' ? sw(m.enabled, (on) => attempt(() => invoke('set_module', { name: m.name, on }), on ? `Starting ${m.title}…` : `Stopping ${m.title}…`).then(() => setTimeout(draw, 2500))) : status),
        h('p', {}, m.description),
        m.kind === 'module' && h('div', { class: 'row' }, status, m.platform && pill(m.platform)),
        m.setup && h('p', { class: 'small' }, m.setup)));
    }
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
  main.append(h('h1', {}, 'Voice'), h('p', { class: 'lede' }, 'Hold the Back button on the Car Thing and talk. Speech is transcribed on this Mac with whisper.cpp; nothing leaves your computer.'));
  const box = h('div', { class: 'steps' });
  main.append(box);
  const draw = async () => {
    const [v, st] = await Promise.all([invoke('voice'), invoke('settings')]);
    box.innerHTML = '';
    const l1 = h('pre', { class: 'log' }), l2 = h('pre', { class: 'log' }), l3 = h('pre', { class: 'log' });
    const step = (n, done, title, ...kids) => h('div', { class: 'step' + (done ? ' done' : '') }, h('div', { class: 'n' }, done ? '✓' : n), h('div', { class: 'card' }, h('h2', {}, title), ...kids));
    box.append(
      step(1, !!v.whisper, 'whisper.cpp', h('p', {}, v.whisper ? `Installed: ${v.whisper}` : 'The speech recogniser. Installs with Homebrew.'),
        !v.whisper && h('button', { class: 'primary', disabled: !v.brew, onclick: () => runJob('brew-whisper', l1, null, () => draw()) }, v.brew ? 'Install with Homebrew' : 'Homebrew not found'), l1),
      step(2, !!v.model, 'Speech model', h('p', {}, v.model ? `small.en, ${v.model_mb} MB` : 'Whisper small.en (quantised, about 190 MB). Good with song and artist names.'),
        !v.model && h('button', { class: 'primary', onclick: () => runJob('model', l2, null, () => draw()) }, 'Download'), l2),
      step(3, st.voice && v.whisper && v.model, 'Push-to-talk',
        h('div', { class: 'row' }, sw(st.voice, (on) => attempt(() => invoke('set_voice', { on }), on ? 'Push-to-talk on' : 'Push-to-talk off')), h('span', { class: 'muted' }, 'Hold Back for half a second, talk, let go.')),
        h('p', { class: 'small' }, 'Try: “play Strobe by deadmau5”, “playlist chill vibes”, “album Random Access Memories”, “pause”, “next”, “shuffle on”, “repeat one”, “volume 40”. On any other module’s screen the words go to that module.'),
        h('div', { class: 'row' }, h('button', { disabled: !(v.whisper && v.model), onclick: () => runJob('voice-test', l3) }, 'Test recognition on this Mac')), l3)
    );
  };
  await draw();
};

// ------------------------------------------------------------------ appearance
pages.appearance = async () => {
  const st = await invoke('settings');
  const { wrap, img } = deviceFrame(0.6);
  const colours = ['#FFA838', '#1ED760', '#5AC8FA', '#BF5AF2', '#FF5A6E', '#FFD60A', '#64D2FF', '#EEEEF4'];
  const sw_ = h('div', { class: 'swatches' });
  const current = (st.accent || '#FFA838').toUpperCase();
  const pick = async (hex) => {
    await attempt(() => invoke('set_accent', { hex }));
    sw_.querySelectorAll('.swatch').forEach((s) => s.classList.toggle('on', s.dataset.c === hex.toUpperCase()));
  };
  colours.forEach((c) => sw_.append(h('div', { class: 'swatch' + (c === current ? ' on' : ''), 'data-c': c, style: { background: c }, onclick: () => pick(c) })));
  const custom = h('input', { type: 'color', value: current.toLowerCase(), style: { width: '44px', height: '38px', border: 'none', background: 'none' } });
  custom.addEventListener('change', () => pick(custom.value));
  sw_.append(custom);
  main.append(h('h1', {}, 'Appearance'), h('p', { class: 'lede' }, 'The accent colour shows up in gauges, buttons and highlights. The media player tints itself from the album art.'),
    h('div', { class: 'overview' }, wrap,
      h('div', { class: 'stats' },
        h('div', { class: 'card' }, h('h2', {}, 'Accent'), sw_),
        h('div', { class: 'card' }, h('h2', {}, 'Knob zone'),
          h('p', {}, 'The knob covers part of the screen’s top-right corner. Perch keeps everything readable out of it. Show the zone in previews:'),
          sw(outline(), (on) => localStorage.setItem('perch.outline', on ? '1' : '0'))),
        h('div', { class: 'card' }, h('h2', {}, 'Retro skins'), h('p', {}, 'Use a classic .wsz skin for the retro player.'), h('button', { onclick: () => go('skins') }, 'Skins…')))));
  const refresh = async () => { try { img.src = await invoke('live', { outline: outline() }); } catch (e) {} };
  refresh();
  every(1500, refresh);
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
