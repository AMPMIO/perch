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

// ------------------------------------------------------------------ theme
// The app wears the same theme as the Car Thing: colours come from the theme itself (theme_get),
// the stylesheet adds its type and touches (data-font / data-layout / data-theme on <html>).
let themeName = 'object';
function hexLum(hex) {
  const v = parseInt((hex || '#000000').slice(1), 16);
  return (0.299 * (v >> 16) + 0.587 * ((v >> 8) & 255) + 0.114 * (v & 255)) / 255;
}
// With "follow the Mac" on, Daylight and Nightfall swap with macOS light and dark, here too.
const darkMac = window.matchMedia('(prefers-color-scheme: dark)');
let followMac = false;
const forMac = (name) => (followMac && (name === 'daylight' || name === 'nightfall') ? (darkMac.matches ? 'nightfall' : 'daylight') : name);
darkMac.addEventListener('change', () => { if (followMac && (themeName === 'daylight' || themeName === 'nightfall')) applyTheme(themeName); });

async function applyTheme(name, accent) {
  name = forMac(name);
  const t = await invoke('theme_get', { name }).catch(() => null);
  if (!t) return;
  themeName = t.name || name;
  const root = document.documentElement;
  const v = {
    bg: t.bg, surface: t.surface, raised: t.raised, line: t.line, text: t.text, dim: t.dim, faint: t.faint,
    accent: accent || t.accent, ok: t.ok, warn: t.warn, err: t.err,
  };
  if (themeName === 'secondimpact') v.line = '#ff6a00';
  for (const [k, c] of Object.entries(v)) if (c) root.style.setProperty('--' + k, c);
  const r = t.radius ?? 14;
  root.style.setProperty('--radius', Math.min(r, 20) + 'px');
  root.style.setProperty('--ctl', (t.layout === 'object' ? 999 : Math.min(r, 12)) + 'px');
  root.style.setProperty('--ink', hexLum(v.accent) > 0.6 ? '#111' : '#fff');
  const light = hexLum(t.bg) > 0.55;
  root.style.setProperty('--side', light ? `color-mix(in srgb, ${t.bg}, ${t.text} 4%)` : `color-mix(in srgb, ${t.bg}, black 18%)`);
  root.dataset.theme = themeName;
  root.dataset.font = t.font || '';
  root.dataset.layout = t.layout || '';
  root.dataset.light = light ? '1' : '';
  let tick = document.getElementById('ticker');
  if (themeName === 'secondimpact') {
    if (!tick) {
      const words = 'HUB NOMINAL · 全系統正常 · CAR THING LINKED · 端末接続確立 · SYNC HOLDING · 同期率安定 · ALL CHANNELS OPEN · 回線接続 · WAITING FOR ORDERS · 決議待機 · ';
      tick = h('div', { id: 'ticker' }, h('span', {}, words.repeat(6)));
      document.body.append(tick);
    }
  } else if (tick) tick.remove();
}
(async () => {
  const st = await invoke('settings').catch(() => null);
  if (st) { followMac = !!st.follow_mac; applyTheme(st.theme || 'object', st.accent); }
})();

// ------------------------------------------------------------------ overview
const ago = (s) => (s < 60 ? 'just now' : s < 3600 ? `${Math.round(s / 60)} min ago` : s < 86400 ? `${Math.round(s / 3600)} h ago` : `${Math.round(s / 86400)} d ago`);
pages.overview = async () => {
  const { wrap, img } = deviceFrame(0.55);
  const [st, scr] = await Promise.all([invoke('settings').catch(() => ({})), invoke('screens').catch(() => [])]);
  const titleOf = (id) => (scr.find((s) => s.id === id) || {}).title || (id.split('/')[0][0] || '').toUpperCase() + id.split('/')[0].slice(1);
  const now = new Date();
  const eyebrow = now.toLocaleDateString('en-GB', { weekday: 'long' }) + ' · ' + now.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
  const conn = h('span', { class: 'chip' }, h('span', { class: 'dot' }), 'Car Thing');
  const head = h('div', { class: 'ov-head' },
    h('div', {}, h('div', { class: 'ov-eyebrow' }, themeName === 'secondimpact' ? eyebrow + '  //  端末状況報告' : eyebrow), h('h1', {}, 'Your Car Thing')),
    h('div', { class: 'ov-actions' }, conn,
      h('button', { class: 'chip', onclick: () => go('appearance') }, 'Theme · ' + (themeName === 'secondimpact' ? 'Second Impact' : themeName[0].toUpperCase() + themeName.slice(1))),
      h('button', { class: 'primary', onclick: () => go('screens') }, 'Arrange screens')));
  const pager = h('div', { class: 'pager' });
  const order = (st.order || []).filter((id) => !(scr.find((s) => s.id === id) || {}).hidden);
  const hidden = scr.filter((s) => s.hidden).length;
  const drawPager = () => {
    pager.replaceChildren(...order.map((id) => h('button', { class: last && last.visible === id ? 'on' : '', onclick: () => attempt(() => invoke('show_screen', { id })).then(() => setTimeout(refresh, 400)) }, titleOf(id))),
      hidden ? h('span', { class: 'muted small' }, `+${hidden} hidden`) : null);
  };

  // what the Car Thing does on its own
  const ds = await invoke('device_settings').catch(() => null);
  const devCard = h('div', { class: 'card ov-card' }, h('h2', {}, 'On the device'));
  if (ds) {
    const save = (patch) => attempt(() => invoke('set_device_settings', { settings: Object.assign(ds, patch) }));
    const val = h('b', {}, (ds.brightness ?? 85) + '%');
    const br = h('input', { type: 'range', min: 5, max: 100, value: ds.brightness ?? 85 });
    br.addEventListener('input', () => (val.textContent = br.value + '%'));
    br.addEventListener('change', () => save({ brightness: +br.value }));
    const dim = h('select', {}, [1, 2, 5, 10, 30, 0].map((m) => h('option', { value: m }, m ? m + ' min' : 'Never')));
    dim.value = ds.dim_after_min ?? 5;
    dim.addEventListener('change', () => save({ dim_after_min: +dim.value }));
    const row = (label, sub, ctl) => h('div', { class: 'ctlrow' }, h('div', {}, h('div', { class: 'lbl' }, label), h('div', { class: 'sub' }, sub)), ctl);
    devCard.append(
      h('div', { class: 'spread' }, h('span', { class: 'lbl' }, 'Brightness'), val), br,
      row('Follow the room', 'Light sensor sets brightness', sw(ds.auto_brightness, (on) => save({ auto_brightness: on }))),
      row('Do Not Disturb', 'Alerts wait until you look', sw(ds.dnd, (on) => save({ dnd: on }))),
      row('Dim after', ds.off_after_min ? `Then off after ${ds.off_after_min} min` : 'Stays on', dim));
  } else devCard.append(h('p', {}, 'Connect the Car Thing to change its brightness and quiet hours from here.'));

  const waitCard = h('div', { class: 'card ov-card' });
  const agentCard = h('div', { class: 'card ov-card' });
  const modCard = h('div', { class: 'card ov-card' });
  main.append(head,
    h('div', { class: 'ov-row' }, h('div', {}, wrap, pager), devCard),
    h('div', { class: 'ov-cards' }, waitCard, agentCard, modCard));

  const drawWaiting = async () => {
    const reqs = await invoke('waiting').catch(() => []);
    const head = h('h2', {}, 'Waiting for you', h('span', { class: 'meta' }, reqs.length ? String(reqs.length) : ''));
    if (!reqs.length) {
      waitCard.replaceChildren(head, h('p', {}, 'Nothing waiting. When an agent asks for approval it shows up here and on the Car Thing, and you can answer from either.'));
      return;
    }
    const r = reqs[0];
    const opts = r.options && r.options.length ? r.options : ['Approve', 'Deny'];
    waitCard.replaceChildren(head,
      h('div', { class: 'req' },
        h('div', { class: 'who' }, r.source || 'An agent'),
        h('div', { class: 'what' }, r.title),
        r.detail ? h('code', {}, r.detail.length > 140 ? r.detail.slice(0, 140) + '…' : r.detail) : null,
        h('div', { class: 'row' }, ...opts.map((o, i) => h('button', { class: i === 0 ? 'primary' : '', onclick: async () => { await attempt(() => invoke('answer', { id: r.id, index: i, choice: o }), o + ': sent'); drawWaiting(); } }, o)))),
      reqs[1] ? h('p', { class: 'small' }, 'Next: ' + (reqs[1].source ? reqs[1].source + ' · ' : '') + reqs[1].title) : null);
  };
  const drawAgents = async () => {
    const a = await invoke('agents_now').catch(() => null);
    const rows = [];
    for (const r of (a && a.recent) || []) {
      rows.push(h('div', { class: 'ov-agent' }, h('div', { class: 'ico' }, r.name.slice(0, 1).toUpperCase()),
        h('div', {}, h('b', {}, r.name), h('div', { class: 'small muted' }, r.who === 'bot' ? 'replied' : 'you asked')),
        h('span', { class: 'state' }, ago(r.ago_s))));
    }
    if (a && a.herdr_total) {
      rows.push(h('div', { class: 'ov-agent' }, h('div', { class: 'ico' }, '>'),
        h('div', {}, h('b', {}, 'Herdr'), h('div', { class: 'small muted' }, `${a.herdr_total} sessions`)),
        h('span', { class: 'state' }, h('span', { class: 'dot ' + (a.herdr_working ? 'warn' : 'ok') }), a.herdr_working ? `${a.herdr_working} working` : 'all idle')));
    }
    // Claude reaches the Car Thing through three connections; show whether each is made
    const cl = await invoke('claude_state').catch(() => null);
    const link = (label, on, tip) => h('span', { class: 'mod' + (on ? '' : ' off'), title: tip }, h('span', { class: 'dot ' + (on ? 'ok' : '') }), label);
    const claude = cl && h('div', { class: 'ov-claude', title: 'Connect or disconnect on the Agents page', onclick: () => go('agents') },
      h('div', { class: 'small muted' }, 'Claude on the Car Thing'),
      h('div', { class: 'mods' },
        cl.code_cli && link('Code: permission prompts', cl.hooks, 'Claude Code’s Approve / Deny prompts pop up on the Car Thing'),
        cl.code_cli && link('Code: questions', cl.code, 'Claude Code can ask you things on the Car Thing (MCP)'),
        cl.desktop_installed && link('Desktop app: questions', cl.desktop, 'The Claude desktop app can ask you things on the Car Thing (MCP)')));
    agentCard.replaceChildren(h('h2', {}, 'Agents', h('button', { class: 'pillbtn', onclick: () => go('agents') }, 'All agents')),
      ...(rows.length ? rows : [h('p', {}, 'Talk to an agent on the Bots screen and it shows up here.')]), claude);
  };
  // the same list as the Modules page: the system monitor and every module that isn't an agent
  const drawModules = async () => {
    const [mods, s2] = await Promise.all([invoke('modules').catch(() => []), invoke('settings').catch(() => ({}))]);
    const sysmon = s2.sysmon !== false;
    const list = [{ title: 'System monitor', enabled: sysmon, running: sysmon, description: 'CPU, cores, memory, network, disk and top processes for this Mac.' }]
      .concat(mods.filter((m) => m.kind === 'module' && m.group !== 'agents'));
    const on = list.filter((m) => m.enabled && m.running).length;
    modCard.replaceChildren(h('h2', {}, 'Modules', h('button', { class: 'pillbtn', onclick: () => go('modules') }, `${on} of ${list.length} running`)),
      h('div', { class: 'mods' }, ...list.map((m) => h('span', { class: 'mod' + (m.enabled && m.running ? '' : ' off'), title: m.description || '' }, h('span', { class: 'dot ' + (m.enabled && m.running ? 'ok' : '') }), m.title || m.name))));
  };
  const refresh = async () => {
    try { img.src = await invoke('live', { outline: outline() }); } catch (e) { img.removeAttribute('src'); }
  };
  const status = () => {
    const o = last;
    conn.querySelector('.dot').className = 'dot ' + (o && o.device ? 'ok' : o && o.connected ? 'warn' : 'err');
    conn.lastChild.textContent = o && o.device ? 'Connected · USB' : o && o.connected ? 'Car Thing not connected' : 'Hub not running';
    drawPager();
  };
  await pollStatus();
  status();
  refresh();
  drawWaiting(); drawAgents(); drawModules();
  every(1500, refresh);
  every(3000, () => { status(); drawWaiting(); });
  every(15000, () => { drawAgents(); drawModules(); });
};

