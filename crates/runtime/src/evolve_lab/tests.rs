//! Pruebas unitarias del laboratorio de Matemáticas y Música (`evolve_lab`).

use std::fs;

use super::math::parse_lean_diagnostics;
use super::*;

#[test]
fn logs_ranks_and_builds_map_elites_archive() {
    let tmp = std::env::temp_dir().join(format!("cockpit_evolve_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let e1 = LabEntry {
        id: "exp-1".into(),
        timestamp: 100,
        domain: "math".into(),
        hypothesis: "Cota inicial".into(),
        score: 0.72,
        parent_id: None,
        artifact_path: None,
        notes: "base".into(),
        niche: Some("small_k".into()),
        island: Some("sat".into()),
    };
    let e2 = LabEntry {
        id: "exp-2".into(),
        timestamp: 200,
        domain: "math".into(),
        hypothesis: "Mutación Z3".into(),
        score: 0.94,
        parent_id: Some("exp-1".into()),
        artifact_path: None,
        notes: "mejorado".into(),
        niche: Some("small_k".into()),
        island: Some("sat".into()),
    };
    let e3 = LabEntry {
        id: "exp-3".into(),
        timestamp: 300,
        domain: "math".into(),
        hypothesis: "CP-SAT nicho grande".into(),
        score: 0.88,
        parent_id: None,
        artifact_path: None,
        notes: "diversidad".into(),
        niche: Some("large_k".into()),
        island: Some("ortools".into()),
    };
    append_lab_entry(&tmp, &e1).unwrap();
    append_lab_entry(&tmp, &e2).unwrap();
    append_lab_entry(&tmp, &e3).unwrap();

    let best = read_lab_entries(&tmp, Some("math"));
    assert_eq!(best.len(), 3);
    assert_eq!(best[0].id, "exp-2");

    let elites = read_map_elites(&tmp, Some("math"));
    assert_eq!(elites["total_experiments"], 3);
    assert_eq!(elites["diverse_cells"], 2);
    assert_eq!(elites["map_elites"][0]["id"], "exp-2");
    assert_eq!(elites["map_elites"][1]["id"], "exp-3");
    assert_eq!(extract_score_from_output("ok\nSCORE=0.94\n"), Some(0.94));
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn parses_lean_decls_sorry_lines_and_auto_error_queries() {
    let code = "theorem foo : True := by\n  sorry\nlemma bar : 1 = 1 := rfl\n";
    let err = "proof.lean:2:2: error: unknown identifier 'Nat.prime_two'\n⊢ Prime 2";
    let (decls, sorries, q) = parse_lean_diagnostics(code, err);
    assert_eq!(decls, vec!["foo", "bar"]);
    assert_eq!(sorries, vec![2]);
    assert_eq!(q.as_deref(), Some("Nat.prime_two"));
}

#[test]
fn playbook_and_context_hint_cover_math_and_music_without_touching_3d_video() {
    let pb = math_music_playbook();
    for needle in [
        "PySR", "CaDiCaL", "OR-Tools", "FLINT", "CVXPY", "OEIS", "LeanSearch",
        "Basic Pitch", "FluidSynth", "Pedalboard", "Matchering", "pyloudnorm",
        "HTDemucs", "DawDreamer", "LilyPond", "Faust DSP", "midi_humanize",
        "audio_preview", "reaper-mcp", "fl-studio-mcp", "ableton-mcp", "suno-mcp",
        "supercollider-mcp", "lean-lsp-mcp",
    ] {
        assert!(pb.contains(needle), "missing `{needle}` in playbook");
    }

    let tmp = std::env::temp_dir().join(format!("cockpit_mm_hint_{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp);
    assert!(math_music_context_hint(&tmp, "arregla el botón css").is_none());
    assert!(math_music_context_hint(&tmp, "crea un rig R15 en blender para roblox").is_none());
    assert!(math_music_context_hint(&tmp, "edita los keyframes del video y animacion").is_none());

    let math_hint =
        math_music_context_hint(&tmp, "encuentra una cota de Ramsey con CaDiCaL y OEIS")
            .expect("should trigger on math prompt");
    assert!(math_hint.contains("novelty_radar"));
    assert!(math_hint.contains("use_ortools"));

    let music_hint =
        math_music_context_hint(&tmp, "analiza el LUFS y espectrograma del synth midi")
            .expect("should trigger on music prompt");
    assert!(music_hint.contains("music_analyze"));
    assert!(music_hint.contains("midi_humanize"));
    let _ = fs::remove_dir_all(&tmp);
}
