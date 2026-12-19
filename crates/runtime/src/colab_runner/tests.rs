//! Tests unitarios para `colab_runner`: parsers, máquina de estados, auto-stop,
//! guardia loopback y generación de comandos multiplataforma (WSL2 / Unix).

use super::*;

#[test]
fn parses_colab_sessions_table_and_json() {
    let table = "\
SESSION       GPU    STATUS   RATE        UPTIME
------------------------------------------------
sess-g4-01    G4     running  10.05 CU/hr 18m
sess-l4-02    L4     active   1.96/hr     3m
";
    let parsed = parse_colab_sessions(table);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].id, "sess-g4-01");
    assert_eq!(parsed[0].gpu, "G4");
    assert_eq!(parsed[0].status, "running");
    assert_eq!(parsed[0].cu_per_hour, Some(10.05));
    assert_eq!(parsed[0].uptime.as_deref(), Some("18m"));
    assert_eq!(parsed[1].id, "sess-l4-02");
    assert_eq!(parsed[1].gpu, "L4");
    assert_eq!(parsed[1].cu_per_hour, Some(1.96));

    let json_raw =
        r#"[{"id":"s-99","gpu":"A100","status":"running","cu_per_hour":6.89,"uptime":"5m"}]"#;
    let parsed_json = parse_colab_sessions(json_raw);
    assert_eq!(parsed_json.len(), 1);
    assert_eq!(parsed_json[0].id, "s-99");
    assert_eq!(parsed_json[0].gpu, "A100");
    assert_eq!(parsed_json[0].cu_per_hour, Some(6.89));

    assert!(parse_colab_sessions("No active sessions.").is_empty());
}

#[test]
fn parses_colab_usage_and_zero_burn_detection() {
    let burning = "\
Compute Units Balance: 184.50 CU
Active sessions: 1
Current burn rate: 10.05 CU/hr
";
    let u = parse_colab_usage(burning);
    assert!((u.cu_per_hour - 10.05).abs() < 0.001);
    assert_eq!(u.remaining_cu, Some(184.50));
    assert_eq!(u.active_sessions, 1);
    assert!(!u.is_zero_burn());

    let idle = "Remaining: 199.20 CU\nActive sessions: 0\nRate: 0.00/hr\n";
    let u0 = parse_colab_usage(idle);
    assert!(u0.is_zero_burn());
    assert_eq!(u0.remaining_cu, Some(199.20));
    assert_eq!(u0.active_sessions, 0);

    let json_u = r#"{"cu_per_hour":0.0,"remaining_cu":200.0,"active_sessions":0}"#;
    let uj = parse_colab_usage(json_u);
    assert!(uj.is_zero_burn());
    assert_eq!(uj.remaining_cu, Some(200.0));

    // Formato real de `google-colab-cli 0.8.1`:
    let real_v08 =
        "Current balance: 0.00 compute units\nUsage rate: 0.00/hr\nActive assignments: 0\n";
    let uv08 = parse_colab_usage(real_v08);
    assert!(uv08.is_zero_burn());
    assert_eq!(uv08.remaining_cu, Some(0.0));
    assert_eq!(uv08.active_sessions, 0);

    let real_v08_active =
        "Current balance: 94.12 compute units\nUsage rate: 10.05/hr\nActive assignments: 2\n";
    let uv08_a = parse_colab_usage(real_v08_active);
    assert!(!uv08_a.is_zero_burn());
    assert_eq!(uv08_a.remaining_cu, Some(94.12));
    assert_eq!(uv08_a.active_sessions, 2);
}

#[test]
fn state_machine_enforces_valid_transitions() {
    let mut state = ColabRunnerState::default();
    assert_eq!(state.phase, ColabStatePhase::Idle);
    // No se puede saltar directo de Idle -> Ready sin pasar por Provisioning -> Tunneling.
    assert!(state.transition_to(ColabStatePhase::Ready).is_err());

    assert!(state.transition_to(ColabStatePhase::Provisioning).is_ok());
    assert!(state.transition_to(ColabStatePhase::Tunneling).is_ok());
    assert!(state.transition_to(ColabStatePhase::Ready).is_ok());
    assert!(state.transition_to(ColabStatePhase::Stopping).is_ok());
    assert!(state.transition_to(ColabStatePhase::Stopped).is_ok());
    assert!(state.transition_to(ColabStatePhase::Idle).is_ok());
}

