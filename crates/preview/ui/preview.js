// Bek Preview's page: the app's screen, live from the preview's API, with
// taps, scrolling and typing sent back to it; and its elements, its log
// and its store beside it. Text from the app is only ever set as text.
'use strict';

/** How far a finger moves, in the page's pixels, before it drags: the phone's. */
const SLOP = 8;
/** How many lines the log keeps on the page. */
const LOG_KEPT = 2000;
/** A wheel's line, in pixels, for a wheel that counts lines. */
const WHEEL_LINE = 16;

/** How far a wheel goes, in pixels, for two fingers 2.7 times as far apart. */
const WHEEL_PINCH = 300;

const $ = (id) => document.getElementById(id);
const ui = {
  status: $('status'), title: $('title'), timing: $('timing'),
  reload: $('reload'), reset: $('reset'), share: $('share'), inspect: $('inspect'), theme: $('theme'),
  locale: $('locale'), size: $('size'), fixedTime: $('fixed-time'), zoom: $('zoom'),
  textSize: $('text-size'),
  stage: $('stage'), clock: $('clock'), screen: $('screen'), picture: $('picture'),
  hovered: $('hovered'), picked: $('picked'), failure: $('failure'), back: $('back'),
  tree: $('tree'), details: $('details'), lines: $('lines'), logCount: $('log-count'),
  stored: $('stored'), clearLog: $('clear-log'),
};

/** What the preview said last, the page's nodes, and what the person picked. */
let state = null;
let nodes = [];
let pickedId = null;
let inspecting = false;
let lastLine = 0;

// Actions go one after another, in the order they were made.
let queue = Promise.resolve();

function act(path, body) {
  queue = queue.then(() => send(path, body)).catch(() => {});
  return queue;
}

async function send(path, body) {
  const response = await fetch(path, { method: 'POST', body });
  if (response.ok) {
    show(await response.json());
  } else {
    say(`${path}: ${await response.text()}`);
  }
}

/** Follows the preview: each new version, as soon as it is there. */
async function follow() {
  let after = 0;
  for (;;) {
    try {
      const response = await fetch(`/api/state?after=${after}`);
      const next = await response.json();
      after = next.version;
      show(next);
    } catch {
      ui.status.className = 'status offline';
      ui.status.title = 'The preview is not answering';
      await new Promise((resolve) => setTimeout(resolve, 1000));
      after = 0;
    }
  }
}

function show(next) {
  if (state && next.version < state.version) return;
  const before = state;
  state = next;
  showIdentity(next);
  showSettings(next.settings);
  ui.failure.hidden = next.running;
  ui.failure.textContent = next.error ?? '';
  if (!before || next.screen !== before.screen || sizeChanged(before, next)) {
    ui.picture.src = `/api/screen.png?v=${next.screen}`;
  }
  if (!before || next.version !== before.version) {
    loadTree();
    loadStore();
  }
  if (next.last_log > lastLine) loadLog();
  fit();
}

function sizeChanged(before, next) {
  return before.settings.width !== next.settings.width
    || before.settings.height !== next.settings.height;
}

function showIdentity(next) {
  ui.title.textContent = next.app.title;
  document.title = `${next.app.title} · Bek Preview`;
  ui.status.className = next.running ? 'status' : 'status stopped';
  ui.status.title = next.running ? 'Running' : 'Stopped';
  const { start, update, draw } = next.timing;
  ui.timing.textContent =
    `start ${start.toFixed(0)} ms · update ${update.toFixed(1)} ms · draw ${draw.toFixed(1)} ms`;
}

function showSettings(settings) {
  ui.theme.setAttribute('aria-pressed', String(settings.dark));
  ui.locale.value = settings.locale;
  const textSize = String(settings.text_size);
  if (![...ui.textSize.options].some((option) => option.value === textSize)) {
    ui.textSize.add(new Option(`${textSize}%`, textSize));
  }
  ui.textSize.value = textSize;
  const size = `${settings.width}x${settings.height}`;
  if (![...ui.size.options].some((option) => option.value === size)) {
    ui.size.add(new Option(`${settings.width} × ${settings.height}`, size));
  }
  ui.size.value = size;
  ui.fixedTime.checked = settings.fixed_time;
  ui.clock.textContent = settings.fixed_time ? '12:00' : clockNow();
}

function clockNow() {
  return new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
}

// The screen's size: fitted to the stage, or zoomed as chosen.

