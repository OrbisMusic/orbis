const $ = (id) => document.getElementById(id);
let token = localStorage.getItem('orbis_token') || '';
let ws = null;
let curDuration = 1;
let lastTrackId = '';
let coverBlobUrl = '';
let upNextIds = [];
let upNextKey = '';
let searchTimer = 0;
let isPlaying = false;
// Elapsed as of the last snapshot; the seek bar runs on from it locally between server updates.
let baseElapsed = 0;
let baseAt = 0;
let seeking = false;
let toastTimer = 0;
let currentTrack = null;
const UP_NEXT = 30;
// Preset names the three built-in gear profiles apply, so the lit button follows the Mac, not this phone.
const DSP_BY_PRESET = { 'Bypass (Bit-Exact)': 'bypass', 'Late Night Warmth + Crossfeed': 'warm', 'HD 650 Harman': 'ref' };
const SVG = {
  play: '<svg viewBox="0 0 24 24"><path d="M7 4.6v14.8c0 .9 1 1.4 1.7.9l11.2-7.4a1.1 1.1 0 0 0 0-1.8L8.7 3.7C8 3.2 7 3.7 7 4.6z"/></svg>',
  next: '<svg viewBox="0 0 24 24"><path d="M3 6h11v2H3zm0 5h11v2H3zm0 5h7v2H3zm15-4v-3h-2v3h-3v2h3v3h2v-3h3v-2z"/></svg>',
};

function clock(sec) {
  const s = Math.max(0, Math.floor(sec || 0));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

function setRange(el, frac) {
  el.style.setProperty('--p', `${Math.min(100, Math.max(0, frac * 100))}%`);
}

function toast(text) {
  let el = $('toast');
  if (!el) { el = document.createElement('div'); el.id = 'toast'; el.className = 'toast'; el.setAttribute('role', 'status'); document.body.append(el); }
  el.textContent = text;
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), 1400);
}

// Builds one list row from text nodes only (titles come from file tags; never parse them as HTML).
function row(title, sub, { num, actions = [], onTap } = {}) {
  const li = document.createElement('li');
  if (num !== undefined) { const n = document.createElement('span'); n.className = 'num'; n.textContent = num; li.append(n); }
  const txt = document.createElement('div');
  txt.className = 'txt';
  const t = document.createElement('div'); t.className = 't'; t.textContent = title;
  const s = document.createElement('div'); s.className = 's'; s.textContent = sub;
  txt.append(t, s);
  li.append(txt);
  for (const [icon, label, fn] of actions) {
    const b = document.createElement('button');
    b.className = 'act';
    b.setAttribute('aria-label', label);
    b.innerHTML = SVG[icon]; // fixed markup from SVG above, never data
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
  $('results').replaceChildren(...(tracks.length ? tracks.map((h) => row(h.title, h.subtitle, {
    actions: [
      ['play', 'Play now', () => { send({ cmd: 'play_track', track_id: h.id, policy: 'InterruptCurrent' }); toast('Playing'); }],
      // While paused, play_track would start this track; enqueue_track only adds it.
      ['next', 'Play next', () => {
        send(isPlaying ? { cmd: 'play_track', track_id: h.id, policy: 'EnqueueNext' } : { cmd: 'enqueue_track', track_id: h.id });
        toast(isPlaying ? 'Playing next' : 'Added to queue');
      }],
    ],
  })) : [emptyRow('No matches')]));
}

function renderUpNext(tracks) {
  const byId = new Map(tracks.map((t) => [t.id, t]));
  const ids = upNextIds.filter((id) => byId.has(id));
  // Jump inside the core's own queue: sending the phone's copy back could undo edits made on the Mac.
  const rows = ids.map((id, i) => {
    const t = byId.get(id);
    return row(t.title, t.artist, { num: i + 1, onTap: () => send({ cmd: 'play_track', track_id: id, policy: 'InterruptCurrent' }) });
  });
  const now = [];
  if (currentTrack) {
    const li = row(currentTrack.title, currentTrack.artist);
    li.classList.add('current');
    const eq = document.createElement('span');
    eq.className = 'eq';
    eq.append(document.createElement('i'), document.createElement('i'), document.createElement('i'));
    li.prepend(eq);
    now.push(li);
  }
  $('upnext').classList.toggle('paused-eq', !isPlaying);
  $('upnext').replaceChildren(...now, ...(rows.length ? rows : [emptyRow('Nothing queued yet. Find something in Search.')]));
}

function refreshUpNext(s) {
  // Protocol 2 hosts send the next ids only; older ones sent the whole queue.
  const slot = s.slot || 0;
  upNextIds = (s.protocol >= 2 ? s.upcoming || [] : (s.queue_ids || []).slice(slot + 1)).slice(0, UP_NEXT);
  const ids = upNextIds;
  const key = `${s.current_track ? s.current_track.id : ''}|${ids.join('\n')}`;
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
  const btn = $('pair-btn');
  btn.disabled = true;
  try {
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
  } catch {
    $('pair-err').textContent = 'Cannot reach your Mac. Same Wi-Fi?';
  } finally {
    btn.disabled = false;
  }
}

function send(cmd) {
  if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(cmd));
}

