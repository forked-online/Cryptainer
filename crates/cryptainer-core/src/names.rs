//! File names from inside a container are untrusted: anyone can make one.

/// Characters that are invisible or reorder text, so a name can lie about itself.
fn deceptive(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A name that is safe to show.
pub fn display(name: &str) -> String {
    name.chars().filter(|c| !deceptive(*c)).collect()
}

/// A single path component that is safe to create on every platform.
pub fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !deceptive(*c))
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let (stem, ext) = split(clean);
    let device = stem.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let numbered = |p: &str| {
        device
            .strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && ("1"..="9").contains(&n))
    };
    let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT");
    let mut stem = if clean.is_empty() || clean.starts_with('.') && stem.trim_matches('.').is_empty() {
        "file".to_owned()
    } else if reserved {
        format!("_{stem}")
    } else {
        stem.to_owned()
    };
    // Most file systems allow 255 bytes; leave room for " (999)" and ".part".
    let ext = if ext.len() > 40 { "" } else { ext };
    while stem.len() + ext.len() > 230 {
        stem.pop();
    }
    format!("{stem}{ext}")
}

/// `a.tar.gz` -> (`a.tar`, `.gz`); `.env` -> (`.env`, ``).
pub(crate) fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_names_become_one_plain_component() {
        for (bad, good) in [
            ("../../.bashrc", ".bashrc"),
            ("/etc/passwd", "passwd"),
            ("..\\..\\evil.exe", "evil.exe"),
            ("C:\\x\\a.txt", "a.txt"),
            ("..", "file"),
            (".", "file"),
            ("", "file"),
            ("a/", "file"),
            ("CON", "_CON"),
            ("con.txt", "_con.txt"),
            ("lpt1.tar.gz", "_lpt1.tar.gz"),
            ("COMMON.txt", "COMMON.txt"),
            ("photo\u{202E}gpj.exe", "photogpj.exe"),
            ("a\0b\n.txt", "ab.txt"),
            ("what?.txt", "what_.txt"),
            ("trailing. . ", "trailing"),
            ("naïve résumé.pdf", "naïve résumé.pdf"),
        ] {
            assert_eq!(file_name(bad), good, "{bad:?}");
        }
        let long = file_name(&format!("{}.mp4", "é".repeat(400)));
        assert!(long.len() <= 230 && long.ends_with(".mp4"));
    }
}