function fit() {
  if (!state) return;
  const { width, height } = state.settings;
  let scale = Number(ui.zoom.value);
  if (ui.zoom.value === 'fit') {
    const room = ui.stage.getBoundingClientRect();
    const bars = 28 + 36 + 20 + 60;
    scale = Math.min(1, (room.height - bars - 40) / height, (room.width - 40) / width);
  }
  ui.picture.style.width = `${Math.max(1, width * scale)}px`;
  ui.picture.style.height = `${Math.max(1, height * scale)}px`;
  place(ui.picked, nodes.find((node) => node.id === pickedId));
}

/** A place on the screen as a place on the page. */
function onPage(event) {
  const box = ui.picture.getBoundingClientRect();
  const scale = state.settings.width / box.width;
  return { x: (event.clientX - box.left) * scale, y: (event.clientY - box.top) * scale };
}

// Touches: a press that does not move is a tap; one that moves drags,
// which scrolls what is under it or swipes it sideways, and is lifted. What
// listens for a finger has it from the press on, told of its every move. The
// wheel turned with Ctrl held, as a touchpad's two fingers come, is a pinch.

let press = null;
const scrolling = { x: 0, y: 0, dx: 0, dy: 0, sending: false };
const dragging = { x: 0, y: 0, dx: 0, dy: 0, sending: false, lifted: false };

ui.screen.addEventListener('pointerdown', (event) => {
  if (event.button !== 0 || !state) return;
  ui.screen.focus();
  ui.screen.setPointerCapture(event.pointerId);
  const at = onPage(event);
  press = { start: at, last: at, dragging: false };
  if (!inspecting) act(`/api/press?x=${at.x.toFixed(1)}&y=${at.y.toFixed(1)}`);
  event.preventDefault();
});

ui.screen.addEventListener('pointermove', (event) => {
  if (!state) return;
  const at = onPage(event);
  if (inspecting && !press) place(ui.hovered, nodeAt(at));
  if (!press) return;
  const slop = state.finger ? 0 : SLOP;
  if (!press.dragging && Math.hypot(at.x - press.start.x, at.y - press.start.y) > slop) {
    press.dragging = true;
    // The first move is from where the finger was put down.
    press.last = press.start;
  }
  if (press.dragging && !inspecting) {
    dragBy(at, at.x - press.last.x, at.y - press.last.y);
  }
  press.last = at;
});

ui.screen.addEventListener('pointerup', async (event) => {
  if (!press) return;
  const at = onPage(event);
  const moved = press.dragging;
  press = null;
  if (inspecting) {
    if (!moved) pick(nodeAt(at));
    return;
  }
  // Whether the press was taken is known once it is answered.
  await queue;
  if (moved || state.finger) {
    dragging.lifted = true;
    sendDrag();
  } else {
    act(`/api/tap?x=${at.x.toFixed(1)}&y=${at.y.toFixed(1)}`);
  }
});

ui.screen.addEventListener('pointerleave', () => place(ui.hovered, null));

ui.screen.addEventListener('wheel', (event) => {
  if (!state) return;
  event.preventDefault();
  if (event.ctrlKey) {
    const { x, y } = onPage(event);
    const scale = Math.exp(-event.deltaY / WHEEL_PINCH);
    act(`/api/pinch?x=${x.toFixed(1)}&y=${y.toFixed(1)}&scale=${scale.toFixed(4)}`);
    return;
  }
  const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? WHEEL_LINE : 1;
  scrollBy(onPage(event), event.deltaX * unit, event.deltaY * unit);
}, { passive: false });

/** Scrolling gathered while the last of it is on its way, then sent at once. */
function scrollBy(at, dx, dy) {
  scrolling.x = at.x;
  scrolling.y = at.y;
  scrolling.dx += dx;
  scrolling.dy += dy;
  sendScroll();
}

/** A finger's moves gathered while the last of them is on its way, then
 * sent at once; its lifting sent after them. */
function dragBy(at, dx, dy) {
  dragging.x = at.x;
  dragging.y = at.y;
  dragging.dx += dx;
  dragging.dy += dy;
  sendDrag();
}

async function sendDrag() {
  if (dragging.sending) return;
  dragging.sending = true;
  if (dragging.dx !== 0 || dragging.dy !== 0) {
    const { x, y, dx, dy } = dragging;
    dragging.dx = 0;
    dragging.dy = 0;
    await act(`/api/drag?x=${x.toFixed(1)}&y=${y.toFixed(1)}&dx=${dx.toFixed(1)}&dy=${dy.toFixed(1)}`);
  } else if (dragging.lifted) {
    dragging.lifted = false;
    await act('/api/release');
  }
  dragging.sending = false;
  if (dragging.dx !== 0 || dragging.dy !== 0 || dragging.lifted) sendDrag();
}

