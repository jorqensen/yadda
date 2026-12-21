//! Touches the real clipboard (and restores it), so it's ignored by default:
//! `cargo test -p snippets-win -- --ignored`

use snippets_win::clipboard::{self, Snapshot};

#[test]
#[ignore]
fn set_text_reports_final_sequence_number() {
    let snapshot = Snapshot::take().unwrap();
    let seq = clipboard::set_text("snippets clipboard test").unwrap();
    // Same wait as a real paste, in case anything bumps the number late.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = clipboard::sequence_number();
    let text = clipboard::get_text();
    snapshot.restore().unwrap();
    assert_eq!(text.as_deref(), Some("snippets clipboard test"));
    assert_eq!(
        seq, after,
        "sequence number changed after set_text returned"
    );
}
