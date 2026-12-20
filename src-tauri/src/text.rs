//! Text preparation: normalising captured selections and splitting them into
//! sentence-sized chunks so playback can start on the first sentence while the
//! rest are still being synthesised.

/// Longest chunk we hand to a synthesizer in one go. Kokoro's context is ~510
/// phoneme tokens, so very long "sentences" (e.g. lists without full stops)
/// are broken at softer boundaries.
const MAX_CHUNK_CHARS: usize = 360;

/// Collapse whitespace runs (including the hard line breaks that PDF viewers
/// insert mid-sentence) while keeping blank-line paragraph breaks as sentence
/// boundaries. Words are never changed.
pub fn normalize(input: &str) -> String {
    let unified = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut paragraphs: Vec<String> = Vec::new();
    for para in unified.split("\n\n") {
        let joined = para.split_whitespace().collect::<Vec<_>>().join(" ");
        if !joined.is_empty() {
            paragraphs.push(joined);
        }
    }
    paragraphs.join("\n\n")
}

fn is_terminal(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？')
}

fn is_closer(c: char) -> bool {
    matches!(c, '"' | '\'' | ')' | ']' | '”' | '’' | '»')
}

/// Abbreviations that end in a full stop but rarely end a sentence.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "etc", "e.g", "i.e", "fig", "no",
    "vol", "approx", "inc", "ltd", "co", "mt", "jan", "feb", "mar", "apr", "jun", "jul", "aug",
    "sep", "sept", "oct", "nov", "dec",
];

fn ends_with_abbreviation(buf: &str) -> bool {
    let word = buf
        .trim_end_matches('.')
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_lowercase();
    if word.len() == 1 && word.chars().all(|c| c.is_alphabetic()) {
        return true; // initials: "J. R. R. Tolkien"
    }
    ABBREVIATIONS.contains(&word.as_str())
}

/// Split normalised text into sentences. Every character of the input (other
/// than the whitespace between sentences) ends up in exactly one sentence, so
/// the original wording is preserved.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split("\n\n") {
        let chars: Vec<char> = para.chars().collect();
        let mut buf = String::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            buf.push(c);
            if is_terminal(c) {
                // absorb runs like "?!" or "..." and trailing quotes/brackets
                while i + 1 < chars.len() && (is_terminal(chars[i + 1]) || is_closer(chars[i + 1]))
                {
                    i += 1;
                    buf.push(chars[i]);
                }
                let at_end = i + 1 >= chars.len();
                let next_is_space = !at_end && chars[i + 1].is_whitespace();
                // a decimal like "3.14" or a URL never splits: require a space after
                let is_boundary =
                    at_end || (next_is_space && !(c == '.' && ends_with_abbreviation(&buf)));
                if is_boundary {
                    push_chunked(&mut out, buf.trim());
                    buf.clear();
                }
            }
            i += 1;
        }
        push_chunked(&mut out, buf.trim());
    }
    out
}

/// First chunk longer than this is split at its first clause boundary, so
/// time-to-first-audio depends on a short phrase, not a whole long sentence.
const FIRST_CHUNK_SOFT_MAX: usize = 90;

/// Sentences, with the first one trimmed to a leading clause when it's long.
pub fn plan_chunks(text: &str) -> Vec<String> {
    let mut chunks = split_sentences(text);
    if let Some(first) = chunks.first().cloned() {
        if first.chars().count() > FIRST_CHUNK_SOFT_MAX {
            let cut = first
                .char_indices()
                .filter(|&(i, c)| matches!(c, ',' | ';' | ':' | '—') && (20..=140).contains(&i))
                .map(|(i, c)| i + c.len_utf8())
                .next();
            if let Some(cut) = cut {
                let (head, tail) = first.split_at(cut);
                if !tail.trim().is_empty() {
                    chunks.splice(0..1, [head.trim().to_string(), tail.trim().to_string()]);
                }
            }
        }
    }
    chunks
}

/// Push a sentence, breaking it at commas/semicolons (or, failing that, at
/// spaces) when it is longer than the synthesizer comfortably handles.
fn push_chunked(out: &mut Vec<String>, sentence: &str) {
    if sentence.is_empty() {
        return;
    }
    if sentence.chars().count() <= MAX_CHUNK_CHARS {
        out.push(sentence.to_string());
        return;
    }
    let mut rest = sentence;
    while rest.chars().count() > MAX_CHUNK_CHARS {
        let limit = rest
            .char_indices()
            .nth(MAX_CHUNK_CHARS)
            .map(|(i, _)| i)
            .unwrap_or(rest.len());
        let window = &rest[..limit];
        let cut = window
            .rfind([',', ';', ':', '—'])
            .map(|i| i + window[i..].chars().next().map(char::len_utf8).unwrap_or(1))
            .filter(|&i| i > limit / 3)
            .or_else(|| window.rfind(' ').filter(|&i| i > 0))
            .unwrap_or(limit);
        out.push(rest[..cut].trim().to_string());
        rest = rest[cut..].trim_start();
    }
    if !rest.trim().is_empty() {
        out.push(rest.trim().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_joins_pdf_line_breaks_but_keeps_paragraphs() {
        let raw = "The quick brown\r\nfox jumps.\r\n\r\nNew   paragraph\there.";
        assert_eq!(
            normalize(raw),
            "The quick brown fox jumps.\n\nNew paragraph here."
        );
    }

    #[test]
    fn splits_basic_sentences() {
        let s = split_sentences("Hello there. How are you? I'm fine!");
        assert_eq!(s, vec!["Hello there.", "How are you?", "I'm fine!"]);
    }

    #[test]
    fn keeps_abbreviations_decimals_and_initials_together() {
        let s = split_sentences("Dr. Smith paid $3.50 to J. R. Tolkien. Then he left.");
        assert_eq!(
            s,
            vec!["Dr. Smith paid $3.50 to J. R. Tolkien.", "Then he left."]
        );
    }

    #[test]
    fn absorbs_closing_quotes_and_ellipses() {
        let s = split_sentences("She said \"Stop!\" He waited... Then nothing.");
        assert_eq!(
            s,
            vec!["She said \"Stop!\"", "He waited...", "Then nothing."]
        );
    }

    #[test]
    fn paragraphs_are_boundaries_even_without_punctuation() {
        let s = split_sentences("Heading\n\nBody text here");
        assert_eq!(s, vec!["Heading", "Body text here"]);
    }

    #[test]
    fn long_sentences_are_chunked_without_losing_words() {
        let long = (0..120)
            .map(|i| format!("word{i},"))
            .collect::<Vec<_>>()
            .join(" ");
        let chunks = split_sentences(&long);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.chars().count() <= MAX_CHUNK_CHARS));
        assert_eq!(chunks.join(" "), long.trim());
    }

    #[test]
    fn long_first_sentence_starts_with_a_short_clause() {
        let text = "When the committee finally met on Thursday afternoon, after weeks of delays and arguments, nobody expected a decision. Short one.";
        let c = plan_chunks(text);
        assert_eq!(
            c[0],
            "When the committee finally met on Thursday afternoon,"
        );
        assert_eq!(c.join(" "), text);
        assert_eq!(plan_chunks("Short. Two."), vec!["Short.", "Two."]);
    }

    #[test]
    fn preserves_wording_exactly() {
        let text = "I did not expect to see you here.";
        assert_eq!(split_sentences(text), vec![text]);
    }
}
