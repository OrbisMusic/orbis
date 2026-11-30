use crate::capabilities::{CapError, check_net_allowlist};
use crate::io_backend::{
    DEFAULT_IO_TIMEOUT_MS, ExecOptions, ExecResult, FetchOptions, FetchResponse,
    EXEC_DEFAULT_PATH, MAX_EXEC_OUTPUT_BYTES, MAX_FETCH_BODY_BYTES, MAX_IO_TIMEOUT_MS,
    MAX_TEXT_FILE_BYTES, is_inherited_exec_env,
};
use reqwest::Method;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

const MAX_REDIRECTS: usize = 5;

pub(crate) fn read_regular_text_blocking(path: &Path) -> Result<String, CapError> {
    let pre_meta = fs::symlink_metadata(path).map_err(|e| CapError::IoError(e.to_string()))?;
    if !pre_meta.is_file() {
        return Err(CapError::NotRegularFile);
    }

    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK);
    }
    let file = opts
        .open(path)
        .map_err(|e| CapError::IoError(e.to_string()))?;
    let fd_meta = file
        .metadata()
        .map_err(|e| CapError::IoError(e.to_string()))?;
    if !fd_meta.is_file() {
        return Err(CapError::NotRegularFile);
    }
    if fd_meta.len() > MAX_TEXT_FILE_BYTES as u64 {
        return Err(CapError::FileTooLarge);
    }

    let mut buf = Vec::new();
    file.take((MAX_TEXT_FILE_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| CapError::IoError(e.to_string()))?;
    if buf.len() > MAX_TEXT_FILE_BYTES {
        return Err(CapError::FileTooLarge);
    }
    String::from_utf8(buf).map_err(|_| CapError::IoError("file is not valid UTF-8".into()))
}

pub(crate) fn write_regular_text_blocking(path: &Path, content: &str) -> Result<(), CapError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return Err(CapError::NotRegularFile),
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(CapError::IoError(err.to_string())),
    }
    orbis_deck::write_atomic(path, content.as_bytes()).map_err(|e| CapError::IoError(e.to_string()))
}

pub(crate) async fn run_fetch_with_redirects(
    client: reqwest::Client,
    initial_url: String,
    allowlist: Vec<String>,
    opts: FetchOptions,
) -> Result<FetchResponse, CapError> {
    let timeout = clamped_timeout(opts.timeout_ms);
    let mut method = parse_method(opts.method.as_deref())?;
    let mut current_url =
        reqwest::Url::parse(&initial_url).map_err(|_| CapError::DomainNotAllowed)?;
    let headers = opts.headers;
    let mut body = opts.body;

    tokio::time::timeout(timeout, async move {
        for hop in 0..=MAX_REDIRECTS {
            let mut req = client.request(method.clone(), current_url.clone());
            for (k, v) in &headers {
                req = req.header(k.as_str(), v.as_str());
            }
            if let Some(ref payload) = body {
                req = req.body(payload.clone());
            }
            let mut resp = req
                .send()
                .await
                .map_err(|e| CapError::IoError(e.to_string()))?;
            let status = resp.status();

            if status.is_redirection()
                && let Some(loc) = resp.headers().get(reqwest::header::LOCATION)
            {
                if hop == MAX_REDIRECTS {
                    return Err(CapError::IoError("too many HTTP redirects".into()));
                }
                let loc_str = loc.to_str().map_err(|_| CapError::DomainNotAllowed)?;
                let next_url = current_url
                    .join(loc_str)
                    .map_err(|_| CapError::DomainNotAllowed)?;
                check_net_allowlist(next_url.as_str(), &allowlist)?;
                if status.as_u16() == 303
                    || (matches!(status.as_u16(), 301 | 302) && method == Method::POST)
                {
                    method = Method::GET;
                    body = None;
                }
                current_url = next_url;
                continue;
            }

            let resp_headers = collect_headers(resp.headers());
            let mut raw = Vec::new();
            while let Some(chunk) = resp
                .chunk()
                .await
                .map_err(|e| CapError::IoError(e.to_string()))?
            {
                if raw.len().saturating_add(chunk.len()) > MAX_FETCH_BODY_BYTES {
                    return Err(CapError::IoError(
                        "response body exceeds 4 MiB limit".into(),
                    ));
                }
                raw.extend_from_slice(&chunk);
            }
            return Ok(FetchResponse {
                ok: status.is_success(),
                status: status.as_u16(),
                headers: resp_headers,
                body: String::from_utf8_lossy(&raw).into_owned(),
            });
        }
        Err(CapError::IoError("too many HTTP redirects".into()))
    })
    .await
    .map_err(|_| CapError::IoError(format!("fetch timed out after {}ms", timeout.as_millis())))?
}