#[test]
fn auto_stop_watchdog_triggers_after_idle_timeout() {
    let mut state = ColabRunnerState {
        phase: ColabStatePhase::Ready,
        idle_timeout_mins: 15,
        started_at_utc: Some(1_000),
        last_activity_utc: 1_000,
        ..Default::default()
    };

    // 10 minutos después: aún no debe parar.
    assert!(!should_auto_stop(&state, 1_600));
    assert_eq!(idle_remaining_secs(&state, 1_600), Some(300));

    // Exactamente 15 minutos después: debe disparar auto-stop.
    assert!(should_auto_stop(&state, 1_900));
    assert_eq!(idle_remaining_secs(&state, 1_900), Some(0));

    // Si está detenida o inactiva, jamás dispara.
    state.phase = ColabStatePhase::Stopped;
    assert!(!should_auto_stop(&state, 99_999));
    assert_eq!(idle_remaining_secs(&state, 99_999), None);
}

#[test]
fn validates_strict_loopback_and_blocks_public_tunnels() {
    assert!(validate_local_endpoint("http://127.0.0.1:18100/v1").is_ok());
    assert!(validate_local_endpoint("http://localhost:18100/v1/models").is_ok());
    assert!(validate_local_endpoint("https://abc.ngrok-free.app/v1").is_err());
    assert!(validate_local_endpoint("https://demo.trycloudflare.com/v1").is_err());
    assert!(validate_local_endpoint("http://0.0.0.0:18100/v1").is_err());
    assert!(validate_local_endpoint("http://192.168.1.50:18100/v1").is_err());
}

#[test]
fn generates_wsl2_and_unix_cli_invocations_and_converts_paths() {
    assert_eq!(
        windows_path_to_wsl(r"C:\Users\alice\assets\hero.png"),
        "/mnt/c/Users/alice/assets/hero.png"
    );
    assert_eq!(
        wsl_path_to_windows("/mnt/d/Projects/out.glb"),
        r"D:\Projects\out.glb"
    );

    let args = vec![
        "upload".to_string(),
        "-s".into(),
        "s1".into(),
        r"C:\Users\alice\my sprite.png".into(),
        "/content/in.png".into(),
    ];

    // Windows sin COLAB_BIN -> envuelve en wsl.exe con ruta /mnt/c/... citada.
    let win_wsl = build_colab_invocation(&args, HostPlatform::Windows, None, Some("Ubuntu"));
    assert_eq!(win_wsl.program, "wsl.exe");
    assert_eq!(win_wsl.mode, "wsl2");
    assert_eq!(win_wsl.args[0], "-d");
    assert_eq!(win_wsl.args[1], "Ubuntu");
    let script = win_wsl.args.last().expect("bash script");
    assert!(script.contains("'/mnt/c/Users/alice/my sprite.png'"));

    // Windows con COLAB_BIN nativo `.exe` -> ejecuta directo sin WSL.
    let win_native = build_colab_invocation(
        &args,
        HostPlatform::Windows,
        Some(r"C:\Tools\colab.exe"),
        None,
    );
    assert_eq!(win_native.program, r"C:\Tools\colab.exe");
    assert_eq!(win_native.mode, "custom");

    // Unix con COLAB_BIN personalizado -> ejecuta directo.
    let unix_custom = build_colab_invocation(
        &["usage".into()],
        HostPlatform::Unix,
        Some("/opt/colab/bin/colab"),
        None,
    );
    assert_eq!(unix_custom.program, "/opt/colab/bin/colab");
    assert_eq!(unix_custom.args, vec!["usage"]);
}

