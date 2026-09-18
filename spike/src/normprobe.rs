//! Measurement only: what does kokoro-en's built-in normalisation already do?
//!
//! M0 showed Misaki handles more than the brief assumed. This probes the
//! remaining FR-1.1 to FR-1.3 categories so normalize.rs is scoped to the
//! actual gaps rather than duplicating work already done upstream.

use anyhow::Result;

const CASES: &[(&str, &str)] = &[
    // FR-1.1 abbreviations — the brief calls these out explicitly
    ("Dr. Smith arrived.", "abbrev: title"),
    ("Mr. and Mrs. Jones", "abbrev: titles"),
    ("e.g. this one", "abbrev: latin"),
    ("i.e. that one", "abbrev: latin"),
    ("etc. and so on", "abbrev: latin"),
    ("vs. the others", "abbrev: versus"),
    ("St. Mary's St.", "abbrev: saint/street ambiguity"),
    ("Approx. 40 units", "abbrev: approx"),
    ("Jan. 5th", "abbrev: month"),
    // FR-1.1 numbers and money
    ("It costs $49.99 today.", "currency"),
    ("We saw 1,250 people.", "thousands"),
    ("Only 0.5 percent.", "decimal"),
    ("Chapter 3 of 12", "bare numbers"),
    ("In 1998 and 2026", "years"),
    ("Call 555-0142", "phone-like"),
    ("The 1st, 2nd and 3rd", "ordinals"),
    ("-5 degrees", "negative"),
    // FR-1.1 dates and times
    ("On 17/09/2026 we ship.", "date dmy"),
    ("At 9:30am sharp.", "time"),
    ("From 2-4 PM", "time range"),
    // FR-1.1 units
    ("A 5km run", "unit km"),
    ("Needs 3GB free", "unit GB"),
    ("Set to 20°C", "unit degrees"),
    ("About 6ft tall", "unit feet"),
    // FR-1.2 acronyms
    ("NASA and the API", "acronym mixed"),
    ("Our SaaS and the GIF", "acronym word-ish"),
    // FR-1.3 web forms
    ("Visit textaudible.com now", "url bare"),
    ("See https://example.com/x", "url full"),
    ("Mail hello@example.com", "email"),
    ("Follow @creatorhandle ok", "handle"),
    ("Tagged #shorts today", "hashtag"),
    // FR-1.4 sentence segmentation is kokoro-en's split_sentences
    ("First. Second! Third?", "segmentation"),
];

pub fn run() -> Result<()> {
    println!("== normalisation probe: what does kokoro-en already handle? ==\n");
    for (input, label) in CASES {
        let out = kokoro_en::g2p(input, false).unwrap_or_else(|_| "<G2P ERROR>".into());
        println!("  {label:<28} {input:<30} -> {out}");
    }
    Ok(())
}