pub(crate) async fn run_bounded_exec(
    bin: String,
    args: Vec<String>,
    resolved_cwd: Option<PathBuf>,
    opts: ExecOptions,
) -> Result<ExecResult, CapError> {
    let timeout = clamped_timeout(opts.timeout_ms);
    let mut cmd = Command::new(&bin);
    cmd.args(&args)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear()
        .envs(std::env::vars_os().filter(|(k, _)| k.to_str().is_some_and(is_inherited_exec_env)))
        .env("PATH", EXEC_DEFAULT_PATH)
        .envs(&opts.env);
    // Own process group so a timeout/cancel can kill grandchildren (`sh -c 'x &'`), not just the leader.
    #[cfg(unix)]
    cmd.process_group(0);
    if let Some(ref cwd) = resolved_cwd {
        if !cwd.is_dir() {
            return Err(CapError::IoError(format!(
                "invalid working directory: {}",
                cwd.display()
            )));
        }
        cmd.current_dir(cwd);
    }

    let mut child = cmd.spawn().map_err(|e| CapError::IoError(e.to_string()))?;
    let mut group = ProcessGroupKill(child.id());
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    tokio::time::timeout(timeout, async {
        let (status_res, out_res, err_res) = tokio::join!(
            child.wait(),
            read_capped_pipe(stdout),
            read_capped_pipe(stderr)
        );
        let status = status_res.map_err(|e| CapError::IoError(e.to_string()))?;
        group.0 = None;
        let out = out_res.map_err(|e| CapError::IoError(e.to_string()))?;
        let err = err_res.map_err(|e| CapError::IoError(e.to_string()))?;
        Ok(ExecResult {
            code: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
        })
    })
    .await
    .map_err(|_| CapError::IoError(format!("command timed out after {}ms", timeout.as_millis())))?
}

/// Kills the child's whole process group on drop unless disarmed (`.0 = None`) after a normal exit.
struct ProcessGroupKill(Option<u32>);

impl Drop for ProcessGroupKill {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.0.and_then(|p| libc::pid_t::try_from(p).ok()) {
            // SAFETY: plain syscall. Armed only while the leader is unreaped or group members still run,
            // so the pgid cannot have been recycled.
            unsafe { libc::killpg(pgid, libc::SIGKILL) };
        }
    }
}

async fn read_capped_pipe<R: AsyncRead + Unpin>(pipe: Option<R>) -> std::io::Result<Vec<u8>> {
    let Some(mut reader) = pipe else {
        return Ok(Vec::new());
    };
    let mut buf = Vec::new();
    let mut scratch = [0u8; 8192];
    loop {
        let n = reader.read(&mut scratch).await?;
        if n == 0 {
            break;
        }
        let room = MAX_EXEC_OUTPUT_BYTES.saturating_sub(buf.len());
        if room > 0 {
            buf.extend_from_slice(&scratch[..n.min(room)]);
        }
    }
    Ok(buf)
}

fn parse_method(method: Option<&str>) -> Result<Method, CapError> {
    let raw = method.unwrap_or("GET").trim().to_ascii_uppercase();
    Method::from_bytes(raw.as_bytes())
        .map_err(|e| CapError::IoError(format!("invalid HTTP method: {e}")))
}

fn collect_headers(map: &reqwest::header::HeaderMap) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (name, val) in map {
        if let Ok(text) = val.to_str() {
            out.insert(name.as_str().to_ascii_lowercase(), text.to_string());
        }
    }
    out
}

fn clamped_timeout(ms: Option<u64>) -> Duration {
    Duration::from_millis(
        ms.unwrap_or(DEFAULT_IO_TIMEOUT_MS)
            .clamp(1, MAX_IO_TIMEOUT_MS),
    )
}