async function loadCover(trackId) {
  const cov = $('cover');
  const showEmpty = () => { cov.classList.add('hidden'); $('art-empty').classList.remove('hidden'); $('backdrop').style.backgroundImage = ''; $('backdrop').classList.remove('art-on'); };
  try {
    const res = await fetch('/api/cover', { headers: { Authorization: `Bearer ${token}` } });
    if (!res.ok) { showEmpty(); return; }
    const blob = await res.blob();
    if (trackId !== lastTrackId) return;
    if (coverBlobUrl) URL.revokeObjectURL(coverBlobUrl);
    coverBlobUrl = URL.createObjectURL(blob);
    cov.onload = () => {
      cov.classList.remove('hidden');
      $('art-empty').classList.add('hidden');
      $('backdrop').style.backgroundImage = `url("${coverBlobUrl}")`;
      $('backdrop').classList.add('art-on');
    };
    cov.onerror = showEmpty;
    cov.src = coverBlobUrl;
  } catch {
    showEmpty();
  }
}

function formatBadge(t) {
  if (!t) return '';
  if (t.is_dsd) return t.format;
  const khz = t.sample_rate / 1000;
  return `${t.format} · ${t.bit_depth}/${Number.isInteger(khz) ? khz : khz.toFixed(1)}`;
}

function paintPosition(elapsed) {
  const frac = Math.min(1, elapsed / curDuration);
  if (!seeking) { $('seek').value = Math.round(frac * 1000); setRange($('seek'), frac); }
  $('t-el').textContent = clock(seeking ? (Number($('seek').value) / 1000) * curDuration : elapsed);
  $('t-rem').textContent = `-${clock(curDuration - (seeking ? (Number($('seek').value) / 1000) * curDuration : elapsed))}`;
}

