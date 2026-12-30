//! Starter snippets, written to the library on first run and restored from the settings.

pub const STARTER: &[(&str, &str)] = &[
    ("Thank you", "Thank you so much for your help!"),
    ("Signature", "Best regards,\nYour name"),
    ("Today's date", "{{@date format=\"%Y-%m-%d\"}}"),
    ("Shrug", "¯\\_(ツ)_/¯"),
    (
        "Meeting notes",
        "Meeting with {{who label=\"Meeting with\"}}, {{@date format=\"%e %B %Y\"}}\n\nNotes:\n{{@cursor}}",
    ),
    (
        "Meeting proposal",
        "Does {{day:select label=\"Day\" options=\"Monday|Tuesday|Wednesday|Thursday|Friday\" default=\"Tuesday\"}} at {{time label=\"Time\" default=\"10:00\"}} work for you?",
    ),
    (
        "Order shipped",
        "Hi {{first_name label=\"First name\"}},\n\nThanks for order {{order label=\"Order number\"}}. It ships on {{ship:date label=\"Ship date\" format=\"%A %e %B\"}} with {{carrier:select label=\"Carrier\" options=\"DHL|FedEx|UPS\" default=\"DHL\"}}.\n\nBest regards,\nYour name",
    ),
    (
        "Quote and reply",
        "You wrote:\n\"{{@clipboard}}\"\n\n{{@cursor}}",
    ),
    (
        "Reply by tone",
        "{{tone:select label=\"Tone\" options=\"Friendly|Formal\" default=\"Friendly\" insert=no}}\n{{#if tone = \"Friendly\"}}\nHi {{name label=\"Name\"}}!\n\nThanks for reaching out. We'll be in touch soon.\n{{#else}}\nDear {{name}},\n\nThank you for your message. We will get back to you shortly.\n{{/if}}",
    ),
];

/// A name, the language it's written in, the body, and translations.
pub type Translated = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Starter snippets written in several languages.
pub const TRANSLATED: &[Translated] = &[(
    "Out of office",
    "English",
    "I'm out of the office and back on {{back:date label=\"Back on\" format=\"%e %B\"}}.",
    &[
        (
            "Español",
            "Estoy fuera de la oficina y vuelvo el {{back:date label=\"Vuelta\" format=\"%d/%m\"}}.",
        ),
        (
            "Deutsch",
            "Ich bin nicht im Büro und bin am {{back:date label=\"Zurück am\" format=\"%d.%m.\"}} wieder da.",
        ),
    ],
)];

#[cfg(test)]
mod tests {
    #[test]
    fn starters_parse() {
        for (name, body) in super::STARTER {
            assert!(yadda_core::parse(body).is_ok(), "{name}: {body}");
        }
        for (name, _, body, translations) in super::TRANSLATED {
            for body in std::iter::once(body).chain(translations.iter().map(|(_, b)| b)) {
                assert!(yadda_core::parse(body).is_ok(), "{name}: {body}");
            }
        }
    }
}
