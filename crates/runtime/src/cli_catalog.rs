//! Local, opt-in interactive CLI sessions. Discovery never executes a program.
use std::path::{Path, PathBuf};

pub const PIN_LIMIT: usize = 4;
#[derive(Clone, Copy, Debug)]
pub struct Cli {
    pub id: &'static str,
    pub name: &'static str,
    pub free_or_oss: bool,
    pub install_hint: &'static str,
}

macro_rules! catalog {
    ($($id:literal => ($name:literal, $free_or_oss:expr, $install_hint:literal)),+ $(,)?) => {
        pub const CATALOG: &[Cli] = &[$(Cli {
            id: $id,
            name: $name,
            free_or_oss: $free_or_oss,
            install_hint: $install_hint,
        }),+];
    };
}

catalog! {
    "claude" => ("Claude Code", false, "npm i -g @anthropic-ai/claude-code"),
    "codex" => ("Codex", false, "npm i -g @openai/codex"),
    "agy" => ("Antigravity", true, "curl -fsSL https://antigravity.google/install.sh | sh"),
    "grok" => ("Grok CLI", true, "npm i -g @vibe-kit/grok-cli"),
    "opencode" => ("OpenCode", true, "curl -fsSL https://opencode.ai/install | bash"),
    "gemini" => ("Gemini", true, "npm i -g @google/gemini-cli"),
    "copilot" => ("Copilot", false, "npm i -g @github/copilot"),
    "qwen" => ("Qwen Code", true, "npm i -g @qwen-code/qwen-code"),
    "aider" => ("Aider", true, "pip install aider-install && aider-install"),
    "amp" => ("Amp", false, "npm i -g @sourcegraph/amp"),
    "kiro-cli" => ("Kiro", false, "curl -fsSL https://cli.kiro.dev/install | bash"),
    "goose" => ("Goose", true, "brew install block-goose-cli"),
    "cline" => ("Cline", true, "npm i -g cline"),
    "roo" => ("Roo Code", true, "npm i -g @roocode/cli"),
    "vibe" => ("Mistral Vibe", true, "pip install mistral-vibe"),
    "cursor-agent" => ("Cursor", false, "curl -fsSL https://cursor.com/install | bash"),
    "crush" => ("Crush", true, "brew install charmbracelet/tap/crush"),
    "kilocode" => ("Kilo Code", true, "npm i -g @kilocode/cli"),
    "plandex" => ("Plandex", true, "curl -sL https://plandex.ai/install.sh | bash"),
    "cn" => ("Continue CLI", true, "npm i -g @continuedev/cli"),
    "ollama" => ("Ollama", true, "brew install ollama · curl -fsSL https://ollama.com/install.sh | sh"),
    "interpreter" => ("Open Interpreter", true, "pip install open-interpreter"),
    "cody" => ("Cody", true, "npm i -g @sourcegraph/cody"),
    "forge" => ("ForgeCode", true, "npm i -g forgecode"),
    "mods" => ("Charm Mods", true, "brew install charmbracelet/tap/mods"),
    "droid" => ("Droid", true, "curl -fsSL https://app.factory.ai/cli | sh"),
}

pub fn by_id(id: &str) -> Option<&'static Cli> {
    CATALOG.iter().find(|cli| cli.id == id)
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

fn search_dirs() -> Vec<PathBuf> {
    // Never resolve a relative PATH entry against the untrusted project.
    let mut dirs: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    if let Some(home) = std::env::home_dir().filter(|p| p.is_absolute()) {
        for suffix in [
            ".local/bin",
            ".cargo/bin",
            ".gemini/bin",
            ".agy/bin",
            ".opencode/bin",
            ".bun/bin",
            ".npm-global/bin",
            ".volta/bin",
            ".pnpm",
            ".nvm/current/bin",
            ".pyenv/shims",
            ".asdf/shims",
            ".mise/shims",
            "AppData/Roaming/npm",
        ] {
            dirs.push(home.join(suffix));
        }
    }
    #[cfg(unix)]
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs
}

pub fn resolve(id: &str) -> Option<PathBuf> {
    resolve_name(by_id(id)?.id)
}

pub(crate) fn gws_path() -> Option<PathBuf> {
    resolve_name("gws")
}

