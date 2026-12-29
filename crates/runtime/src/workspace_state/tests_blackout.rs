//! Pruebas de estrés, apagón eléctrico (blackout), auto-curación y rendimiento anti-amplificación.

use std::collections::HashMap;
use std::sync::Arc;

use orchestrator_core::AgentKind;
use rusqlite::Connection;

use super::backups::IndexBackupCache;
use super::io::{compact_state_for_disk, hash_turns, session_jsonl_bak_path_in, session_jsonl_path_in};
use super::shared_snapshot::{
    SharedThreadTurns, SharedTurn, SharedWorkspaceSnapshot, ThreadTurnsRef, fold_turn_hashes,
    hash_shared_turns_detailed, preserve_pending_provided_turns,
};
use super::split_store::{load_workspace_state_in, save_split_shared};
use super::sqlite_store::{PersistentWorkspaceDb, load_workspace_sqlite_in, workspace_db_path_in};
use super::types::{SavedThread, SavedTurn, SavedUsageTotals, SavedWorkspaceState};

fn mk_turn(id: usize, text: &str) -> SavedTurn {
    SavedTurn {
        id,
        is_user: id % 2 == 1,
        user_text: if id % 2 == 1 {
            text.to_string()
        } else {
            String::new()
        },
        attachments: Vec::new(),
        markdown_text: if id % 2 == 0 {
            format!("reply {text}")
        } else {
            String::new()
        },
        kind: AgentKind::Antigravity,
        model_label: "Gemini 4 Neon".into(),
        working_dir: "C:/repo".into(),
        was_active: false,
        thinking_text: String::new(),
        analyzed_files: Vec::new(),
        modified_files: Vec::new(),
        tools: Vec::new(),
        usage: SavedUsageTotals::default(),
        error_text: None,
        task_plan: None,
        starred: false,
    }
}

fn mk_thread(id: &str, turns: Vec<SavedTurn>) -> SavedThread {
    serde_json::from_value::<SavedThread>(serde_json::json!({
        "id": id,
        "title": format!("Chat {id}"),
        "working_dir": "C:/repo",
        "last_kind": "Antigravity",
        "last_model_label": "Gemini 4 Neon"
    }))
    .map(|mut t| {
        t.turns = turns;
        t
    })
    .unwrap()
}

fn save_owned_state(
    dir: &std::path::Path,
    state: &SavedWorkspaceState,
    durable: bool,
    thread_cache: Option<&mut HashMap<String, (usize, u64)>>,
    db: Option<&mut PersistentWorkspaceDb>,
    index_cache: Option<&mut IndexBackupCache>,
) -> super::split_store::SplitSaveOutcome {
    let turns_refs: Vec<ThreadTurnsRef<'_>> = state
        .threads
        .iter()
        .map(|t| ThreadTurnsRef::Owned(&t.turns))
        .collect();
    let per_hashes: Vec<Option<&[u64]>> = vec![None; state.threads.len()];
    let agg_hashes: Vec<Option<u64>> = vec![None; state.threads.len()];
    save_split_shared(
        dir,
        state,
        &turns_refs,
        &per_hashes,
        &agg_hashes,
        durable,
        thread_cache,
        db,
        index_cache,
        None,
    )
    .unwrap()
}