#[test]
fn builds_g4_start_without_high_mem_and_strict_local_ssh_tunnel() {
    let start_args = build_start_g4_args();
    assert_eq!(start_args, vec!["new", "-s", "cockpit-llm", "--gpu", "G4"]);
    assert!(!start_args.iter().any(|a| a.contains("high-mem")));

    let bootstrap = build_glm53_remote_bootstrap_cmd(Glm53Tier::T251, 131_072);
    assert!(bootstrap.contains("MAYA_TIER=2.51"));
    assert!(bootstrap.contains("MAYA_HOST=127.0.0.1"));
    assert!(bootstrap.contains("MAYA_PORT=8090"));
    assert!(bootstrap.contains("sha256sum -c -"));
    assert!(bootstrap.contains("/colab-g4-glm53/start.sh"));
    assert!(!bootstrap.contains("/setup.sh"));

    // ProxyCommand SSH nativo en Windows cuando `colab.exe` es nativo.
    let proxy_win_native = build_colab_proxy_ssh_tunnel_command(
        "cockpit-llm",
        18100,
        8090,
        Some(r"C:\Users\alice\.local\bin\colab.exe"),
        None,
        HostPlatform::Windows,
        None,
    );
    assert_eq!(proxy_win_native.program, "ssh.exe");
    assert_eq!(proxy_win_native.mode, "native-ssh");
    assert!(
        proxy_win_native
            .args
            .contains(&"127.0.0.1:18100:127.0.0.1:8090".into())
    );
    assert!(
        proxy_win_native
            .args
            .iter()
            .any(|a| a.contains("ssh --proxy-mode -s cockpit-llm"))
    );

    // ProxyCommand SSH en WSL2 cuando no hay binario Windows.
    let proxy_win_wsl = build_colab_proxy_ssh_tunnel_command(
        "cockpit-llm",
        18100,
        8090,
        None,
        None,
        HostPlatform::Windows,
        Some("Ubuntu"),
    );
    assert_eq!(proxy_win_wsl.program, "wsl.exe");
    assert_eq!(proxy_win_wsl.mode, "wsl2-ssh");
    assert!(
        proxy_win_wsl
            .args
            .last()
            .unwrap()
            .contains("ssh --proxy-mode -s cockpit-llm")
    );

    // ProxyCommand SSH nativo en Unix.
    let proxy_unix = build_colab_proxy_ssh_tunnel_command(
        "cockpit-llm",
        18100,
        8090,
        Some("/usr/local/bin/colab"),
        None,
        HostPlatform::Unix,
        None,
    );
    assert_eq!(proxy_unix.program, "ssh");
    assert!(
        proxy_unix
            .args
            .contains(&"127.0.0.1:18100:127.0.0.1:8090".into())
    );

    let ssh_unix = build_ssh_tunnel_command(
        "colab-s1",
        18100,
        8090,
        COLAB_SSH_KEY_PATH,
        HostPlatform::Unix,
        None,
    );
    assert_eq!(ssh_unix.program, "ssh");
    assert!(
        ssh_unix
            .args
            .contains(&"127.0.0.1:18100:127.0.0.1:8090".into())
    );
    assert!(ssh_unix.args.contains(&COLAB_SSH_KEY_PATH.into()));

    let ssh_win = build_ssh_tunnel_command(
        "colab-s1",
        18100,
        8090,
        COLAB_SSH_KEY_PATH,
        HostPlatform::Windows,
        None,
    );
    assert_eq!(ssh_win.program, "wsl.exe");
    assert!(
        ssh_win
            .args
            .last()
            .unwrap()
            .contains("127.0.0.1:18100:127.0.0.1:8090")
    );
}