// ------------------------------------------------------------------ screens (builder)
const B = { id: null, pv: null, sel: null, scale: 0.75, list: [] };
pages.screens = async () => {
  const listEl = h('div', { class: 'slist' });
  const right = h('div', {});
  main.append(
    h('h1', {}, 'Screens'),
    h('p', { class: 'lede' }, 'Everything the Car Thing can show. The switch on a screen shows or hides it on the Car Thing; its module keeps running (to stop a module altogether, turn it off on the Modules page). Pick a screen to arrange it: drag a tile to move or swap it, drag its corner to resize, hide tiles and add them back from the list under the preview. + New screen makes one of your own from any screens’ tiles. Changes reach the Car Thing within two seconds.'),
    h('div', { class: 'builder' }, listEl, right)
  );
  try {
    B.list = await invoke('screens');
  } catch (e) {
    right.append(h('div', { class: 'card' }, h('h2', {}, 'No hub'), h('p', {}, String(e))));
    return;
  }
  const pick = (id) => { B.id = id; B.sel = null; drawList(); load(); };
  B.pick = async (id) => { B.list = await invoke('screens'); pick(id); };
  const drawList = () => {
    listEl.innerHTML = '';
    const make = h('div', { class: 'newscreen' });
    const closed = () => make.replaceChildren(h('button', { class: 'primary', onclick: open }, '+ New screen'));
    const open = () => {
      const name = h('input', { type: 'text', placeholder: 'Name, e.g. Desk' });
      const go = async () => {
        const id = await attempt(() => invoke('new_mix', { title: name.value }), null);
        if (id) B.pick(id);
      };
      name.addEventListener('keydown', (e) => { if (e.key === 'Enter') go(); if (e.key === 'Escape') closed(); });
      make.replaceChildren(name, h('div', { class: 'row' }, h('button', { class: 'primary', onclick: go }, 'Create'), h('button', { onclick: closed }, 'Cancel')));
      name.focus();
    };
    closed();
    listEl.append(make);
    for (const s of B.list) {
      const toggle = sw(!s.hidden, async (on) => {
        await attempt(() => invoke('set_screen_shown', { id: s.id, shown: on }), on ? `${s.title} shows on the Car Thing` : `${s.title} hidden; its module keeps running`);
        s.hidden = !on;
        drawList();
      });
      toggle.classList.add('mini');
      toggle.title = s.hidden ? 'Hidden: show it on the Car Thing' : 'On the Car Thing: hide it';
      toggle.addEventListener('click', (e) => e.stopPropagation());
      const what = s.owner === 'mix' ? 'your screen' : s.module_hidden && !s.hidden ? `${s.id} · shown by you` : s.id;
      listEl.append(h('a', { class: (s.id === B.id ? 'on' : '') + (s.hidden ? ' off' : ''), onclick: () => pick(s.id) },
        h('span', { class: 'txt' }, h('span', { class: 't' }, s.title),
          h('span', { class: 'o' }, what, s.hidden ? (s.module_hidden ? ' · hidden (feeds another screen)' : ' · hidden') : '', s.customised ? ' · customised' : '')),
        toggle));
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
  // as big as the page allows (it's 1100 device pixels wide with the knob), 0.75 at most
  B.scale = Math.min(0.75, Math.max(0.45, ((main.clientWidth || 1100) - 64 - 44) / 1100));
  const pv = B.pv, s = B.scale;
  root.innerHTML = '';
  const title = h('input', { type: 'text', value: pv.title, style: { width: '220px' } });
  title.addEventListener('change', () => edit({ op: 'title', title: title.value }));
  const step = (label, val, min, max, fn) =>
    h('span', { class: 'stepper' }, h('span', { class: 'muted' }, label + ' '), h('b', {}, val),
      h('button', { onclick: () => val > min && fn(val - 1) }, '−'), h('button', { onclick: () => val < max && fn(val + 1) }, '+'));
  root.append(h('div', { class: 'toolbar' },
    title,
    !pv.fixed && step('Columns', pv.cols, 1, 8, (v) => edit({ op: 'grid', cols: v, rows: pv.rows })),
    !pv.fixed && step('Rows', pv.rows, 1, 6, (v) => edit({ op: 'grid', cols: pv.cols, rows: v })),
    h('label', { class: 'row muted' }, sw(outline(), (on) => { localStorage.setItem('perch.outline', on ? '1' : '0'); B.reload(); }), 'Knob zone'),
    pv.customised && h('button', { onclick: () => edit({ op: 'reset' }) }, pv.mix ? 'Reset layout' : 'Reset to default'),
    pv.mix && h('button', { class: 'danger', onclick: async () => {
      if (!confirm(`Delete “${pv.title}”? The tiles stay on their own screens.`)) return;
      await attempt(() => invoke('edit_layout', { id: B.id, edit: { op: 'delete' }, outline: false }).catch((e) => { if (!String(e).includes('no screen')) throw e; }), 'Deleted');
      B.id = null;
      go('screens');
    } }, 'Delete screen')));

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
      !pv.fixed && h('span', { class: 'eye', onclick: (e) => { e.stopPropagation(); edit({ op: 'hide', id: w.id }); } }, pv.mix ? 'Remove' : 'Hide'),
      !pv.fixed && h('span', { class: 'grip' }));
    box.addEventListener('pointerdown', (ev) => {
      if (ev.target.classList.contains('eye')) return;
      ev.preventDefault();
      B.sel = w.id;
      ov.querySelectorAll('.box').forEach((b) => b.classList.toggle('sel', b === box));
      drawInspector(root, w);
      if (pv.fixed) return;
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
          const pushed = pv.widgets.filter((o) => o.id !== w.id && o.col < w.col + nw && w.col < o.col + o.w && o.row < w.row + nh && w.row < o.row + o.h);
          ghost.textContent = `${nw} × ${nh}` + (pushed.length ? ` · moves ${pushed.map((o) => o.label).join(', ')}` : '');
        } else {
          const c = Math.max(0, Math.min(pv.cols - w.w, cell.c - grab.c));
          const r = Math.max(0, Math.min(pv.rows - w.h, cell.r - grab.r));
          target = { c, r };
          const a = pv.cells[r * pv.cols + c], b = pv.cells[(r + w.h - 1) * pv.cols + (c + w.w - 1)];
          Object.assign(ghost.style, px([a[0], a[1], b[0] + b[2] - a[0], b[1] + b[3] - a[1]]));
          const over = pv.widgets.filter((o) => o.id !== w.id && o.col < c + w.w && c < o.col + o.w && o.row < r + w.h && r < o.row + o.h);
          ghost.textContent = over.length === 0 ? 'Move here' : over.length === 1 ? `Swap with ${over[0].label}` : `Swap with ${over.length} tiles`;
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
  if (pv.mix && !pv.widgets.length) root.append(h('p', { class: 'notice' }, 'Empty for now: add tiles from the list below. It shows up on the Car Thing once it has one.'));

  if (pv.fixed) root.append(h('p', { class: 'notice' }, pv.fixed));
  // every tile this screen offers: on it, not fitting, or hidden (add it back)
  const tile = (w, state, action) => h('div', { class: 'tile-row' }, h('span', { class: 'tile-dot ' + state }),
    h('b', {}, w.label), h('span', { class: 'small muted' }, { on: 'on screen', unfit: 'doesn’t fit: add a row or column, or shrink something', hidden: 'hidden' }[state]), action);
  const left = h('div', { class: 'builder-left' });
  if (!pv.fixed) left.append(h('div', { class: 'card tray' },
    h('div', { class: 'spread' }, h('h3', {}, 'Tiles'), !pv.mix && h('span', { class: 'small muted' }, 'Tiles from several screens together? + New screen, top left.')),
    pv.widgets.map((w) => tile(w, 'on', h('button', { onclick: () => edit({ op: 'hide', id: w.id }) }, pv.mix ? 'Remove' : 'Hide'))),
    pv.unplaced.map((w) => tile(w, 'unfit', h('button', { onclick: () => edit({ op: 'grid', cols: pv.cols, rows: Math.min(6, pv.rows + 1) }) }, 'Add a row'))),
    pv.hidden.map((w) => tile(w, 'hidden', h('button', { class: 'primary', onclick: () => edit({ op: 'show', id: w.id }) }, 'Add')))));
  if (pv.mix) {
    // every other screen's tiles, to borrow
    const pickCard = h('div', { class: 'card tray' }, h('h3', {}, 'Add from other screens'), h('p', { class: 'small muted' }, 'A tile keeps working here: it updates with its module, and a tap reaches it.'));
    left.append(pickCard);
    invoke('tile_sources').then((srcs) => {
      const have = new Set([...pv.widgets, ...pv.unplaced].map((w) => w.id));
      if (!srcs.length) pickCard.append(h('p', { class: 'muted' }, 'No module screens yet.'));
      for (const s of srcs) {
        pickCard.append(h('div', { class: 'srcscreen' }, h('b', {}, s.title),
          h('div', { class: 'chips' }, s.widgets.map((w) => {
            const on = have.has(`${s.id}#${w.id}`);
            return h('button', { class: 'chip' + (on ? ' on' : ''), disabled: on, title: on ? 'Already on this screen' : `${w.kind}`,
              onclick: () => edit({ op: 'add_tile', from: s.id, widget: w.id }) }, (on ? '✓ ' : '+ ') + w.label);
          }))));
      }
    }).catch((e) => pickCard.append(h('p', { class: 'muted' }, String(e))));
  }
  left.append(h('div', { class: 'inspector', id: 'inspector' }, h('div', { class: 'card muted' }, 'Select a tile to rename it or change its style.')));
  const bottom = h('div', { class: 'builder-bottom' }, left, orderCard());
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
      h('button', { onclick: () => edit({ op: 'hide', id: w.id }) }, B.pv && B.pv.mix ? 'Remove' : 'Hide'))];
  if (w.kind === 'nowplaying') {
    const st = h('select', {}, h('option', { value: '' }, 'Modern'), h('option', { value: 'retro' }, 'Retro'));
    st.value = w.style === 'retro' ? 'retro' : '';
    st.addEventListener('change', () => edit({ op: 'style', id: w.id, style: st.value }));
    parts.push(h('div', { class: 'row', style: { marginTop: '10px' } }, h('span', { class: 'muted' }, 'Player style'), st));
  }
  el.append(h('div', { class: 'card' }, parts));
}

function orderCard() {
  const card = h('div', { class: 'card' }, h('h3', {}, 'Order'),
    h('p', { class: 'small muted' }, 'The knob pages through your screens in this order. What the top buttons open is on the Buttons page.'));
  (async () => {
    const st = await invoke('settings');
    let screens = B.list.filter((s) => !s.hidden).map((s) => s.id);
    let order = (st.order.length ? st.order : screens).filter((id) => screens.includes(id));
    screens.forEach((id) => !order.includes(id) && order.push(id));
    // the presets ride along unchanged (set_order saves both)
    const presets = [0, 1, 2, 3, 4].map((i) => st.presets[i] || '');
    const save = () => attempt(() => invoke('set_order', { order, presets }), 'Saved');
    const draw = () => {
      card.querySelectorAll('.ord').forEach((n) => n.remove());
      const titleOf = (id) => (B.list.find((s) => s.id === id) || {}).title || id;
      order.forEach((id, i) => card.append(h('div', { class: 'row ord small', style: { margin: '3px 0' } },
        h('span', { style: { flex: 1 }, title: id }, h('b', {}, titleOf(id)), h('span', { class: 'muted' }, '  ' + id)),
        h('button', { onclick: () => { if (i) { [order[i - 1], order[i]] = [order[i], order[i - 1]]; draw(); save(); } } }, '↑'),
        h('button', { onclick: () => { if (i < order.length - 1) { [order[i + 1], order[i]] = [order[i], order[i + 1]]; draw(); save(); } } }, '↓'))));
    };
    draw();
  })();
  return card;
}

// ------------------------------------------------------------------ buttons & quick menu
// The Car Thing drawn as in the quick-menu mockup: click a control to choose what it does.
const ICONS = {
  brightness: 'M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8z M12 2v2 M12 20v2 M4.9 4.9l1.4 1.4 M17.7 17.7l1.4 1.4 M2 12h2 M20 12h2 M4.9 19.1l1.4-1.4 M17.7 6.3l1.4-1.4',
  warm: 'M3 17h18 M7 17a5 5 0 0 1 10 0 M5.2 13.8l-1.8-0.9 M8.2 11.1l-0.9-1.8 M12 10V8 M15.8 11.1l0.9-1.8 M18.8 13.8l1.8-0.9 M8 20.5h8',
  notifications: 'M6 16v-5a6 6 0 0 1 12 0v5l2 2H4z M10 20a2 2 0 0 0 4 0',
  quiet: 'M12 7v5l3 2 M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z',
  inbox: 'M3 13l3-8h12l3 8v6H3z M3 13h5l1 3h6l1-3h5',
  dictate: 'M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0z M5 11a7 7 0 0 0 14 0 M12 18v3',
  note: 'M5 19l1-4L16 5l3 3L9 18z M14 7l3 3 M12 21h8',
  standby: 'M3 5h18v14H3z M5 17l5-6 3 3 2-2 4 5 M16 9h.01',
  nowplaying: 'M9 18V5l11-2v13 M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0z M20 16a3 3 0 1 1-6 0a3 3 0 1 1 6 0z',
  screenoff: 'M12 3v8 M6.3 6.3a8 8 0 1 0 11.4 0',
  settings: 'M4 7h10 M18 7h2 M4 17h4 M12 17h8 M16 5v4 M10 15v4',
};
const MENU_ITEMS = [
  ['brightness', 'Brightness', 'A dial: turn to change it, press to keep, Back to undo'],
  ['warm', 'Warm filter', 'Less blue and softer contrast, on or off'],
  ['notifications', 'Notifications', 'A second ring: All, Important only, Quiet 1 h, Do not disturb'],
  ['quiet', 'Quiet 1 h', 'Do not disturb for an hour, then back to normal'],
  ['inbox', 'Inbox', 'Opens the Notification Center'],
  ['dictate', 'Dictate', 'Mic on until you press Back'],
  ['note', 'Quick note', 'Say it; saved to your notes'],
  ['standby', 'Standby', 'Clocks, weather, photos'],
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

// What a button can do, for the press and hold pickers. Agents come from the Bots screen.
const BTN_ACTIONS = [
  ['menu', 'Quick menu', 'Quick menu'],
  ['note', 'Quick note (until you press again)', 'Quick note while you hold it'],
  ['talk', 'Dictate to this screen (until Back)', 'Talk to the screen you’re on'],
  ['back', 'Back', 'Back'],
  ['prev', 'Previous screen', 'Previous screen'],
  ['next', 'Next screen', 'Next screen'],
  ['nowplaying', 'Now Playing', 'Now Playing'],
  ['playpause', 'Play / pause', 'Play / pause'],
  ['nexttrack', 'Next track', 'Next track'],
  ['prevtrack', 'Previous track', 'Previous track'],
  ['warm', 'Warm filter on/off', 'Warm filter on/off'],
  ['quiet', 'Quiet for an hour', 'Quiet for an hour'],
  ['dnd', 'Do not disturb on/off', 'Do not disturb on/off'],
  ['inbox', 'Notification Center', 'Notification Center'],
  ['standby', 'Standby', 'Standby'],
  ['screenoff', 'Screen off', 'Screen off'],
  ['settings', 'Settings', 'Settings'],
];
// A short name for what a button does, for the tags on the drawing.
function btnShort(a, screens) {
  if (!a) return '';
  if (a.startsWith('talk:')) return 'talk to ' + a.slice(5);
  const known = { menu: 'quick menu', note: 'quick note', talk: 'talk', back: 'Back', prev: '◀ screen', next: 'screen ▶', nowplaying: 'Now Playing',
    playpause: 'play/pause', nexttrack: 'next track', prevtrack: 'prev track', warm: 'warm', quiet: 'quiet 1 h', dnd: 'DND', inbox: 'inbox', standby: 'standby',
    screenoff: 'screen off', settings: 'settings' };
  if (known[a]) return known[a];
  const sc = screens.find((x) => x.id === a);
  return sc ? sc.title : a;
}
// A picker for one press or hold. `hold`: the labels say what holding does.
function btnPicker(value, { hold, screens, bots, first }, onchange) {
  const sel = h('select', {});
  const opt = (v, label) => h('option', { value: v }, label);
  if (first) sel.append(opt(first[0], first[1]));
  sel.append(opt('', 'Nothing'));
  const perch = h('optgroup', { label: 'Perch' });
  BTN_ACTIONS.filter(([id]) => !first || id !== first[0]).forEach(([id, press, held]) => perch.append(opt(id, hold ? held : press)));
  sel.append(perch);
  const ag = h('optgroup', { label: hold ? 'Hold to talk to an agent' : 'Talk to an agent' });
  const names = bots.slice();
  if (value && value.startsWith('talk:') && !names.includes(value.slice(5))) names.push(value.slice(5));
  names.forEach((n) => ag.append(opt('talk:' + n, (hold ? 'Talk to ' : 'Talk to ') + n + (bots.includes(n) ? '' : '  (not on the Bots screen now)'))));
  if (!names.length) ag.append(h('option', { value: '', disabled: true }, 'No agents on the Bots screen yet'));
  sel.append(ag);
  const sg = h('optgroup', { label: 'Open a screen' });
  screens.forEach((x) => sg.append(opt(x.id, x.title)));
  if (value && !value.startsWith('talk:') && !BTN_ACTIONS.some(([id]) => id === value) && !screens.some((x) => x.id === value) && (!first || value !== first[0])) sg.append(opt(value, value));
  sel.append(sg);
  sel.value = value || '';
  sel.addEventListener('change', () => onchange(sel.value, sel.selectedOptions[0] ? sel.selectedOptions[0].textContent : sel.value));
  return sel;
}

pages.buttons = async () => {
  main.append(h('h1', {}, 'Buttons & quick menu'), h('p', { class: 'lede' },
    'Click a control on the Car Thing to choose what it does. Every top button and Back can do one thing when pressed and another when held: open a screen, the quick menu, a quick note, play or pause, or talk to one of your agents from any screen.'));
  const box = h('div', { class: 'btnpage' });
  main.append(box);
  let sel = null;
  let d = null, st = null, vs = null, screens = [], bots = [];
  const load = async () => {
    [d, st, vs, bots] = await Promise.all([deviceSettings(), invoke('settings').catch(() => null), invoke('voice_setup').catch(() => null), invoke('bot_names').catch(() => [])]);
    try { screens = (await invoke('screens')).filter((x) => !x.hidden); } catch (e) { screens = []; }
    if (sel == null) sel = 'p1';
  };
  const menuIds = () => ((d && d.menu && d.menu.length) ? d.menu : MENU_ITEMS.map((m) => m[0]));
  const holds = () => {
    if (d && Array.isArray(d.holds) && d.holds.length) return [0, 1, 2, 3, 4].map((i) => d.holds[i] || '');
    const m = d && d.menu_button != null ? d.menu_button : 5;
    return [1, 2, 3, 4, 5].map((n) => (n === m ? 'menu' : ''));
  };
  const presses = () => (st ? [0, 1, 2, 3, 4].map((i) => st.presets[i] || '') : ['', '', '', '', '']);
  const backPress = () => (d && d.back_press != null ? d.back_press : 'back');
  const backHold = () => (d && d.back_hold != null ? d.back_hold : 'talk');
  const setDev = async (patch, msg) => {
    if (!d) return toast('Connect the Car Thing to change this', true);
    Object.assign(d, patch);
    draw();
    await setDevice(patch, msg);
  };

  const draw = () => {
    box.innerHTML = '';
    const hs = holds();
    const menuAt = hs.indexOf('menu') + 1;
    const ids = menuIds();

    // 1 · 2 · 3, as on the device
    const step = (n, text) => h('div', { class: 'qstep' }, h('span', { class: 'n' }, n), h('span', {}, text));
    box.append(h('div', { class: 'qsteps' },
      step(1, menuAt === 5 ? 'Hold button 5 (above the knob) for half a second' : menuAt ? `Hold button ${menuAt} for half a second` : (backHold() === 'menu' ? 'Hold Back for half a second' : 'No button opens it: pick one below')),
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
      const held = hs[n - 1];
      thing.append(ctl('p' + n, 'hbtn' + (held ? ' hold' : ''), at(x, 124, w, 22), String(n),
        n === 5 ? 'Button 5 (top right, above the knob)' : `Button ${n}`));
      if (held) thing.append(h('span', { class: 'holdtag', style: at(x + w / 2 - 70, 100, 140, 18), title: 'Held: ' + btnShort(held, screens) }, 'hold: ' + btnShort(held, screens)));
    });
    thing.append(ctl('knob', 'hknob', at(543, 150, 228, 228), h('span', {}, 'TURN', h('small', {}, 'press')), 'The knob'));
    thing.append(ctl('back', 'hback', at(680, 418, 40, 40), '', 'Back'));
    thing.append(h('span', { class: 'backtag', style: at(730, 428, 120, 20) }, 'Back'));

    // what the picked control does
    const panel = h('div', { class: 'card ctlpanel' });
    const add = (...k) => panel.append(...k.filter((x) => x != null && x !== false));
    const line = (label, note, control) => h('div', { class: 'spread', style: { margin: '12px 0' } },
      h('div', {}, h('b', {}, label), note ? h('div', { class: 'small muted' }, note) : null), control);
    const ctx = { screens, bots };
    const voiceOff = vs && vs.settings && !vs.settings.enabled;
    const needsVoice = (a) => a === 'note' || a === 'talk' || (a || '').startsWith('talk:');
    const warnVoice = (a) => (voiceOff && needsVoice(a) ? h('p', { class: 'small', style: { color: 'var(--warn)' } }, 'Voice is off, so this hears nothing yet: switch it on on the Voice page.') : null);
    if (sel && sel[0] === 'p') {
      const n = Number(sel.slice(1));
      const ps = presses();
      const savePress = (v, label) => {
        ps[n - 1] = v;
        const order = st && st.order.length ? st.order : screens.map((x) => x.id);
        attempt(() => invoke('set_order', { order, presets: ps }), `Button ${n}: ${v ? label.trim() : 'nothing'} when pressed`).then(load).then(draw);
      };
      const saveHold = (v, label) => {
        const next = hs.slice();
        next[n - 1] = v;
        setDev({ holds: next }, `Button ${n}: ${v ? label.trim() : 'nothing'} when held`);
      };
      add(h('h2', {}, n === 5 ? 'Button 5' : `Button ${n}`),
        n === 5 ? h('p', { class: 'small muted' }, 'The top-right button, above the knob.') : null,
        line('Press', hs[n - 1] ? 'With a hold set, a press acts as you let go.' : 'Acts at once.', btnPicker(ps[n - 1], Object.assign({ hold: false }, ctx), savePress)),
        line('Hold', 'Half a second. Talking and notes record while you hold and send when you let go.', btnPicker(hs[n - 1], Object.assign({ hold: true }, ctx), saveHold)),
        warnVoice(hs[n - 1]) || warnVoice(ps[n - 1]),
        !menuAt && backHold() !== 'menu' ? h('p', { class: 'small', style: { color: 'var(--warn)' } }, 'No button opens the quick menu now. Set a hold to Quick menu to bring it back.') : null,
        h('p', { class: 'small muted' }, 'When a question pops up, a press of buttons 1–4 still picks an answer.'));
    } else if (sel === 'knob') {
      panel.append(h('h2', {}, 'The knob'),
        h('p', {}, 'Turn: the next or previous screen (or what the screen uses it for, like volume or a list). Press: the screen’s action. In the quick menu: turn to move round the wheel, press to choose.'),
        line('Reverse direction', 'Turn the other way, everywhere.', sw(d && d.knob_reverse, (on) => setDev({ knob_reverse: on }, on ? 'Knob reversed' : 'Knob normal'))));
    } else if (sel === 'back') {
      const enabled = vs && vs.settings ? vs.settings.enabled : false;
      add(h('h2', {}, 'Back button'),
        line('Press', 'In the quick menu, a question, standby or a game, Back is always Back.',
          btnPicker(backPress(), Object.assign({ hold: false, first: ['back', 'Back (the usual)'] }, ctx), (v, label) => setDev({ back_press: v }, `Back: ${v ? label.trim() : 'nothing'} when pressed`))),
        line('Hold', 'Half a second. When it talks, a double-press keeps the mic on until the next press.',
          btnPicker(backHold(), Object.assign({ hold: true, first: ['talk', 'Talk to the screen you’re on (the usual)'] }, ctx), (v, label) => setDev({ back_hold: v }, `Back: ${v ? label.trim() : 'nothing'} when held`))),
        warnVoice(backHold()),
        line('Voice', 'Turns what you say into text on this Mac, for talking, dictation and notes. Set up on the Voice page.',
          sw(enabled, (on) => attempt(() => invoke('set_voice', { on }), on ? 'Voice on' : 'Voice off').then(load).then(draw))));
    }
    if (!d) panel.append(h('p', { class: 'small' }, 'The Car Thing isn’t connected: presses still save, holds and Back need the device.'));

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
  main.append(h('h1', {}, 'Modules'), h('p', { class: 'lede' }, 'Modules are the programs behind Perch: they gather data, answer taps and send notifications, and most put a screen or two on the Car Thing. Switching one off stops it and takes its screens away. To keep one running but not see its screen, hide the screen on the Screens page instead. Agents, bots and Claude are on the Agents page.'));
  let grid = h('div', { class: 'grid2' });
  main.append(grid);
  let shown = '';
  const draw = async () => {
    const [mods, st, screens] = await Promise.all([invoke('modules'), invoke('settings'), invoke('screens').catch(() => [])]);
    const list = mods.filter((m) => m.group !== 'agents');
    // redraw only when something changed, and swap the whole grid at once (no half-drawn page)
    const key = JSON.stringify([list, st.sysmon, screens.map((s) => [s.id, s.title, s.hidden])]);
    if (key === shown) return;
    shown = key;
    const next = h('div', { class: 'grid2' });
    const chips = (owner) => {
      const ss = screens.filter((s) => s.owner === owner);
      return ss.length ? h('div', { class: 'row', style: { marginTop: '10px' } }, h('span', { class: 'small muted' }, ss.length > 1 ? 'Screens' : 'Screen'),
        ss.map((s) => h('button', { class: 'link', title: s.hidden ? 'Hidden on the Car Thing: show it or edit it on the Screens page' : 'Show, hide or arrange it on the Screens page', onclick: () => { B.id = s.id; go('screens'); } }, s.title + (s.hidden ? ' (hidden)' : '')))) : null;
    };
    const logOf = (name) => {
      const pre = h('pre', { class: 'log', style: { display: 'none' } });
      const b = h('button', { onclick: async () => {
        const open = pre.style.display === 'none';
        if (open) pre.textContent = (await invoke('module_log', { name }).catch(() => '')) || 'Nothing about it in the hub’s log lately.';
        pre.style.display = open ? '' : 'none';
        b.textContent = open ? 'Hide log' : 'Log';
      } }, 'Log');
      return [b, pre];
    };
    const toggle = (name, title) => (on) => attempt(() => invoke('set_module', { name, on }), on ? `Starting ${title}…` : `Stopping ${title}…`).then(() => setTimeout(draw, 2500));
    // a module's options (its environment), e.g. a city, an API key, a list of repos
    const optionsOf = (name, options) => {
      const keys = Object.keys(options || {});
      if (!keys.length) return null;
      const human = (k) => { const s = k.replace(/^PERCH_/, '').replace(/_/g, ' ').toLowerCase(); return s.charAt(0).toUpperCase() + s.slice(1); };
      const inputs = keys.map((k) => {
        const secret = /KEY|TOKEN|SECRET|PASSWORD/.test(k);
        return [k, h('input', { type: secret ? 'password' : 'text', value: options[k] || '', placeholder: secret ? 'paste it here' : '', style: { width: '100%' } })];
      });
      return h('div', { class: 'setup' }, h('b', {}, 'Options'),
        inputs.map(([k, el]) => h('label', { style: { display: 'block', marginTop: '8px' } }, h('div', { class: 'small muted' }, human(k)), el)),
        h('div', { class: 'row', style: { marginTop: '10px' } },
          h('button', { class: 'primary', onclick: () => attempt(() => invoke('set_module_options', { name, options: Object.fromEntries(inputs.map(([k, el]) => [k, el.value])) }), 'Saved; the hub restarts').then(() => setTimeout(draw, 3000)) }, 'Save options')));
    };
    const card = (name, title, enabled, running, desc, setup, platform, isModule, options) => {
      const status = !isModule ? pill('built in', 'ok') : !enabled ? pill('off') : running ? pill('running', 'ok') : pill('not running', 'warn');
      const [lb, lp] = logOf(name);
      return h('div', { class: 'card module' },
        h('div', { class: 'spread' }, h('h2', {}, title), sw(enabled, toggle(name, title))),
        h('div', { class: 'row', style: { margin: '2px 0 8px' } }, status, platform && pill(platform)),
        h('p', {}, desc),
        setup && h('div', { class: 'setup' }, h('b', {}, 'Setup'), h('p', {}, setup)),
        enabled && optionsOf(name, options),
        chips(name),
        isModule && enabled && !running && h('p', { class: 'small', style: { color: 'var(--warn)' } }, 'It isn’t running. The log usually says why (a missing tool, a permission).'),
        isModule && h('div', { class: 'row', style: { marginTop: '10px' } }, lb), lp);
    };
    next.append(card('sysmon', 'System monitor', st.sysmon, true, 'CPU, cores, memory, network, disk and top processes for this Mac.', '', '', false));
    for (const m of list) {
      if (m.kind !== 'module') continue;
      next.append(card(m.name, m.title, m.enabled, m.running, m.description, m.setup, m.platform, true, m.options));
    }
    const old = grid;
    grid = next;
    old.replaceWith(grid);
  };
  await draw();
  every(5000, draw);
};

// ------------------------------------------------------------------ pop-ups

// A pop-up over the page: a title, its content, and buttons. Esc or a click outside closes it.
function popup(title, ...content) {
  const d = h('dialog', { class: 'pop' }, h('div', { class: 'spread' }, h('h2', {}, title),
    h('button', { class: 'mini pop-x', title: 'Close', onclick: () => d.close() }, '✕')), ...content);
  d.addEventListener('click', (e) => { if (e.target === d) d.close(); });
  d.addEventListener('close', () => d.remove());
  document.body.append(d);
  d.showModal();
  return d;
}

const field = (label, el, note) => h('label', { class: 'field' }, h('span', { class: 'small muted' }, label), el, note && h('span', { class: 'small muted' }, note));

// Turning on SSH on the other machine, step by step, for a Mac and for Linux.
function sshWalkthrough() {
  const cmd = (text) => h('div', { class: 'cmd' }, h('code', {}, text),
    h('button', { class: 'mini', onclick: (e) => { navigator.clipboard.writeText(text); e.target.textContent = 'Copied'; setTimeout(() => (e.target.textContent = 'Copy'), 1500); } }, 'Copy'));
  const step = (n, title, ...body) => h('li', { class: 'walk-step' }, h('span', { class: 'walk-n' }, String(n)), h('div', {}, h('b', {}, title), ...body));
  const mac = h('ol', { class: 'walk' },
    step(1, 'Open Sharing', h('p', {}, 'On that Mac: System Settings › General › Sharing.')),
    step(2, 'Turn on Remote Login', h('p', {}, 'Then click ⓘ next to it and allow your user (or All users). Leave “Allow full disk access for remote users” off.')),
    step(3, 'Note its address', h('p', {}, 'Remote Login shows it, like “ssh alex@studio.local”: studio.local is the address, alex the user. If both Macs are on Tailscale, its Tailscale name works from anywhere.')),
    step(4, 'Back here', h('p', {}, 'Fill in Address and User below, then “Let this Mac in…” and “Check the connection”.')));
  const linux = h('ol', { class: 'walk', style: { display: 'none' } },
    step(1, 'Install the SSH server', h('p', {}, 'On that machine (Ubuntu, Debian, Raspberry Pi OS):'), cmd('sudo apt install -y openssh-server'),
      h('p', { class: 'small muted' }, 'Fedora: ', h('code', {}, 'sudo dnf install -y openssh-server'))),
    step(2, 'Start it, and at every boot', cmd('sudo systemctl enable --now ssh'), h('p', { class: 'small muted' }, 'Fedora: ', h('code', {}, 'sudo systemctl enable --now sshd'))),
    step(3, 'Note its address and your user', cmd('hostname -I; whoami'), h('p', {}, 'The first address is its IP on your network. Its name with .local, or its Tailscale name, works too.')),
    step(4, 'Back here', h('p', {}, 'Fill in Address and User below, then “Let this Mac in…” and “Check the connection”.')));
  const tabs = [['Mac', mac], ['Linux', linux]];
  const bar = h('div', { class: 'tabs' }, tabs.map(([name, el], i) => {
    const b = h('button', { class: 'tab' + (i === 0 ? ' on' : ''), onclick: () => {
      tabs.forEach(([, x]) => (x.style.display = 'none')); el.style.display = '';
      bar.querySelectorAll('.tab').forEach((t) => t.classList.remove('on')); b.classList.add('on');
    } }, name);
    return b;
  }));
  return h('details', { class: 'walkthrough' }, h('summary', {}, 'How to turn on SSH on that machine'),
    bar, mac, linux,
    h('p', { class: 'small muted' }, 'Windows: run the agent in WSL (Ubuntu) and follow the Linux steps there.'));
}

// Add an agent on another machine: pick it from your ssh machines, or add a new one.
function addMachine(hosts, done) {
  const NEW = '__new';
  const name = h('input', { type: 'text', placeholder: 'e.g. Atlas' });
  const kind = h('select', {}, h('option', { value: 'hermes' }, 'Hermes'), h('option', { value: 'claude' }, 'Claude Code'));
  const host = h('select', {}, hosts.map((x) => h('option', { value: x }, x)), h('option', { value: NEW }, 'A new machine…'));
  const address = h('input', { type: 'text', placeholder: 'hostname, IP or Tailscale name' });
  const user = h('input', { type: 'text', placeholder: 'your user on it' });
  const port = h('input', { type: 'text', placeholder: '22', style: { width: '80px' } });
  const alias = h('input', { type: 'text', placeholder: 'e.g. atlas' });
  const fresh = h('div', { class: 'setup' }, h('b', {}, 'A new machine'),
    h('p', {}, 'Perch adds it to your ssh settings (~/.ssh/config, backed up first). “Let this Mac in…” then copies this Mac’s key to it in Terminal: it asks for that machine’s password once, and from then on Perch gets in without one. The machine needs SSH on first:'),
    sshWalkthrough(),
    h('div', { class: 'fields' }, field('Address', address), field('User', user), field('Port', port), field('Short name', alias)));
  const status = h('p', { class: 'small muted' });
  let saved = '';
  const sync = () => { fresh.style.display = host.value === NEW ? '' : 'none'; };
  host.addEventListener('change', sync);
  if (!hosts.length) host.value = NEW;
  sync();
  name.addEventListener('input', () => { if (!alias.dataset.touched) alias.value = name.value.toLowerCase().replace(/[^a-z0-9.-]+/g, '-').replace(/^-+|-+$/g, ''); });
  alias.addEventListener('input', () => { alias.dataset.touched = '1'; });
  // the machine's ssh name, saving a new one first
  const machine = async () => {
    if (host.value !== NEW) return host.value;
    if (saved) return saved;
    await invoke('ssh_host_add', { alias: alias.value, address: address.value, user: user.value, port: port.value });
    saved = alias.value.trim();
    return saved;
  };
  const step = (fn) => async () => {
    status.style.color = '';
    try { await fn(); } catch (e) { status.textContent = String(e); status.style.color = 'var(--err)'; }
  };
  const d = popup('Add an agent on another machine',
    h('p', { class: 'small muted' }, 'A Hermes or Claude Code installed on another computer of yours, reached over ssh. It keeps its own memory, profile and tools.'),
    h('div', { class: 'fields' }, field('Name on the Bots screen', name), field('Agent', kind), field('Machine', host)),
    fresh, status,
    h('div', { class: 'row actions' },
      h('button', { onclick: step(async () => { const m = await machine(); await invoke('ssh_key_setup', { host: m }); status.textContent = `Terminal is copying this Mac’s key to ${m}: type that machine’s password there, then check the connection.`; }) }, 'Let this Mac in…'),
      h('button', { onclick: step(async () => { const m = await machine(); status.textContent = `Checking ${m}…`; status.textContent = await invoke('remote_check', { host: m, kind: kind.value }); }) }, 'Check the connection'),
      h('button', { class: 'primary', onclick: step(async () => {
        const m = await machine();
        await invoke('remote_add', { name: name.value, kind: kind.value, host: m });
        toast(`${name.value} added; the hub restarts`);
        d.close();
        setTimeout(done, 2500);
      }) }, 'Add')));
  name.focus();
}

const SLACK_HELP = 'A Slack user token (xoxp-…) that can post and read where your bots are: chat:write, channels:history, groups:history, im:history. Make one with a Slack app of your own (api.slack.com/apps, User Token Scopes). It’s kept in the Bots module’s options, not in bots.toml.';

// Add a bot that answers in Slack.
function addSlackBot(haveToken, done) {
  const name = h('input', { type: 'text', placeholder: 'e.g. TARS' });
  const about = h('select', {}, ['Grok Bot', 'Hermes', 'Claude', 'ChatGPT', 'Other'].map((x) => h('option', { value: x }, x)));
  const channel = h('input', { type: 'text', placeholder: 'C0123ABCD or D0123ABCD' });
  const botUser = h('input', { type: 'text', placeholder: 'U0123ABCD' });
  const token = h('input', { type: 'password', placeholder: 'xoxp-…' });
  const status = h('p', { class: 'small', style: { color: 'var(--err)' } });
  const d = popup('Add a bot in Slack',
    h('p', { class: 'small muted' }, 'Perch posts your message in the channel (or your DM with the bot), mentioning it, and reads its reply in the thread.'),
    h('div', { class: 'fields two' }, field('Name on the Bots screen', name), field('What it is', about),
      field('Channel or DM id', channel, 'In Slack: the channel’s details, at the bottom'),
      field('Bot’s member id', botUser, 'Its profile, ⋮, Copy member ID')),
    !haveToken && h('div', { class: 'setup' }, h('b', {}, 'Slack token'), h('p', {}, SLACK_HELP), h('div', { class: 'fields' }, field('Token', token))),
    status,
    h('div', { class: 'row actions' }, h('button', { class: 'primary', onclick: async () => {
      try {
        await invoke('slack_add', { name: name.value, about: about.value === 'Other' ? '' : about.value, channel: channel.value, botUser: botUser.value, token: token.value || null });
        toast(`${name.value} added; the hub restarts`);
        d.close();
        setTimeout(done, 2500);
      } catch (e) { status.textContent = String(e); }
    } }, 'Add')));
  name.focus();
}

function slackToken(done) {
  const token = h('input', { type: 'password', placeholder: 'xoxp-…' });
  const d = popup('Slack token', h('p', { class: 'small muted' }, SLACK_HELP), h('div', { class: 'fields' }, field('New token', token)),
    h('div', { class: 'row actions' }, h('button', { class: 'primary', onclick: () => attempt(() => invoke('slack_token', { token: token.value }), 'Saved; the hub restarts').then(() => { d.close(); setTimeout(done, 2500); }) }, 'Save')));
  token.focus();
}

// an open dropdown closes when you click anywhere else
document.addEventListener('click', (e) => {
  for (const d of document.querySelectorAll('details.dropdown[open]')) if (!d.contains(e.target)) d.open = false;
});

// ------------------------------------------------------------------ agents
// Ando (ando.so): a workspace where agents from any platform are members. With your key, pick
// which of its agents get a face on the Bots screen; Perch talks to each in a direct message.
function andoCard(cx, redraw) {
  const card = h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'Through Ando'),
    cx.ando_key_set ? pill('key saved', 'ok') : pill('no key')),
    h('p', { class: 'small muted' }, 'Ando is a team chat where agents are members: Grok Bot, Hermes, Claude Code or your own, each with its own inbox. Add yours there, and Perch reaches any of them in a direct message, with their answers coming back to the Bots screen.'));
  const keyForm = () => {
    const key = h('input', { type: 'password', placeholder: 'ando_sk_…', style: { width: '240px' } });
    return h('div', { class: 'row', style: { marginTop: '8px' } }, key,
      h('button', { class: 'primary', onclick: () => attempt(() => invoke('ando_key', { key: key.value }), 'Saved; the hub restarts').then(() => setTimeout(redraw, 2500)) }, 'Save key'),
      h('button', { class: 'link', onclick: () => invoke('open', { target: 'https://docs.ando.so/api-reference/overview' }) }, 'Where to get one'));
  };
  if (!cx.ando_key_set) {
    card.append(h('p', { class: 'small' }, 'A personal API key from Ando (Studio, Developer, API keys).'), keyForm());
    return card;
  }
  const list = h('div', {}, h('p', { class: 'small muted' }, 'Asking Ando for your agents…'));
  card.append(list);
  (async () => {
    let agents;
    try { agents = await invoke('ando_agents'); } catch (e) { list.replaceChildren(h('p', { class: 'small', style: { color: 'var(--warn)' } }, String(e)), keyForm()); return; }
    const on = new Set(cx.ando.map((a) => a.agent));
    // agents on the Bots screen that Ando no longer lists stay visible, so they can be removed
    cx.ando.filter((a) => !agents.some((x) => x.agent === a.agent)).forEach((a) => agents.push(a));
    if (!agents.length) { list.replaceChildren(h('p', { class: 'small' }, 'No agents in your Ando workspace yet. Add one there (Settings, Members, Agents), then check again.')); return; }
    const save = () => attempt(() => invoke('set_ando', { agents: agents.filter((a) => on.has(a.agent)) }), 'Saved; the hub restarts').then(() => setTimeout(redraw, 2500));
    list.replaceChildren(...agents.map((a) => h('div', { class: 'spread', style: { margin: '6px 0' } }, h('b', {}, a.name),
      h('label', { class: 'row small' }, sw(on.has(a.agent), (v) => { if (v) on.add(a.agent); else on.delete(a.agent); save(); }), 'On the Bots screen'))),
    h('div', { class: 'row', style: { marginTop: '8px' } }, h('button', { class: 'link', onclick: () => { card.replaceWith(andoCard(Object.assign({}, cx, { ando_key_set: false }), redraw)); } }, 'New key')));
  })();
  return card;
}

