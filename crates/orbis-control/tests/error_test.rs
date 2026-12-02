#![allow(clippy::unwrap_used)]
use orbis_control::{Error, OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon, ui_sock_request};
use orbis_types::OrbisCommand;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-err-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Serves one connection: reads the request line, answers with `reply` bytes, then closes.
fn serve_once(sock: &Path, reply: Vec<u8>) {
    let listener = UnixListener::bind(sock).unwrap();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let _ = BufReader::new(&s).read_line(&mut String::new());
            let _ = s.write_all(&reply);
        }
    });
}

#[test]
fn talking_to_a_missing_socket_is_an_io_error() {
    let sock = temp("missing").join("none.sock");
    assert!(matches!(UdsClient::new(&sock).send(&OrbisCommand::GetSnapshot), Err(Error::Io(_))));
}

#[test]
fn a_garbage_reply_is_a_json_error() {
    let sock = temp("garbage").join("ui.sock");
    serve_once(&sock, b"not json\n".to_vec());
    assert!(matches!(ui_sock_request(&sock, "status", &serde_json::json!({})), Err(Error::Json(_))));
}

#[test]
fn an_oversized_reply_is_rejected_with_its_text() {
    let sock = temp("big").join("orbis.sock");
    serve_once(&sock, vec![b'x'; 4 * 1024 * 1024 + 2]);
    let err = UdsClient::new(&sock).send(&OrbisCommand::GetSnapshot).unwrap_err();
    assert!(matches!(err, Error::ReplyTooLarge));
    assert_eq!(err.to_string(), "UDS reply exceeded maximum allowed size");
}

#[test]
fn daemon_refuses_bad_socket_paths_with_their_text() {
    let dir = temp("daemon");
    let core = OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), Vec::new()).unwrap();
    let rt = TokioRuntimeHost::start().unwrap();

    let err = UdsDaemon::start(&rt, core.clone(), Path::new("/")).err().unwrap();
    assert!(matches!(err, Error::NoSocketParent));
    assert_eq!(err.to_string(), "invalid socket path without parent directory");

    let file = dir.join("plain.txt");
    std::fs::write(&file, b"x").unwrap();
    let err = UdsDaemon::start(&rt, core.clone(), &file).err().unwrap();
    assert!(matches!(err, Error::NotASocket(_)));
    assert_eq!(err.to_string(), format!("refusing to replace non-socket path {}", file.display()));

    let sock = dir.join("orbis.sock");
    let _first = UdsDaemon::start(&rt, core.clone(), &sock).unwrap();
    let err = UdsDaemon::start(&rt, core, &sock).err().unwrap();
    assert!(matches!(err, Error::AlreadyRunning(_)));
    assert_eq!(err.to_string(), format!("another Orbis instance is already running on {}", sock.display()));
}

#[test]
fn core_on_an_unusable_app_dir_reports_the_index_error() {
    let file = temp("core").join("not-a-dir");
    std::fs::write(&file, b"x").unwrap();
    let db = orbis_db::OrbisDb::open(&temp("core-db").join("orbis.sqlite")).unwrap();
    assert!(matches!(OrbisCore::start(&file, db, Vec::new()), Err(Error::Search(_))));
}
