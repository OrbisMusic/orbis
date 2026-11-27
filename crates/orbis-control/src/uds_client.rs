use anyhow::Result;
use orbis_types::{OrbisCommand, OrbisResponse};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// Synchronous lightweight client for `orbis ctl --json` communicating over `~/.orbis` / AppSupport `orbis.sock`.
pub struct UdsClient {
    sock_path: PathBuf,
}

impl UdsClient {
    pub fn new(sock_path: &Path) -> Self {
        Self { sock_path: sock_path.to_path_buf() }
    }

    pub fn send(&self, cmd: &OrbisCommand) -> Result<OrbisResponse> {
        let mut stream = UnixStream::connect(&self.sock_path)?;
        let mut line = serde_json::to_string(cmd)?;
        line.push('\n');
        stream.write_all(line.as_bytes())?;
        stream.flush()?;

        let mut reader = BufReader::new(stream);
        let mut reply = String::new();
        reader.read_line(&mut reply)?;
        Ok(serde_json::from_str(&reply)?)
    }
}