// Hold a button and talk to one agent, whatever screen the Car Thing shows: pick the button per
// agent here, or the agent per button on the Buttons page (it's the same setting).
function holdToTalkCard(redraw) {
  const card = h('div', { class: 'card' }, h('h2', {}, 'Talk from anywhere'),
    h('p', { class: 'small muted' }, 'Pick a button for an agent: hold it on any screen, say what you want, let go. It goes to that agent; its answer comes back as a banner.'));
  (async () => {
    const [d, names] = await Promise.all([deviceSettings(), invoke('bot_names').catch(() => [])]);
    if (!d) { card.append(h('p', { class: 'small' }, 'Connect the Car Thing to set this.')); return; }
    if (!names.length) { card.append(h('p', { class: 'small' }, 'No agents on the Bots screen yet.')); return; }
    const hs = Array.isArray(d.holds) && d.holds.length ? [0, 1, 2, 3, 4].map((i) => d.holds[i] || '') : [1, 2, 3, 4, 5].map((n) => (n === (d.menu_button ?? 5) ? 'menu' : ''));
    const backHold = d.back_hold ?? 'talk';
    const slotOf = (name) => { const i = hs.indexOf('talk:' + name); return i >= 0 ? String(i + 1) : (backHold === 'talk:' + name ? 'back' : ''); };
    const what = (a) => (!a ? '' : a === 'menu' ? 'quick menu' : a.startsWith('talk:') ? a.slice(5) : a === 'talk' ? 'talk to the screen' : a);
    for (const name of names) {
      const pick = h('select', {}, h('option', { value: '' }, 'No button'),
        [1, 2, 3, 4, 5].map((n) => h('option', { value: String(n) }, `Hold button ${n}` + (hs[n - 1] && hs[n - 1] !== 'talk:' + name ? `  (now: ${what(hs[n - 1])})` : ''))),
        h('option', { value: 'back' }, 'Hold Back' + (backHold !== 'talk:' + name ? `  (now: ${what(backHold)})` : '')));
      pick.value = slotOf(name);
      pick.addEventListener('change', () => {
        const next = hs.map((a) => (a === 'talk:' + name ? '' : a));
        const patch = { holds: next };
        if (backHold === 'talk:' + name) patch.back_hold = 'talk';
        let msg = `${name}: no button`;
        if (pick.value === 'back') { patch.back_hold = 'talk:' + name; msg = `Hold Back to talk to ${name}`; }
        else if (pick.value) {
          const n = Number(pick.value);
          if (next[n - 1] === 'menu') msg = `Hold button ${n} to talk to ${name}. The quick menu has no button now: set one on the Buttons page`;
          else msg = `Hold button ${n} to talk to ${name}`;
          next[n - 1] = 'talk:' + name;
        }
        setDevice(patch, msg).then(() => setTimeout(redraw, 500));
      });
      card.append(h('div', { class: 'spread', style: { margin: '8px 0' } }, h('b', {}, name), pick));
    }
  })();
  return card;
}

