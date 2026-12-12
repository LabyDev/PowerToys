//! Tests for settings defaults and partial JSON loading.

use super::*;

#[test]
fn missing_nested_field_keeps_other_values() {
    let json = r#"{
        "darkMode": "dark",
        "fileRandomiser": { "randomnessLevel": 77 },
        "fileAuditor": {
            "allowProcessTracking": true,
            "keybinds": { "prev": "j" }
        }
    }"#;
    let s: AppSettings = serde_json::from_str(json).unwrap();
    assert!(matches!(s.dark_mode, DarkModeOption::Dark));
    assert_eq!(s.file_randomiser.randomness_level, 77);
    assert!(s.file_auditor.allow_process_tracking);
    assert_eq!(s.file_auditor.keybinds.prev, "j");
    assert_eq!(s.file_auditor.keybinds.next, "d");
    assert_eq!(s.file_auditor.keybinds.close_viewer, "w");
    assert_eq!(s.bookmark_colors.len(), 6);
    assert_eq!(s.quick_launch.entries.len(), 2);
}