#[test]
fn cold_start_durable_flush_skips_unchanged_jsonl_and_index_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let threads: Vec<SavedThread> = (0..50)
        .map(|i| {
            let turns = (1..=6)
                .map(|seq| mk_turn(seq, &format!("t{i}-msg{seq}")))
                .collect();
            mk_thread(&format!("thread-{i:03}"), turns)
        })
        .collect();
    let mut state = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads,
        ..Default::default()
    };
    compact_state_for_disk(&mut state);

    // Sesión 1: guardado durable inicial escribe todos los hilos y el índice.
    let mut cache1 = HashMap::new();
    let mut db1 = PersistentWorkspaceDb::new();
    let mut idx1 = IndexBackupCache::default();
    let out1 = save_owned_state(
        dir.path(),
        &state,
        true,
        Some(&mut cache1),
        Some(&mut db1),
        Some(&mut idx1),
    );
    assert_eq!(out1.jsonl_rewrites, 50);
    assert!(out1.index_written);

    // Sesión 2 (arranque en frío): cachés vacíos, mismo estado -> 0 reescrituras JSONL/índice.
    let mut cache2 = HashMap::new();
    let mut db2 = PersistentWorkspaceDb::new();
    let mut idx2 = IndexBackupCache::default();
    let out2 = save_owned_state(
        dir.path(),
        &state,
        true,
        Some(&mut cache2),
        Some(&mut db2),
        Some(&mut idx2),
    );
    assert_eq!(out2.jsonl_rewrites, 0, "cold start must not rewrite identical JSONL files");
    assert_eq!(out2.jsonl_appends, 0);
    assert!(!out2.index_written, "cold start must not rewrite identical workspace_index.json");
    assert!(session_jsonl_bak_path_in(dir.path(), "thread-000").is_file());
    assert!(super::io::workspace_index_bak_path_in(dir.path()).is_file());

    // Agregar 1 turno a 1 solo hilo: únicamente 1 append-only en disco.
    state.threads[25].turns.push(mk_turn(7, "new-turn-7"));
    let out3 = save_owned_state(
        dir.path(),
        &state,
        true,
        Some(&mut cache2),
        Some(&mut db2),
        Some(&mut idx2),
    );
    assert_eq!(out3.jsonl_rewrites, 0);
    assert_eq!(out3.jsonl_appends, 1);

    let reloaded = load_workspace_state_in(dir.path()).expect("must reload all 50 threads");
    assert_eq!(reloaded.threads.len(), 50);
    assert_eq!(reloaded.threads[25].turns.len(), 7);
    assert_eq!(reloaded.threads[25].turns[6].user_text, "new-turn-7");
}

#[test]
fn sqlite_streaming_edit_writes_single_changed_turn_and_skips_unchanged_threads() {
    let dir = tempfile::tempdir().unwrap();
    let threads: Vec<SavedThread> = (0..40)
        .map(|i| {
            let turns = (1..=30)
                .map(|seq| mk_turn(seq, &format!("t{i}-turn{seq}")))
                .collect();
            mk_thread(&format!("stream-{i:02}"), turns)
        })
        .collect();
    let mut state = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads,
        ..Default::default()
    };

    let mut db = PersistentWorkspaceDb::new();
    let mut cache = HashMap::new();
    let mut idx = IndexBackupCache::default();

    // Guardado inicial durable.
    save_owned_state(dir.path(), &state, true, Some(&mut cache), Some(&mut db), Some(&mut idx));
    assert_eq!(db.last_outcome().turns_rows_written, 40 * 30);
    assert_eq!(db.last_outcome().threads_rows_written, 40);

    // Simular streaming: crece el texto del último turno (mismo `turns.len() == 30`).
    state.threads[10].turns[29].markdown_text.push_str(" + streaming chunk 1");
    save_owned_state(dir.path(), &state, false, Some(&mut cache), Some(&mut db), Some(&mut idx));
    assert_eq!(
        db.last_outcome().turns_rows_written,
        1,
        "streaming update must upsert only the 1 modified turn row, not all 30"
    );
    assert_eq!(
        db.last_outcome().threads_rows_written,
        1,
        "unchanged 39 threads must not be upserted"
    );

    // Marcar estrella en un turno viejo (#3) en el mismo hilo: solo 1 fila escrita.
    state.threads[10].turns[3].starred = true;
    save_owned_state(dir.path(), &state, false, Some(&mut cache), Some(&mut db), Some(&mut idx));
    assert_eq!(db.last_outcome().turns_rows_written, 1);
    assert_eq!(db.last_outcome().threads_rows_written, 1);

    // Guardado sin cambios: 0 filas escritas.
    save_owned_state(dir.path(), &state, false, Some(&mut cache), Some(&mut db), Some(&mut idx));
    assert_eq!(db.last_outcome().turns_rows_written, 0);
    assert_eq!(db.last_outcome().threads_rows_written, 0);

    let loaded = load_workspace_sqlite_in(dir.path()).expect("reload after incremental upserts");
    assert_eq!(loaded.threads.len(), 40);
    assert!(loaded.threads[10].turns[29].markdown_text.ends_with(" + streaming chunk 1"));
    assert!(loaded.threads[10].turns[3].starred);
    assert_eq!(loaded.threads[0].turns.len(), 30);
}

