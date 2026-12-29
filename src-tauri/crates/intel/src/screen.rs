//! Checks what a person typed before it may be sent. It is a safety net, not a guarantee: no check can prove that free
//! text holds nothing sensitive, which is why the built-in questions are the default. Runs here only; rejected text is
//! never sent anywhere.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

pub const MAX_QUESTION: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    TooLong,
    PrivateKey,
    Token,
    Secret,
    Address,
    HostName,
    Path,
    LongRandomString,
    SavedIdentity,
}

impl Reason {
    pub fn message(self) -> &'static str {
        match self {
            Self::TooLong => "The question is too long.",
            Self::PrivateKey => "It looks like it contains a private key or certificate.",
            Self::Token => "It looks like it contains an API key or access token.",
            Self::Secret => "It looks like it contains a password or secret.",
            Self::Address => "It contains an IP address, URL or connection string.",
            Self::HostName => "It contains a domain name or user@host.",
            Self::Path => "It contains a file path.",
            Self::LongRandomString => "It contains a long random-looking string that could be a key.",
            Self::SavedIdentity => "It mentions a saved host name, address or username.",
        }
    }
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a fixed pattern")
}

/// Shapes that are never acceptable, in typed text or anywhere in an outgoing context.
static HARD: LazyLock<Vec<(Reason, Regex)>> = LazyLock::new(|| {
    vec![
        (Reason::PrivateKey, re(r"-----BEGIN [A-Z0-9 ]+-----|PuTTY-User-Key-File")),
        (Reason::Token, re(r"\b(sk-[A-Za-z0-9_\-]{8,}|gh[pousr]_[A-Za-z0-9]{16,}|github_pat_\w{20,}|AKIA[0-9A-Z]{12,}|AIza[0-9A-Za-z_\-]{20,}|xox[abprs]-[A-Za-z0-9\-]{8,}|eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{4,})")),
        (Reason::Address, re(r"\b\d{1,3}(\.\d{1,3}){3}\b|[a-zA-Z][a-zA-Z0-9+.\-]*://|\b[0-9a-fA-F]{1,4}(:[0-9a-fA-F]{0,4}){3,7}\b|\b[0-9a-fA-F]{1,4}::[0-9a-fA-F]{0,4}")),
    ]
});

/// Extra checks for free text.
static SOFT: LazyLock<Vec<(Reason, Regex)>> = LazyLock::new(|| {
    vec![
        (Reason::Secret, re(r"(?i)(pass(word|wd|phrase)?|pwd|secret|token|api[_\- ]?key|authorization|bearer)\s*(is\b|[:=])\s*\S+|(?i)\bbearer\s+[A-Za-z0-9._\-]{8,}")),
        (Reason::HostName, re(r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+|\b([A-Za-z0-9\-]+\.)+[A-Za-z]{2,}\b")),
        (Reason::Path, re(r"(^|\s)(~|\.{1,2})?/[\w.\-]+(/[\w.\-]*)*|\b[A-Za-z]:\\|\\\\\w+")),
    ]
});

static LONG: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9+/=_\-]{24,}"));

/// The shapes no outgoing payload may contain, whoever produced it.
pub fn scan_payload(text: &str) -> Result<(), Reason> {
    match HARD.iter().find(|(_, r)| r.is_match(text)) {
        Some((reason, _)) => Err(*reason),
        None => Ok(()),
    }
}

/// `identities` are the saved names, addresses and usernames on this computer. They are only compared, never sent.
pub fn scan_question(text: &str, identities: &[String]) -> Result<(), Reason> {
    if text.chars().count() > MAX_QUESTION {
        return Err(Reason::TooLong);
    }
    scan_payload(text)?;
    if let Some((reason, _)) = SOFT.iter().find(|(_, r)| r.is_match(text)) {
        return Err(*reason);
    }
    if LONG.find_iter(text).any(|m| m.as_str().bytes().any(|b| b.is_ascii_digit()) && m.as_str().bytes().any(|b| b.is_ascii_alphabetic())) {
        return Err(Reason::LongRandomString);
    }
    let lower = text.to_lowercase();
    if identities.iter().any(|id| mentions(&lower, &id.trim().to_lowercase())) {
        return Err(Reason::SavedIdentity);
    }
    Ok(())
}

/// Whether `needle` appears as a whole word.
fn mentions(haystack: &str, needle: &str) -> bool {
    if needle.chars().count() < 3 {
        return false;
    }
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    haystack.match_indices(needle).any(|(i, m)| edge(haystack[..i].chars().next_back()) && edge(haystack[i + m.len()..].chars().next()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_identities_are_refused_and_ordinary_questions_are_not() {
        let ids = vec!["db-prod".to_string(), "deploy".to_string()];
        for (text, reason) in [
            ("-----BEGIN OPENSSH PRIVATE KEY-----", Reason::PrivateKey),
            ("use sk-CANARY1234567890", Reason::Token),
            ("the password is hunter2", Reason::Secret),
            ("why is 10.1.2.3 slow", Reason::Address),
            ("postgres://u:p@h/db", Reason::Address),
            ("fe80::1ff:fe23 is down", Reason::Address),
            ("is example.internal up", Reason::HostName),
            ("root@web is slow", Reason::HostName),
            ("look at /etc/shadow", Reason::Path),
            ("key Zm9vYmFyYmF6cXV4MTIzNDU2Nzg5MA", Reason::LongRandomString),
            ("why is DB-Prod unhealthy?", Reason::SavedIdentity),
        ] {
            assert_eq!(scan_question(text, &ids), Err(reason), "{text}");
        }
        for text in ["Why is infrastructure health declining?", "Which hosts are low on storage, and what first?", "Is the deployment at risk?"] {
            assert_eq!(scan_question(text, &ids), Ok(()), "{text}");
        }
    }
}