#[test]
fn auto_detects_windows_colab_exe_in_home_local_bin() {
    let tmp = std::env::temp_dir().join(format!("cockpit_colab_test_home_{}", std::process::id()));
    let bin_dir = tmp.join(".local").join("bin");
    let _ = std::fs::create_dir_all(&bin_dir);
    let fake_exe = bin_dir.join("colab.exe");
    std::fs::write(&fake_exe, b"stub").expect("write stub colab.exe");

    let found = resolve_windows_colab_bin_in(Some(&tmp), None);
    assert_eq!(found.as_deref(), Some(fake_exe.to_string_lossy().as_ref()));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn plans_ephemeral_3d_and_audio_jobs_with_stop_guaranteed() {
    let seq = plan_ephemeral_3d_commands(ColabGpu::L4, "s3d", Some("hero.png"), "out/hero.glb");
    assert_eq!(
        seq.first().unwrap(),
        &vec!["new", "-s", "s3d", "--gpu", "L4"]
    );
    assert_eq!(seq.last().unwrap(), &vec!["stop", "-s", "s3d"]);

    let py3d = build_3d_remote_command(
        Colab3dModel::Hunyuan3d2,
        Some("/content/cockpit_input.png"),
        None,
        "/content/cockpit_out.glb",
    );
    assert!(py3d.contains("hunyuan3d2"));
    assert!(py3d.contains("COCKPIT_COLAB_3D_OK"));

    let py_audio = build_audio_remote_command(
        ColabAudioTask::Sfx,
        ColabAudioModel::AudioGen,
        Some("retro laser zap"),
        None,
        "/content/cockpit_audio.wav",
        4,
    );
    assert!(py_audio.contains("audiogen"));
    assert!(py_audio.contains("COCKPIT_COLAB_AUDIO_OK"));
}

#[test]
fn parses_ccu_info_eligible_gpus_and_adapts_llm_sizes_globally() {
    let stderr_log = r#"
2026-12-08 02:21:20,755 - colab_cli.client - DEBUG - Response Body: )]}'
{"currentBalance":0, "consumptionRateHourly":0, "assignmentsCount":0, "eligibleGpus":["T4"], "ineligibleGpus":["H100", "G4", "A100", "L4"], "eligibleTpus":["V5E1"], "ineligibleTpus":["V6E1"]}
"#;
    let mut usage = parse_colab_usage(
        "Current balance: 0.00 compute units\nUsage rate: 0.00/hr\nActive assignments: 0\n",
    );
    merge_ccu_capabilities_from_text(&mut usage, stderr_log);
    assert_eq!(usage.eligible_gpus, vec![ColabGpu::T4]);
    assert_eq!(
        usage.ineligible_gpus,
        vec![ColabGpu::H100, ColabGpu::G4, ColabGpu::A100, ColabGpu::L4]
    );
    assert_eq!(usage.eligible_tpus, vec!["V5E1"]);
    assert_eq!(usage.eligible_gpus_summary(), "T4 (Gratis)");

    // Cuenta Free (solo T4): Auto -> Small en T4; Ultra (G4) devuelve error explicativo sin HTTP 400.
    let free_plan = ColabLlmSize::Auto
        .resolve_for(
            &usage.eligible_gpus,
            &usage.ineligible_gpus,
            usage.remaining_cu,
            Glm53Tier::T251,
            None,
            None,
        )
        .expect("free auto plan");
    assert_eq!(free_plan.effective_size, ColabLlmSize::Small);
    assert_eq!(free_plan.gpu, ColabGpu::T4);
    assert!(!free_plan.uses_maya);
    assert!(is_colab_model_id(&free_plan.model_id));

    assert!(
        ColabLlmSize::Ultra
            .resolve_for(
                &usage.eligible_gpus,
                &usage.ineligible_gpus,
                usage.remaining_cu,
                Glm53Tier::T251,
                None,
                None,
            )
            .is_err()
    );

    // Cuenta Pro (T4 + L4 con saldo): Auto -> Medium en L4; Small sigue pudiendo elegirse en T4.
    let pro_gpus = vec![ColabGpu::T4, ColabGpu::L4];
    let pro_auto = ColabLlmSize::Auto
        .resolve_for(&pro_gpus, &[], Some(80.0), Glm53Tier::T251, None, None)
        .expect("pro auto");
    assert_eq!(pro_auto.effective_size, ColabLlmSize::Medium);
    assert_eq!(pro_auto.gpu, ColabGpu::L4);

    let pro_small = ColabLlmSize::Small
        .resolve_for(&pro_gpus, &[], Some(80.0), Glm53Tier::T251, None, None)
        .expect("pro small");
    assert_eq!(pro_small.gpu, ColabGpu::T4);

    // Cuenta Pro+ (G4 habilitada con saldo): Auto -> Ultra en G4 (Project Maya).
    let pro_plus = vec![ColabGpu::T4, ColabGpu::L4, ColabGpu::A100, ColabGpu::G4];
    let ultra_auto = ColabLlmSize::Auto
        .resolve_for(&pro_plus, &[], Some(150.0), Glm53Tier::T305, None, None)
        .expect("pro+ auto");
    assert_eq!(ultra_auto.effective_size, ColabLlmSize::Ultra);
    assert_eq!(ultra_auto.gpu, ColabGpu::G4);
    assert!(ultra_auto.uses_maya);

    // Adaptive GPU para 3D: Pro elige L4; Free cae limpio a T4.
    assert_eq!(
        resolve_adaptive_gpu(
            None,
            &[ColabGpu::L4, ColabGpu::A100, ColabGpu::T4],
            &[ColabGpu::T4],
            &[ColabGpu::L4, ColabGpu::A100, ColabGpu::G4],
            ColabGpu::T4
        )
        .unwrap(),
        ColabGpu::T4
    );
    assert_eq!(
        resolve_adaptive_gpu(
            None,
            &[ColabGpu::L4, ColabGpu::A100, ColabGpu::T4],
            &pro_plus,
            &[],
            ColabGpu::T4
        )
        .unwrap(),
        ColabGpu::L4
    );

    // Bootstrap Ollama usa /content/ollama y loopback 127.0.0.1:8090.
    let ollama_cmd = build_ollama_remote_bootstrap_cmd(
        "qwen2.5-coder:7b",
        "colab-small-qwen2.5-coder-7b",
        32_768,
    );
    assert!(ollama_cmd.contains("OLLAMA_MODELS=/content/ollama"));
    assert!(ollama_cmd.contains("127.0.0.1:8090"));
    assert!(ollama_cmd.contains("ollama cp"));
    assert!(ollama_cmd.contains("/api/generate"));
    assert!(ollama_cmd.contains("eval_count"));
}