#[test]
fn corrupt_sqlite_db_or_missing_turn_rows_fall_back_to_jsonl_and_self_heal() {
    let dir = tempfile::tempdir().unwrap();
    let state = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![
            mk_thread("t-a", (1..=4).map(|i| mk_turn(i, &format!("a-{i}"))).collect()),
            mk_thread("t-b", (1..=4).map(|i| mk_turn(i, &format!("b-{i}"))).collect()),
        ],
        ..Default::default()
    };
    let mut db = PersistentWorkspaceDb::new();
    let mut cache = HashMap::new();
    let mut idx = IndexBackupCache::default();
    save_owned_state(dir.path(), &state, true, Some(&mut cache), Some(&mut db), Some(&mut idx));

    // Escenario A: faltan filas en `turns` mientras `threads.turn_count` dice 4 (corrupción parcial).
    {
        let conn = Connection::open(workspace_db_path_in(dir.path())).unwrap();
        conn.execute("DELETE FROM turns WHERE thread_id = 't-a' AND seq >= 2", [])
            .unwrap();
    }
    assert!(
        load_workspace_sqlite_in(dir.path()).is_none(),
        "SQLite loader must reject truncated/missing turns and trigger Level 1-5 fallback"
    );
    let recovered_a = load_workspace_state_in(dir.path()).expect("fallback to JSONL");
    assert_eq!(recovered_a.threads[0].turns.len(), 4);
    assert_eq!(recovered_a.threads[1].turns.len(), 4);

    // Escenario B: `workspace.db` completamente corrupto (ceros tras apagón).
    drop(db);
    let db_path = workspace_db_path_in(dir.path());
    std::fs::write(&db_path, vec![0xFFu8; 4096]).unwrap();
    let _ = std::fs::remove_file(dir.path().join("workspace.db-wal"));
    let _ = std::fs::remove_file(dir.path().join("workspace.db-shm"));

    let recovered_b = load_workspace_state_in(dir.path()).expect("recover from JSONL when DB corrupt");
    assert_eq!(recovered_b.threads.len(), 2);
    assert_eq!(recovered_b.threads[0].turns.len(), 4);

    // El siguiente guardado debe poner en cuarentena `workspace.db` corrupto y reconstruir uno sano.
    let mut fresh_db = PersistentWorkspaceDb::new();
    let out = save_owned_state(dir.path(), &state, true, None, Some(&mut fresh_db), None);
    assert!(out.needs_full_resync);
    let has_quarantined_db = std::fs::read_dir(super::io::backups_dir_in(dir.path()))
        .unwrap()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("workspace.db.corrupt.")
        });
    assert!(
        has_quarantined_db,
        "corrupt workspace.db must be quarantined in backups/"
    );
    let healed = load_workspace_sqlite_in(dir.path()).expect("rebuilt clean workspace.db");
    assert_eq!(healed.threads.len(), 2);
    assert_eq!(healed.threads[0].turns.len(), 4);
    assert_eq!(healed.threads[1].turns.len(), 4);
}

