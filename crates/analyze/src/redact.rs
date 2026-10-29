//! Removes the obvious secrets and personal identifiers from text before it is exported:
//! card numbers, South African ID numbers, email addresses, long digit runs after labels such
//! as "password" or "PIN", and anything typed right after such a label.

use regex::Regex;
use std::sync::OnceLock;

pub const MASK: &str = "[redacted]";

struct Patterns {
    card: Regex,
    sa_id: Regex,
    email: Regex,
    secret_label: Regex,
    phone: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        // 13 to 19 digits, optionally grouped by spaces or dashes.
        card: Regex::new(r"\b\d(?:[ -]?\d){12,18}\b").unwrap(),
        sa_id: Regex::new(r"\b\d{13}\b").unwrap(),
        email: Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap(),
        // "password: hunter2", "PIN 1234", "OTP=99123", "passcode - abc"
        secret_label: Regex::new(r"(?i)\b(password|passwd|passphrase|pin|otp|secret|token|api[ _-]?key|cvv|cvc)\b\s*[:=\-]?\s*\S+")
            .unwrap(),
        // 10+ digit phone-like runs with optional + and separators
        phone: Regex::new(r"\+?\d(?:[ -]?\d){9,14}\b").unwrap(),
    })
}

/// Scrub a block of text. Labels are kept, the value after them is masked.
pub fn scrub(text: &str) -> String {
    let p = patterns();
    let mut out = p
        .secret_label
        .replace_all(text, |c: &regex::Captures| format!("{} {MASK}", &c[1]))
        .into_owned();
    out = p.email.replace_all(&out, MASK).into_owned();
    out = p.card.replace_all(&out, MASK).into_owned();
    out = p.sa_id.replace_all(&out, MASK).into_owned();
    out = p.phone.replace_all(&out, MASK).into_owned();
    out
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