async function sendScroll() {
  if (scrolling.sending || (scrolling.dx === 0 && scrolling.dy === 0)) return;
  scrolling.sending = true;
  const { x, y, dx, dy } = scrolling;
  scrolling.dx = 0;
  scrolling.dy = 0;
  await act(`/api/scroll?x=${x.toFixed(1)}&y=${y.toFixed(1)}&dx=${dx.toFixed(1)}&dy=${dy.toFixed(1)}`);
  scrolling.sending = false;
  sendScroll();
}

// Keys: letters typed into the field in focus where its caret is; Backspace,
// Enter, those that move the caret (with Shift, selecting), and Esc for Back.

const moves = { ArrowLeft: 'left', ArrowRight: 'right', Home: 'start', End: 'end' };

ui.screen.addEventListener('keydown', (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.key === 'Escape') act('/api/back');
  else if (event.key === 'Backspace') act('/api/key?name=backspace');
  else if (event.key === 'Enter') act('/api/key?name=enter');
  else if (moves[event.key]) {
    act(`/api/key?name=${encodeURIComponent((event.shiftKey ? 'shift+' : '') + moves[event.key])}`);
  } else if (event.key.length === 1) act('/api/type', event.key);
  else return;
  event.preventDefault();
});

ui.screen.addEventListener('paste', (event) => {
  const text = event.clipboardData?.getData('text') ?? '';
  if (text) act('/api/type', text);
  event.preventDefault();
});

// The toolbar.

ui.back.addEventListener('click', () => act('/api/back'));
ui.reload.addEventListener('click', () => act('/api/reload'));
ui.reset.addEventListener('click', () => {
  if (confirm('Start the app again with its store emptied?')) act('/api/reset');
});
ui.share.addEventListener('click', () => act('/api/share'));
ui.theme.addEventListener('click', () => setting('dark', String(!state.settings.dark)));
ui.locale.addEventListener('change', () => setting('locale', ui.locale.value));
ui.size.addEventListener('change', () => setting('size', ui.size.value));
ui.textSize.addEventListener('change', () => setting('text_size', ui.textSize.value));
ui.fixedTime.addEventListener('change', () => setting('fixed_time', String(ui.fixedTime.checked)));
ui.zoom.addEventListener('change', fit);
window.addEventListener('resize', fit);

ui.inspect.addEventListener('click', () => {
  inspecting = !inspecting;
  ui.inspect.setAttribute('aria-pressed', String(inspecting));
  ui.screen.classList.toggle('inspecting', inspecting);
  if (!inspecting) place(ui.hovered, null);
});

function setting(name, value) {
  act(`/api/settings?${name}=${encodeURIComponent(value)}`);
}

for (const tab of document.querySelectorAll('.tabs button')) {
  tab.addEventListener('click', () => {
    for (const other of document.querySelectorAll('.tabs button, .panel')) {
      other.classList.remove('active');
    }
    tab.classList.add('active');
    $(tab.dataset.tab).classList.add('active');
  });
}

// The elements: the tree, the one picked, and their boxes on the screen.

async function loadTree() {
  nodes = await (await fetch('/api/tree')).json();
  ui.tree.replaceChildren(...nodes.filter(shown).map(row));
  const picked = nodes.find((node) => node.id === pickedId);
  place(ui.picked, picked);
  showDetails(picked);
}

/** Whether a node is listed: text that is only spaces is not. */
function shown(node) {
  return node.kind === 'element' || node.text.trim() !== '';
}

function row(node) {
  const line = document.createElement('div');
  line.className = node.id === pickedId ? 'row picked' : 'row';
  line.style.paddingLeft = `${8 + node.depth * 14}px`;
  if (node.kind === 'element') {
    line.append(...opening(node));
    for (const listener of node.listeners) line.append(span('listener', listener));
  } else {
    line.append(span('text', JSON.stringify(node.text)));
  }
  line.addEventListener('click', () => pick(node));
  line.addEventListener('mouseenter', () => place(ui.hovered, node));
  line.addEventListener('mouseleave', () => place(ui.hovered, null));
  return line;
}

/** `<div id="main" class="card">`, coloured as a browser's tools colour it. */
function opening(node) {
  const parts = [span('tag', `<${node.tag}`)];
  const attributes = [...node.attributes];
  if (node.classes.length > 0) attributes.push(['class', node.classes.join(' ')]);
  for (const [name, value] of attributes) {
    parts.push(span('attribute', ` ${name}`), document.createTextNode('='));
    parts.push(span('value', JSON.stringify(value)));
  }
  parts.push(span('tag', '>'));
  return parts;
}

