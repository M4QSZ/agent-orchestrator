use super::*;

/// Construye un túnel SSH local estricto usando `colab ssh --proxy-mode -s <session_id>` (compatible con `google-colab-cli >= 0.8`).
/// Soporta `ssh.exe` nativo en Windows cuando `colab_bin` es ejecutable Windows, `ssh` nativo en Unix y fallback WSL2.
pub fn build_colab_proxy_ssh_tunnel_command(
    session_id: &str,
    local_port: u16,
    remote_port: u16,
    colab_bin: Option<&str>,
    identity_file: Option<&str>,
    platform: HostPlatform,
    wsl_distro: Option<&str>,
) -> ColabCliInvocation {
    let forward = format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}");
    let clean_bin = colab_bin.map(str::trim).filter(|s| !s.is_empty());
    let clean_id = identity_file.map(str::trim).filter(|s| !s.is_empty());
    // The proxy authorizes the public key and OpenSSH must sign with the same identity.
    let identity = clean_id.map(|p| format!(" --identity {}", sh_quote(p))).unwrap_or_default();

    match platform {
        HostPlatform::Unix => {
            let bin = clean_bin.unwrap_or("colab");
            let proxy_cmd = format!(
                "{} ssh --proxy-mode -s {}{identity}",
                sh_quote(bin),
                sh_quote(session_id)
            );
            let mut ssh_args = vec![
                "-N".to_string(),
                "-o".into(),
                "ExitOnForwardFailure=yes".into(),
                "-o".into(),
                "ServerAliveInterval=30".into(),
                "-o".into(),
                "ServerAliveCountMax=3".into(),
                "-o".into(),
                "StrictHostKeyChecking=no".into(),
                "-o".into(),
                "UserKnownHostsFile=/dev/null".into(),
                "-o".into(),
                format!("ProxyCommand={proxy_cmd}"),
            ];
            if let Some(id) = clean_id {
                ssh_args.push("-i".into());
                ssh_args.push(id.to_string());
            }
            ssh_args.push("-L".into());
            ssh_args.push(forward);
            ssh_args.push("root@colab".into());
            ColabCliInvocation {
                program: "ssh".into(),
                args: ssh_args,
                mode: "native-ssh".into(),
            }
        }
        HostPlatform::Windows => {
            if let Some(bin) = clean_bin.filter(|b| looks_like_windows_binary(b)) {
                let identity = clean_id.map(|p| format!(" --identity \"{p}\"")).unwrap_or_default();
                let proxy_cmd = format!("\"{bin}\" ssh --proxy-mode -s {session_id}{identity}");
                let mut ssh_args = vec![
                    "-N".to_string(),
                    "-o".into(),
                    "ExitOnForwardFailure=yes".into(),
                    "-o".into(),
                    "ServerAliveInterval=30".into(),
                    "-o".into(),
                    "ServerAliveCountMax=3".into(),
                    "-o".into(),
                    "StrictHostKeyChecking=no".into(),
                    "-o".into(),
                    "UserKnownHostsFile=NUL".into(),
                    "-o".into(),
                    format!("ProxyCommand={proxy_cmd}"),
                ];
                if let Some(id) = clean_id {
                    ssh_args.push("-i".into());
                    ssh_args.push(id.to_string());
                }
                ssh_args.push("-L".into());
                ssh_args.push(forward);
                ssh_args.push("root@colab".into());
                return ColabCliInvocation {
                    program: "ssh.exe".into(),
                    args: ssh_args,
                    mode: "native-ssh".into(),
                };
            }

            let bin_part = clean_bin.map(sh_quote).unwrap_or_else(|| "colab".into());
            let proxy_cmd = format!("{bin_part} ssh --proxy-mode -s {}{identity}", sh_quote(session_id));
            let mut ssh_args = vec![
                "-N".to_string(),
                "-o".into(),
                "ExitOnForwardFailure=yes".into(),
                "-o".into(),
                "ServerAliveInterval=30".into(),
                "-o".into(),
                "ServerAliveCountMax=3".into(),
                "-o".into(),
                "StrictHostKeyChecking=no".into(),
                "-o".into(),
                "UserKnownHostsFile=/dev/null".into(),
                "-o".into(),
                format!("ProxyCommand={proxy_cmd}"),
            ];
            if let Some(id) = clean_id {
                ssh_args.push("-i".into());
                ssh_args.push(id.to_string());
            }
            ssh_args.push("-L".into());
            ssh_args.push(forward);
            ssh_args.push("root@colab".into());
            let quoted: Vec<String> = ssh_args.iter().map(|a| sh_quote(a)).collect();
            let script = format!("export PATH=\"$HOME/.local/bin:$PATH\"; ssh {}", quoted.join(" "));
            let mut args = Vec::new();
            if let Some(distro) = wsl_distro.map(str::trim).filter(|s| !s.is_empty()) {
                args.push("-d".into());
                args.push(distro.to_string());
            }
            args.push("--".into());
            args.push("bash".into());
            args.push("-lc".into());
            args.push(script);
            ColabCliInvocation {
                program: "wsl.exe".into(),
                args,
                mode: "wsl2-ssh".into(),
            }
        }
    }
}

/// Ejecuta un comando POSIX arbitrario (por ej. `ssh -N -L ...` en WSL2 o Unix) sin ventanas visibles.
pub fn build_ssh_tunnel_command(
    ssh_target: &str,
    local_port: u16,
    remote_port: u16,
    identity_file: &str,
    platform: HostPlatform,
    wsl_distro: Option<&str>,
) -> ColabCliInvocation {
    let forward = format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}");
    let ssh_args = vec![
        "-N".to_string(),
        "-o".into(),
        "ExitOnForwardFailure=yes".into(),
        "-o".into(),
        "ServerAliveInterval=30".into(),
        "-o".into(),
        "ServerAliveCountMax=3".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
        "-i".into(),
        identity_file.to_string(),
        "-L".into(),
        forward,
        ssh_target.to_string(),
    ];
    match platform {
        HostPlatform::Unix => ColabCliInvocation {
            program: "ssh".into(),
            args: ssh_args,
            mode: "native-ssh".into(),
        },
        HostPlatform::Windows => {
            let quoted: Vec<String> = ssh_args.iter().map(|a| sh_quote(a)).collect();
            let script = format!("ssh {}", quoted.join(" "));
            let mut args = Vec::new();
            if let Some(distro) = wsl_distro.map(str::trim).filter(|s| !s.is_empty()) {
                args.push("-d".into());
                args.push(distro.to_string());
            }
            args.push("--".into());
            args.push("bash".into());
            args.push("-lc".into());
            args.push(script);
            ColabCliInvocation {
                program: "wsl.exe".into(),
                args,
                mode: "wsl2-ssh".into(),
            }
        }
    }
}
