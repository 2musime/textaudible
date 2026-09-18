//! Text normalisation (SRS FR-1.1 to FR-1.3).
//!
//! Runs before the text reaches the engine, converting written forms into words
//! the phonemiser already handles well.
//!
//! **Scope is deliberately narrow, and measured rather than assumed.** M0 and
//! the `spike normprobe` run showed `kokoro-en`'s bundled Misaki tiers already
//! handle currency, thousands separators, decimals, years, common titles
//! (Dr., Mr., Mrs.), `etc.`, acronyms both spoken and spelled, email `@`,
//! hashtags and sentence segmentation. Re-implementing those would add risk and
//! no value, so this module only fixes what was observed to be wrong.
//!
//! Users experience these failures as "it sounds robotic" even when synthesis
//! is perfect, which is why the module is first-class rather than a
//! preprocessing afterthought.

use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Normalise one line of script.
///
/// Rule order matters: web forms are consumed first so their internals are not
/// rewritten by later numeric rules.
pub fn normalize(input: &str) -> String {
    let s = input.to_string();
    let s = web_forms(&s);
    let s = dates(&s);
    let s = times(&s);
    let s = digit_runs(&s);
    let s = ordinals(&s);
    let s = units(&s);
    let s = negatives(&s);
    let s = abbreviations(&s);
    lone_article_a(&s)
}

// --- Web forms (FR-1.3) -----------------------------------------------------

static URL: LazyLock<Regex> = LazyLock::new(|| {
    // Deliberately not a general URL grammar: creator scripts contain readable
    // links, not arbitrary URIs.
    Regex::new(r"(?i)\b(?:https?://)?((?:[a-z0-9-]+\.)+(?:com|net|org|io|dev|co|uk|ai|app))(/\S*)?")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

static HANDLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"@([A-Za-z][A-Za-z0-9_]{1,30})\b")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([A-Za-z0-9._%+-]+)@((?:[A-Za-z0-9-]+\.)+[A-Za-z]{2,})\b")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn web_forms(s: &str) -> String {
    // Email first: it contains an @ that the handle rule would otherwise claim.
    let s = EMAIL.replace_all(s, |c: &Captures| {
        format!("{} at {}", split_words(&c[1]), speak_domain(&c[2]))
    });

    let s = URL.replace_all(&s, |c: &Captures| {
        let domain = speak_domain(&c[1]);
        // A path is read as "slash <words>"; long paths are not worth reading.
        match c.get(2).map(|m| m.as_str().trim_end_matches('/')) {
            Some(p) if !p.is_empty() && p.len() <= 24 => {
                format!("{domain} slash {}", split_words(p.trim_start_matches('/')))
            }
            _ => domain,
        }
    });

    HANDLE
        .replace_all(&s, |c: &Captures| format!("at {}", split_words(&c[1])))
        .into_owned()
}

/// "example.com" -> "example dot com". Without this the dot is punctuation and
/// the domain is letter-spelled.
fn speak_domain(domain: &str) -> String {
    domain
        .split('.')
        .map(split_words)
        .collect::<Vec<_>>()
        .join(" dot ")
}

/// Break runs like `creatorhandle` or `my_name-here` into separate tokens so
/// the phonemiser sees words rather than one unknown blob it will letter-spell.
fn split_words(s: &str) -> String {
    let spaced: String = s
        .chars()
        .map(|c| {
            if c == '_' || c == '-' || c == '.' {
                ' '
            } else {
                c
            }
        })
        .collect();
    // Split camelCase, which creators use in handles.
    let mut out = String::new();
    let mut prev_lower = false;
    for ch in spaced.chars() {
        if ch.is_uppercase() && prev_lower {
            out.push(' ');
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// --- Dates (FR-1.1) ---------------------------------------------------------

static DATE_NUMERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d{1,2})[/-](\d{1,2})[/-](\d{4})\b")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn dates(s: &str) -> String {
    DATE_NUMERIC
        .replace_all(s, |c: &Captures| {
            let a: u32 = c[1].parse().unwrap_or(0);
            let b: u32 = c[2].parse().unwrap_or(0);
            let year = &c[3];
            // Ambiguous by design: 17/09 is unambiguous, 05/06 is not. Prefer
            // day-first only when the first field cannot be a month, and say so
            // in the docs rather than guessing silently.
            let (day, month) = if a > 12 && (1..=12).contains(&b) {
                (a, b)
            } else if b > 12 && (1..=12).contains(&a) {
                (b, a)
            } else {
                (a, b)
            };
            match MONTHS.get(month.saturating_sub(1) as usize) {
                Some(name) if (1..=31).contains(&day) => {
                    format!("the {} of {} {}", ordinal_word(day), name, year)
                }
                _ => format!("{a} {b} {year}"),
            }
        })
        .into_owned()
}

// --- Times (FR-1.1) ---------------------------------------------------------

static TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d{1,2}):(\d{2})\s*(?i:(am|pm))?")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn times(s: &str) -> String {
    TIME.replace_all(s, |c: &Captures| {
        let h: u32 = c[1].parse().unwrap_or(0);
        let m: u32 = c[2].parse().unwrap_or(0);
        let suffix = c.get(3).map(|x| {
            // "a m" / "p m" so the phonemiser says the letters rather than
            // trying to pronounce "am" as the verb.
            if x.as_str().eq_ignore_ascii_case("am") {
                " a m"
            } else {
                " p m"
            }
        });
        let spoken = if m == 0 {
            format!("{h} o'clock")
        } else if m < 10 {
            format!("{h} oh {m}")
        } else {
            format!("{h} {m}")
        };
        format!("{spoken}{}", suffix.unwrap_or(""))
    })
    .into_owned()
}

