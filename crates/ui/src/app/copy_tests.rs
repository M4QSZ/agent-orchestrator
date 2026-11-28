//! Pruebas unitarias de extracción de fragmentos copiables desde Markdown.

use super::{extract_copy_parts, fenced_blocks};

#[test]
fn fenced_blocks_extracts_prompts_and_code() {
    let md = "Usa esto:\n\n```text\nEres un experto.\nHaz X.\n```\n\nY:\n~~~\ncargo test\n~~~\n```rust\nfn a() {}\n";
    let blocks = fenced_blocks(md);
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0], (Some("text".into()), "Eres un experto.\nHaz X.".into()));
    assert_eq!(blocks[1], (None, "cargo test".into()));
    assert_eq!(blocks[2].1, "fn a() {}");
    assert!(fenced_blocks("sin bloques").is_empty());
    let nested = "````md\n```bash\nls\n```\n````";
    assert_eq!(fenced_blocks(nested), vec![(Some("md".into()), "```bash\nls\n```".into())]);
}

#[test]
fn extract_copy_parts_handles_headings_prompts_quotes_and_paragraphs() {
    let with_headings = "## Prompt para revisar\nRevisa agent_runner.rs y lista bugs.\n\n## Notas\nCorre cargo test al final.";
    let parts = extract_copy_parts(with_headings);
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].label, "Prompt · Prompt para revisar");
    assert_eq!(parts[0].content, "Revisa agent_runner.rs y lista bugs.");
    assert_eq!(parts[1].label, "§ Notas");
    assert_eq!(parts[1].content, "## Notas\nCorre cargo test al final.");

    let wrapped_fence = "## Prompt para Codex\n```text\nAplica el parche en mcp_server.rs\n```";
    let wrapped_parts = extract_copy_parts(wrapped_fence);
    assert_eq!(wrapped_parts.len(), 1);
    assert_eq!(wrapped_parts[0].label, "Prompt · Prompt para Codex");
    assert_eq!(wrapped_parts[0].content, "Aplica el parche en mcp_server.rs");

    let quote_and_labeled = "> Este bloque citado tiene suficiente longitud para copiarlo.\n\nPrompt: Resume el archivo principal.\n\n**Prompt para tests:**\nAgrega pruebas unitarias.";
    let ql_parts = extract_copy_parts(quote_and_labeled);
    assert_eq!(ql_parts.len(), 3);
    assert_eq!(ql_parts[0].label, "Cita 1");
    assert_eq!(ql_parts[0].content, "Este bloque citado tiene suficiente longitud para copiarlo.");
    assert_eq!(ql_parts[1].label, "Prompt");
    assert_eq!(ql_parts[1].content, "Resume el archivo principal.");
    assert_eq!(ql_parts[2].label, "Prompt · Prompt para tests");
    assert_eq!(ql_parts[2].content, "Agrega pruebas unitarias.");

    let multi_para = "Primer apartado suficientemente largo para poder copiarse aparte.\n\nSegundo apartado también suficientemente largo para copiarse.";
    let mp_parts = extract_copy_parts(multi_para);
    assert_eq!(mp_parts.len(), 2);
    assert_eq!(mp_parts[0].label, "Apartado 1");
    assert_eq!(mp_parts[1].label, "Apartado 2");

    assert!(extract_copy_parts("Respuesta corta única.").is_empty());
}
