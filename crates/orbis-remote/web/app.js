const $ = (id) => document.getElementById(id);
let token = localStorage.getItem('orbis_token') || '';
let ws = null;
let curDuration = 1;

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

function renderSnap(s) {
  $('title').textContent = s.current_track ? s.current_track.title : 'Orbis Ready';
  $('artist').textContent = s.current_track ? `${s.current_track.artist} · ${s.current_track.format}` : 'Select a track';
  $('toggle').textContent = s.playing ? 'Pause' : 'Play';
  $('vol').value = s.volume;
  $('vol-v').textContent = `${s.volume}%`;
  curDuration = s.current_track ? Math.max(1, s.current_track.duration) : 1;
  $('seek').value = Math.min(100, Math.round((s.elapsed / curDuration) * 100));
  $('tier').textContent = s.ledger ? s.dsp.preset_name.toUpperCase() : 'CONNECTED';
}

function connect() {
  if (!token) return;
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  ws = new WebSocket(`${proto}//${location.host}/ws?token=${encodeURIComponent(token)}`);
  ws.onopen = () => {
    $('pair-view').classList.add('hidden');
    $('ctrl-view').classList.remove('hidden');
    send({ cmd: 'get_snapshot' });
  };
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.status === 'snapshot') renderSnap(msg);
    if (msg.event === 'state_changed') renderSnap(msg);
    if (msg.event === 'meter_updated') {
      $('vu-l').style.width = `${Math.min(100, Math.round(Math.sqrt(msg.peak_linear[0]) * 100))}%`;
      $('vu-r').style.width = `${Math.min(100, Math.round(Math.sqrt(msg.peak_linear[1]) * 100))}%`;
    }
  };
  ws.onclose = () => setTimeout(connect, 1500);
}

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
