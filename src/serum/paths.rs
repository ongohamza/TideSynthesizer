//! Path normalization + SFZ sample-reference extraction (P1 Task 8).
//! Mirrors tools/serum/corpus_scan.py semantics (the reference behavior).

/// Normalize a Serum relative content path: backslashes → slashes, collapse
/// duplicate slashes, strip leading slashes; `../` segments are preserved.
pub fn normalize_rel_path(s: &str) -> String {
    let slashed = s.replace('\\', "/");
    let mut out = String::with_capacity(slashed.len());
    let mut prev_slash = false;
    for c in slashed.chars() {
        if c == '/' {
            if !prev_slash {
                out.push(c);
            }
            prev_slash = true;
        } else {
            out.push(c);
            prev_slash = false;
        }
    }
    out.trim_start_matches('/').to_string()
}

/// Extract `sample=` opcode values from SFZ text. Values run to end-of-line
/// or the next `key=` opcode (spaces preserved); `//` comments are stripped;
/// the opcode must start at a line/whitespace boundary.
pub fn sfz_sample_refs(sfz: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for line in sfz.lines() {
        let line = match line.find("//") {
            Some(i) => &line[..i],
            None => line,
        };
        let bytes = line.as_bytes();
        let mut from = 0;
        while let Some(pos) = line[from..].find("sample=") {
            let abs = from + pos;
            let boundary = abs == 0 || bytes[abs - 1].is_ascii_whitespace();
            if boundary {
                let rest = &line[abs + 7..];
                let end = next_opcode_start(rest);
                let val = rest[..end].trim();
                if !val.is_empty() {
                    refs.push(val.to_string());
                }
            }
            from = abs + 7;
        }
    }
    refs
}

/// Index of the whitespace preceding the next `identifier=` opcode token.
fn next_opcode_start(rest: &str) -> usize {
    let b = rest.as_bytes();
    for i in 0..b.len() {
        if !b[i].is_ascii_whitespace() {
            continue;
        }
        let start = i + 1;
        if start >= b.len() || !(b[start].is_ascii_alphabetic() || b[start] == b'_') {
            continue;
        }
        let mut j = start + 1;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
            j += 1;
        }
        if j < b.len() && b[j] == b'=' {
            return i;
        }
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_leading_slashes() {
        assert_eq!(normalize_rel_path("//Analog/x.wav"), "Analog/x.wav");
        assert_eq!(normalize_rel_path("/Analog/4088.wav"), "Analog/4088.wav");
    }

    #[test]
    fn normalize_backslashes() {
        assert_eq!(normalize_rel_path("Analog\\Sub\\x.wav"), "Analog/Sub/x.wav");
        assert_eq!(normalize_rel_path("\\Analog\\x.wav"), "Analog/x.wav");
    }

    #[test]
    fn normalize_collapses_inner_duplicates_keeps_parent() {
        assert_eq!(normalize_rel_path("Drum//Clap/x.flac"), "Drum/Clap/x.flac");
        assert_eq!(
            normalize_rel_path("../../Samples/x.flac"),
            "../../Samples/x.flac"
        );
    }

    #[test]
    fn sfz_refs_with_spaces() {
        assert_eq!(
            sfz_sample_refs("<region> hikey=23 sample=Baby Grand Samples/XF 04 A-1.flac"),
            vec!["Baby Grand Samples/XF 04 A-1.flac".to_string()]
        );
    }

    #[test]
    fn sfz_refs_relative_parent() {
        assert_eq!(
            sfz_sample_refs(
                "<region> sample=../../../../Samples/Factory Non-Tonal/Drum/Clap/808 Clap.flac"
            ),
            vec!["../../../../Samples/Factory Non-Tonal/Drum/Clap/808 Clap.flac".to_string()]
        );
    }

    #[test]
    fn sfz_ignores_other_opcodes() {
        assert_eq!(
            sfz_sample_refs("<region> sample=foo bar.flac pitch_keycenter=60 lokey=0"),
            vec!["foo bar.flac".to_string()]
        );
        assert_eq!(sfz_sample_refs("mysample=x.flac"), Vec::<String>::new());
        assert_eq!(
            sfz_sample_refs("// sample=notreal.flac\n<region> sample=real.flac"),
            vec!["real.flac".to_string()]
        );
    }
}