pages.agents = async () => {
  main.append(h('h1', {}, 'Agents'), h('p', { class: 'lede' }, 'Your agents on the Car Thing. Each gets a face on the Bots screen (hold Back to talk to it), and their questions and permission prompts pop up on the device.'));
  const body = h('div', { class: 'agents-page' }, h('p', { class: 'muted' }, 'Looking for agents on this Mac…'));
  main.append(body);
  const draw = async (refresh) => {
    const [a, mods, claude, cx] = await Promise.all([invoke('agents', { refresh: !!refresh }), invoke('modules'), invoke('claude_state').catch(() => null), invoke('connections').catch(() => null)]);
    const next = h('div', { class: 'agents-page' });
    const bots = mods.find((m) => m.name === 'bots');
    const herdr = mods.find((m) => m.name === 'herdr');
    const restartToggle = (name, title) => (on) => attempt(() => invoke('set_module', { name, on }), on ? `Starting ${title}…` : `Stopping ${title}…`).then(() => setTimeout(() => draw(), 2500));
    const term = (id, action, msg) => attempt(() => invoke('agent_terminal', { id, action }), msg);

    // the Bots screen
    if (bots) next.append(h('div', { class: 'card' },
      h('div', { class: 'spread' }, h('div', {}, h('h2', {}, 'Bots screen'),
        h('p', { class: 'small muted' }, a.custom ? 'Your bots.toml decides who’s on it. Switch agents on or off below; your own entries (other machines over ssh, any command) stay.' : 'Shows Hermes, Claude Code, Grok Build and your Herdr sessions when they’re installed. Switch agents on or off below.')),
        sw(bots.enabled, restartToggle('bots', 'Bots'))),
      h('div', { class: 'row', style: { marginTop: '10px' } }, bots.enabled ? (bots.running ? pill('running', 'ok') : pill('not running', 'warn')) : pill('off'),
        h('button', { onclick: () => attempt(() => invoke('edit_bots'), 'Opened bots.toml') }, a.custom ? 'Edit bots.toml' : 'Customise in bots.toml'),
        h('button', { onclick: () => { cur.style.opacity = '.5'; draw(true); } }, 'Check again'))));

    // talk from anywhere: a button held for an agent
    if (bots && bots.running) next.append(holdToTalkCard(() => draw()));

    // Claude's connections come next (filled in below)
    const claudeSlot = h('div');
    next.append(claudeSlot);

    // agent CLIs
    const grid = h('div', { class: 'grid2' });
    for (const g of a.agents) {
      const installed = !!g.path;
      grid.append(h('div', { class: 'card agent' + (installed ? '' : ' missing') },
        h('div', { class: 'spread' }, h('h2', {}, g.title), installed ? pill('installed', 'ok') : pill('not installed')),
        h('p', { class: 'small muted' }, g.about),
        installed && h('p', { class: 'small mono', title: g.path }, g.version || g.path),
        h('div', { class: 'row', style: { marginTop: '8px' } },
          installed && h('button', { onclick: () => term(g.id, 'signin', 'Opened Terminal: finish signing in there') }, 'Sign in…'),
          installed && h('button', { onclick: () => term(g.id, 'open', 'Opened Terminal') }, 'Open in Terminal'),
          !installed && g.install && h('button', { class: 'primary', title: g.install, onclick: () => term(g.id, 'install', 'Installing in Terminal…') }, 'Install'),
          !installed && g.docs && h('button', { onclick: () => invoke('open', { target: g.docs }) }, 'How to install'),
          !installed && !g.install && !g.docs && h('span', { class: 'small muted' }, 'Install it from its maker, then press Check again.')),
        installed && h('label', { class: 'row', style: { marginTop: '12px' } }, sw(g.on_bots, (on) => attempt(() => invoke('set_bot', { id: g.id, on }), on ? `${g.title} is on the Bots screen` : `${g.title} left the Bots screen`).then(() => draw())), h('span', {}, 'On the Bots screen')),
        h('p', { class: 'small muted', style: { marginTop: '8px' } }, installed ? 'Sign in: ' : 'Install: ', h('code', {}, installed ? g.signin : (g.install || '—')))));
    }
    next.append(h('h3', { class: 'section' }, 'Agent apps on this Mac'), grid);

    // agents elsewhere: other machines over ssh, Herdr's sessions, Grok Bot, bots in Slack
    if (cx) {
      const elsewhere = h('div', { class: 'grid2' });
      // other machines
      const result = h('p', { class: 'small muted' });
      const check = async (host, kind) => { result.textContent = `Checking ${host}…`; result.textContent = await invoke('remote_check', { host, kind }); };
      elsewhere.append(h('div', { class: 'card' }, h('h2', {}, 'On other machines'),
        h('p', { class: 'small muted' }, 'A Hermes or Claude Code on another computer of yours (a VPS, a homelab), reached over ssh from this Mac: it keeps its own memory, profile and tools.'),
        cx.remote.length ? cx.remote.map((r) => h('div', { class: 'linkrow two' },
          h('div', {}, h('b', {}, r.name), h('div', { class: 'small muted' }, `${r.kind === 'claude' ? 'Claude Code' : 'Hermes'} on ${r.host}`)),
          h('button', { onclick: () => check(r.host, r.kind) }, 'Check'),
          h('button', { class: 'danger', onclick: () => attempt(() => invoke('remote_remove', { name: r.name }), `${r.name} removed; the hub restarts`).then(() => setTimeout(() => draw(), 2500)) }, 'Remove')))
          : h('p', { class: 'small' }, 'None yet.'),
        result,
        h('div', { class: 'row', style: { marginTop: '10px' } }, h('button', { class: 'primary', onclick: () => addMachine(cx.hosts, () => draw()) }, 'Add a machine…'))));

      // Herdr sessions
      const herdrShow = h('select', {}, h('option', { value: 'busy' }, 'Only working or waiting'), h('option', { value: 'all' }, 'All of them'));
      herdrShow.value = cx.herdr_show || 'busy';
      herdrShow.addEventListener('change', () => attempt(() => invoke('set_herdr_show', { show: herdrShow.value }), herdrShow.value === 'all' ? 'Every Herdr session is on the Bots screen' : 'Only busy Herdr sessions on the Bots screen').then(() => setTimeout(() => draw(), 2500)));
      elsewhere.append(h('div', { class: 'card' },
        h('div', { class: 'spread' }, h('h2', {}, 'Herdr sessions'), cx.herdr_installed && sw(cx.herdr_on, (on) => attempt(() => invoke('set_herdr', { on }), on ? 'Herdr sessions are on the Bots screen' : 'Herdr sessions left the Bots screen').then(() => setTimeout(() => draw(), 2500)))),
        h('p', { class: 'small muted' }, cx.herdr_installed
          ? 'Claude Code and Codex sessions in Herdr get a face, named by their Herdr title. What you say is typed into the session; its answer is read off its screen when the turn ends. Their questions pop up either way.'
          : 'Herdr isn’t installed on this Mac.'),
        cx.herdr_installed && cx.herdr_on && h('div', { style: { marginTop: '10px' } },
          h('b', {}, 'Which sessions'), h('div', { class: 'small muted', style: { margin: '2px 0 8px' } }, 'Only the ones working or waiting for you keeps the knob short. One you’ve talked to stays for half an hour.'), herdrShow)));

      // Grok Bot, through its app: which Bots, in a dropdown
      const via = cx.grokbot_via;
      const boxes = cx.grokbots.map((g) => { const c = h('input', { type: 'checkbox' }); c.checked = g.on; c.dataset.name = g.name; return [g, c]; });
      const summary = h('summary', {});
      const sumText = () => {
        const on = boxes.filter(([, c]) => c.checked).map(([g]) => g.name);
        summary.textContent = !on.length ? 'None on the Bots screen' : on.length <= 2 ? on.join(', ') : `${on.slice(0, 2).join(', ')} and ${on.length - 2} more`;
      };
      boxes.forEach(([, c]) => c.addEventListener('change', sumText));
      sumText();
      const picker = cx.grokbots.length
        ? h('details', { class: 'dropdown' }, summary, h('div', { class: 'dropdown-menu' },
          boxes.map(([g, c]) => h('label', { class: 'dropdown-item' }, c, h('span', {}, g.name), g.pinned && h('span', { class: 'small muted' }, 'pinned')))))
        : h('span', { class: 'small muted' }, 'Open Grok Bot on this Mac; your Bots show up here within a minute (press Check again).');
      elsewhere.append(h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'Grok Bot'), cx.grokbot_installed ? pill('app installed', 'ok') : pill('app not installed')),
        h('p', { class: 'small muted' }, 'xAI’s always-on Bots, through the Grok Bot app: Perch picks the Bot in its window, types your message into the Prompt box and reads the reply (Accessibility; perch-hub already has it). The app must be open; it can stay in the background, but you’ll see it switch Bots.'),
        h('div', { class: 'row', style: { marginTop: '10px' } }, picker,
          cx.grokbots.length && h('button', { class: 'primary', onclick: () => {
            const names = boxes.filter(([, c]) => c.checked).map(([g]) => g.name);
            picker.open = false;
            attempt(() => invoke('set_grokbots', { names }), names.length ? `${names.length} Bot(s) on the Bots screen` : 'Grok Bots left the Bots screen').then(() => setTimeout(() => draw(), 2500));
          } }, 'Save')),
        h('p', { class: 'small muted', style: { marginTop: '10px' } }, 'A Bot that’s in your Slack can go through Slack instead, without the app: see Through Slack.')));

      // bots in Slack, from any platform
      elsewhere.append(h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'Through Slack'),
        cx.slack_token_set ? pill('token saved', 'ok') : pill('no token')),
        h('p', { class: 'small muted' }, 'Any bot that’s a member of your Slack and answers when mentioned: a Grok Bot, a Hermes or Claude Slack app, your own. Perch posts your message where the bot is, mentioning it, and reads its reply.'),
        cx.slack.length ? cx.slack.map((b) => h('div', { class: 'linkrow one' },
          h('div', {}, h('b', {}, b.name), h('div', { class: 'small muted' }, `${b.about || 'In Slack'} · ${b.channel}`)),
          h('button', { class: 'danger', onclick: () => attempt(() => invoke('slack_remove', { name: b.name }), `${b.name} removed; the hub restarts`).then(() => setTimeout(() => draw(), 2500)) }, 'Remove')))
          : h('p', { class: 'small' }, 'None yet.'),
        h('div', { class: 'row', style: { marginTop: '10px' } },
          h('button', { class: 'primary', onclick: () => addSlackBot(cx.slack_token_set, () => draw()) }, 'Add a bot in Slack…'),
          cx.slack_token_set && h('button', { class: 'link', onclick: () => slackToken(() => draw()) }, 'New token')),
        h('p', { class: 'small muted', style: { marginTop: '10px' } }, 'Or put them all in Ando, below, and reach every one from one place.')));

      // bots in Ando: one workspace where agents from anywhere are members
      elsewhere.append(andoCard(cx, () => draw()));
      next.append(h('h3', { class: 'section' }, 'Agents elsewhere'), elsewhere);
    }

    // Claude and Herdr
    const link = (label, on, target, note) => h('div', { class: 'linkrow' },
      h('div', {}, h('b', {}, label), note && h('div', { class: 'small muted' }, note)),
      h('div', { class: 'linkrow-pill' }, on ? pill('connected', 'ok') : null),
      h('button', { class: on ? '' : 'primary', onclick: () => attempt(() => invoke('claude_connect', { target, on: !on }), on ? 'Disconnected' : 'Connected').then(() => draw()) }, on ? 'Disconnect' : 'Connect'));
    const more = h('div', { class: 'grid2' });
    if (claude) claudeSlot.replaceChildren(h('h3', { class: 'section' }, 'Claude'), h('div', { class: 'card' }, h('h2', {}, 'Claude on the Car Thing'),
      h('p', { class: 'small muted' }, 'Claude can ask you things on the Car Thing, and Claude Code’s permission prompts can pop up there.'),
      claude.code_cli ? link('Claude Code: permission prompts', claude.hooks, 'hooks', 'When Claude Code wants to run a command or edit a file, Approve / Deny / Always pops up on the Car Thing (and “finished” toasts). Adds Perch’s hook to ~/.claude/settings.json.')
        : h('p', { class: 'small' }, 'Claude Code isn’t installed on this Mac.'),
      claude.code_cli && link('Claude Code: questions', claude.code, 'code', 'Claude Code can ask you something on the Car Thing and wait for your answer (Perch’s MCP server, all projects).'),
      claude.desktop_installed && link('Claude desktop app: questions', claude.desktop, 'desktop', 'Claude in the desktop app can do the same (Perch’s MCP server). Restart Claude after connecting.'),
      h('p', { class: 'small muted' }, 'Each change backs up the file it edits first.')));
    if (herdr) more.append(h('div', { class: 'card' },
      h('div', { class: 'spread' }, h('h2', {}, herdr.title), sw(herdr.enabled, restartToggle('herdr', herdr.title))),
      h('div', { class: 'row', style: { margin: '2px 0 8px' } }, herdr.enabled ? (herdr.running ? pill('running', 'ok') : pill('not running', 'warn')) : pill('off')),
      h('p', {}, herdr.description), herdr.setup && h('div', { class: 'setup' }, h('b', {}, 'Setup'), h('p', {}, herdr.setup))));
    const cli = a.cli;
    more.append(h('div', { class: 'card' }, h('h2', {}, 'The perch command'),
      h('p', { class: 'small muted' }, 'For scripts and agents: put a question or a note on the Car Thing, play a video, or talk to the screen that’s showing.'),
      h('pre', { class: 'log', style: { display: 'block' } }, 'perch ask "Deploy to prod?" -o Yes -o No\nperch notify "Build finished"\nperch play https://youtu.be/…\nperch say "what’s on my calendar"'),
      h('div', { class: 'row', style: { marginTop: '10px' } }, cli.installed ? pill('installed', 'ok') : pill('not installed'),
        h('button', { class: cli.installed ? '' : 'primary', onclick: () => attempt(() => invoke('cli_install'), 'perch is ready: open a new Terminal window').then(() => draw()) }, cli.installed ? 'Reinstall' : 'Install'),
        h('span', { class: 'small muted' }, cli.path)),
      cli.installed && !cli.on_path && h('p', { class: 'small', style: { color: 'var(--warn)' } }, '~/.local/bin isn’t on your PATH. Add export PATH="$HOME/.local/bin:$PATH" to ~/.zshrc.'),
      cli.installed && !cli.noglob && h('p', { class: 'small muted' }, 'In zsh, put links in quotes (perch play \'https://…\'), or press Reinstall to let perch take them as they are.')));
    next.append(h('h3', { class: 'section' }, 'Questions and the command line'), more);
    cur.replaceWith(next);
    cur = next;
  };
  let cur = body;
  await draw();
};

