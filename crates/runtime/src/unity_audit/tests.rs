//! Pruebas unitarias para el módulo `unity_audit`.

use std::fs;

use super::*;

#[test]
fn detects_update_alloc_and_event_leak() {
    let tmp = std::env::temp_dir().join(format!("cockpit_unity_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("ProjectSettings")).unwrap();
    fs::create_dir_all(tmp.join("Assets").join("Scripts")).unwrap();
    fs::create_dir_all(tmp.join("Packages")).unwrap();
    fs::write(
        tmp.join("ProjectSettings").join("ProjectVersion.txt"),
        "m_EditorVersion: 6000.3.12f1\n",
    )
    .unwrap();
    fs::write(
        tmp.join("Packages").join("manifest.json"),
        r#"{"dependencies":{"com.unity.inputsystem":"1.14.2"}}"#,
    )
    .unwrap();
    fs::write(
        tmp.join("Assets").join("Scripts").join("Player.cs"),
        r#"
using UnityEngine;
public class Player : MonoBehaviour {
    void OnEnable() { jumpAction.performed += OnJump; }
    void Update() {
        var rb = GetComponent<Rigidbody>();
        var cam = Camera.main;
        if (Input.GetKeyDown(KeyCode.Space)) Debug.Log("jump");
    }
}
"#,
    )
    .unwrap();

    assert!(is_unity_project(&tmp));
    assert!(unity_project_context_hint(&tmp).unwrap().contains("6000.3.12f1"));
    let rep = audit_unity_project(&tmp, 50);
    let rules: Vec<&str> = rep.findings.iter().map(|f| f.rule).collect();
    assert!(rules.contains(&"UNITY001"));
    assert!(rules.contains(&"UNITY002"));
    assert!(rules.contains(&"UNITY004"));
    assert!(rules.contains(&"UNITY006"));
    assert!(rules.contains(&"UNITY010"));

    let _ = fs::remove_dir_all(&tmp);
}
