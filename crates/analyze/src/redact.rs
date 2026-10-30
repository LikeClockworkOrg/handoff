//! Removes the obvious secrets and personal identifiers from text before it is exported:
//! card numbers, South African ID numbers, email addresses, long digit runs after labels such
//! as "password" or "PIN", anything typed right after such a label, the query and fragment of
//! web addresses (where sign-in links, session ids and search terms go) and long tokens.

use regex::Regex;
use std::sync::OnceLock;

pub const MASK: &str = "[redacted]";

struct Patterns {
    card: Regex,
    sa_id: Regex,
    email: Regex,
    secret_label: Regex,
    phone: Regex,
    url_query: Regex,
    token: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        // 13 to 19 digits, optionally grouped by spaces or dashes; a card only when it passes
        // the Luhn check (see `is_card`), so dates and order numbers are not called cards.
        card: Regex::new(r"\b\d(?:[ -]?\d){12,18}\b").unwrap(),
        sa_id: Regex::new(r"\b\d{13}\b").unwrap(),
        email: Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap(),
        // "password: hunter2", "PIN 1234", "OTP=99123", "passcode - abc"
        secret_label: Regex::new(r"(?i)\b(password|passwd|passphrase|pin|otp|secret|token|api[ _-]?key|cvv|cvc)\b\s*[:=\-]?\s*\S+")
            .unwrap(),
        // 10+ digit phone-like runs with optional + and separators
        phone: Regex::new(r"\+?\d(?:[ -]?\d){9,14}\b").unwrap(),
        // An address's ?query or #fragment: the site and path stay readable.
        url_query: Regex::new(r"(?i)\b((?:https?|file)://[^\s?#]+|www\.[^\s?#]+)[?#]\S*").unwrap(),
        // 24+ characters of letters and digits mixed, as in reset links and session ids.
        token: Regex::new(r"\b[A-Za-z0-9_\-]{24,}\b").unwrap(),
    })
}

/// Scrub a block of text. Labels are kept, the value after them is masked.
pub fn scrub(text: &str) -> String {
    let p = patterns();
    // Addresses first: a query such as ?token=… is masked whole, not label by label.
    let mut out = p.url_query.replace_all(text, |c: &regex::Captures| format!("{}?{MASK}", &c[1])).into_owned();
    out = p
        .secret_label
        .replace_all(&out, |c: &regex::Captures| format!("{} {MASK}", &c[1]))
        .into_owned();
    out = p
        .token
        .replace_all(&out, |c: &regex::Captures| {
            let t = &c[0];
            let mixed = t.chars().any(|ch| ch.is_ascii_digit()) && t.chars().any(|ch| ch.is_ascii_alphabetic());
            if mixed { MASK.to_string() } else { t.to_string() }
        })
        .into_owned();
    out = p.email.replace_all(&out, MASK).into_owned();
    out = p
        .card
        .replace_all(&out, |c: &regex::Captures| if is_card(&c[0]) { MASK.to_string() } else { c[0].to_string() })
        .into_owned();
    out = p.sa_id.replace_all(&out, MASK).into_owned();
    out = p.phone.replace_all(&out, MASK).into_owned();
    out
}

/// What personal detail or secret a piece of screen text holds, if any, in words for the person
/// reviewing ("email address"). The same patterns as [`scrub`], so a screenshot is blurred where
/// its text would be redacted.
pub fn sensitive(text: &str) -> Option<&'static str> {
    let p = patterns();
    if p.secret_label.is_match(text) {
        return Some("password or code");
    }
    if p.email.is_match(text) {
        return Some("email address");
    }
    if p.card.find_iter(text).any(|m| is_card(m.as_str())) {
        return Some("card number");
    }
    if p.sa_id.is_match(text) {
        return Some("ID number");
    }
    if p.phone.is_match(text) {
        return Some("phone number");
    }
    if p.url_query.is_match(text) {
        return Some("web address");
    }
    let mixed_token = p.token.find_iter(text).any(|m| {
        let t = m.as_str();
        t.chars().any(|c| c.is_ascii_digit()) && t.chars().any(|c| c.is_ascii_alphabetic())
    });
    mixed_token.then_some("code")
}