// ------------------------------------------------------------------ accounts
pages.music = async () => {
  main.append(h('h1', {}, 'Music'), h('p', { class: 'lede' }, 'Now Playing controls Spotify and Apple Music on this Mac without logging in. Spotify needs a login for your library, repeat-one and voice search.'));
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
  // the looks first: what Now Playing wears, and what the Style key's picker offers
  const looksBox = h('section', {});
  main.insertBefore(looksBox, grid);
  const previews = {};
  const drawLooks = async () => {
    const st = await invoke('looks_state').catch(() => null);
    if (!st) return;
    const cards = h('div', { class: 'themes looks-grid' });
    for (const l of st.looks) {
      const img = h('img', { alt: '' });
      if (previews[l.id]) img.src = previews[l.id];
      invoke('look_preview', { name: l.id }).then((src) => { previews[l.id] = src; img.src = src; }).catch(() => {});
      const using = st.style === l.id;
      const toggle = sw(l.on || using, (on) => {
        const list = st.looks.filter((x) => (x.id === l.id ? on : x.on)).map((x) => x.id);
        invoke('set_looks', { on: list }).then(() => toast(on ? `${l.name} is in the picker` : `${l.name} left the picker`)).then(drawLooks).catch((e) => toast(String(e), true));
      });
      if (using) toggle.querySelector('input').disabled = true;
      cards.append(h('div', { class: 'theme-tile' + (using ? ' on' : ''), onclick: (e) => {
        if (e.target.closest('.switch')) return;
        invoke('set_looks', { style: l.id }).then(() => toast(`Now Playing wears ${l.name}`)).then(drawLooks).catch((e2) => toast(String(e2), true));
      } },
        img, h('b', {}, l.name), h('div', { class: 'small muted' }, l.about),
        h('label', { class: 'row small', style: { marginTop: '8px', gap: '8px' } }, toggle, using ? 'Wearing it' : 'In the picker')));
    }
    // podcast episodes keep a look of their own
    const pod = h('select', {}, h('option', { value: 'podcast' }, 'The Podcast look'), h('option', { value: 'same' }, 'The same look as music'),
      st.looks.filter((l) => l.id !== 'podcast').map((l) => h('option', { value: l.id }, l.name)));
    pod.value = st.podcast || 'podcast';
    pod.addEventListener('change', () => invoke('set_looks', { podcast: pod.value }).then(() => toast(pod.value === 'same' ? 'Podcasts wear the music’s look' : 'Podcasts get their own look')).then(drawLooks).catch((e) => toast(String(e), true)));
    looksBox.replaceChildren(h('div', { class: 'card' },
      h('h2', {}, 'Now Playing looks'),
      h('p', { class: 'small muted' }, 'Click one to wear it. Switch on the ones you want close at hand: Style on the Car Thing opens a wheel of them round the knob. Turn it and press, or tap one.'),
      cards,
      h('div', { class: 'spread', style: { marginTop: '12px' } },
        h('div', {}, h('b', {}, 'When a podcast plays'), h('div', { class: 'small muted' }, 'Spotify episodes, and Podcasts, Overcast or Pocket Casts. Picking a look on the Car Thing while one plays changes this.')),
        pod)));
  };
  await drawLooks();
  await draw();
  const skins = h('section', { id: 'skins' });
  main.append(skins);
  await skinsSection(skins);
  if (pages._scrollTo) { skins.scrollIntoView(); pages._scrollTo = null; }
};

pages.accounts = (...a) => pages.music(...a);
// Skins live on the Music page now
pages.skins = (...a) => { pages._scrollTo = 'skins'; return pages.music(...a); };