#[test]
fn actual_colab_cli_names_and_dedicated_identity() {
    let output = "[colab] Creating session 'cockpit-llm'...\n[colab] Session READY.";
    assert_eq!(cli::extract_session_id(output), None);
    let list = parse_colab_sessions(
        "[cockpit-llm] gpu-t4-example | Hardware: T4 | Shape: Standard | Variant: GPU",
    );
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "cockpit-llm");
    assert_eq!(list[0].gpu, "T4");
    assert!(parse_colab_sessions(output).is_empty());
    let inv = build_colab_proxy_ssh_tunnel_command(
        "cockpit-llm",
        18100,
        8090,
        Some("/bin/colab"),
        Some("/test keys/id_ed25519_colab"),
        HostPlatform::Unix,
        None,
    );
    assert!(
        inv.args
            .iter()
            .any(|s| s.contains("--identity '/test keys/id_ed25519_colab'"))
    );
    assert!(
        inv.args
            .windows(2)
            .any(|w| w[0] == "-i" && w[1] == "/test keys/id_ed25519_colab")
    );
}

#[test]
fn colab_payloads_preserve_python_blocks_and_data() {
    let unusual = "quote \" ' \\ and newline\nprint(1)\0";
    let aud = build_audio_remote_command(
        ColabAudioTask::Stems,
        ColabAudioModel::Demucs,
        Some(unusual),
        Some("sample.wav"),
        "/content/test.tar.gz",
        1,
    );
    let mesh = build_3d_remote_command(
        Colab3dModel::Hunyuan3d2,
        Some("sample.png"),
        Some(unusual),
        "/content/test.glb",
    );
    let media = build_media_remote_command("upscale", unusual, "/content/test.png");
    assert!(aud.contains("demucs':\n    "));
    for script in [aud, mesh, media] {
        assert!(script.contains(&serde_json::to_string(unusual).unwrap()));
        if let Ok(status) = cli::hidden_command("python3")
            .args([
                "-c",
                "import sys; compile(sys.argv[1], '<colab>', 'exec')",
                &script,
            ])
            .status()
        {
            assert!(status.success());
        }
    }
}

#[test]
fn invalid_media_inputs_fail_before_allocation() {
    assert!(run_media_job("unknown", "x", None, None, None).is_err());
    assert!(run_media_job("upscale", "", None, None, None).is_err());
    assert!(run_media_job("cutout", "photo.jpg", Some("bad.mp4"), None, None).is_err());
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("real.png");
    std::fs::write(&original, b"original").unwrap();
    let f = original.to_str().unwrap();
    assert!(run_media_job("upscale", f, Some(f), None, None).is_err());
    assert_eq!(std::fs::read(original).unwrap(), b"original");
}

#[test]
fn restores_legacy_cockpit_session_names() {
    let saved = ColabRunnerState {
        session_id: Some("[cockpit-media-123]".into()),
        idle_timeout_mins: 29,
        ..Default::default()
    };
    let state = parse_saved_state(&serde_json::to_string(&saved).unwrap());
    assert_eq!(state.session_id.as_deref(), Some("cockpit-media-123"));
    assert_eq!(state.idle_timeout_mins, 29);
}

