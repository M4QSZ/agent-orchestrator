//! Solvers matemáticos (Z3, CaDiCaL/DRAT, SymPy, OR-Tools, FLINT, CVXPY, PySR) y verificador Lean 4.

use std::fs;
use std::path::Path;
use std::process::Command;

use super::archive::MathSolverOpts;
use super::radar::run_novelty_radar;
use super::runner::{DEFAULT_TIMEOUT_SECS, run_command_with_timeout, run_uv_python_with_timeout};

/// Ejecuta código Python matemático con la pila estándar (`z3`, `python-sat`, `sympy`, `numpy`, `scipy`, `networkx`).
pub fn run_math_solver(root: &Path, code: &str) -> Result<String, String> {
    run_math_solver_with_opts(root, code, &MathSolverOpts::default())
}

/// Ejecuta el solver matemático con `PySR` y paquetes adicionales opcionales.
pub fn run_math_solver_ext(
    root: &Path,
    code: &str,
    use_pysr: bool,
    extra_packages: &[String],
) -> Result<String, String> {
    run_math_solver_with_opts(
        root,
        code,
        &MathSolverOpts {
            use_pysr,
            extra_packages: extra_packages.to_vec(),
            ..Default::default()
        },
    )
}

/// Ejecuta el solver matemático activando motores élite bajo demanda (`OR-Tools`, `FLINT`, `CVXPY`, `PySR`).
pub fn run_math_solver_with_opts(
    root: &Path,
    code: &str,
    opts: &MathSolverOpts,
) -> Result<String, String> {
    let mut pkgs: Vec<&str> = vec![
        "z3-solver",
        "python-sat",
        "sympy",
        "numpy",
        "scipy",
        "networkx",
    ];
    if opts.use_ortools {
        pkgs.push("ortools");
    }
    if opts.use_flint {
        pkgs.push("python-flint");
        pkgs.push("mpmath");
    }
    if opts.use_cvxpy {
        pkgs.push("cvxpy");
        pkgs.push("highspy");
    }
    if opts.use_pysr {
        pkgs.push("pysr");
    }
    for ep in &opts.extra_packages {
        let t = ep.trim();
        if !t.is_empty() && !pkgs.contains(&t) {
            pkgs.push(t);
        }
    }
    run_uv_python_with_timeout(
        root,
        &pkgs,
        code,
        opts.timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS),
    )
}

/// Solver SAT de combinatoria dura con CaDiCaL 1.9.5 (`Cadical195`) y certificado DRAT verificado.
pub fn run_sat_solver(root: &Path, code_or_cnf: &str) -> Result<String, String> {
    run_sat_solver_with_timeout(root, code_or_cnf, DEFAULT_TIMEOUT_SECS)
}

/// Variante de `run_sat_solver` con timeout configurable.
pub fn run_sat_solver_with_timeout(
    root: &Path,
    code_or_cnf: &str,
    timeout_secs: u64,
) -> Result<String, String> {
    let trimmed = code_or_cnf.trim();
    if trimmed.starts_with("p cnf")
        || trimmed.lines().any(|l| l.trim_start().starts_with("p cnf"))
    {
        let cockpit_dir = root.join(".cockpit");
        let _ = fs::create_dir_all(&cockpit_dir);
        let cnf_path = cockpit_dir.join("problem.cnf");
        let drat_path = cockpit_dir.join("unsat_proof.drat");
        let _ = fs::write(&cnf_path, trimmed);
        let cnf_file_json = serde_json::to_string(&cnf_path.to_string_lossy()).unwrap_or_default();
        let drat_json = serde_json::to_string(&drat_path.to_string_lossy()).unwrap_or_default();
        let cnf_json = serde_json::to_string(trimmed).unwrap_or_else(|_| "\"\"".into());
        let wrapper = format!(
            r#"import shutil, subprocess, time
from pysat.formula import CNF
from pysat.solvers import Cadical195

t0 = time.perf_counter()
cnf = CNF(from_string={cnf_json})
with Cadical195(bootstrap_with=cnf.clauses, with_proof=True) as solver:
    sat = solver.solve()
    dt = (time.perf_counter() - t0) * 1000.0
    print(f"SOLVER=CaDiCaL195 vars={{cnf.nv}} clauses={{len(cnf.clauses)}} time_ms={{dt:.2f}}")
    if sat:
        model = solver.get_model() or []
        pos = [lit for lit in model if lit > 0][:40]
        print(f"STATUS=SAT sample_positive_lits={{pos}}")
        print("SCORE=1.0")
    else:
        proof = solver.get_proof() or []
        drat_file = {drat_json}
        cnf_file = {cnf_file_json}
        with open(drat_file, "w", encoding="utf-8") as f:
            f.write("\n".join(proof))
        drat_status = "unverified (install drat-trim or cake_lpr for formal check)"
        for checker in ("drat-trim", "cake_lpr"):
            if shutil.which(checker):
                r = subprocess.run([checker, cnf_file, drat_file], capture_output=True, text=True)
                drat_status = f"VERIFIED_BY_{{checker}}" if r.returncode == 0 else f"CHECK_FAILED_{{checker}}: {{r.stdout.strip()}} {{r.stderr.strip()}}"
                break
        print(f"STATUS=UNSAT drat_proof_lines={{len(proof)}} drat_certificate={{drat_file}} drat_check={{drat_status}}")
        print("SCORE=1.0" if drat_status.startswith("VERIFIED_BY_") else "SCORE=0.8")
"#
        );
        return run_uv_python_with_timeout(root, &["python-sat", "numpy"], &wrapper, timeout_secs);
    }
    run_uv_python_with_timeout(
        root,
        &["python-sat", "z3-solver", "numpy", "networkx"],
        trimmed,
        timeout_secs,
    )
}