/// Whether a run of digits (spaces and dashes ignored) passes the Luhn check, as every card
/// number does.
fn is_card(digits: &str) -> bool {
    let sum: u32 = digits
        .chars()
        .filter_map(|c| c.to_digit(10))
        .rev()
        .enumerate()
        .map(|(i, d)| if i % 2 == 1 { if d * 2 > 9 { d * 2 - 9 } else { d * 2 } } else { d })
        .sum();
    sum % 10 == 0
}

/// Typed text is riskier than screen text: if the screen just before showed a secret label,
/// the whole burst is masked.
pub fn scrub_typed(typed: &str, screen_before: &str) -> String {
    static LABEL: OnceLock<Regex> = OnceLock::new();
    let label = LABEL.get_or_init(|| {
        Regex::new(r"(?i)\b(password|passwd|passphrase|pin|otp|passcode|cvv|cvc)\b").unwrap()
    });
    if label.is_match(screen_before) {
        MASK.to_string()
    } else {
        scrub(typed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_cards_ids_emails_and_phones() {
        let s = scrub("Card 4111 1111 1111 1111 for anna@example.com, ID 8001015009087, call +27 82 123 4567 now");
        assert_eq!(
            s,
            "Card [redacted] for [redacted], ID [redacted], call [redacted] now"
        );
    }

    #[test]
    fn masks_values_after_secret_labels() {
        assert_eq!(scrub("password: hunter2 then PIN 1234"), "password [redacted] then PIN [redacted]");
        assert_eq!(scrub("API key=abc123"), "API key [redacted]");
    }

    #[test]
    fn web_addresses_keep_site_and_path_but_not_query_or_tokens() {
        assert_eq!(
            scrub("https://portal.example.com/invoices?id=1042&session=abc"),
            "https://portal.example.com/invoices?[redacted]"
        );
        assert_eq!(scrub("www.bank.co.za/login#token=xyz done"), "www.bank.co.za/login?[redacted] done");
        assert_eq!(
            scrub("https://example.com/reset/9f8a7b6c5d4e3f2a1b0c9d8e7f6a5b4c"),
            "https://example.com/reset/[redacted]"
        );
        assert_eq!(scrub("file:///Users/me/Invoices/october.pdf"), "file:///Users/me/Invoices/october.pdf");
        assert_eq!(scrub("Approve invoice 1042 in Supplier Portal"), "Approve invoice 1042 in Supplier Portal");
        assert_eq!(scrub("supercalifragilisticexpialidocious"), "supercalifragilisticexpialidocious");
    }

    #[test]
    fn names_what_a_piece_of_screen_text_holds() {
        assert_eq!(sensitive("From: jane.doe@example.com"), Some("email address"));
        assert_eq!(sensitive("Card 4111 1111 1111 1111"), Some("card number"));
        // A date and time in a file name is not a card, though it is still masked as digits.
        assert_ne!(sensitive("blur-20261030-181206/work"), Some("card number"));
        assert_eq!(sensitive("5500-0000-0000-0004"), Some("card number"));
        assert_eq!(sensitive("Password: hunter2"), Some("password or code"));
        assert_eq!(sensitive("https://bank.example/login?session=abc123"), Some("web address"));
        assert_eq!(sensitive("Approve invoice 1042"), None);
        assert_eq!(sensitive("Supplier Portal"), None);
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        let t = "Open the March invoice INV-2291 and approve it for Acme";
        assert_eq!(scrub(t), t);
        assert_eq!(scrub("ref 123456"), "ref 123456");
    }

    #[test]
    fn typed_after_password_prompt_is_fully_masked() {
        assert_eq!(scrub_typed("hunter2", "Username\nPassword\nSign in"), MASK);
        assert_eq!(scrub_typed("acme ltd", "Supplier search"), "acme ltd");
    }
}
