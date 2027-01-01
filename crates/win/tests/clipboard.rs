//! Touches the real clipboard (and restores it), so it's ignored by default:
//! `cargo test -p yadda-win -- --ignored`

use yadda_win::clipboard::{self, Snapshot};

#[test]
#[ignore]
fn replace_reports_final_sequence_number() {
    let snapshot = Snapshot::take().unwrap();
    let seq = snapshot.replace("snippets clipboard test").unwrap();
    // Same wait as a real paste, in case anything bumps the number late.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = clipboard::sequence_number();
    let text = clipboard::get_text();
    let restored = snapshot.restore(after).unwrap();
    assert_eq!(text.as_deref(), Some("snippets clipboard test"));
    assert_eq!(seq, after, "sequence number changed after replace returned");
    assert!(restored);
    assert!(!snapshot.restore(after).unwrap(), "restored over a change");
}
