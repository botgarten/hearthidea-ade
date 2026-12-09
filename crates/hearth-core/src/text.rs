//! Text that comes from inside a sandbox (hooks, journal, OSC 7501) is shown in the UI and
//! sometimes typed back into an agent's prompt: it is bounded and stripped of control and
//! invisible formatting characters first.

/// Unicode "Cf" (format) characters that matter for spoofing: bidi overrides, zero-width
/// joiners and the like. Rust's std has no general-category table, so the list is explicit.
fn is_format(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x08E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F
        | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Drops control and format characters, trims, caps the length. `None` when nothing is left.
pub fn clean(text: Option<&str>, max: usize) -> Option<String> {
    let text = text?;
    let filtered: String = text.chars().filter(|c| !c.is_control() && !is_format(*c)).collect();
    let trimmed = filtered.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max).collect())
}

/// Like `clean`, but control characters become spaces (keeps word boundaries in titles).
pub fn clean_spaced(text: Option<&str>, max: usize) -> Option<String> {
    let text = text?;
    let mapped: String = text
        .chars()
        .filter(|c| !is_format(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = mapped.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max).collect())
}

/// POSIX single-quote quoting for one shell word.
pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// "3:07" or "1:02:03".
pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_bidi_and_controls() {
        assert_eq!(clean(Some(" a\u{202E}b\u{7}c "), 300).as_deref(), Some("abc"));
        assert_eq!(clean(Some("\u{200B}"), 300), None);
        assert_eq!(clean_spaced(Some("a\nb"), 300).as_deref(), Some("a b"));
    }

    #[test]
    fn quoting() {
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(187.0), "3:07");
        assert_eq!(format_duration(3723.0), "1:02:03");
    }
}
