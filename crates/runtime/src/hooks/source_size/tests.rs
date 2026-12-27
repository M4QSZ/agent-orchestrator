use super::*;

#[test]
fn line_boundaries_and_header_position() {
    let path = Path::new("app.RS");
    for n in [150, 151, 300, 301, 500, 501] {
        let src = "x\r\n".repeat(n);
        let warning = feedback(path, &src);
        match n {
            150 => assert!(warning.is_empty()),
            151 | 300 => assert!(warning.contains(">150")),
            301 | 500 => assert!(warning.contains(">300")),
            _ => assert!(warning.contains(">500")),
        }
        assert_eq!(validate(path, src.as_bytes()).is_ok(), n <= 500);
        assert_eq!(validate(path, src.trim_end().as_bytes()).is_ok(), n <= 500);
    }
    let reason = "cockpit-size: All match arms share one exhaustive protocol enum";
    for prefix in ["//", "\u{feff}#", "<!--", "--", "/*"] {
        let src = format!("{prefix} {reason}\n{}", "x\n".repeat(500));
        assert!(validate(path, src.as_bytes()).is_ok());
    }
    for bad in ["// cockpit-size: ok", "// cockpit-size: TODO add a good explanation here",
                "let reason = \"cockpit-size: a string is not a comment\";"] {
        assert!(!justified(bad));
    }
    for n in [29, 30] {
        let src = format!("{}// {reason}\n{}", "\n".repeat(n), "x\n".repeat(501));
        assert_eq!(validate(path, src.as_bytes()).is_ok(), n == 29);
    }
}

#[test]
fn native_edits_are_checked_even_without_a_patch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = "pass\n".repeat(501);
    let path = root.join("test.py");
    assert!(write_checked(&path, &src).is_err());
    assert!(!path.exists());
    std::fs::write(&path, &src).unwrap();
    assert!(check_files(root, ["test.py"]).unwrap_err().contains("500"));
    write_checked(root.join("readme.md"), &src).unwrap();
    check_files(root, ["readme.md", "deleted.py"]).unwrap();
    let header = "# cockpit-size: This fixture preserves the original positional parser input\n";
    write_checked(&path, format!("{header}{src}")).unwrap();
    check_files(root, [path.to_str().unwrap()]).unwrap();
}