// --- Digit runs (FR-1.1) ----------------------------------------------------

static DIGIT_RUN: LazyLock<Regex> = LazyLock::new(|| {
    // Hyphenated digit groups, e.g. 555-0142. Without this the hyphen is read
    // as "to" and the groups become cardinal numbers.
    Regex::new(r"\b(\d{3,})-(\d{3,})\b")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn digit_runs(s: &str) -> String {
    DIGIT_RUN
        .replace_all(s, |c: &Captures| {
            format!("{} {}", spell_digits(&c[1]), spell_digits(&c[2]))
        })
        .into_owned()
}

fn spell_digits(s: &str) -> String {
    const NAMES: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    s.chars()
        .filter_map(|c| c.to_digit(10))
        .filter_map(|d| NAMES.get(d as usize).copied())
        .collect::<Vec<_>>()
        .join(" ")
}

// --- Ordinals (FR-1.1) ------------------------------------------------------

static ORDINAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d+)(?i:st|nd|rd|th)\b")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn ordinals(s: &str) -> String {
    ORDINAL
        .replace_all(s, |c: &Captures| {
            c[1].parse::<u32>()
                .map(ordinal_word)
                .unwrap_or_else(|_| c[0].to_string())
        })
        .into_owned()
}

/// Spoken ordinal for the range creator scripts actually contain.
fn ordinal_word(n: u32) -> String {
    const ONES: [&str; 20] = [
        "zeroth",
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
    ];
    const TENS: [&str; 10] = [
        "",
        "",
        "twentieth",
        "thirtieth",
        "fortieth",
        "fiftieth",
        "sixtieth",
        "seventieth",
        "eightieth",
        "ninetieth",
    ];
    const TENS_PREFIX: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];

    if let Some(w) = ONES.get(n as usize) {
        return (*w).to_string();
    }
    if n < 100 {
        let (t, o) = ((n / 10) as usize, (n % 10) as usize);
        return match (TENS.get(t), ONES.get(o)) {
            (Some(tw), _) if o == 0 => (*tw).to_string(),
            (_, Some(ow)) => format!("{} {}", TENS_PREFIX.get(t).copied().unwrap_or(""), ow),
            _ => n.to_string(),
        };
    }
    // Beyond 99 the cardinal plus suffix is clearer than a hand-rolled speller.
    format!("number {n}")
}

// --- Units (FR-1.1) ---------------------------------------------------------

static UNIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d+(?:\.\d+)?)\s*(km|kg|mg|cm|mm|ml|GB|MB|TB|KB|kph|mph|ft|hrs|hr|min|sec|lbs|oz)\b")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

static DEGREES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)\s*°\s*([CF])?")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn unit_words(unit: &str, plural: bool) -> &'static str {
    match unit.to_ascii_lowercase().as_str() {
        "km" => {
            if plural {
                "kilometres"
            } else {
                "kilometre"
            }
        }
        "kg" => {
            if plural {
                "kilograms"
            } else {
                "kilogram"
            }
        }
        "mg" => {
            if plural {
                "milligrams"
            } else {
                "milligram"
            }
        }
        "cm" => {
            if plural {
                "centimetres"
            } else {
                "centimetre"
            }
        }
        "mm" => {
            if plural {
                "millimetres"
            } else {
                "millimetre"
            }
        }
        "ml" => {
            if plural {
                "millilitres"
            } else {
                "millilitre"
            }
        }
        "gb" => {
            if plural {
                "gigabytes"
            } else {
                "gigabyte"
            }
        }
        "mb" => {
            if plural {
                "megabytes"
            } else {
                "megabyte"
            }
        }
        "tb" => {
            if plural {
                "terabytes"
            } else {
                "terabyte"
            }
        }
        "kb" => {
            if plural {
                "kilobytes"
            } else {
                "kilobyte"
            }
        }
        "kph" => "kilometres per hour",
        "mph" => "miles per hour",
        "ft" => {
            if plural {
                "feet"
            } else {
                "foot"
            }
        }
        "hr" | "hrs" => {
            if plural {
                "hours"
            } else {
                "hour"
            }
        }
        "min" => {
            if plural {
                "minutes"
            } else {
                "minute"
            }
        }
        "sec" => {
            if plural {
                "seconds"
            } else {
                "second"
            }
        }
        "lbs" => "pounds",
        "oz" => "ounces",
        other => Box::leak(other.to_string().into_boxed_str()),
    }
}

