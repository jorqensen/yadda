//! Hard-coded snippets until storage exists.

use snippets_core::Snippet;

const DEMO: &[(&str, &str)] = &[
    ("Greeting", "Hi {{name}},\n\nThanks for reaching out!"),
    (
        "Signature",
        "Best regards\n{{sender default=\"Your Name\"}}",
    ),
    ("Address", "Example Street 1\n1234 Town\nDenmark"),
    (
        "Meeting proposal",
        "Does {{day:select options=\"Monday|Tuesday|Wednesday|Thursday|Friday\" default=\"Tuesday\"}} at {{time default=\"10:00\"}} work for you?",
    ),
    (
        "Follow-up",
        "Hi {{name}}, just checking in on this. Any news?",
    ),
    ("Thank you", "Thank you so much for your help!"),
    (
        "Out of office",
        "I'm out of the office until {{back:date format=\"%A %e %B\"}} with limited access to email.",
    ),
    ("Code review LGTM", "LGTM, nice work! {{@cursor}}"),
    ("Today's date", "{{@date format=\"%d/%m/%Y\"}}"),
    ("Timestamp", "{{@date format=\"%Y-%m-%d\"}} {{@time}}"),
    (
        "Bug report",
        "**Steps to reproduce**\n1. {{@cursor}}\n\n**Expected**\n\n**Actual**\n",
    ),
    ("Quote clipboard", "> {{@clipboard}}\n\n"),
    ("Phone number", "+45 12 34 56 78"),
    ("Email", "hello@example.com"),
    ("Shrug", "¯\\_(ツ)_/¯"),
];

pub fn demo() -> Vec<Snippet> {
    DEMO.iter()
        .map(|(name, body)| Snippet {
            name: (*name).to_owned(),
            body: (*body).to_owned(),
        })
        .collect()
}