#[test]
fn strips_xssi_and_ansi_and_parses_kernel_json_and_errors_cleanly() {
    // 1. Google XSSI prefix `)]}'` + ANSI escape codes must not break usage or session JSON parsing.
    let xssi_usage = ")]}'\n{\"currentBalance\":42.5,\"consumptionRateHourly\":1.96,\"assignmentsCount\":1,\"eligibleGpus\":[\"T4\",\"L4\"]}";
    let parsed_u = parse_colab_usage(xssi_usage);
    assert_eq!(parsed_u.remaining_cu, Some(42.5));
    assert!((parsed_u.cu_per_hour - 1.96).abs() < 0.001);
    assert_eq!(parsed_u.eligible_gpus, vec![ColabGpu::T4, ColabGpu::L4]);

    let ansi_sessions = "\x1b[32m[cockpit-run-1] m-s-abc | Hardware: T4 | running 2m\x1b[0m";
    let parsed_s = parse_colab_sessions(ansi_sessions);
    assert_eq!(parsed_s.len(), 1);
    assert_eq!(parsed_s[0].id, "cockpit-run-1");
    assert_eq!(parsed_s[0].gpu, "T4");

    // 2. Jupyter kernel JSON output envelope (success & error).
    let ok_envelope = r#")]}'
{"status":"ok","outputs":[{"output_type":"stream","name":"stdout","text":"GPU: Tesla T4\n"},{"output_type":"execute_result","data":{"text/plain":"42"}}]}"#;
    let res_ok = parse_colab_exec_output("cockpit-runtime", false, ok_envelope, "", 120);
    assert!(res_ok.ok);
    assert!(res_ok.stdout.contains("Tesla T4"));
    assert!(res_ok.stdout.contains("42"));
    assert!(res_ok.kernel_error.is_none());

    let err_envelope = r#"{"status":"error","ename":"ZeroDivisionError","evalue":"division by zero","traceback":["Traceback...","ZeroDivisionError: division by zero"]}"#;
    let res_err = parse_colab_exec_output("cockpit-runtime", true, err_envelope, "", 55);
    assert!(!res_err.ok);
    assert!(res_err.kernel_error.as_deref().unwrap().contains("ZeroDivisionError"));

    // Plain output strips `[colab]` transport lines.
    let plain = "[colab] Executing script...\nhello from GPU\n[colab] Done.";
    let res_plain = parse_colab_exec_output("s1", false, plain, "", 40);
    assert!(res_plain.ok);
    assert_eq!(res_plain.stdout, "hello from GPU");

    // 3. Structured error classification.
    assert_eq!(
        diagnose_colab_error("google.auth.exceptions.RefreshError: invalid_grant (401)").kind,
        ColabErrorKind::AuthRequired
    );
    assert_eq!(
        diagnose_colab_error("HTTP 503: Cannot connect to GPU backend").kind,
        ColabErrorKind::CapacityUnavailable
    );
    assert_eq!(
        diagnose_colab_error("HTTP 429 quota exceeded for compute units").kind,
        ColabErrorKind::QuotaExhausted
    );
    assert_eq!(
        diagnose_colab_error("Session not found: cockpit-old").kind,
        ColabErrorKind::SessionNotFound
    );
    assert_eq!(
        diagnose_colab_error("Timeout tras 90s ejecutando colab").kind,
        ColabErrorKind::Timeout
    );
    assert_eq!(
        diagnose_colab_error(
            "No se pudo ejecutar `C:\\Users\\test\\colab.exe` (windows-native): Timeout tras 45s ejecutando `colab` (verifica login OAuth con `colab usage`)."
        )
        .kind,
        ColabErrorKind::Timeout
    );
    assert_eq!(
        diagnose_colab_error(
            "No se pudo ejecutar `colab` (windows-native): The system cannot find the file specified. (os error 2)"
        )
        .kind,
        ColabErrorKind::CliMissing
    );
    assert_eq!(
        diagnose_colab_error(
            "No se pudo ejecutar `C:\\Users\\test\\colab.exe` (windows-native): Access is denied. (os error 5)"
        )
        .kind,
        ColabErrorKind::Unknown
    );
    assert!(
        diagnose_colab_error("HTTP 401 unauthorized")
            .remediation
            .contains("Do NOT retry")
    );

    // 4. Remote path validation and pre-allocation input validation.
    assert_eq!(validate_remote_colab_path("data.csv").unwrap(), "/content/data.csv");
    assert_eq!(validate_remote_colab_path("/content/out/model.pt").unwrap(), "/content/out/model.pt");
    assert!(validate_remote_colab_path("../etc/passwd").is_err());
    assert!(validate_remote_colab_path("").is_err());
    assert!(run_python_code("   ", None, None, 30, true).is_err());
    assert!(upload_file("", None, None, None).is_err());
    assert!(download_file("../secret", "out.bin", None, None).is_err());
}
