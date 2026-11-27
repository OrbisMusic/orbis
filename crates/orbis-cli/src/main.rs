use orbis_db::OrbisStore;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("status") | Some("--status") => match OrbisStore::open_default() {
            Ok(store) => {
                let (tracks, mixes) = store.load_catalog();
                let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
                let s = store.load_session(&ids);
                let out = serde_json::json!({
                    "app": "Orbis Music",
                    "tracks": tracks.len(),
                    "mixes": mixes.len(),
                    "theme": s.theme.name(),
                    "dsp_preset": s.dsp.preset_name,
                    "volume": s.volume,
                });
                println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("orbis: failed to open store: {err}");
                ExitCode::FAILURE
            }
        },
        Some("--help") | Some("-h") => {
            println!("Usage: orbis [status|--status|--help]");
            ExitCode::SUCCESS
        }
        _ => {
            orbis_ui::run_orbis_gui();
            ExitCode::SUCCESS
        }
    }
}
