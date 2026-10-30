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
        // 13 to 19 digits, optionally grouped by spaces or dashes.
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
