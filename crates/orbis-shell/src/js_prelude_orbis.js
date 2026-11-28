const native = () => globalThis.__orbis_native;

let cachedRev = -1;
let cachedSnap = null;
let cachedProps = null;
const pendingAsync = new Map();
let nextAsyncId = 1;

function snap() {
  const rev = native().snapshotRevision();
  if (cachedSnap === null || rev !== cachedRev) {
    cachedSnap = JSON.parse(native().snapshotJson());
    cachedRev = rev;
  }
  return cachedSnap;
}

globalThis.__orbis_settle_async = (id, ok, payloadJson) => {
  const entry = pendingAsync.get(id);
  if (!entry) return;
  pendingAsync.delete(id);
  if (!ok) {
    entry.reject(new Error(String(payloadJson || "async operation failed")));
    return;
  }
  const value = payloadJson === "" ? undefined : JSON.parse(payloadJson);
  if (entry.op === "fetch" && value && typeof value === "object") {
    value.json = () => JSON.parse(value.body);
  }
  entry.resolve(value);
};

if (!globalThis.console) {
  const fmt = (args) => args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" ");
  globalThis.console = {
    log() {},
    info() {},
    debug() {},
    warn(...args) { native().reportWarning(fmt(args)); },
    error(...args) { native().reportError(fmt(args)); },
  };
}

function startAsync(op, payload) {
  return new Promise((resolve, reject) => {
    const id = nextAsyncId++;
    pendingAsync.set(id, { op, resolve, reject });
    const immediateErr = native().startAsync(id, op, JSON.stringify(payload));
    if (immediateErr != null) {
      pendingAsync.delete(id);
      reject(new Error(String(immediateErr)));
    }
  });
}

export const playback = () => snap().playback;
export const currentTrack = () => snap().currentTrack ?? null;
export const queue = () => snap().queue;
export const playlists = () => snap().playlists || [];
export const ledger = () => snap().ledger || [];
export const dsp = () => snap().dsp;
export const targets = () => snap().targets || [];
export const theme = () => snap().theme;
export const themes = () => snap().themes || [];
export const mods = () => snap().mods || [];
export const settings = () => snap().settings;
export const layout = () => snap().layout;
export const placement = () => snap().placement;
export const window = () => snap().window;
export const keys = () => snap().keys || {};
export const checking = () => Boolean(native().isChecking());

export function props() {
  if (cachedProps === null) cachedProps = JSON.parse(native().propsJson());
  return cachedProps;
}

export function tracks(filter) {
  let list = snap().tracks || [];
  if (filter && typeof filter === "object") {
    if (filter.likedOnly) list = list.filter((t) => Boolean(t.liked));
    if (filter.genre) {
      const g = String(filter.genre).toLowerCase();
      list = list.filter((t) => String(t.genre || "").toLowerCase().includes(g));
    }
    if (filter.query) {
      const q = String(filter.query).toLowerCase();
      list = list.filter((t) =>
        `${t.title || ""} ${t.artist || ""} ${t.album || ""}`.toLowerCase().includes(q)
      );
    }
    if (typeof filter.limit === "number" && filter.limit >= 0) {
      list = list.slice(0, Math.floor(filter.limit));
    }
  }
  return list;
}

export function albums(filter) {
  let list = snap().albums || [];
  if (filter && typeof filter === "object") {
    if (filter.artist) {
      const a = String(filter.artist).toLowerCase();
      list = list.filter((x) => String(x.artist || "").toLowerCase().includes(a));
    }
    if (filter.query) {
      const q = String(filter.query).toLowerCase();
      list = list.filter((x) =>
        `${x.title || ""} ${x.artist || ""}`.toLowerCase().includes(q)
      );
    }
    if (typeof filter.limit === "number" && filter.limit >= 0) {
      list = list.slice(0, Math.floor(filter.limit));
    }
  }
  return list;
}

export function run(command, args) {
  native().pushAction("run", JSON.stringify({ name: String(command ?? ""), args: args ?? {} }));
}

export function openOverlay(modName, overlayProps) {
  native().pushAction(
    "open_overlay",
    JSON.stringify({ mod_name: String(modName ?? ""), props: overlayProps ?? {} })
  );
}

export function closeOverlay(id) {
  native().pushAction(
    "close_overlay",
    JSON.stringify({ id: id == null ? null : String(id) })
  );
}

export function notify(toast) {
  const payload = typeof toast === "string"
    ? { title: toast, body: null, level: "info" }
    : {
        title: String(toast?.title ?? ""),
        body: toast?.body == null ? null : String(toast.body),
        level: String(toast?.level ?? "info"),
      };
  native().pushAction("notify", JSON.stringify(payload));
}

export function shared(key) {
  const raw = native().sharedGet(String(key ?? ""));
  return raw == null ? undefined : JSON.parse(raw);
}

export function setShared(key, value) {
  native().pushAction(
    "set_shared",
    JSON.stringify({ key: String(key ?? ""), value: value === undefined ? null : value })
  );
}

export const localStorage = {
  getItem(key) { return native().storageGet(String(key ?? "")); },
  setItem(key, value) { native().storageSet(String(key ?? ""), String(value ?? "")); },
  removeItem(key) { native().storageRemove(String(key ?? "")); },
  clear() { native().storageClear(); },
};

function normOpts(opts) {
  if (!opts || typeof opts !== "object") return {};
  const out = { ...opts };
  if (out.timeout_ms === undefined && out.timeoutMs !== undefined) {
    if (typeof out.timeoutMs === "number" && Number.isFinite(out.timeoutMs) && out.timeoutMs >= 0) {
      out.timeout_ms = Math.floor(out.timeoutMs);
    }
  }
  delete out.timeoutMs;
  return out;
}

export const fetch = (url, opts) => startAsync("fetch", { url: String(url ?? ""), opts: normOpts(opts) });
export const readTextFile = (path) => startAsync("read_text", { path: String(path ?? "") });
export const writeTextFile = (path, content) =>
  startAsync("write_text", { path: String(path ?? ""), content: String(content ?? "") });
export const exec = (bin, args, opts) =>
  startAsync("exec", {
    bin: String(bin ?? ""),
    args: Array.isArray(args) ? args.map(String) : [],
    opts: normOpts(opts),
  });
