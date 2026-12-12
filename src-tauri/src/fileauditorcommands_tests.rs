//! Tests for the File Auditor's folder watcher (Windows only).
//!
//! Checks which event kinds the `notify` crate reports on Windows for a rename and a
//! delete, because the auditor's watcher matches on exactly those kinds.

use notify::{Event, EventKind, RecursiveMode, Watcher};
use std::sync::mpsc::channel;
use std::time::Duration;

#[test]
fn windows_watcher_event_kinds() {
    let dir = std::env::temp_dir().join(format!("pt_watch_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = channel::<Event>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(e) = res {
            let _ = tx.send(e);
        }
    })
    .unwrap();
    watcher.watch(&dir, RecursiveMode::Recursive).unwrap();

    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    std::fs::write(&a, b"x").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    std::fs::rename(&a, &b).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    std::fs::remove_file(&b).unwrap();
    std::thread::sleep(Duration::from_millis(600));

    let events: Vec<Event> = rx.try_iter().collect();
    for e in &events {
        println!("{:?} {:?}", e.kind, e.paths);
    }
    let _ = std::fs::remove_dir_all(&dir);

    use notify::event::{ModifyKind, RemoveKind, RenameMode};
    let has = |f: fn(&EventKind) -> bool| events.iter().any(|e| f(&e.kind));
    assert!(has(|k| matches!(
        k,
        EventKind::Modify(ModifyKind::Name(RenameMode::From))
    )));
    assert!(has(|k| matches!(
        k,
        EventKind::Modify(ModifyKind::Name(RenameMode::To))
    )));
    assert!(has(|k| matches!(
        k,
        EventKind::Remove(RemoveKind::File) | EventKind::Remove(RemoveKind::Any)
    )));
}