/// Extrae teoremas/lemas declarados, líneas con `sorry` y consultas automáticas para Mathlib4.
pub(super) fn parse_lean_diagnostics(
    lean_code: &str,
    compiler_output: &str,
) -> (Vec<String>, Vec<usize>, Option<String>) {
    let mut decls = Vec::new();
    let mut sorry_lines = Vec::new();
    for (idx, line) in lean_code.lines().enumerate() {
        let t = line.trim();
        if t.contains("sorry") && !t.starts_with("--") {
            sorry_lines.push(idx + 1);
        }
        for kw in ["theorem ", "lemma "] {
            if let Some(rest) = t.strip_prefix(kw) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.' || *c == '\'')
                    .collect();
                if !name.is_empty() {
                    decls.push(name);
                }
            }
        }
    }

    let mut auto_query: Option<String> = None;
    for line in compiler_output.lines() {
        if let Some(pos) = line.find("unknown identifier '") {
            let rest = &line[pos + "unknown identifier '".len()..];
            if let Some(end) = rest.find('\'') {
                let ident = rest[..end].trim();
                if !ident.is_empty() {
                    auto_query = Some(ident.to_string());
                    break;
                }
            }
        }
        if let Some(pos) = line.find("⊢ ") {
            let goal = line[pos + "⊢ ".len()..].trim();
            if !goal.is_empty() {
                auto_query = Some(goal.chars().take(80).collect());
            }
        }
    }
    (decls, sorry_lines, auto_query)
}

/// Verificador formal Lean 4 con chequeo anti-trampa `#print axioms` y búsqueda automática en Mathlib4.
pub fn run_lean_verify(
    root: &Path,
    lean_code: &str,
    lemma_query: Option<&str>,
) -> Result<String, String> {
    let cockpit_dir = root.join(".cockpit");
    let _ = fs::create_dir_all(&cockpit_dir);
    let lean_file = cockpit_dir.join("proof.lean");

    let (decls, sorry_lines, _) = parse_lean_diagnostics(lean_code, "");
    let mut code_to_verify = lean_code.to_string();
    if !lean_code.contains("#print axioms")
        && let Some(last_decl) = decls.last()
    {
        code_to_verify.push_str(&format!("\n\n#print axioms {last_decl}\n"));
    }
    fs::write(&lean_file, &code_to_verify)
        .map_err(|e| format!("Error escribiendo proof.lean: {e}"))?;

    let mut report = format!("# Lean 4 Formal Verifier (`{}`)\n\n", lean_file.display());
    if !sorry_lines.is_empty() {
        report.push_str(&format!("- **Subgoals `sorry` pendientes (líneas):** `{sorry_lines:?}`\n"));
    }

    let mut lean_cmd =
        if root.join("lakefile.lean").is_file() || root.join("lakefile.toml").is_file() {
            let mut c = Command::new("lake");
            c.args(["env", "lean", &lean_file.to_string_lossy()]);
            c
        } else {
            let mut c = Command::new("lean");
            c.arg(&lean_file);
            c
        };
    lean_cmd.current_dir(root);

    let mut combined_out = String::new();
    match run_command_with_timeout(lean_cmd, DEFAULT_TIMEOUT_SECS, "Lean 4") {
        Ok((ok, status_str, stdout, stderr)) => {
            combined_out = format!("{stdout}\n{stderr}");
            let has_sorry_ax = combined_out.contains("sorryAx") || !sorry_lines.is_empty();
            if ok && !has_sorry_ax {
                report.push_str("- **STATUS:** `VERIFIED_QED` (0 errores Lean 4, 0 `sorry`, `#print axioms` verificado).\n");
                if !stdout.trim().is_empty() {
                    report.push_str(&format!("```text\n{}\n```\n", stdout.trim()));
                }
                report.push_str("SCORE=1.0\n");
            } else if ok && has_sorry_ax {
                report.push_str("- **STATUS:** `PARTIAL_SORRY` (compila, pero usa `sorry` / `sorryAx`).\n");
                if !stdout.trim().is_empty() {
                    report.push_str(&format!("```text\n{}\n```\n", stdout.trim()));
                }
                report.push_str("SCORE=0.5\n");
            } else {
                report.push_str(&format!(
                    "- **STATUS:** `COMPILER_ERROR` ({status_str})\n```text\n{}\n{}\n```\nSCORE=0.0\n",
                    stdout.trim(),
                    stderr.trim()
                ));
            }
        }
        Err(e) => {
            if e.contains("Timeout") {
                return Err(e);
            }
            report.push_str("- **Lean 4 CLI (`lean`/`lake`):** no detectado en `PATH` (instala `elan` o activa el puente `lean-lsp-mcp`).\n");
        }
    }

    let (_, _, auto_q) = parse_lean_diagnostics(lean_code, &combined_out);
    let effective_q = lemma_query
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or(auto_q);
    if let Some(q) = effective_q
        && let Ok(radar) = run_novelty_radar(None, Some(&q))
    {
        report.push_str(&format!(
            "\n## Lemas candidatos en Mathlib4 (auto-query: `{q}`)\n{radar}"
        ));
    }
    Ok(report)
}