fn resolve_name(name: &str) -> Option<PathBuf> {
    let dirs = search_dirs();
    #[cfg(windows)]
    let suffixes = [".exe", ".cmd"];
    #[cfg(not(windows))]
    let suffixes = [""];
    for dir in dirs {
        for ext in suffixes {
            let candidate = dir.join(format!("{name}{ext}"));
            if executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn normalized(ids: Vec<String>) -> Vec<String> {
    let mut pins = Vec::new();
    for id in ids {
        if by_id(&id).is_some() && !pins.contains(&id) {
            pins.push(id);
        }
        if pins.len() == PIN_LIMIT {
            break;
        }
    }
    pins
}

fn pin_path() -> PathBuf {
    crate::skills::app_data_dir().join("cli-pins.json")
}
fn read(path: &Path) -> Result<Vec<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(normalized)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.to_string()),
    }
}

fn toggle_at(path: &Path, id: &str) -> Result<Vec<String>, String> {
    if by_id(id).is_none() {
        return Err("Unknown CLI".into());
    }
    let mut pins = read(path)?;
    if let Some(i) = pins.iter().position(|item| item == id) {
        pins.remove(i);
    } else if pins.len() < PIN_LIMIT {
        pins.push(id.to_owned());
    } else {
        return Err("4/4".into());
    }
    let bytes = serde_json::to_vec(&pins).map_err(|e| e.to_string())?;
    crate::workspace_state::atomic_write_bytes(path, &bytes)?;
    Ok(pins)
}

#[derive(Default)]
pub struct Picker {
    pub expanded: bool,
    pub pins: Vec<String>,
    pub installed: Vec<&'static str>,
}

impl Picker {
    pub fn refresh(&mut self) {
        self.pins = read(&pin_path()).unwrap_or_default();
        self.installed = CATALOG
            .iter()
            .filter(|c| resolve(c.id).is_some())
            .map(|c| c.id)
            .collect();
    }
    pub fn toggle(&mut self, id: &str) -> Result<(), String> {
        self.pins = toggle_at(&pin_path(), id)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_catalog_names_can_launch() {
        for bad in [
            "",
            "./codex",
            "gemini --yolo",
            "amp;id",
            "../claude",
            "agent",
            "cursor-agent\n",
        ] {
            assert!(resolve(bad).is_none());
        }
        for (i, cli) in CATALOG.iter().enumerate() {
            assert!(!CATALOG[..i].iter().any(|c| c.id == cli.id));
        }
    }
    #[test]
    fn pins_persist_and_a_fifth_never_evicts() {
        let dir = std::env::temp_dir().join(format!("cockpit-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pins.json");
        std::fs::write(&path, br#"["fake","gemini","gemini","codex"]"#).unwrap();
        toggle_at(&path, "copilot").unwrap();
        toggle_at(&path, "claude").unwrap();
        assert!(toggle_at(&path, "amp").is_err());
        assert_eq!(
            read(&path).unwrap(),
            ["gemini", "codex", "copilot", "claude"]
        );
        toggle_at(&path, "codex").unwrap();
        assert_eq!(
            toggle_at(&path, "amp").unwrap(),
            ["gemini", "copilot", "claude", "amp"]
        );
        std::fs::write(&path, b"broken").unwrap();
        assert!(toggle_at(&path, "amp").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"broken");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn grok_and_free_oss_clis_are_cataloged_unique_and_have_install_hints() {
        assert_eq!(PIN_LIMIT, 4);
        let expected_new = [
            ("grok", "Grok CLI"),
            ("crush", "Crush"),
            ("kilocode", "Kilo Code"),
            ("plandex", "Plandex"),
            ("cn", "Continue CLI"),
            ("ollama", "Ollama"),
            ("interpreter", "Open Interpreter"),
            ("cody", "Cody"),
            ("forge", "ForgeCode"),
            ("mods", "Charm Mods"),
            ("droid", "Droid"),
        ];
        for (id, name) in expected_new {
            let cli = by_id(id).unwrap_or_else(|| panic!("missing CLI `{id}` in CATALOG"));
            assert_eq!(cli.name, name);
            assert!(cli.free_or_oss, "expected `{id}` to be marked free_or_oss");
            assert!(
                !cli.install_hint.trim().is_empty(),
                "expected non-empty install_hint for `{id}`"
            );
        }
        let mut seen = std::collections::HashSet::new();
        for cli in CATALOG {
            assert!(seen.insert(cli.id), "duplicate CLI id `{}`", cli.id);
            assert!(!cli.name.trim().is_empty());
            assert!(
                !cli.install_hint.trim().is_empty(),
                "missing install_hint for `{}`",
                cli.id
            );
        }
        for dir in search_dirs() {
            assert!(dir.is_absolute(), "search_dirs returned relative path: {dir:?}");
        }
    }
}