// ------------------------------------------------------------------ voice
pages.voice = async () => {
  main.append(h('h1', {}, 'Voice'), h('p', { class: 'lede' },
    'Hold Back (under the knob) and talk, or double-press it to keep listening until you press it again. Music pauses while the mic is on. With a popup open, your words answer it.'));
  const box = h('div', { class: 'voice' });
  main.append(box);
  const draw = async () => {
    const [v, vs] = await Promise.all([invoke('voice'), invoke('voice_setup')]);
    const set = vs.settings;
    const ready = !!(v.whisper && v.model);
    const l1 = h('pre', { class: 'log' }), l2 = h('pre', { class: 'log' }), l3 = h('pre', { class: 'log' });
    const save = (patch, msg) => attempt(() => invoke('save_voice', { settings: Object.assign({}, set, patch) }), msg).then(draw);
    const target = set.target === 'auto' ? (set.hotkey ? 'hotkey' : 'paste') : set.target;
    const next = h('div', { class: 'voice' });

    next.append(h('div', { class: 'card' },
      h('div', { class: 'spread' },
        h('div', {}, h('h2', {}, 'Push-to-talk'), h('p', { class: 'small muted' }, 'Hold Back: talk while held. Double-press: talk until the next press.')),
        sw(set.enabled, (on) => attempt(() => invoke('set_voice', { on }), on ? 'Push-to-talk on' : 'Push-to-talk off'))),
      h('div', { class: 'row', style: { marginTop: '12px' } },
        h('button', { disabled: !ready, onclick: () => runJob('voice-test', l3) }, 'Test recognition on this Mac'),
        !ready && h('span', { class: 'small muted' }, 'Needs speech recognition, below.')), l3));

    const choice = (val, title, sub) => h('div', { class: 'choice' + (target === val ? ' on' : ''), onclick: () => target !== val && save({ target: val }, 'Saved') },
      h('span', { class: 'radio' }), h('div', {}, h('b', {}, title), h('div', { class: 'small muted' }, sub)));
    const hotkey = h('input', { type: 'text', value: set.hotkey, placeholder: 'option+command' });
    const appSel = h('select', {}, h('option', { value: '' }, 'Choose…'), vs.apps.map(([n, running]) => h('option', { value: n }, n + (running ? '' : ' (not running)'))));
    appSel.value = set.hotkey_app;
    const ax = vs.accessibility;
    const apps = vs.apps.length ? vs.apps.map((a) => a[0]).join(' / ') : 'Hex, Wispr Flow or superwhisper';
    next.append(h('div', { class: 'card' }, h('h2', {}, 'When no popup is open, your words go to'),
      h('div', { class: 'choices' },
        choice('hotkey', 'My dictation app', `Back holds its shortcut, so ${apps} listens and types for you.`),
        choice('paste', 'Transcribe and paste', 'The Car Thing’s mics, Whisper on this Mac, typed into the app in front.'),
        choice('perch', 'Perch only', 'The screen that’s showing gets them, nothing else.')),
      target === 'hotkey' && h('div', { class: 'form-row' },
        h('label', {}, h('span', { class: 'small muted' }, 'Dictation app'), appSel),
        h('label', {}, h('span', { class: 'small muted' }, 'Its hold-to-talk shortcut'), hotkey),
        h('button', { class: 'primary', onclick: () => save({ hotkey: hotkey.value, hotkey_app: appSel.value, target: 'hotkey' }, 'Shortcut saved') }, 'Save')),
      (target === 'hotkey' || target === 'paste') && h('p', { class: 'small', style: { color: ax ? 'var(--ok)' : 'var(--warn)', marginTop: '12px' } },
        ax ? '✓ perch-hub can press keys on this Mac.' : 'perch-hub needs Accessibility permission to press keys or paste. macOS asks the first time.',
        !ax && ' ', !ax && h('button', { onclick: () => invoke('open', { target: 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility' }).catch(() => {}) }, 'Open Accessibility settings'),
        !ax && ' ', !ax && h('button', { onclick: () => attempt(() => invoke('hub', { action: 'restart' }), 'Hub restarted').then(() => setTimeout(draw, 2500)) }, 'Allowed it? Restart the hub')),
      h('div', { class: 'divider' }),
      h('div', { class: 'spread' }, h('div', {}, h('b', {}, 'Music commands'), h('div', { class: 'small muted' }, 'On Now Playing, words are commands: “play Strobe”, “next”, “shuffle on”.')),
        sw(set.music_commands, (on) => save({ music_commands: on }, on ? 'Music commands on' : 'Music commands off')))));

    // quick notes: where they go
    const ns = await invoke('notes_settings').catch(() => null);
    if (ns) {
      const n = Object.assign({}, ns.settings);
      const vaultSel = h('select', {}, h('option', { value: '' }, ns.vaults.length ? 'Choose a vault…' : 'No Obsidian vaults found'),
        ns.vaults.map((v) => h('option', { value: v.path }, v.name)));
      vaultSel.value = n.vault;
      const vault = () => ns.vaults.find((v) => v.path === vaultSel.value);
      const where = h('div', { class: 'small muted', style: { marginTop: '6px' } });
      const folder = h('input', { type: 'text', value: n.folder, placeholder: 'from the vault' });
      const heading = h('input', { type: 'text', value: n.heading, placeholder: 'e.g. Captures (optional)' });
      const dir = h('input', { type: 'text', value: n.dir, placeholder: '~/Perch Notes', style: { width: '320px' } });
      const appleFolder = h('input', { type: 'text', value: n.apple_folder, placeholder: 'Perch' });
      const showWhere = () => {
        const v = vault();
        const f = folder.value.trim() || (v && v.folder) || '';
        where.textContent = v ? `Today’s note: ${v.name}/${f ? f + '/' : ''}${(n.format || (v && v.format) || 'YYYY-MM-DD')}.md` : '';
      };
      vaultSel.addEventListener('change', showWhere);
      folder.addEventListener('input', showWhere);
      showWhere();
      const saveNotes = (patch, msg) => attempt(() => invoke('save_notes', { settings: Object.assign(n, patch) }), msg).then(draw);
      const pick = (val, title, sub) => h('div', { class: 'choice' + (n.target === val ? ' on' : ''), onclick: () => n.target !== val && saveNotes({ target: val }, 'Quick notes: ' + title) },
        h('span', { class: 'radio' }), h('div', {}, h('b', {}, title), h('div', { class: 'small muted' }, sub)));
      const fields = n.target === 'obsidian'
        ? h('div', {}, h('div', { class: 'form-row' },
            h('label', {}, h('span', { class: 'small muted' }, 'Vault'), vaultSel),
            h('label', {}, h('span', { class: 'small muted' }, 'Folder (blank: the vault’s daily notes setting)'), folder),
            h('label', {}, h('span', { class: 'small muted' }, 'Under heading'), heading),
            h('button', { class: 'primary', onclick: () => saveNotes({ vault: vaultSel.value, folder: folder.value, heading: heading.value }, 'Saved') }, 'Save')), where)
        : n.target === 'apple'
          ? h('div', { class: 'form-row' }, h('label', {}, h('span', { class: 'small muted' }, 'Notes folder'), appleFolder),
              h('button', { class: 'primary', onclick: () => saveNotes({ apple_folder: appleFolder.value }, 'Saved') }, 'Save'),
              h('span', { class: 'small muted' }, 'One note per day, “Quick notes 11 Dec 2026”. macOS asks once to let perch-hub use Notes.'))
          : h('div', { class: 'form-row' }, h('label', {}, h('span', { class: 'small muted' }, 'Folder'), dir),
              h('label', {}, h('span', { class: 'small muted' }, 'Under heading'), heading),
              h('button', { class: 'primary', onclick: () => saveNotes({ dir: dir.value, heading: heading.value }, 'Saved') }, 'Save'),
              h('span', { class: 'small muted' }, 'One Markdown file per day, e.g. 2026-12-11.md.'));
      next.append(h('div', { class: 'card' }, h('h2', {}, 'Quick note'),
        h('p', { class: 'small muted' }, 'Hold button 5, pick Quick note, say it, press Back. It shows on screen and lands as a timestamped line; “todo …” becomes a checkbox. Back on the saved card takes it out again.'),
        h('div', { class: 'choices' },
          pick('obsidian', 'Obsidian daily note', 'Today’s note in a vault, the way Obsidian’s Daily notes names it.'),
          pick('markdown', 'Markdown files', 'A plain .md file per day in a folder you choose.'),
          pick('apple', 'Apple Notes', 'A note per day in a Notes folder, synced with iCloud.')),
        fields));
    }

    const status = (ok, title, detail, action, log) => h('div', { class: 'status-row' },
      h('span', { class: 'tick' + (ok ? ' ok' : '') }, ok ? '✓' : '•'),
      h('div', { style: { flex: '1', minWidth: '0' } }, h('b', {}, title), h('div', { class: 'small muted mono-ish' }, detail), log), action);
    next.append(h('div', { class: 'card' }, h('h2', {}, 'Speech recognition on this Mac'),
      h('p', { class: 'small muted' }, 'For popups, Transcribe and paste, and music commands. Your dictation app brings its own.'),
      status(!!v.whisper, 'whisper.cpp', v.whisper || 'Installs with Homebrew.',
        !v.whisper && h('button', { class: 'primary', disabled: !v.brew, onclick: () => runJob('brew-whisper', l1, null, () => draw()) }, v.brew ? 'Install' : 'Homebrew not found'), l1),
      status(!!v.model, 'Speech model', v.model ? `Whisper small.en · ${v.model_mb} MB` : 'Whisper small.en, about 190 MB, downloaded from Hugging Face when you press Download. Good with names.',
        !v.model && h('button', { class: 'primary', onclick: () => runJob('model', l2, null, () => draw()) }, 'Download'), l2)));
    box.replaceChildren(...next.childNodes);
  };
  await draw();
};

// ------------------------------------------------------------------ appearance
// Brightness, idle dimming and knob direction on the Car Thing.
let warmWithDark = null;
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
    h('label', { class: 'row muted', style: { marginTop: '10px' } }, sw(!!d.knob_reverse, (on) => setDevice({ knob_reverse: on }, 'Saved')), 'Reverse the knob'),
    h('div', { class: 'spread', style: { marginTop: '14px' } },
      h('div', {}, h('b', {}, 'Warm filter'), h('p', { class: 'small muted' }, 'Less blue and softer contrast over every screen, for late hours. Also in the quick menu.')),
      sw(!!d.warm, (on) => setDevice({ warm: on }, on ? 'Warm filter on' : 'Warm filter off'))),
    h('label', { class: 'row muted', style: { marginTop: '8px' } },
      sw(!!(warmWithDark && warmWithDark.on), (on) => attempt(() => invoke('set_appearance', { followMac: null, warmWithDark: on }), on ? 'On with dark mode' : 'Saved')),
      'Turn it on when the Mac goes dark, off when it’s light again'),
    h('div', { class: 'spread', style: { marginTop: '14px' } },
      h('div', {}, h('b', {}, 'Mini player'), h('p', { class: 'small muted' }, 'While music plays, the track, its time and its keys along the bottom of every other screen.')),
      sw(d.mini !== false, (on) => setDevice({ mini: on }, on ? 'Mini player on' : 'Mini player off'))));
  return card;
}

pages.appearance = async () => {
  const st = await invoke('settings');
  warmWithDark = { on: !!st.warm_with_dark };
  followMac = !!st.follow_mac;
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
  let chosen = st.theme || 'object';
  const themes = await invoke('themes').catch(() => []);
  const tiles = themes.map((t) => {
    const img = h('img', { alt: '' });
    const tile = h('div', { class: 'theme-tile' + (t.id === chosen ? ' on' : ''), 'data-id': t.id, onclick: async () => {
      await attempt(() => invoke('set_theme', { name: t.id }), t.title + ' on the Car Thing');
      chosen = t.id;
      applyTheme(t.id);
      grid.querySelectorAll('.theme-tile').forEach((x) => x.classList.toggle('on', x.dataset.id === chosen));
      sw_.querySelectorAll('.swatch').forEach((s) => s.classList.toggle('on', !s.dataset.c));
    } }, img, h('b', {}, t.title), h('small', {}, t.about));
    grid.append(tile);
    return { t, img };
  });
  // Daylight and Nightfall can trade places with the Mac's light and dark appearance
  const follow = h('label', { class: 'row', style: { marginTop: '14px' } },
    sw(followMac, async (on) => {
      await attempt(() => invoke('set_appearance', { followMac: on, warmWithDark: null }), on ? 'Daylight by day, Nightfall by night' : 'Saved');
      followMac = on;
      applyTheme(chosen);
    }),
    h('span', {}, h('b', {}, 'Follow the Mac'), h('span', { class: 'muted' }, ' · Daylight while macOS is light, Nightfall when it turns dark (Auto switches at sunset)')));
  const showFollow = () => { follow.style.display = chosen === 'daylight' || chosen === 'nightfall' ? '' : 'none'; };
  showFollow();
  grid.addEventListener('click', () => setTimeout(showFollow, 50));
  (async () => { for (const { t, img } of tiles) { try { img.src = await invoke('theme_preview', { name: t.id }); } catch (e) {} } })();

  // the editor: start from any theme, change anything, see it on the current screen
  const editor = h('div', { class: 'card', style: { marginTop: '14px' } });
  const openEditor = async (from) => {
    const base = await invoke('theme_get', { name: from }).catch(() => ({}));
    const th = Object.assign({}, base);
    delete th.name; delete th.skin; delete th.keepout; delete th.mode;
    const img = h('img', { class: 'editor-preview', alt: '' });
    let timer = null;
    const refresh = () => { clearTimeout(timer); timer = setTimeout(async () => { try { img.src = await invoke('theme_preview_custom', { theme: th }); } catch (e) {} }, 200); };
    const name = h('input', { type: 'text', placeholder: 'Name, e.g. Midnight', value: themes.find((x) => x.id === from && x.custom) ? from : '' });
    const colour = (k, label) => { const i = h('input', { type: 'color', value: th[k] || '#000000' }); i.addEventListener('input', () => { th[k] = i.value; refresh(); }); return h('label', { class: 'tok' }, i, h('span', {}, label)); };
    const choose = (k, label, opts) => { const s = h('select', {}, opts.map((o) => h('option', { value: o }, o || 'none'))); s.value = th[k] || opts[0]; s.addEventListener('change', () => { th[k] = s.value; refresh(); }); return h('label', {}, h('span', { class: 'small muted' }, label), s); };
    const flag = (k, label) => h('label', { class: 'row' }, sw(!!th[k], (on) => { th[k] = on; refresh(); }), h('span', {}, label));
    const radius = h('input', { type: 'range', min: 0, max: 24, value: th.radius ?? 16 });
    radius.addEventListener('input', () => { th.radius = +radius.value; refresh(); });
    editor.replaceChildren(h('div', { class: 'spread' }, h('h2', {}, 'Make your own'), h('button', { onclick: () => editor.replaceChildren(editorIntro()) }, 'Close')),
      h('div', { class: 'editor' },
        h('div', {}, img),
        h('div', {},
          h('div', { class: 'toks' }, [['bg', 'Background'], ['surface', 'Panels'], ['raised', 'Buttons'], ['line', 'Lines'], ['text', 'Text'], ['dim', 'Labels'], ['faint', 'Hints'], ['accent', 'Accent'], ['ok', 'Good'], ['warn', 'Warning'], ['err', 'Alarm']].map(([k, l]) => colour(k, l))),
          h('div', { class: 'form-row' },
            choose('panel', 'Panels', ['card', 'frame', 'flat']),
            choose('deco', 'Background', ['', 'hex', 'grid', 'dots', 'scanlines']),
            choose('gauge', 'Gauges', ['ring', 'segments']),
            choose('display', 'Big type', ['bold', 'condensed', 'narrow', 'mono']),
            choose('alert', 'Questions', ['card', 'alarm']),
            choose('motion', 'Changing screens', ['slide', 'fade', 'wipe', 'glitch', 'none'])),
          h('div', { class: 'row', style: { marginTop: '12px', gap: '18px' } }, flag('codes', 'System codes'), flag('caps', 'Capital titles'),
            h('label', { class: 'row' }, h('span', { class: 'small muted' }, 'Corners'), radius)),
          h('div', { class: 'row', style: { marginTop: '16px' } }, name,
            h('button', { class: 'primary', onclick: async () => {
              await attempt(() => invoke('theme_save', { name: name.value, theme: th }), 'Saved and on the Car Thing');
              go('appearance');
            } }, 'Save and use it')))));
    refresh();
  };
  const editorIntro = () => {
    const from = h('select', {}, themes.map((x) => h('option', { value: x.id }, x.title)));
    from.value = chosen;
    return h('div', { class: 'spread' }, h('div', {}, h('h2', {}, 'Make your own'), h('p', { class: 'small muted' }, 'Start from any theme, change colours, panels, type and motion, and watch it on the current screen.')),
      h('div', { class: 'row' }, from, h('button', { class: 'primary', onclick: () => openEditor(from.value) }, 'Edit a copy')));
  };
  editor.append(editorIntro());

  main.append(h('h1', {}, 'Appearance'), h('p', { class: 'lede' }, 'A theme sets the whole look of the Car Thing and of this app: colours, type, panels, how questions arrive and how screens change. Each one lays out Now Playing its own way.'),
    h('div', { class: 'card' }, h('h2', {}, 'Theme'), grid, follow), editor,
    h('div', { class: 'overview', style: { marginTop: '18px' } }, wrap,
      h('div', { class: 'stats' },
        h('div', { class: 'card' }, h('h2', {}, 'Accent'), h('p', {}, 'Use the theme’s own, or pick one to override it.'), sw_),
        h('div', { class: 'card' }, h('h2', {}, 'Knob zone'),
          h('p', {}, 'The knob covers part of the screen’s top-right corner. Perch keeps everything readable out of it. Show the zone in previews:'),
          sw(outline(), (on) => localStorage.setItem('perch.outline', on ? '1' : '0'))))),
    displayCard,
    chosen === 'secondimpact'
      ? h('div', { class: 'impact-card' }, h('div', {}, h('b', {}, 'Second Impact is running'), h('p', {}, 'It stays until you stand down. Your theme comes back as it was.')),
          h('button', { class: 'impact', onclick: endImpact }, 'Stand down', h('small', {}, '解除')))
      : h('div', { class: 'impact-card' }, h('div', {}, h('b', {}, 'Restricted'), h('p', {}, 'Authorised pilots only. Takes over Perch for Mac and the Car Thing.')),
          h('button', { class: 'impact', onclick: initiateImpact }, 'Initiate Second Impact', h('small', {}, '発進準備'))));
  const refresh = async () => { try { img.src = await invoke('live', { outline: outline() }); } catch (e) {} };
  refresh();
  every(1500, refresh);
};


// ------------------------------------------------------------------ the easter egg
// Two tones and a boom, synthesised: no sound files ship with Perch.
function klaxon() {
  try {
    const ac = new (window.AudioContext || window.webkitAudioContext)();
    const g = ac.createGain();
    g.gain.value = 0.06;
    g.connect(ac.destination);
    const o = ac.createOscillator();
    o.type = 'square';
    o.connect(g);
    for (let i = 0; i < 8; i++) o.frequency.setValueAtTime(i % 2 ? 660 : 880, ac.currentTime + i * 0.16);
    o.start();
    o.stop(ac.currentTime + 1.3);
    const b = ac.createOscillator(), bg = ac.createGain();
    b.type = 'sine';
    b.connect(bg);
    bg.connect(ac.destination);
    const at = ac.currentTime + 4.5;
    b.frequency.setValueAtTime(90, at);
    b.frequency.exponentialRampToValueAtTime(28, at + 0.9);
    bg.gain.setValueAtTime(0.0001, ac.currentTime);
    bg.gain.setValueAtTime(0.35, at);
    bg.gain.exponentialRampToValueAtTime(0.0001, at + 1.1);
    b.start(at);
    b.stop(at + 1.2);
    setTimeout(() => ac.close(), 6500);
  } catch (e) {}
}

async function initiateImpact() {
  if (document.getElementById('impact')) return;
  const log = h('div', { class: 'log' });
  const n = h('div', { class: 'n' }, '0.0%');
  const count = h('div', { class: 'count' });
  const o = h('div', { id: 'impact' },
    h('div', { class: 'flash' }), h('div', { class: 'hex' }), h('div', { class: 'tape t1' }), h('div', { class: 'tape t2' }),
    h('div', { class: 'warn' }, '警告'),
    h('div', { class: 'title' }, h('div', { class: 'jp' }, '第二衝撃'), h('div', { class: 'en' }, 'SECOND', h('br'), 'IMPACT')),
    count, log, h('div', { class: 'sync' }, n, h('div', { class: 'l' }, '同期率 // SYNC')),
    h('div', { class: 'launch' }, '発進'), h('div', { class: 'white' }));
  document.body.append(o);
  klaxon();
  // the Car Thing starts its own launch sequence as soon as the theme lands
  invoke('second_impact', { on: true }).catch((e) => toast(e, true));
  const lines = [['EMERGENCY OVERRIDE', '緊急'], ['PILOT LINK', 'OK'], ['SYNC START', '同期開始'], ['ALL SYSTEMS TO CONSOLE', '全系統切替'],
    ['CAR THING', 'SIGNAL ACQUIRED'], ['SAFETY LOCKS', 'RELEASED'], ['LAUNCH', '発進']];
  lines.forEach(([a, b], i) => setTimeout(() => log.append(h('div', {}, a + '   ', h('b', {}, b))), 500 + i * 520));
  ['3', '2', '1', ''].forEach((k, i) => setTimeout(() => (count.textContent = k), 2100 + i * 700));
  const t0 = performance.now() + 2400;
  const tick = setInterval(() => {
    const e = (performance.now() - t0) / 2000;
    if (e < 0) return;
    n.textContent = (100 * (1 - Math.pow(1 - Math.min(e, 1), 3))).toFixed(1) + '%';
    if (e >= 1) clearInterval(tick);
  }, 40);
  setTimeout(() => applyTheme('secondimpact'), 5400);
  setTimeout(() => {
    o.classList.add('out');
    setTimeout(() => { o.remove(); go('overview'); }, 700);
  }, 6400);
}

async function endImpact() {
  const name = await attempt(() => invoke('second_impact', { on: false }), 'Standing down');
  if (!name) return;
  const st = await invoke('settings').catch(() => ({}));
  await applyTheme(name, st.accent);
  go('appearance');
}

// ------------------------------------------------------------------ deck
const DECK_ACTIONS = [
  ['keys', 'Press a shortcut', 'cmd+shift+5'],
  ['type', 'Type text', 'Kind regards,'],
  ['open', 'Open an app, file or link', 'Figma, ~/Desktop, https://…'],
  ['shell', 'Run a shell command', 'say hello'],
  ['shortcut', 'Run a Shortcut', 'Shortcut name'],
  ['applescript', 'Run AppleScript', 'tell application "Finder" to …'],
  ['media', 'Media', 'playpause | next | previous | volup | voldown | mute'],
  ['mic', 'Mute the Mac’s mic', '(lights up while muted)'],
  ['page', 'Go to page', 'page name'],
  ['screen', 'Show a Perch screen', 'bots/main'],
  ['prompt', 'Ask a bot', 'What’s on my calendar today?'],
];
const DECK_COLORS = ['', '#ffa838', '#ee5858', '#48de8e', '#5ac8fa', '#7c9cff', '#bf5af2', '#ffca48', '#8e93a4'];

pages.deck = async () => {
  main.append(h('h1', {}, 'Deck'), h('p', { class: 'lede' },
    'A screen of programmable buttons. Tap one on the Car Thing, or turn the knob to pick one and press. Click a button here to change it; drag it onto another to swap the two, or onto an empty spot to move it to the end. Pages for Photoshop, Lightroom, Figma, VS Code, Xcode, Zoom, browsers, Logic, Final Cut and Blender come up by themselves while that app is in front.'));
  const body = h('div', { class: 'voice', style: { maxWidth: '980px' } });
  main.append(body);
  let deck = await invoke('deck_get');
  let pi = 0, bi = null, dragged = false;
  const save = (msg) => attempt(() => invoke('deck_set', { deck }), msg || 'Saved to the Car Thing').then(() => { deck.saved = true; draw(); });
  const draw = () => {
    const pg = deck.page[Math.min(pi, deck.page.length - 1)];
    const next = h('div', {});
    const num = (val, lo, hi, fn) => { const s = h('select', {}, Array.from({ length: hi - lo + 1 }, (_, i) => h('option', { value: lo + i }, String(lo + i)))); s.value = String(val); s.addEventListener('change', () => fn(+s.value)); return s; };
    next.append(h('div', { class: 'card' },
      h('div', { class: 'row' },
        h('label', { class: 'row' }, h('span', { class: 'muted' }, 'Columns'), num(deck.cols, 1, 6, (v) => { deck.cols = v; save(); })),
        h('label', { class: 'row' }, h('span', { class: 'muted' }, 'Rows'), num(deck.rows, 1, 4, (v) => { deck.rows = v; save(); })),
        h('label', { class: 'row', style: { marginLeft: 'auto' } }, sw(deck.follow_apps, (on) => { deck.follow_apps = on; save(on ? 'App pages on' : 'App pages off'); }), h('span', {}, 'Pages for the app in front'))),
      !deck.saved && h('p', { class: 'small muted', style: { marginTop: '8px' } }, 'This is the starter deck. Change anything and it’s saved as yours (~/.config/perch/deck.toml).')));

    // pages
    const tabs = h('div', { class: 'row', style: { margin: '14px 0 10px' } },
      deck.page.map((p, i) => h('button', { class: i === pi ? 'primary' : '', onclick: () => { pi = i; bi = null; draw(); } }, p.name || `Page ${i + 1}`)),
      h('button', { onclick: () => { deck.page.push({ name: `Page ${deck.page.length + 1}`, button: [] }); pi = deck.page.length - 1; bi = null; save('Page added'); } }, '+ Page'));
    next.append(tabs);

    // the grid, as the Car Thing lays it out
    const n = deck.cols * deck.rows;
    const grid = h('div', { class: 'deck-grid', style: { gridTemplateColumns: `repeat(${deck.cols}, 1fr)` } });
    const cells = [];
    // drag a button: onto another to swap, onto an empty spot to move it to the end
    const startDrag = (ev, i, el) => {
      if (ev.button !== 0) return;
      const x0 = ev.clientX, y0 = ev.clientY, r = el.getBoundingClientRect();
      let ghost = null, over = null;
      const move = (e) => {
        if (!ghost && Math.hypot(e.clientX - x0, e.clientY - y0) < 6) return;
        if (!ghost) {
          ghost = el.cloneNode(true);
          ghost.classList.add('deck-ghost');
          Object.assign(ghost.style, { width: r.width + 'px', height: r.height + 'px' });
          document.body.append(ghost);
          el.classList.add('dragging');
        }
        Object.assign(ghost.style, { left: e.clientX - (x0 - r.left) + 'px', top: e.clientY - (y0 - r.top) + 'px' });
        const hit = document.elementFromPoint(e.clientX, e.clientY);
        over = hit && hit.closest('.deck-btn');
        cells.forEach((c) => c.classList.toggle('drop', c === over && c !== el));
      };
      const up = () => {
        window.removeEventListener('pointermove', move);
        if (!ghost) return;
        ghost.remove();
        el.classList.remove('dragging');
        cells.forEach((c) => c.classList.remove('drop'));
        dragged = true;
        setTimeout(() => { dragged = false; }, 0);
        if (!over || over === el || !cells.includes(over)) return;
        let j = +over.dataset.i;
        if (j < pg.button.length) {
          [pg.button[i], pg.button[j]] = [pg.button[j], pg.button[i]];
        } else {
          const [m] = pg.button.splice(i, 1);
          pg.button.push(m);
          j = pg.button.length - 1;
        }
        bi = j;
        save('Moved');
      };
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up, { once: true });
    };
    for (let i = 0; i < n; i++) {
      const b = pg.button[i];
      const col = (b && b.color) || 'var(--accent)';
      const el = b
        ? h('div', { class: 'deck-btn' + (bi === i ? ' sel' : ''), style: { background: `color-mix(in srgb, ${col} 22%, var(--surface))` }, onclick: () => { if (dragged) return; bi = i; draw(); } },
          h('div', { class: 'g' }, b.glyph || (b.label || '').slice(0, 2).toUpperCase()), h('div', { class: 'l' }, b.label))
        : h('div', { class: 'deck-btn empty' + (bi === i ? ' sel' : ''), onclick: () => { if (dragged) return; pg.button.push({ label: 'New', glyph: '', color: '', action: 'keys', value: '' }); bi = pg.button.length - 1; draw(); } }, '+');
      el.dataset.i = String(i);
      if (b) el.addEventListener('pointerdown', (ev) => startDrag(ev, i, el));
      cells.push(el);
      grid.append(el);
    }
    next.append(h('div', { class: 'card' }, grid,
      h('div', { class: 'row', style: { marginTop: '10px' } },
        h('span', { class: 'small muted' }, `${pg.button.length} of ${n} buttons`),
        pg.button.length > n && h('span', { class: 'small', style: { color: 'var(--warn)' } }, `${pg.button.length - n} don’t fit: add a row or column`),
        h('span', { style: { marginLeft: 'auto' } }),
        deck.page.length > 1 && h('button', { class: 'danger', onclick: () => { deck.page.splice(pi, 1); pi = 0; bi = null; save('Page removed'); } }, 'Remove page'))));

    // the editor for the chosen button
    if (bi !== null && pg.button[bi]) {
      const b = pg.button[bi];
      const label = h('input', { type: 'text', value: b.label });
      const glyph = h('input', { type: 'text', value: b.glyph, placeholder: 'e.g. ▶ or MIC', style: { width: '110px' } });
      const action = h('select', {}, DECK_ACTIONS.map(([v, l]) => h('option', { value: v }, l)));
      action.value = b.action;
      const val = h('input', { type: 'text', value: b.value, style: { width: '320px' } });
      const hint = () => { const a = DECK_ACTIONS.find((x) => x[0] === action.value); val.placeholder = a ? a[2] : ''; val.disabled = action.value === 'mic'; };
      action.addEventListener('change', hint); hint();
      const pageName = h('input', { type: 'text', value: pg.name, style: { width: '160px' } });
      const colors = h('div', { class: 'swatches' }, DECK_COLORS.map((c) => h('div', { class: 'swatch' + ((b.color || '') === c ? ' on' : '') + (c ? '' : ' own'), style: c ? { background: c } : {}, onclick: () => { b.color = c; draw(); } }, c ? '' : 'Theme')));
      next.append(h('div', { class: 'card' }, h('h2', {}, 'Button'),
        h('div', { class: 'form-row' },
          h('label', {}, h('span', { class: 'small muted' }, 'Name'), label),
          h('label', {}, h('span', { class: 'small muted' }, 'On the button'), glyph),
          h('label', {}, h('span', { class: 'small muted' }, 'Does'), action),
          h('label', {}, h('span', { class: 'small muted' }, 'With'), val)),
        h('div', { style: { marginTop: '12px' } }, h('span', { class: 'small muted' }, 'Colour'), colors),
        h('div', { class: 'row', style: { marginTop: '14px' } },
          h('button', { class: 'primary', onclick: () => { Object.assign(b, { label: label.value, glyph: glyph.value, action: action.value, value: val.value }); pg.name = pageName.value || pg.name; save(); } }, 'Save'),
          h('button', { disabled: bi === 0, onclick: () => { [pg.button[bi - 1], pg.button[bi]] = [pg.button[bi], pg.button[bi - 1]]; bi -= 1; save('Moved'); } }, '← Earlier'),
          h('button', { disabled: bi >= pg.button.length - 1, onclick: () => { [pg.button[bi + 1], pg.button[bi]] = [pg.button[bi], pg.button[bi + 1]]; bi += 1; save('Moved'); } }, 'Later →'),
          h('button', { class: 'danger', onclick: () => { pg.button.splice(bi, 1); bi = null; save('Button removed'); } }, 'Remove'),
          h('label', { class: 'row', style: { marginLeft: 'auto' } }, h('span', { class: 'small muted' }, 'Page name'), pageName)),
        h('p', { class: 'small muted', style: { marginTop: '10px' } }, 'Shortcuts are pressed by perch-hub, which needs Accessibility (the same permission push-to-talk uses). Keys: cmd, option, ctrl, shift, letters, digits, f1–f12, space, return, tab, escape, delete, arrows (left, up…), backtick, backslash.')));
    }

    if (deck.presets.length) next.append(h('div', { class: 'card' }, h('h2', {}, 'App pages'),
      h('p', { class: 'small muted' }, deck.follow_apps ? 'While the Deck is showing, these replace your page when their app comes to the front, and step aside when it leaves.' : 'Off: switch on “Pages for the app in front” above.'),
      h('div', { class: 'chips' }, deck.presets.map(([name]) => h('span', { class: 'chip', style: { paddingRight: '12px' } }, name)))));
    body.replaceChildren(...next.childNodes);
  };
  draw();
};

// ------------------------------------------------------------------ standby
const FACES = [
  ['clock', 'Big clock', 'Hours and minutes on two cards, the date under them.'],
  ['album', 'Album art', 'The cover of what’s playing, in its colours. Shows only while music plays.'],
  ['weather', 'Weather', 'Now, today’s high and low, the next 12 hours. Needs your city below.'],
  ['photos', 'Photo frame', 'Slow pan and zoom over your photos. Needs photos below.'],
  ['analog', 'Analog clock', 'A watch face with a ticking second hand.'],
  ['words', 'Word clock', '“It’s twenty past nine.”'],
];

pages.privacy = async () => {
  main.append(h('h1', {}, 'Privacy'), h('p', { class: 'lede' },
    'Perch runs on this Mac and the Car Thing. There’s no Perch server and no account, and Perch collects nothing: no analytics, no crash reports, no tracking.'));
  const body = h('div', { class: 'stack' });
  main.append(body);
  const STATE = {
    granted: ['ok', 'Allowed'], off: ['warn', 'Off'], not_asked: ['', 'Not asked yet'], denied: ['err', 'Not allowed'],
    restricted: ['err', 'Blocked by a profile'], write_only: ['warn', 'Add only'], not_running: ['', 'Open the app to check'], checking: ['', 'Checking…'], unknown: ['', 'Can’t tell'],
  };
  const SVC = { on: ['accent', 'On'], off: ['', 'Off'], once: ['', 'Downloaded once'], on_use: ['', 'When you use it'] };
  const pill = ([cls, label]) => h('span', { class: 'pill' + (cls ? ' ' + cls : '') }, label);
  const draw = async () => {
    const p = await invoke('privacy').catch(() => null);
    if (!p) return;
    const next = h('div', {});
    // where things go
    next.append(h('div', { class: 'card' }, h('h2', {}, 'What stays here'),
      h('div', { class: 'status-row' }, h('span', { class: 'tick ok' }, '✓'), h('div', {}, h('b', {}, 'The Car Thing talks only to this Mac'), h('div', { class: 'small muted' }, 'Over the USB cable. It has no Wi-Fi and never reaches the internet itself.'))),
      h('div', { class: 'status-row' }, h('span', { class: 'tick' + (p.local_only ? ' ok' : '') }, p.local_only ? '✓' : '!'),
        h('div', {}, h('b', {}, p.local_only ? 'The hub only listens on this Mac' : 'The hub listens on your network'),
          h('div', { class: 'small muted' }, p.local_only ? `This app, the modules and your agents reach it at ${p.listen}. Nothing else on your network can.` : `hub.toml sets [api] bind = "${p.listen}", so other machines on your network can reach it. Set it back to 127.0.0.1 unless you need that.`))),
      h('div', { class: 'status-row' }, h('span', { class: 'tick ok' }, '✓'), h('div', {}, h('b', {}, 'Speech is turned into text on this Mac'), h('div', { class: 'small muted' }, 'With whisper.cpp. Recordings are deleted once they’re transcribed.'))),
      h('div', { class: 'status-row' }, h('span', { class: 'tick ok' }, '✓'), h('div', {}, h('b', {}, 'Your settings and keys stay in your home folder'), h('div', { class: 'small muted' }, '~/.config/perch, readable only by you. It also keeps what agents asked you and how you answered (for their Log on the Car Thing), and what just played (for the Jukebox look).'))),
      h('div', { class: 'status-row' }, h('span', { class: 'tick ok' }, '✓'), h('div', {}, h('b', {}, 'What other apps play is read from macOS'), h('div', { class: 'small muted' }, 'Now Playing for a browser tab or a podcast app asks the system on this Mac, the same as Control Center does, not the site or the app.')))));

    // outside services
    next.append(h('div', { class: 'card' }, h('h2', {}, 'Outside services, only when you turn them on'),
      h('p', { class: 'small muted' }, 'Everything Perch can reach on the internet. Each is off until you set it up.'),
      ...p.services.map((s) => h('div', { class: 'status-row' },
        h('span', { class: 'tick' + (s.state === 'on' ? ' ok' : '') }, s.state === 'on' ? '↗' : '·'),
        h('div', { style: { flex: '1', minWidth: '0' } }, h('b', {}, s.title), h('span', { class: 'small muted' }, ' · ' + s.host),
          h('div', { class: 'small' }, s.sends), s.note && h('div', { class: 'small muted' }, s.note)),
        pill(SVC[s.state] || SVC.off)))));

    // permissions
    const settings = (pane) => h('button', { class: 'mini', onclick: () => invoke('open', { target: pane }).catch(() => {}) }, 'Open in System Settings');
    next.append(h('div', { class: 'card' }, h('h2', {}, 'What macOS lets Perch do'),
      h('p', { class: 'small muted' }, p.hub
        ? 'These belong to perch-hub, the part that runs in the background. macOS asks the first time a feature needs one; Perch never needs them all.'
        : 'perch-hub isn’t running, so these can’t be read right now.'),
      ...p.permissions.map((q) => h('div', { class: 'status-row' },
        h('span', { class: 'tick' + (q.state === 'granted' ? ' ok' : '') }, q.state === 'granted' ? '✓' : '·'),
        h('div', { style: { flex: '1', minWidth: '0' } }, h('b', {}, q.title), h('div', { class: 'small muted' }, q.uses),
          q.apps.length > 0 && h('div', { class: 'chips', style: { marginTop: '6px' } },
            q.apps.map((a) => h('span', { class: 'small' }, a.name + ' ', pill(STATE[a.state] || STATE.unknown))))),
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '10px', flex: 'none' } },
          q.apps.length === 0 && pill(STATE[q.state] || STATE.unknown), settings(q.pane)))),
      h('p', { class: 'small muted', style: { marginTop: '10px' } }, 'Turned one on or off? Some only take effect once the hub restarts. ',
        h('button', { onclick: () => attempt(() => invoke('hub', { action: 'restart' }), 'Hub restarted').then(() => setTimeout(draw, 2500)) }, 'Restart the hub'))));
    body.replaceChildren(...next.childNodes);
  };
  await draw();
  every(6000, draw);
};

