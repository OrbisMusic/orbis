const $ = (id) => document.getElementById(id);
let token = localStorage.getItem('orbis_token') || '';
let ws = null;
let curDuration = 1;
let lastTrackId = '';
let coverBlobUrl = '';
let queueIds = [];
let queueSlot = 0;
let upNextKey = '';
let searchTimer = 0;
let isPlaying = false;
const UP_NEXT = 30;

// Builds one list row from text nodes only (titles come from file tags; never parse them as HTML).
function row(title, sub, buttons, onTap) {
  const li = document.createElement('li');
  const txt = document.createElement('div');
  txt.className = 'txt';
  const t = document.createElement('div'); t.className = 't'; t.textContent = title;
  const s = document.createElement('div'); s.className = 's'; s.textContent = sub;
  txt.append(t, s);
  li.append(txt);
  for (const [label, fn] of buttons) {
    const b = document.createElement('button');
    b.textContent = label;
    b.onclick = (e) => { e.stopPropagation(); fn(); };
    li.append(b);
  }
  if (onTap) { li.classList.add('tap'); li.onclick = onTap; }
  return li;
}

function emptyRow(text) {
  const li = document.createElement('li');
  li.className = 'empty';
  li.textContent = text;
  return li;
}

function renderResults(hits) {
  if (!$('search').value.trim()) return; // a late answer after the box was cleared
  const tracks = hits.filter((h) => h.kind === 'Track');
  const list = $('results');
  list.replaceChildren(...(tracks.length ? tracks.map((h) => row(h.title, h.subtitle, [
    ['▶', () => send({ cmd: 'play_track', track_id: h.id, policy: 'InterruptCurrent' })],
    // While paused, play_track would start this track; enqueue_track only adds it.
    ['+', () => send(isPlaying ? { cmd: 'play_track', track_id: h.id, policy: 'EnqueueNext' } : { cmd: 'enqueue_track', track_id: h.id })],
  ])) : [emptyRow($('search').value.trim() ? 'No matches' : '')]));
}

function renderUpNext(tracks) {
  const byId = new Map(tracks.map((t) => [t.id, t]));
  const ids = queueIds.slice(queueSlot + 1, queueSlot + 1 + UP_NEXT);
  const rows = ids.filter((id) => byId.has(id)).map((id) => {
    const t = byId.get(id);
    // Jump inside the core's own queue: sending the phone's copy back could undo edits made on the Mac.
    return row(t.title, t.artist, [], () => send({ cmd: 'play_track', track_id: id, policy: 'InterruptCurrent' }));
  });
  $('upnext').replaceChildren(...(rows.length ? rows : [emptyRow('Nothing queued')]));
}

function refreshUpNext(s) {
  queueIds = s.queue_ids || [];
  queueSlot = s.slot || 0;
  const ids = queueIds.slice(queueSlot + 1, queueSlot + 1 + UP_NEXT);
  const key = ids.join('\n');
  if (key === upNextKey) return;
  upNextKey = key;
  if (ids.length) send({ cmd: 'get_tracks', track_ids: ids }); else renderUpNext([]);
}

function consumeUrlPin() {
  const hashParams = new URLSearchParams(location.hash.replace(/^#/, ''));
  const queryParams = new URLSearchParams(location.search);
  const pin = hashParams.get('pin') || queryParams.get('pin');
  if (pin) {
    $('pin-input').value = pin.trim();
    history.replaceState(null, '', location.pathname);
  }
}

function resetToPair(errMsg) {
  token = '';
  localStorage.removeItem('orbis_token');
  $('ctrl-view').classList.add('hidden');
  $('pair-view').classList.remove('hidden');
  $('pair-err').textContent = errMsg || '';
}

async function pair() {
  $('pair-err').textContent = '';
  const res = await fetch('/api/pair', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ pin: $('pin-input').value.trim(), device_name: $('dev-name').value.trim() }),
  });
  const data = await res.json();
  if (!res.ok) { $('pair-err').textContent = data.error || 'Pairing failed'; return; }
  token = data.token;
  localStorage.setItem('orbis_token', token);
  connect();
}

function send(cmd) {
  if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(cmd));
}

