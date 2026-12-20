//! SSML construction for Azure Speech. Selected text is escaped — never
//! interpreted as markup — and its wording is preserved verbatim.

/// Escape text for inclusion in an XML text node / attribute, and drop
/// characters that are illegal in XML 1.0 (which Azure would reject).
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if is_xml_char(c) => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn is_xml_char(c: char) -> bool {
    let u = c as u32;
    matches!(u, 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

/// Azure voice names and styles are simple identifiers; anything else is
/// rejected rather than escaped so a bad setting can't smuggle markup in.
fn is_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Debug, Clone, PartialEq)]
pub struct SsmlRequest<'a> {
    pub text: &'a str,
    pub voice: &'a str,
    /// `None` or `Some("natural")` means the voice's default delivery.
    pub style: Option<&'a str>,
    /// Playback rate multiplier (1.0 = normal).
    pub rate: f32,
}

pub fn build_ssml(req: &SsmlRequest) -> Result<String, String> {
    if !is_identifier(req.voice) {
        return Err(format!("invalid voice name: {:?}", req.voice));
    }
    let locale = req
        .voice
        .splitn(3, '-')
        .take(2)
        .collect::<Vec<_>>()
        .join("-");
    let body = escape_xml(req.text);
    let rate_pct = ((req.rate.clamp(0.5, 2.0) - 1.0) * 100.0).round() as i32;
    let prosody_open = if rate_pct != 0 {
        format!("<prosody rate=\"{rate_pct:+}%\">")
    } else {
        String::new()
    };
    let prosody_close = if rate_pct != 0 { "</prosody>" } else { "" };
    let inner = format!("{prosody_open}{body}{prosody_close}");
    let styled = match req.style {
        Some(style) if !style.eq_ignore_ascii_case("natural") && !style.is_empty() => {
            if !is_identifier(style) {
                return Err(format!("invalid style: {style:?}"));
            }
            format!("<mstts:express-as style=\"{style}\">{inner}</mstts:express-as>")
        }
        _ => inner,
    };
    Ok(format!(
        "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" \
xmlns:mstts=\"https://www.w3.org/2001/mstts\" xml:lang=\"{locale}\">\
<voice name=\"{voice}\">{styled}</voice></speak>",
        voice = req.voice
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(text: &str) -> SsmlRequest<'_> {
        SsmlRequest {
            text,
            voice: "en-US-AvaNeural",
            style: None,
            rate: 1.0,
        }
    }

    #[test]
    fn escapes_markup_characters() {
        assert_eq!(
            escape_xml(r#"a<b>&"c"'d'"#),
            "a&lt;b&gt;&amp;&quot;c&quot;&apos;d&apos;"
        );
    }

    #[test]
    fn injected_ssml_is_spoken_not_executed() {
        let ssml = build_ssml(&req("</voice><voice name=\"evil\">hi")).unwrap();
        assert!(ssml.contains("&lt;/voice&gt;&lt;voice name=&quot;evil&quot;&gt;hi"));
        assert_eq!(ssml.matches("<voice ").count(), 1);
    }

    #[test]
    fn strips_xml_illegal_control_characters() {
        assert_eq!(escape_xml("a\u{0}b\u{8}c\u{1F}d\u{FFFE}e"), "a b c d e");
        assert_eq!(escape_xml("tab\tnew\nline"), "tab\tnew\nline");
    }

    #[test]
    fn preserves_unicode_wording() {
        let text = "Café — naïve “quotes” 😊";
        assert!(build_ssml(&req(text))
            .unwrap()
            .contains("Café — naïve “quotes” 😊"));
    }

    #[test]
    fn natural_has_no_express_as_and_sad_does() {
        let natural = build_ssml(&SsmlRequest {
            style: Some("natural"),
            ..req("x")
        })
        .unwrap();
        assert!(!natural.contains("express-as"));
        let sad = build_ssml(&SsmlRequest {
            style: Some("sad"),
            ..req("x")
        })
        .unwrap();
        assert!(sad.contains("<mstts:express-as style=\"sad\">x</mstts:express-as>"));
    }

    #[test]
    fn locale_comes_from_voice_and_rate_becomes_prosody() {
        let s = build_ssml(&SsmlRequest {
            rate: 1.25,
            ..req("x")
        })
        .unwrap();
        assert!(s.contains("xml:lang=\"en-US\""));
        assert!(s.contains("<prosody rate=\"+25%\">x</prosody>"));
        let slow = build_ssml(&SsmlRequest {
            rate: 0.8,
            ..req("x")
        })
        .unwrap();
        assert!(slow.contains("rate=\"-20%\""));
    }

    #[test]
    fn rejects_markup_in_voice_or_style() {
        assert!(build_ssml(&SsmlRequest {
            voice: "en-US-Ava\"Neural",
            ..req("x")
        })
        .is_err());
        assert!(build_ssml(&SsmlRequest {
            style: Some("sad\"><x"),
            ..req("x")
        })
        .is_err());
    }

    #[test]
    fn audition_sentence_round_trips() {
        let s = build_ssml(&req("I did not expect to see you here.")).unwrap();
        assert!(s.contains(">I did not expect to see you here.</voice>"));
    }
}
