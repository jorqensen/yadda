//! Starter snippets, written to the library on first run.

pub const STARTER: &[(&str, &str)] = &[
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
    // Form examples: one per form case, to try the placeholder form.
    (
        "Form: Order reply",
        "Hi {{first_name label=\"First name\"}},\n\nThanks for order {{order label=\"Order number\"}}. It ships on {{ship:date label=\"Ship date\" format=\"%A %e %B\"}} with {{carrier:select label=\"Carrier\" options=\"PostNord|GLS|DAO|UPS\" default=\"GLS\"}}.\n\nBest regards\n{{sender label=\"Your name\" default=\"Your Name\"}}",
    ),
    (
        "Form: Meeting notes",
        "Meeting with {{who label=\"Meeting with\"}}, {{@date format=\"%d/%m/%Y\"}}\n\nAttendees: {{people:multi label=\"Attendees\" options=\"Anna|Ben|Carla|David|Emma|Frederik\" default=\"Anna|Ben\"}}\n\nNotes:\n{{notes:multiline label=\"Notes\"}}\n\nNext step: {{@cursor}}",
    ),
    (
        "Form: Away (two dates)",
        "I'm away from {{from:date label=\"First day away\" format=\"%d/%m/%Y\"}} until {{until:date label=\"Back on\" format=\"%A %e %B\"}}. For anything urgent, contact {{backup label=\"Contact person\"}}.",
    ),
    (
        "Form: Name used twice",
        "Hi {{name label=\"Name\"}}!\n\nGreat to hear from you. Talk soon, {{name}}.",
    ),
    (
        "Form: Dropdown, no default",
        "Priority: {{priority:select label=\"Priority\" options=\"Low|Medium|High|Critical\"}}\nArea: {{area:select label=\"Area\" options=\"Billing|Shipping|Account|Other\" default=\"Other\"}}",
    ),
    (
        "Form: Checklist, one per line",
        "Please bring:\n{{items:multi label=\"Bring\" options=\"Laptop|Charger|ID card|Notebook|Headset\" default=\"Laptop|Charger\" separator=\"\\n\"}}",
    ),
    (
        "Form: Many choices",
        "Office: {{office:select label=\"Office\" options=\"Copenhagen|Aarhus|Odense|Aalborg|Esbjerg|Randers|Kolding|Horsens|Vejle|Roskilde|Herning|Silkeborg|Næstved|Viborg\"}}\nTeams: {{teams:multi label=\"Teams\" options=\"Sales|Support|Finance|HR|IT|Marketing|Legal|Logistics|Design\" separator=\" / \"}}",
    ),
    (
        "Form: Sign-up (long form)",
        "New customer\nName: {{name label=\"Full name\"}}\nEmail: {{email label=\"Email\"}}\nPhone: {{phone label=\"Phone\" default=\"+45 \"}}\nCompany: {{company label=\"Company\"}}\nAddress:\n{{address:multiline label=\"Address\"}}\nCountry: {{country:select label=\"Country\" options=\"Denmark|Sweden|Norway|Germany|Other\" default=\"Denmark\"}}\nStarts: {{start:date label=\"Start date\" format=\"%d/%m/%Y\"}}\nPlan: {{plan:select label=\"Plan\" options=\"Free|Basic|Pro\" default=\"Basic\"}}\nExtras: {{extras:multi label=\"Extras\" options=\"Training|Priority support|Extra storage\"}}\nComment:\n{{comment:multiline label=\"Comment\"}}",
    ),
    (
        "Form: Quote and reply",
        "> {{@clipboard}}\n\n{{reply:multiline label=\"Your reply\" default=\"I agree.\"}}\n\n({{@time}}) {{@cursor}}",
    ),
    (
        "Form: Every kind",
        "Text: {{text label=\"Text\" default=\"hello\"}}\nLong text: {{long:multiline label=\"Long text\"}}\nDate: {{day:date label=\"Date\"}}\nDropdown: {{one:select label=\"Dropdown\" options=\"Red|Green|Blue\"}}\nChoices: {{many:multi label=\"Choices\" options=\"A|B|C\" default=\"B\"}}\nToday: {{@date format=\"%e %B %Y\"}} at {{@time format=\"%I:%M %p\"}}\nClipboard: {{@clipboard}}\nCursor here: {{@cursor}}",
    ),
];

#[cfg(test)]
mod tests {
    #[test]
    fn starters_parse() {
        for (name, body) in super::STARTER {
            assert!(snippets_core::parse(body).is_ok(), "{name}: {body}");
        }
    }
}
