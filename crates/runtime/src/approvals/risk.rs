use super::*;

/// Extrae el prefijo estable de un comando (ej. `git push`, `cargo build`, `npm install`)
/// usado para "Permitir en esta sesión". Para cadenas usa el primer segmento.
pub fn command_session_prefix(command: &str) -> String {
    analyze_command(command)
        .segments
        .first()
        .map(|s| segment_prefix(s))
        .unwrap_or_default()
}

/// Resultado del análisis léxico (consciente de comillas) de un comando de shell.
#[derive(Debug, Default)]
struct CommandAnalysis {
    /// Segmentos simples separados por `;`, `&&`, `||`, `|`, `&` o salto de línea.
    segments: Vec<String>,
    /// Sustitución de comandos/variables (`` ` ``, `$(`, `${`), heredoc o redirección a archivo.
    dangerous: bool,
}

fn is_benign_redirect_target(target: &str) -> bool {
    let t = target.trim().to_ascii_lowercase();
    matches!(
        t.as_str(),
        "&1" | "&2" | "/dev/null" | "$null" | "nul" | "/dev/stderr" | "/dev/stdout"
    )
}

/// Tokeniza el comando respetando comillas: separa segmentos y detecta construcciones
/// que impiden la auto-aprobación por prefijo. Redirecciones benignas (`2>&1`,
/// `>/dev/null`, `2>$null`) no cuentan como peligrosas.
fn analyze_command(command: &str) -> CommandAnalysis {
    let chars: Vec<char> = command.chars().collect();
    let mut out = CommandAnalysis::default();
    let mut cur = String::new();
    let (mut in_single, mut in_double) = (false, false);
    let mut i = 0;
    let push_seg = |cur: &mut String, out: &mut CommandAnalysis| {
        let seg = cur.trim();
        if !seg.is_empty() {
            out.segments.push(seg.to_string());
        }
        cur.clear();
    };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if in_single {
            if c == '\'' {
                in_single = false;
            }
            cur.push(c);
            i += 1;
            continue;
        }
        if c == '\\' && !cfg!(windows) && next.is_some() {
            cur.push(c);
            cur.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '`' || (c == '$' && matches!(next, Some('(') | Some('{'))) {
            out.dangerous = true;
        }
        if in_double {
            if c == '"' {
                in_double = false;
            }
            cur.push(c);
            i += 1;
            continue;
        }
        match c {
            '\'' => {
                in_single = true;
                cur.push(c);
            }
            '"' => {
                in_double = true;
                cur.push(c);
            }
            ';' | '\n' | '\r' => push_seg(&mut cur, &mut out),
            '|' | '&' => {
                // `2>&1` ya se consume en la rama de redirección; aquí `&`/`|` separan.
                push_seg(&mut cur, &mut out);
                if next == Some(c) {
                    i += 1;
                }
            }
            '>' | '<' => {
                if c == '<' && next == Some('<') {
                    out.dangerous = true; // heredoc
                }
                // Quitar descriptor numérico pegado (`2>`).
                if cur.ends_with(|ch: char| ch.is_ascii_digit()) {
                    cur.pop();
                }
                let mut j = i + 1;
                if chars.get(j) == Some(&'>') {
                    j += 1; // `>>`
                }
                while chars.get(j).is_some_and(|ch| *ch == ' ' || *ch == '\t') {
                    j += 1;
                }
                let start = j;
                while chars
                    .get(j)
                    .is_some_and(|ch| !ch.is_whitespace() && !matches!(ch, ';' | '|' | '\n' | '\r'))
                {
                    // `&` sólo forma parte del destino si va justo tras `>` (`>&1`).
                    if *chars.get(j).unwrap() == '&' && j != start {
                        break;
                    }
                    j += 1;
                }
                let target: String = chars[start..j].iter().collect();
                if c == '<' || !is_benign_redirect_target(&target) {
                    out.dangerous = true;
                }
                cur.push(' ');
                i = j;
                continue;
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    if in_single || in_double {
        out.dangerous = true;
    }
    push_seg(&mut cur, &mut out);
    out
}

fn is_env_assignment(tok: &str) -> bool {
    let Some((name, _)) = tok.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Tokens del segmento sin asignaciones de entorno iniciales (`FOO=bar cmd ...`).
fn segment_tokens(seg: &str) -> Vec<String> {
    let low = seg.to_ascii_lowercase();
    low.split_whitespace()
        .skip_while(|t| is_env_assignment(t))
        .map(str::to_string)
        .collect()
}

fn program_base(tok: &str) -> String {
    let t = tok.trim_matches(|c| c == '"' || c == '\'');
    let base = t.rsplit(['/', '\\']).next().unwrap_or(t);
    base.strip_suffix(".exe").unwrap_or(base).to_string()
}

/// Prefijo estable por segmento: programa + subcomando (si parece un verbo, no un archivo/URL/flag).
fn segment_prefix(seg: &str) -> String {
    let toks = segment_tokens(seg);
    let Some(first) = toks.first() else {
        return String::new();
    };
    let prog = program_base(first);
    match toks.get(1) {
        Some(sub)
            if sub.len() <= 24
                && !sub.starts_with('-')
                && sub.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
        {
            format!("{prog} {sub}")
        }
        _ => prog,
    }
}

const SAFE_PREFIXES: &[&str] = &[
    "git status",
    "git diff",
    "git log",
    "git branch",
    "git show",
    "git grep",
    "git rev-parse",
    "git ls-files",
    "git blame",
    "git remote -v",
    "ls",
    "dir",
    "pwd",
    "cat",
    "head",
    "tail",
    "wc",
    "sort",
    "uniq",
    "cut",
    "tr",
    "jq",
    "file",
    "stat",
    "du",
    "df",
    "tree",
    "rg",
    "grep",
    "egrep",
    "which",
    "where",
    "type",
    "echo",
    "true",
    "get-childitem",
    "get-content",
    "get-location",
    "select-string",
    "select-object",
    "measure-object",
    "test-path",
    "cargo check",
    "cargo test",
    "cargo clippy",
    "cargo metadata",
    "cargo tree",
    "npm test",
    "npm run lint",
    "node --check",
    "node --test",
    "node --version",
    "python --version",
    "python3 --version",
    "pytest",
    "go test",
    "go vet",
];

/// Riesgo de un segmento simple (sin metacaracteres) excluyendo patrones High globales.
fn segment_is_safe(seg: &str) -> bool {
    let toks = segment_tokens(seg);
    if toks.is_empty() {
        return true;
    }
    let mut norm_toks = toks.clone();
    norm_toks[0] = program_base(&toks[0]);
    let norm = norm_toks.join(" ");
    match norm_toks[0].as_str() {
        "find" => !norm_toks.iter().skip(1).any(|tok| {
            matches!(
                tok.as_str(),
                "-exec" | "-execdir" | "-ok" | "-okdir" | "-delete" | "-fprint" | "-fprintf" | "-fls"
            )
        }),
        "sort" => !norm_toks.iter().any(|t| t == "-o" || t.starts_with("--output")),
        _ => SAFE_PREFIXES
            .iter()
            .any(|pref| matches_safe_word_prefix(&norm, pref)),
    }
}

fn has_split_rm_rf(norm: &str) -> bool {
    // Check each shell segment separated by `;`, `&&`, `||`, `|`, `\n`
    for seg in norm.split([';', '|', '&', '\n', '\r']) {
        let tokens: Vec<&str> = seg.split_whitespace().collect();
        let Some(first) = tokens.first() else {
            continue;
        };
        let cmd_name = first.rsplit('/').next().unwrap_or(first);
        if cmd_name != "rm" {
            continue;
        }
        let mut has_r = false;
        let mut has_f = false;
        for tok in tokens.iter().skip(1) {
            if *tok == "--" {
                break;
            }
            if *tok == "--recursive" {
                has_r = true;
            } else if *tok == "--force" {
                has_f = true;
            } else if let Some(flags) = tok.strip_prefix('-').filter(|s| !s.starts_with('-')) {
                if flags.contains('r') {
                    has_r = true;
                }
                if flags.contains('f') {
                    has_f = true;
                }
            }
        }
        if has_r && has_f {
            return true;
        }
    }
    false
}

fn has_piped_shell_exec(norm: &str) -> bool {
    let mut rest = norm;
    while let Some(idx) = rest.find('|') {
        let after = &rest[idx + 1..];
        if after.starts_with('|') {
            rest = &after[1..];
            continue;
        }
        let first_tok = after.split_whitespace().next().unwrap_or("");
        let base = first_tok.rsplit('/').next().unwrap_or(first_tok);
        if matches!(base, "sh" | "bash" | "zsh" | "dash" | "ash" | "ksh" | "iex" | "pwsh" | "powershell") {
            return true;
        }
        if base == "env" {
            let second = after.split_whitespace().nth(1).unwrap_or("");
            let second_base = second.rsplit('/').next().unwrap_or(second);
            if matches!(second_base, "sh" | "bash" | "zsh" | "dash") {
                return true;
            }
        }
        rest = after;
    }
    false
}

fn matches_safe_word_prefix(norm: &str, pref: &str) -> bool {
    norm == pref || norm.strip_prefix(pref).is_some_and(|rest| rest.starts_with(' '))
}

/// Clasifica el riesgo de un comando de shell para decidir si requiere confirmación interactiva.
pub fn classify_command_risk(command: &str) -> (CommandRisk, &'static str) {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return (CommandRisk::Safe, "Comando vacío");
    }
    let low = trimmed.to_ascii_lowercase();
    let norm: String = low.split_whitespace().collect::<Vec<_>>().join(" ");

    // 1. Patrones de alto riesgo (destructivos, privilegios, ejecución remota, force-push).
    const HIGH_PATTERNS: &[(&str, &str)] = &[
        ("rm -rf", "Borrado recursivo forzado (`rm -rf`)"),
        ("rm -fr", "Borrado recursivo forzado (`rm -fr`)"),
        ("remove-item ", "Borrado de archivos en PowerShell (`Remove-Item`)"),
        ("del /f", "Borrado forzado en Windows (`del /f`)"),
        ("rmdir /s", "Borrado recursivo de carpetas (`rmdir /s`)"),
        ("git push --force", "Force-push que reescribe historial remoto"),
        ("git push -f", "Force-push que reescribe historial remoto"),
        ("git reset --hard", "Reseteo destructivo del árbol de trabajo (`git reset --hard`)"),
        ("git clean -f", "Limpieza permanente de archivos sin rastrear (`git clean -f`)"),
        ("git checkout -- ", "Descarte destructivo de cambios locales"),
        ("sudo ", "Ejecución con privilegios elevados (`sudo`)"),
        ("chmod 777", "Permisos globales inseguros (`chmod 777`)"),
        ("chown -r", "Cambio recursivo de propietario (`chown -R`)"),
        ("drop table", "Eliminación de tabla SQL (`DROP TABLE`)"),
        ("drop database", "Eliminación de base de datos SQL (`DROP DATABASE`)"),
        ("truncate table", "Vaciado destructivo de tabla SQL (`TRUNCATE TABLE`)"),
        ("format-volume", "Formateo de volumen de disco"),
        ("mkfs.", "Formateo de sistema de archivos"),
        ("dd if=", "Escritura de bloques cruda (`dd`)"),
        ("reg delete", "Eliminación de claves del registro de Windows"),
        ("shutdown", "Apagado o reinicio del sistema"),
        ("| sh", "Ejecución directa de script remoto (`| sh`)"),
        ("| bash", "Ejecución directa de script remoto (`| bash`)"),
        ("| /bin/sh", "Ejecución directa de script remoto (`| /bin/sh`)"),
        ("| /bin/bash", "Ejecución directa de script remoto (`| /bin/bash`)"),
        ("| iex", "Ejecución directa de script remoto (`| iex`)"),
        ("invoke-expression", "Ejecución dinámica en PowerShell (`Invoke-Expression`)"),
        ("curl -x delete", "Petición HTTP DELETE externa"),
    ];
    for &(needle, reason) in HIGH_PATTERNS {
        if norm.contains(needle) {
            return (CommandRisk::High, reason);
        }
    }
    if has_split_rm_rf(&norm) {
        return (CommandRisk::High, "Borrado recursivo forzado (`rm -r -f`)");
    }
    if has_piped_shell_exec(&norm) {
        return (CommandRisk::High, "Ejecución directa de script remoto vía pipe a shell");
    }

    // 2. Solo lectura: cada segmento de la cadena (pipes/`;`/`&&`) debe ser seguro y sin
    //    sustituciones ni redirecciones a archivo.
    let analysis = analyze_command(trimmed);
    if !analysis.dangerous && analysis.segments.iter().all(|s| segment_is_safe(s)) {
        return (CommandRisk::Safe, "Inspección o verificación de solo lectura");
    }
    if matches_safe_word_prefix(&norm, "find") && analysis.segments.len() == 1 {
        return (CommandRisk::Moderate, "Comando `find` con acción mutante o ejecución");
    }

    (CommandRisk::Moderate, "Comando de ejecución o modificación local")
}

/// Comprueba si el comando ya fue autorizado de forma permanente o para esta sesión.
pub fn is_session_allowed_in(dir: &Path, command: &str) -> bool {
    let perm = load_permanent_store_in(dir);
    if perm.allow_all_forever {
        return true;
    }
    let (risk, _) = classify_command_risk(command);
    // Safe lo decide el llamador (no se cachea); High nunca se auto-aprueba por prefijo.
    if risk != CommandRisk::Moderate {
        return false;
    }
    // Cadenas: se auto-aprueban sólo si TODOS los segmentos son seguros o ya autorizados,
    // y no hay sustituciones (`$(`, `` ` ``) ni redirecciones a archivo.
    let analysis = analyze_command(command);
    if analysis.dangerous || analysis.segments.is_empty() {
        return false;
    }
    let session = load_store_in(dir).session_allow_prefixes;
    analysis.segments.iter().all(|seg| {
        if segment_is_safe(seg) {
            return true;
        }
        let pref = segment_prefix(seg);
        !pref.is_empty()
            && (perm.forever_allow_prefixes.iter().any(|p| p == &pref)
                || session.iter().any(|p| p == &pref))
    })
}

/// Prefijos cacheables (segmentos no seguros) de un comando; vacío si no es cacheable.
pub(super) fn cacheable_prefixes(command: &str, risk: CommandRisk) -> Vec<String> {
    if risk == CommandRisk::High {
        return Vec::new();
    }
    let analysis = analyze_command(command);
    if analysis.dangerous {
        return Vec::new();
    }
    let mut out = Vec::new();
    for seg in &analysis.segments {
        if segment_is_safe(seg) {
            continue;
        }
        let pref = segment_prefix(seg);
        if pref.is_empty() {
            return Vec::new();
        }
        if !out.contains(&pref) {
            out.push(pref);
        }
    }
    out
}