async function loadCover(trackId) {
  const cov = $('cover');
  try {
    const res = await fetch('/api/cover', { headers: { Authorization: `Bearer ${token}` } });
    if (!res.ok) { cov.classList.add('hidden'); return; }
    const blob = await res.blob();
    if (trackId !== lastTrackId) return;
    if (coverBlobUrl) URL.revokeObjectURL(coverBlobUrl);
    coverBlobUrl = URL.createObjectURL(blob);
    cov.onload = () => cov.classList.remove('hidden');
    cov.onerror = () => cov.classList.add('hidden');
    cov.src = coverBlobUrl;
  } catch {
    cov.classList.add('hidden');
  }
}

function renderSnap(s) {
  $('title').textContent = s.current_track ? s.current_track.title : 'Orbis Ready';
  $('artist').textContent = s.current_track ? `${s.current_track.artist} · ${s.current_track.format}` : 'Select a track';
  if (s.current_track && s.current_track.id !== lastTrackId) {
    lastTrackId = s.current_track.id;
    loadCover(lastTrackId);
  }
  isPlaying = !!s.playing;
  $('toggle').textContent = s.playing ? 'Pause' : 'Play';
  $('vol').value = s.volume;
  $('vol-v').textContent = `${s.volume}%`;
  curDuration = s.current_track ? Math.max(1, s.current_track.duration) : 1;
  $('seek').value = Math.min(100, Math.round((s.elapsed / curDuration) * 100));
  $('tier').textContent = s.ledger ? s.dsp.preset_name.toUpperCase() : 'CONNECTED';
  refreshUpNext(s);
}

async function connect() {
  if (!token) return;
  let ticket = '';
  try {
    const res = await fetch('/api/ws-ticket', { method: 'POST', headers: { Authorization: `Bearer ${token}` } });
    if (res.status === 401) { resetToPair('Session revoked or unauthorized. Please pair again.'); return; }
    if (!res.ok) { setTimeout(connect, 1500); return; }
    ticket = (await res.json()).ticket || '';
  } catch {
    setTimeout(connect, 1500);
    return;
  }
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  ws = new WebSocket(`${proto}//${location.host}/ws?ticket=${encodeURIComponent(ticket)}`);
  ws.onopen = () => {
    $('pair-view').classList.add('hidden');
    $('ctrl-view').classList.remove('hidden');
    upNextKey = '';
    send({ cmd: 'get_snapshot' });
  };
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.status === 'snapshot') renderSnap(msg.data);
    if (msg.status === 'search') renderResults(msg.data);
    if (msg.status === 'tracks') renderUpNext(msg.data);
    if (msg.event === 'state_changed') renderSnap(msg);
    if (msg.event === 'meter_updated') {
      $('vu-l').style.width = `${Math.min(100, Math.round(Math.sqrt(msg.peak_linear[0]) * 100))}%`;
      $('vu-r').style.width = `${Math.min(100, Math.round(Math.sqrt(msg.peak_linear[1]) * 100))}%`;
    }
  };
  ws.onclose = (ev) => {
    // Only an explicit revoke clears the token; a bad token shows up as 401 on the next /api/ws-ticket.
    if (ev.code === 4001) { resetToPair('Session revoked or unauthorized. Please pair again.'); return; }
    setTimeout(connect, 1500);
  };
}

consumeUrlPin();
$('pair-btn').onclick = pair;
$('toggle').onclick = () => send({ cmd: 'toggle_play' });
$('prev').onclick = () => send({ cmd: 'prev' });
$('next').onclick = () => send({ cmd: 'next' });
$('vol').oninput = (e) => send({ cmd: 'set_volume', volume: Number(e.target.value) });
$('seek').onchange = (e) => send({ cmd: 'seek', seconds: (Number(e.target.value) / 100) * curDuration });
document.querySelectorAll('[data-dsp]').forEach((b) => {
  b.onclick = () => send({ cmd: 'apply_gear_profile', profile_id: b.dataset.dsp === 'warm' ? 'late-night' : b.dataset.dsp === 'ref' ? 'hd650-harman' : 'bit-perfect-dac' });
});
$('search').oninput = (e) => {
  clearTimeout(searchTimer);
  const q = e.target.value.trim();
  if (!q) { $('results').replaceChildren(); return; }
  searchTimer = setTimeout(() => send({ cmd: 'search', query: q, limit: 20 }), 250);
};
if (token) connect();
