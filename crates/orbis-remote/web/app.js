const $ = (id) => document.getElementById(id);
let token = localStorage.getItem('orbis_token') || '';
let ws = null;
let curDuration = 1;
let lastTrackId = '';
let coverBlobUrl = '';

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
  $('toggle').textContent = s.playing ? 'Pause' : 'Play';
  $('vol').value = s.volume;
  $('vol-v').textContent = `${s.volume}%`;
  curDuration = s.current_track ? Math.max(1, s.current_track.duration) : 1;
  $('seek').value = Math.min(100, Math.round((s.elapsed / curDuration) * 100));
  $('tier').textContent = s.ledger ? s.dsp.preset_name.toUpperCase() : 'CONNECTED';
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
    send({ cmd: 'get_snapshot' });
  };
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.status === 'snapshot') renderSnap(msg.data);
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
if (token) connect();
