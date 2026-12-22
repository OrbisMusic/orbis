const native = () => globalThis.__orbis_native;

/** Parts of the host snapshot as last read: `[times changed, value]`. */
const held = new Map();
let cachedProps = null;
const pendingAsync = new Map();
let nextAsyncId = 1;

/** Reading a part also makes the mod render again when that part changes, and only then. */
function part(name) {
  const rev = native().partRev(name);
  let entry = held.get(name);
  if (!entry || entry[0] !== rev) {
    entry = [rev, JSON.parse(native().partJson(name))];
    held.set(name, entry);
  }
  return entry[1];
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

export const playback = () => part("playback");
export const currentTrack = () => part("currentTrack") ?? null;
export const queue = () => part("queue");
export const playlists = () => part("playlists") || [];
export const ledger = () => part("ledger") || [];
export const dsp = () => part("dsp");
export const targets = () => part("targets") || [];
export const theme = () => part("theme");
export const themes = () => part("themes") || [];
export const mods = () => part("mods") || [];
export const settings = () => part("settings");
export const layout = () => part("layout");
export const placement = () => part("placement");
export const window = () => part("window");
export const keys = () => part("keys") || {};
export const checking = () => Boolean(native().isChecking());

export function props() {
  if (cachedProps === null) cachedProps = JSON.parse(native().propsJson());
  return cachedProps;
}

export function tracks(filter) {
  let list = part("tracks") || [];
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
  let list = part("albums") || [];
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
/**
 * Reads the whole library, a page at a time: `{ of: "tracks" | "albums" | "artists", query, genre, album, artist, liked, sort, desc, offset, limit }`
 * gives `{ total, rows }`.
 */
export const library = (query) => startAsync("library", query && typeof query === "object" ? query : {});
export const readTextFile = (path) => startAsync("read_text", { path: String(path ?? "") });
export const writeTextFile = (path, content) =>
  startAsync("write_text", { path: String(path ?? ""), content: String(content ?? "") });
export const exec = (bin, args, opts) =>
  startAsync("exec", {
    bin: String(bin ?? ""),
    args: Array.isArray(args) ? args.map(String) : [],
    opts: normOpts(opts),
  });