function span(kind, text) {
  const element = document.createElement('span');
  element.className = kind;
  element.textContent = text;
  return element;
}

/** The deepest element whose box holds a place; the last drawn of equals. */
function nodeAt(at) {
  let found = null;
  for (const node of nodes) {
    if (node.kind !== 'element' || !node.rect) continue;
    const [x, y, width, height] = node.rect;
    const inside = at.x >= x && at.y >= y && at.x < x + width && at.y < y + height;
    if (inside && (!found || node.depth >= found.depth)) found = node;
  }
  return found;
}

function pick(node) {
  pickedId = node ? node.id : null;
  for (const line of ui.tree.children) line.classList.remove('picked');
  const index = nodes.filter(shown).indexOf(node);
  ui.tree.children[index]?.classList.add('picked');
  ui.tree.children[index]?.scrollIntoView({ block: 'nearest' });
  place(ui.picked, node);
  showDetails(node);
}

/** A highlight over a node's box on the screen, or hidden. */
function place(highlight, node) {
  if (!node?.rect || !state) {
    highlight.hidden = true;
    return;
  }
  const scale = ui.picture.getBoundingClientRect().width / state.settings.width;
  const [x, y, width, height] = node.rect;
  Object.assign(highlight.style, {
    left: `${x * scale}px`, top: `${y * scale}px`,
    width: `${width * scale}px`, height: `${height * scale}px`,
  });
  highlight.hidden = false;
}

function showDetails(node) {
  if (!node) {
    const empty = document.createElement('p');
    empty.className = 'empty';
    empty.textContent = 'Pick an element on the screen or in the tree.';
    ui.details.replaceChildren(empty);
    return;
  }
  const title = document.createElement('h3');
  title.append(...(node.kind === 'element' ? opening(node) : [span('text', 'text')]));
  const facts = document.createElement('dl');
  const fact = (name, value) => facts.append(term('dt', name), term('dd', value));
  fact('node', `#${node.id}`);
  if (node.rect) {
    const [x, y, width, height] = node.rect.map((side) => Math.round(side * 10) / 10);
    fact('box', `${x}, ${y} — ${width} × ${height}`);
  }
  if (node.kind === 'text') fact('text', JSON.stringify(node.text));
  if (node.value != null) fact('value', JSON.stringify(node.value));
  if (node.focused) fact('focus', 'yes');
  if (node.listeners?.length) fact('listens', node.listeners.join(', '));
  for (const declaration of (node.style || '').split('; ').filter(Boolean)) {
    const [property, ...value] = declaration.split(': ');
    fact(property, value.join(': '));
  }
  ui.details.replaceChildren(title, facts);
}

function term(kind, text) {
  const element = document.createElement(kind);
  element.textContent = text;
  return element;
}

// The log and the store.

async function loadLog() {
  const lines = await (await fetch(`/api/logs?after=${lastLine}`)).json();
  const atBottom = ui.lines.scrollTop + ui.lines.clientHeight >= ui.lines.scrollHeight - 4;
  for (const line of lines) {
    if (line.number <= lastLine) continue;
    lastLine = line.number;
    const element = document.createElement('div');
    element.className = `line ${line.source}`;
    const time = document.createElement('time');
    time.textContent = `${(line.millis / 1000).toFixed(1)}s`;
    element.append(time, document.createTextNode(line.text));
    ui.lines.append(element);
  }
  while (ui.lines.children.length > LOG_KEPT) ui.lines.firstChild.remove();
  ui.logCount.textContent = ui.lines.children.length ? String(ui.lines.children.length) : '';
  if (atBottom) ui.lines.scrollTop = ui.lines.scrollHeight;
}

/** Something the preview refused, in the log. */
function say(text) {
  const element = document.createElement('div');
  element.className = 'line preview';
  element.textContent = text;
  ui.lines.append(element);
}

ui.clearLog.addEventListener('click', () => {
  ui.lines.replaceChildren();
  ui.logCount.textContent = '';
});

async function loadStore() {
  const stored = await (await fetch('/api/store')).json();
  const head = document.createElement('tr');
  head.append(term('th', 'key'), term('th', 'value'));
  const rows = stored.map(([key, value]) => {
    const line = document.createElement('tr');
    line.append(term('td', key), term('td', value));
    return line;
  });
  ui.stored.replaceChildren(head, ...rows);
}

follow();