function renderSnap(s) {
  const t = s.current_track;
  $('title').textContent = t ? t.title : 'Orbis Ready';
  $('artist').textContent = t ? t.artist : 'Pick something in Search';
  const badge = formatBadge(t);
  $('format').textContent = badge;
  $('format').classList.toggle('hidden', !badge);
  if (t && t.id !== lastTrackId) {
    lastTrackId = t.id;
    loadCover(lastTrackId);
  }
  isPlaying = !!s.playing;
  currentTrack = t || null;
  $('upnext').classList.toggle('paused-eq', !isPlaying);
  $('ic-play').classList.toggle('hidden', isPlaying);
  $('ic-pause').classList.toggle('hidden', !isPlaying);
  $('toggle').setAttribute('aria-label', isPlaying ? 'Pause' : 'Play');
  $('tab-now').classList.toggle('paused', !isPlaying);
  $('vol').value = s.volume;
  setRange($('vol'), s.volume / 100);
  $('vol-v').textContent = s.volume;
  curDuration = t ? Math.max(1, t.duration) : 1;
  baseElapsed = s.elapsed || 0;
  baseAt = performance.now();
  paintPosition(baseElapsed);
  $('tier').textContent = s.ledger ? s.dsp.preset_name.toUpperCase() : 'CONNECTED';
  markDsp(DSP_BY_PRESET[s.dsp && s.dsp.preset_name] || '');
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
    $('conn-dot').classList.add('live');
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
      $('vu-l').style.transform = `scaleX(${Math.max(0.02, Math.min(1, Math.sqrt(msg.peak_linear[0])))})`;
      $('vu-r').style.transform = `scaleX(${Math.max(0.02, Math.min(1, Math.sqrt(msg.peak_linear[1])))})`;
    }
  };
  ws.onclose = (ev) => {
    $('conn-dot').classList.remove('live');
    // Only an explicit revoke clears the token; a bad token shows up as 401 on the next /api/ws-ticket.
    if (ev.code === 4001) { resetToPair('Session revoked or unauthorized. Please pair again.'); return; }
    setTimeout(connect, 1500);
  };
}

function showTab(name) {
  for (const b of document.querySelectorAll('.tabbar button')) {
    const on = b.dataset.tab === name;
    b.classList.toggle('on', on);
    b.setAttribute('aria-selected', on);
  }
  for (const n of ['now', 'search', 'queue']) $(`tab-${n}`).classList.toggle('hidden', n !== name);
  // Only an empty box asks for typing; coming back to results should not cover them with the keyboard.
  if (name === 'search' && !$('search').value) $('search').focus();
  window.scrollTo(0, 0);
}

function markDsp(key) {
  for (const b of document.querySelectorAll('[data-dsp]')) b.classList.toggle('on', b.dataset.dsp === key);
}

consumeUrlPin();
$('pair-btn').onclick = pair;
$('pin-input').onkeydown = (e) => { if (e.key === 'Enter') pair(); };
$('toggle').onclick = () => send({ cmd: 'toggle_play' });
$('prev').onclick = () => send({ cmd: 'prev' });
$('next').onclick = () => send({ cmd: 'next' });
$('vol').oninput = (e) => {
  const v = Number(e.target.value);
  setRange(e.target, v / 100);
  $('vol-v').textContent = v;
  send({ cmd: 'set_volume', volume: v });
};
$('seek').oninput = () => { seeking = true; setRange($('seek'), Number($('seek').value) / 1000); paintPosition(0); };
$('seek').onchange = (e) => {
  const seconds = (Number(e.target.value) / 1000) * curDuration;
  send({ cmd: 'seek', seconds });
  baseElapsed = seconds;
  baseAt = performance.now();
  seeking = false;
};
document.querySelectorAll('[data-dsp]').forEach((b) => {
  b.onclick = () => {
    send({ cmd: 'apply_gear_profile', profile_id: b.dataset.dsp === 'warm' ? 'late-night' : b.dataset.dsp === 'ref' ? 'hd650-harman' : 'bit-perfect-dac' });
    markDsp(b.dataset.dsp);
  };
});
document.querySelectorAll('.tabbar button').forEach((b) => { b.onclick = () => showTab(b.dataset.tab); });
$('search').oninput = (e) => {
  clearTimeout(searchTimer);
  const q = e.target.value.trim();
  if (!q) { $('results').replaceChildren(); return; }
  searchTimer = setTimeout(() => send({ cmd: 'search', query: q, limit: 20 }), 250);
};
// The position moves on between server updates while playing.
setInterval(() => {
  if (isPlaying && !document.hidden) paintPosition(baseElapsed + (performance.now() - baseAt) / 1000);
}, 250);
if (token) connect();