fn units(s: &str) -> String {
    let s = UNIT.replace_all(s, |c: &Captures| {
        let plural = c[1] != *"1";
        format!("{} {}", &c[1], unit_words(&c[2], plural))
    });
    DEGREES
        .replace_all(&s, |c: &Captures| {
            let scale = match c.get(2).map(|m| m.as_str()) {
                Some("C") => " Celsius",
                Some("F") => " Fahrenheit",
                _ => "",
            };
            let plural = c[1] != *"1";
            format!(
                "{} {}{scale}",
                &c[1],
                if plural { "degrees" } else { "degree" }
            )
        })
        .into_owned()
}

// --- Negatives (FR-1.1) -----------------------------------------------------

static NEGATIVE: LazyLock<Regex> = LazyLock::new(|| {
    // Only when the minus opens a token, so "2-4" ranges are untouched.
    Regex::new(r"(^|[\s(\[])-(\d)")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn negatives(s: &str) -> String {
    NEGATIVE.replace_all(s, "${1}minus ${2}").into_owned()
}

// --- Abbreviations (FR-1.1) -------------------------------------------------

/// Only the ones observed to be mishandled. Dr., Mr., Mrs. and etc. are already
/// correct upstream and are deliberately absent.
const ABBREVIATIONS: &[(&str, &str)] = &[
    ("vs.", "versus"),
    ("vs", "versus"),
    ("e.g.", "for example"),
    ("i.e.", "that is"),
    ("approx.", "approximately"),
    ("Jan.", "January"),
    ("Feb.", "February"),
    ("Mar.", "March"),
    ("Apr.", "April"),
    ("Jun.", "June"),
    ("Jul.", "July"),
    ("Aug.", "August"),
    ("Sept.", "September"),
    ("Sep.", "September"),
    ("Oct.", "October"),
    ("Nov.", "November"),
    ("Dec.", "December"),
    ("Prof.", "Professor"),
    ("Ave.", "Avenue"),
    ("Rd.", "Road"),
];

static ST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bSt\.\s*(?P<next>[A-Z][a-z]+)?")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

fn abbreviations(s: &str) -> String {
    let mut out = s.to_string();
    for (from, to) in ABBREVIATIONS {
        out = replace_token_ci(&out, from, to);
    }
    // "St." is Saint before a name, Street otherwise. Guessing wrong is
    // audible either way, so prefer the reading that fits the context.
    ST.replace_all(&out, |c: &Captures| match c.name("next") {
        Some(name) => format!("Saint {}", name.as_str()),
        None => "Street".to_string(),
    })
    .into_owned()
}

/// Case-insensitive whole-token replacement that does not need regex escaping
/// for the dots in abbreviations.
fn replace_token_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower_hay = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut idx = 0;
    while let Some(found) = lower_hay[idx..].find(&lower_needle) {
        let start = idx + found;
        let end = start + needle.len();
        let before_ok = start == 0
            || !haystack[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric());
        let after_ok = end >= haystack.len()
            || !haystack[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric());
        out.push_str(&haystack[idx..start]);
        if before_ok && after_ok {
            out.push_str(replacement);
        } else {
            out.push_str(&haystack[start..end]);
        }
        idx = end;
    }
    out.push_str(&haystack[idx..]);
    out
}

// --- Lone article "A" -------------------------------------------------------

static LONE_A: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|[.!?]\s+)A(\s+[a-z0-9])")
        .unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
});

