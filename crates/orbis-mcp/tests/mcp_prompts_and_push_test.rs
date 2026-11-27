use orbis_control::{OrbisCore, TokioRuntimeHost};
use orbis_mcp::{
    AssistantTier, OrbisMcpServer, SonicAssistant, URI_ACTIVE_DECK, URI_FIDELITY_LEDGER,
    URI_NOW_PLAYING, validate_ptt_input_isolation,
};
use orbis_types::{AudioTargetInfo, Track};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn mk_track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: "So What".into(),
        album: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        genre: "Jazz".into(),
        duration: 562.0,
        sample_rate: 96_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![120; 16],
        cover_path: None,
        audio_path: PathBuf::from(format!("/tmp/missing-{id}.flac")),
    }
}

#[test]
fn mcp_exposes_8_tools_4_resources_3_prompts_and_pushes_live_subscriptions() {
    let dir = std::env::temp_dir().join(format!("orbis-mcp-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let core = OrbisCore::start(&dir, vec![mk_track("t1"), mk_track("t2")]).unwrap();
    let rt = TokioRuntimeHost::start().unwrap();
    let server = OrbisMcpServer::new(core.clone());

    rt.block_on(async {
        let tools_resp = server.handle_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).await.unwrap();
        let tools = tools_resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 8);

        let prompts_resp = server.handle_rpc(json!({"jsonrpc":"2.0","id":2,"method":"prompts/list"})).await.unwrap();
        let prompts = prompts_resp["result"]["prompts"].as_array().unwrap();
        assert_eq!(prompts.len(), 3);
        let audit_prompt = server.handle_rpc(json!({
            "jsonrpc":"2.0","id":3,"method":"prompts/get",
            "params":{"name":"edition-mastering-auditor","arguments":{"album_query":"Kind of Blue"}}
        })).await.unwrap();
        assert!(audit_prompt["result"]["messages"][0]["content"]["text"].as_str().unwrap().contains("LRA"));

        // Subscribe to fidelity-ledger & active-deck and trigger live update events.
        let events_rx = core.subscribe_events();
        let _ = server.handle_rpc(json!({"jsonrpc":"2.0","id":4,"method":"resources/subscribe","params":{"uri":URI_FIDELITY_LEDGER}})).await;
        let _ = server.handle_rpc(json!({"jsonrpc":"2.0","id":5,"method":"resources/subscribe","params":{"uri":URI_ACTIVE_DECK}})).await;
        let _ = server.handle_rpc(json!({"jsonrpc":"2.0","id":6,"method":"resources/subscribe","params":{"uri":URI_NOW_PLAYING}})).await;

        // Call configure_dsp_peq -> emits LedgerUpdated & StateChanged.
        let _ = server.handle_rpc(json!({
            "jsonrpc":"2.0","id":7,"method":"tools/call",
            "params":{"name":"configure_dsp_peq","arguments":{"profile_id":"hd650-harman"}}
        })).await.unwrap();

        let ev = events_rx.recv().await.unwrap();
        let pushed = server.notifications_for_event(&ev).await;
        assert!(!pushed.is_empty(), "subscribed resource must emit notifications/resources/updated");
        assert_eq!(pushed[0]["method"], "notifications/resources/updated");

        // Reject unsafe JS widget in generate_ui_deck before touching user decks.
        let bad_deck = server.handle_rpc(json!({
            "jsonrpc":"2.0","id":8,"method":"tools/call",
            "params":{
                "name":"generate_ui_deck",
                "arguments":{
                    "slug":"bad-loop",
                    "layout_json": serde_json::to_string(&orbis_deck::studio_reference_layout()).unwrap(),
                    "widget_js":"function render(s){ while(true){} }"
                }
            }
        })).await.unwrap();
        assert_eq!(bad_deck["result"]["isError"], true);

        // 3-Tier Cmd+K Sonic Assistant routes Tier-0 `/slash` instantly.
        let assistant = SonicAssistant::default();
        let reply = assistant.handle_prompt(&core, "/deck analog-vu-rack").await;
        assert_eq!(reply.tier, AssistantTier::Tier0Slash);
    });

    // Voice PTT Bluetooth HFP isolation check + 16kHz PCM16 WAV encoder check.
    let bt_out = AudioTargetInfo { name: "AirPods Max".into(), ..Default::default() };
    let bad_ptt = validate_ptt_input_isolation("AirPods Max Hands-Free", &bt_out);
    assert!(!bad_ptt.safe, "must reject Bluetooth HFP input");
    let good_ptt = validate_ptt_input_isolation("MacBook Pro Microphone", &bt_out);
    assert!(good_ptt.safe, "dedicated built-in mic should pass isolation check");
    let wav = orbis_mcp::encode_pcm16_wav(&[0, 16000, -16000, 32767], 16_000);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(wav.len(), 44 + 8);

    // SonicAssistant JSON extractor must never panic on reversed braces.
    assert_eq!(orbis_mcp::sonic_assistant::extract_json_object("} {"), "} {");

    // Streamable HTTP MCP must enforce Bearer token + DNS-rebinding Host & Origin guards.
    rt.block_on(async {
        let bound = orbis_mcp::serve_http_mcp_with_token(
            OrbisMcpServer::new(core.clone()),
            "127.0.0.1:0".parse().unwrap(),
            "test-secret-token".into(),
        )
        .await
        .expect("start http mcp");
        let url = format!("http://{bound}/mcp");
        let body = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::new();

        let no_auth = client.post(&url).json(&body).send().await.unwrap();
        assert_eq!(no_auth.status(), reqwest::StatusCode::UNAUTHORIZED);

        let bad_origin = client
            .post(&url)
            .header("Authorization", "Bearer test-secret-token")
            .header("Origin", "https://evil.example")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(bad_origin.status(), reqwest::StatusCode::FORBIDDEN);

        let bad_host = client
            .post(&url)
            .header("Host", "evil.example:47674")
            .header("Authorization", "Bearer test-secret-token")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(bad_host.status(), reqwest::StatusCode::FORBIDDEN);

        let ok = client
            .post(&url)
            .header("Authorization", "Bearer test-secret-token")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), reqwest::StatusCode::OK);
    });

    let _ = fs::remove_dir_all(&dir);
}