pages.standby = async () => {
  main.append(h('h1', {}, 'Standby'), h('p', { class: 'lede' },
    'Calm full-screen faces when nothing’s going on. The knob flips between them; any other button or a touch brings Perch back. Questions from agents still pop up.'));
  const body = h('div', { class: 'voice' });
  main.append(body);
  const draw = async () => {
    const [d, st] = await Promise.all([deviceSettings(), invoke('standby_state').catch(() => null)]);
    const next = h('div', { class: 'voice' });
    if (!d) {
      next.append(h('div', { class: 'card' }, h('p', {}, 'The Car Thing isn’t connected, so its standby settings can’t be read right now.')));
      body.replaceChildren(...next.childNodes);
      return;
    }
    const faces = (d.standby_faces && d.standby_faces.length ? d.standby_faces : FACES.map((f) => f[0]));
    const sel = (val, opts, fn) => { const s = h('select', {}, opts.map(([v, l]) => h('option', { value: v }, l))); s.value = String(val); s.addEventListener('change', () => fn(+s.value)); return s; };
    next.append(h('div', { class: 'card' }, h('h2', {}, 'When'),
      h('div', { class: 'spread', style: { margin: '6px 0' } }, h('div', {}, h('b', {}, 'After the Car Thing sits idle'), h('div', { class: 'small muted' }, 'No touch or button for this long.')),
        sel(d.standby_after_min || 0, [[0, 'Never'], [2, '2 min'], [5, '5 min'], [10, '10 min'], [15, '15 min'], [30, '30 min']], (v) => setDevice({ standby_after_min: v }, 'Saved'))),
      h('div', { class: 'divider' }),
      h('div', { class: 'spread', style: { margin: '6px 0' } }, h('div', {}, h('b', {}, 'While the Mac is locked'), h('div', { class: 'small muted' }, 'And back to work when you unlock it.')),
        sw(d.standby_locked !== false, (on) => setDevice({ standby_locked: on }, on ? 'Standby follows the Mac' : 'Off'))),
      h('div', { class: 'divider' }),
      h('div', { class: 'spread', style: { margin: '6px 0' } }, h('div', {}, h('b', {}, 'Change face'), h('div', { class: 'small muted' }, 'Or stay on one until you turn the knob.')),
        sel(d.standby_rotate_min || 0, [[0, 'Don’t'], [1, 'Every minute'], [5, 'Every 5 min'], [15, 'Every 15 min'], [60, 'Every hour']], (v) => setDevice({ standby_rotate_min: v }, 'Saved'))),
      h('p', { class: 'small muted', style: { marginTop: '8px' } }, 'You can also start it from the quick menu (Standby) or the Car Thing’s Settings.')));

    // faces: on/off and order, each with a preview
    const order = faces.concat(FACES.map((f) => f[0]).filter((f) => !faces.includes(f)));
    const list = h('div', { class: 'faces' });
    const save = (ids) => setDevice({ standby_faces: ids }, 'Faces saved').then(draw);
    order.forEach((id, i) => {
      const meta = FACES.find((f) => f[0] === id) || [id, id, ''];
      const on = faces.includes(id);
      const img = h('img', { alt: '' });
      invoke('standby_preview', { face: id }).then((src) => (img.src = src)).catch(() => {});
      list.append(h('div', { class: 'face' + (on ? '' : ' off') }, img,
        h('div', { class: 'spread' }, h('b', {}, meta[1]), sw(on, (v) => save(v ? faces.concat([id]) : faces.filter((x) => x !== id).length ? faces.filter((x) => x !== id) : faces))),
        h('div', { class: 'small muted' }, meta[2]),
        on && h('div', { class: 'face-order' },
          h('button', { disabled: faces.indexOf(id) === 0, onclick: () => { const f = faces.slice(); const k = f.indexOf(id); [f[k - 1], f[k]] = [f[k], f[k - 1]]; save(f); } }, '← Earlier'),
          h('button', { disabled: faces.indexOf(id) === faces.length - 1, onclick: () => { const f = faces.slice(); const k = f.indexOf(id); [f[k + 1], f[k]] = [f[k], f[k + 1]]; save(f); } }, 'Later →'))));
    });
    next.append(h('div', { class: 'card' }, h('h2', {}, 'Faces'), h('p', { class: 'small muted' }, 'In the order the knob goes through them. Faces with nothing to show are skipped.'), list));

    if (st) {
      const city = h('input', { type: 'text', value: st.city, placeholder: 'e.g. Zürich', style: { width: '220px' } });
      next.append(h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'Weather'), st.module_running ? pill('running', 'ok') : st.module_on ? pill('starting…') : pill('off')),
        h('div', { class: 'form-row' }, h('label', {}, h('span', { class: 'small muted' }, 'City'), city),
          h('button', { class: 'primary', onclick: () => attempt(() => invoke('set_weather_city', { city: city.value }), 'Saved; the hub restarts').then(() => setTimeout(draw, 3000)) }, 'Save')),
        h('p', { class: 'small muted' }, 'From Open-Meteo, every 15 minutes. No account.')));

      const fileIn = h('input', { type: 'file', accept: 'image/*', multiple: true, style: { display: 'none' } });
      fileIn.addEventListener('change', async () => {
        for (const f of fileIn.files) {
          const buf = new Uint8Array(await f.arrayBuffer());
          let bin = '';
          for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
          await attempt(() => invoke('photo_add', { path: null, name: f.name, data: btoa(bin) }), `Added ${f.name}`);
        }
        draw();
      });
      const drop = h('div', { class: 'card drop' }, h('div', { class: 'spread' }, h('h2', {}, 'Photos'), pill(`${st.photos} photo${st.photos === 1 ? '' : 's'}`, st.photos ? 'ok' : '')),
        h('p', {}, 'Drop photos here, or put them in the folder. Up to 12 at a time go to the Car Thing, a fresh set every hour.'),
        h('div', { class: 'row' }, fileIn, h('button', { onclick: () => fileIn.click() }, 'Choose photos…'),
          h('button', { onclick: () => attempt(() => invoke('open_photos')) }, 'Open the folder'), h('span', { class: 'small muted' }, st.photos_dir)),
        !st.module_on && h('p', { class: 'small', style: { color: 'var(--warn)' } }, 'Weather and photos come from the Standby module: saving a city switches it on.'));
      next.append(drop);

      // which photos, in what order: the first is the one the frame opens with
      const pics = await invoke('photo_list').catch(() => []);
      if (pics.length) {
        const grid = h('div', { class: 'photos' });
        const save = (list) => attempt(() => invoke('photo_arrange', { order: list.map((x) => x.name), off: list.filter((x) => !x.on).map((x) => x.name) }), 'Saved: the Car Thing gets them in this order').then(draw);
        const onFirst = pics.findIndex((x) => x.on);
        pics.forEach((ph, i) => {
          const move = (to) => { const l = pics.slice(); const [x] = l.splice(i, 1); l.splice(Math.max(0, Math.min(l.length, to)), 0, x); save(l); };
          grid.append(h('div', { class: 'photo' + (ph.on ? '' : ' off') + (i === onFirst ? ' first' : '') },
            h('div', { class: 'pic', style: { backgroundImage: `url(${ph.thumb})` }, title: ph.name, onclick: () => { const l = pics.slice(); l[i] = Object.assign({}, ph, { on: !ph.on }); save(l); } },
              ph.on ? h('span', { class: 'num' }, String(pics.slice(0, i + 1).filter((x) => x.on).length)) : h('span', { class: 'num off' }, 'off')),
            h('div', { class: 'row' },
              h('button', { class: 'mini', disabled: i === 0, title: 'Make it the first', onclick: () => move(0) }, '⇤'),
              h('button', { class: 'mini', disabled: i === 0, title: 'Earlier', onclick: () => move(i - 1) }, '←'),
              h('button', { class: 'mini', disabled: i === pics.length - 1, title: 'Later', onclick: () => move(i + 1) }, '→'))));
        });
        next.append(h('div', { class: 'card' }, h('div', { class: 'spread' }, h('h2', {}, 'In the frame'),
          h('span', { class: 'small muted' }, `${pics.filter((x) => x.on).length} of ${pics.length} on`)),
          h('p', { class: 'small muted' }, 'Click a photo to take it out of the frame or put it back. The first one is where the frame starts (and what the preview shows); with more than 12, the next 12 come in each hour.'),
          grid));
      }
      dropHandler = async (ev, p) => {
        if (ev === 'tauri://drag-enter') drop.classList.add('hot');
        else if (ev === 'tauri://drag-leave') drop.classList.remove('hot');
        else {
          drop.classList.remove('hot');
          for (const path of (p.paths || [])) await attempt(() => invoke('photo_add', { path, name: null, data: null }), 'Photo added');
          draw();
        }
      };
    }
    body.replaceChildren(...next.childNodes);
  };
  await draw();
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
    // how banners look on the Car Thing, and a sound on the Mac for them
    if (d) {
      const b = {
        size: d.banner_size || 'standard', text: d.banner_text || 100, secs: d.banner_secs || 0, opacity: d.banner_opacity || 98,
        font: d.banner_font || 'theme', colors: d.banner_colors || 'theme',
      };
      const set = (patch, msg) => setDevice(patch, msg).then(() => setTimeout(draw, 300));
      const choice = (value, opts, onchange) => {
        const el = h('select', {}, opts.map(([v, label]) => h('option', { value: v }, label)));
        el.value = String(value);
        el.addEventListener('change', () => onchange(el.value));
        return el;
      };
      const slider = (value, min, max, stepv, fmt, onchange) => {
        const out = h('span', { class: 'small muted', style: { minWidth: '44px', textAlign: 'right' } }, fmt(value));
        const r = h('input', { type: 'range', min, max, step: stepv, value, style: { width: '150px' } });
        r.addEventListener('input', () => { out.textContent = fmt(Number(r.value)); });
        r.addEventListener('change', () => onchange(Number(r.value)));
        return h('div', { class: 'row', style: { gap: '8px', flexWrap: 'nowrap' } }, r, out);
      };
      const row = (label, note, control) => h('div', { class: 'spread', style: { margin: '10px 0' } },
        h('div', {}, h('b', {}, label), note ? h('div', { class: 'small muted' }, note) : null), control);
      box.append(h('div', { class: 'card', style: { gridColumn: '1 / -1' } }, h('h2', {}, 'How banners look'),
        h('p', { class: 'small muted' }, 'On the Car Thing. Everything starts from the theme; change what helps you read them.'),
        row('Text size', 'Bigger text makes the banner taller.', slider(b.text, 80, 180, 10, (v) => v + '%', (v) => set({ banner_text: v }, `Banner text ${v}%`))),
        row('Size', null, choice(b.size, [['compact', 'Compact: one line'], ['standard', 'Standard: title and a line'], ['large', 'Large: the whole message']], (v) => set({ banner_size: v }, 'Banner size changed'))),
        row('Stays for', 'Some senders ask for longer; this overrides them.', choice(b.secs, [['0', 'As long as it asks (5 s)'], ['3', '3 seconds'], ['5', '5 seconds'], ['8', '8 seconds'], ['12', '12 seconds'], ['20', '20 seconds'], ['30', '30 seconds']], (v) => set({ banner_secs: Number(v) }, 'Banner time changed'))),
        row('See-through', 'How much of the screen shows behind it.', slider(100 - b.opacity, 0, 60, 5, (v) => (v ? v + '%' : 'solid'), (v) => set({ banner_opacity: 100 - v }, v ? `Banners ${v}% see-through` : 'Banners solid'))),
        row('Typeface', null, choice(b.font, [['theme', 'The theme’s'], ['rounded', 'Rounded (Figtree)'], ['inter', 'Clean (Inter)'], ['manrope', 'Soft (Manrope)'], ['condensed', 'Condensed (Oswald)'], ['serif', 'Serif'], ['mono', 'Monospace'], ['pixel', 'Pixel (VT323)']], (v) => set({ banner_font: v }, 'Banner typeface changed'))),
        row('Colours', null, choice(b.colors, [['theme', 'The theme’s'], ['dark', 'Always dark'], ['light', 'Always light'], ['tone', 'The notification’s colour']], (v) => set({ banner_colors: v }, 'Banner colours changed'))),
        h('div', { class: 'row', style: { marginTop: '12px' } },
          h('button', { class: 'primary', onclick: () => attempt(() => invoke('test_notify'), 'Sent: look at the Car Thing') }, 'Show a test banner'),
          h('button', { onclick: () => set({ banner_size: 'standard', banner_text: 100, banner_secs: 0, banner_opacity: 98, banner_font: 'theme', banner_colors: 'theme' }, 'Banners back to the theme’s') }, 'Back to the theme’s'))));
    }
    {
      const sounds = (n.sounds && n.sounds.length) ? n.sounds : ['Glass'];
      const name = h('select', {}, sounds.map((x) => h('option', { value: x }, x)));
      name.value = n.sound_name || 'Glass';
      name.addEventListener('change', () => { invoke('play_sound', { name: name.value }).catch(() => {}); saveHub({ sound_name: name.value }, `Sound: ${name.value}`); });
      const mode = h('select', {}, h('option', { value: 'off' }, 'Off'), h('option', { value: 'reminders' }, 'Perch’s reminders'), h('option', { value: 'all' }, 'Every banner'));
      mode.value = n.sound || 'off';
      mode.addEventListener('change', () => saveHub({ sound: mode.value }, mode.value === 'off' ? 'No sound' : mode.value === 'all' ? 'A sound for every banner' : 'A sound for Perch’s reminders'));
      box.append(h('div', { class: 'card' }, h('h2', {}, 'Sound'),
        h('p', { class: 'small muted' }, 'The Car Thing has no speaker, so the Mac plays it. Perch’s reminders are stand up, water, look away, focus blocks and the day’s wrap-up. Nothing plays in Do not disturb.'),
        h('div', { class: 'spread', style: { margin: '10px 0' } }, h('b', {}, 'Play a sound for'), mode),
        h('div', { class: 'spread', style: { margin: '10px 0' } }, h('b', {}, 'Which sound'),
          h('div', { class: 'row' }, name, h('button', { class: 'mini', onclick: () => invoke('play_sound', { name: name.value }).catch((e) => toast(String(e), true)) }, 'Play')))));
    }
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

async function skinsSection(root) {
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
  root.append(h('h2', { class: 'section' }, 'Retro player skins'), h('p', { class: 'lede' }, 'The retro player can wear a classic Winamp 2.x skin (.wsz). The window stays left of the knob, with big touch buttons underneath.'), drop, grid);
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
}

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