/// A capitalised "A" opening a sentence is read as the letter, not the article.
fn lone_article_a(s: &str) -> String {
    LONE_A.replace_all(s, "${1}a${2}").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> String {
        normalize(s)
    }

    #[test]
    fn ordinals_become_words() {
        assert_eq!(n("The 1st, 2nd and 3rd"), "The first, second and third");
        assert_eq!(n("on the 21st"), "on the twenty first");
        assert_eq!(n("the 30th"), "the thirtieth");
        assert_eq!(n("the 12th"), "the twelfth");
    }

    #[test]
    fn units_are_spoken_not_spelled() {
        assert_eq!(n("A 5km run"), "a 5 kilometres run");
        assert_eq!(n("Needs 3GB free"), "Needs 3 gigabytes free");
        assert_eq!(n("About 6ft tall"), "About 6 feet tall");
        assert_eq!(n("Just 1km"), "Just 1 kilometre");
    }

    #[test]
    fn degrees_keep_their_symbol_meaning() {
        assert_eq!(n("Set to 20°C"), "Set to 20 degrees Celsius");
        assert_eq!(n("At 70°F"), "At 70 degrees Fahrenheit");
    }

    #[test]
    fn negative_sign_is_not_dropped() {
        assert_eq!(n("-5 degrees"), "minus 5 degrees");
        assert_eq!(n("it was -3 outside"), "it was minus 3 outside");
        // A range is not a negative number.
        assert_eq!(n("From 2-4 PM"), "From 2-4 PM");
    }

    #[test]
    fn dates_gain_a_month_name() {
        assert_eq!(
            n("On 17/09/2026 we ship."),
            "On the seventeenth of September 2026 we ship."
        );
        // Unambiguous the other way round.
        assert_eq!(
            n("On 09/17/2026 we ship."),
            "On the seventeenth of September 2026 we ship."
        );
    }

    #[test]
    fn times_lose_the_colon() {
        assert_eq!(n("At 9:30am sharp."), "At 9 30 a m sharp.");
        assert_eq!(n("by 5:00pm"), "by 5 o'clock p m");
        assert_eq!(n("at 6:05"), "at 6 oh 5");
    }

    #[test]
    fn digit_runs_are_read_as_digits() {
        assert_eq!(n("Call 555-0142"), "Call five five five zero one four two");
    }

    #[test]
    fn abbreviations_that_were_wrong_are_fixed() {
        assert_eq!(n("Rust vs. Go"), "Rust versus Go");
        assert_eq!(n("e.g. this"), "for example this");
        assert_eq!(n("i.e. that"), "that is that");
        assert_eq!(n("Jan. next year"), "January next year");
    }

    #[test]
    fn saint_and_street_are_disambiguated() {
        assert_eq!(n("St. Mary walked"), "Saint Mary walked");
        assert_eq!(n("on Baker St."), "on Baker Street");
    }

    #[test]
    fn abbreviations_already_correct_are_left_alone() {
        // These are handled upstream; rewriting them would risk regressions.
        assert_eq!(n("Dr. Smith arrived."), "Dr. Smith arrived.");
        assert_eq!(n("Mr. and Mrs. Jones"), "Mr. and Mrs. Jones");
        assert_eq!(n("etc. and so on"), "etc. and so on");
    }

    #[test]
    fn web_forms_become_speakable() {
        assert_eq!(
            n("Visit textaudible.com now"),
            "Visit textaudible dot com now"
        );
        assert_eq!(n("Mail hello@example.com"), "Mail hello at example dot com");
        assert_eq!(n("Follow @creatorhandle ok"), "Follow at creatorhandle ok");
    }

    #[test]
    fn camel_case_handles_are_split() {
        assert_eq!(
            n("Follow @MyCoolChannel now"),
            "Follow at My Cool Channel now"
        );
        assert_eq!(
            n("Follow @my_cool_channel now"),
            "Follow at my cool channel now"
        );
    }

    #[test]
    fn urls_with_short_paths_are_read() {
        assert_eq!(
            n("See https://example.com/pricing"),
            "See example dot com slash pricing"
        );
    }

    #[test]
    fn long_url_paths_are_dropped_rather_than_read() {
        let out = n("See https://example.com/a/very/long/path/that/nobody/wants/read/aloud");
        assert_eq!(out, "See example dot com");
    }

    #[test]
    fn sentence_initial_article_is_lowercased() {
        assert_eq!(n("A quick note"), "a quick note");
        assert_eq!(n("Stop. A second point"), "Stop. a second point");
        // A genuine initial is untouched.
        assert_eq!(n("A. B. Smith"), "A. B. Smith");
    }

    #[test]
    fn currency_and_thousands_are_left_to_the_engine() {
        assert_eq!(n("It costs $49.99 today."), "It costs $49.99 today.");
        assert_eq!(n("We saw 1,250 people."), "We saw 1,250 people.");
        assert_eq!(n("In 1998 and 2026"), "In 1998 and 2026");
    }

    #[test]
    fn empty_and_plain_text_survive_untouched() {
        assert_eq!(n(""), "");
        assert_eq!(n("Just some ordinary words."), "Just some ordinary words.");
    }
}