#[test]
fn lagging_jsonl_after_streaming_blackout_reconciles_even_for_unchanged_shared_threads() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![
            mk_thread("t-lag", vec![mk_turn(1, "u1"), mk_turn(2, "a1")]),
            mk_thread("t-ok", vec![mk_turn(1, "o1"), mk_turn(2, "o2")]),
        ],
        ..Default::default()
    };

    // 1. Guardado durable inicial (ambos almacenes tienen 2 turnos).
    let mut db = PersistentWorkspaceDb::new();
    let mut cache = HashMap::new();
    save_owned_state(dir.path(), &state, true, Some(&mut cache), Some(&mut db), None);

    // 2. Streaming no durable agrega turnos 3 y 4 solo en SQLite WAL (`t-lag.jsonl` sigue con 2).
    state.threads[0].turns.push(mk_turn(3, "u2-before-blackout"));
    state.threads[0].turns.push(mk_turn(4, "a2-before-blackout"));
    save_owned_state(dir.path(), &state, false, Some(&mut cache), Some(&mut db), None);
    // Cerrar handles del proceso previo simulando apagón eléctrico real.
    drop(db);

    // 3. Simular apagón + reinicio: `load_workspace_state_in` recupera los 4 turnos desde WAL.
    let loaded = load_workspace_state_in(dir.path()).expect("recover from WAL");
    assert_eq!(loaded.threads[0].turns.len(), 4);

    // 4. En el nuevo proceso, `thread_turn_cache` está vacío y llega un flush durable con `Unchanged`.
    // `save_split_shared` debe hidratar desde SQLite y actualizar `sessions/t-lag.jsonl` a 4 turnos.
    let mut cold_cache = HashMap::new();
    let mut cold_db = PersistentWorkspaceDb::new();
    let mut meta_only = loaded.clone();
    for th in &mut meta_only.threads {
        th.turns.clear();
    }
    let refs = [
        ThreadTurnsRef::Unchanged { turn_count: 4 },
        ThreadTurnsRef::Unchanged { turn_count: 2 },
    ];
    let out = save_split_shared(
        dir.path(),
        &meta_only,
        &refs,
        &[None, None],
        &[None, None],
        true,
        Some(&mut cold_cache),
        Some(&mut cold_db),
        None,
        None,
    )
    .unwrap();
    assert_eq!(out.jsonl_rewrites, 1, "only lagging t-lag.jsonl should be rewritten");

    // 5. Incluso borrando `workspace.db`, los 4 turnos sobreviven intactos en `sessions/t-lag.jsonl`.
    drop(cold_db);
    std::fs::remove_file(workspace_db_path_in(dir.path())).unwrap();
    let _ = std::fs::remove_file(dir.path().join("workspace.db-wal"));
    let _ = std::fs::remove_file(dir.path().join("workspace.db-shm"));
    let from_jsonl = load_workspace_state_in(dir.path()).expect("recover healed JSONL");
    assert_eq!(from_jsonl.threads[0].turns.len(), 4);
    assert_eq!(from_jsonl.threads[0].turns[2].user_text, "u2-before-blackout");

    // 6. Si `workspace.db` desaparece en vivo y llega `Unchanged`, SQLite se auto-repara desde `.jsonl`.
    let mut repair_db = PersistentWorkspaceDb::new();
    let out_heal = save_split_shared(
        dir.path(),
        &meta_only,
        &refs,
        &[None, None],
        &[None, None],
        false,
        Some(&mut cold_cache),
        Some(&mut repair_db),
        None,
        None,
    )
    .unwrap();
    assert!(out_heal.needs_full_resync);
    let rebuilt = load_workspace_sqlite_in(dir.path()).expect("rebuilt DB from JSONL");
    assert_eq!(rebuilt.threads[0].turns.len(), 4);
    assert_eq!(rebuilt.threads[1].turns.len(), 2);

    // 7. Si `sessions/t-ok.jsonl` desaparece en vivo y llega `Unchanged`, se restaura desde SQLite.
    std::fs::remove_file(session_jsonl_path_in(dir.path(), "t-ok")).unwrap();
    let out_restore = save_split_shared(
        dir.path(),
        &meta_only,
        &refs,
        &[None, None],
        &[None, None],
        true,
        Some(&mut cold_cache),
        Some(&mut repair_db),
        None,
        None,
    )
    .unwrap();
    assert_eq!(out_restore.jsonl_rewrites, 1);
    assert!(session_jsonl_path_in(dir.path(), "t-ok").is_file());
}

#[test]
fn shared_turn_hash_matches_legacy_and_coalescing_preserves_unpersisted_turns() {
    let raw_turns = vec![mk_turn(1, "hola"), mk_turn(2, "mundo"), mk_turn(3, "apagon")];
    let shared: Arc<Vec<Arc<SharedTurn>>> = Arc::new(
        raw_turns
            .iter()
            .cloned()
            .map(|t| Arc::new(SharedTurn::new(Arc::new(t))))
            .collect(),
    );
    let (per, agg) = hash_shared_turns_detailed(&shared);
    assert_eq!(per.len(), 3);
    assert_eq!(agg, hash_turns(&raw_turns));
    assert_eq!(fold_turn_hashes(&per[..2]), hash_turns(&raw_turns[..2]));

    let prev = SharedWorkspaceSnapshot {
        ws: SavedWorkspaceState {
            threads: vec![mk_thread("t1", vec![])],
            ..Default::default()
        },
        thread_turns: vec![SharedThreadTurns::Provided {
            ui_fp: 999,
            turns: Arc::clone(&shared),
        }],
    };
    let mut next = SharedWorkspaceSnapshot {
        ws: SavedWorkspaceState {
            threads: vec![mk_thread("t1", vec![])],
            ..Default::default()
        },
        thread_turns: vec![SharedThreadTurns::Unchanged {
            ui_fp: 999,
            turn_count: 3,
        }],
    };
    preserve_pending_provided_turns(prev, &mut next);
    match &next.thread_turns[0] {
        SharedThreadTurns::Provided { ui_fp, turns } => {
            assert_eq!(*ui_fp, 999);
            assert_eq!(turns.len(), 3);
            assert!(Arc::ptr_eq(turns, &shared));
        }
        SharedThreadTurns::Unchanged { .. } => {
            panic!("coalescing must preserve unpersisted Provided turns");
        }
    }
}
