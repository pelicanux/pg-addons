//! Nexus texts mix HTML, BBCode and entities, sometimes escaped twice.

/// Names of U+00A0 to U+00FF, in order.
const LATIN1: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf", "laquo", "not", "shy",
    "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro", "para", "middot", "cedil", "sup1", "ordm",
    "raquo", "frac14", "frac12", "frac34", "iquest", "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig",
    "Ccedil", "Egrave", "Eacute", "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH", "Ntilde", "Ograve",
    "Oacute", "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute", "THORN",
    "szlig", "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil", "egrave", "eacute", "ecirc",
    "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde", "ograve", "oacute", "ocirc", "otilde", "ouml",
    "divide", "oslash", "ugrave", "uacute", "ucirc", "uuml", "yacute", "thorn", "yuml",
];

const BBCODE: [&str; 17] = [
    "b", "i", "u", "s", "size", "color", "font", "url", "img", "list", "*", "quote", "spoiler", "center", "left",
    "right", "heading",
];

fn named(name: &str) -> Option<char> {
    Some(match name {
        "amp" | "AMP" => '&',
        "lt" | "LT" => '<',
        "gt" | "GT" => '>',
        "quot" | "QUOT" => '"',
        "apos" => '\'',
        "COPY" => '©',
        "REG" => '®',
        "OElig" => 'Œ',
        "oelig" => 'œ',
        "Scaron" => 'Š',
        "scaron" => 'š',
        "Yuml" => 'Ÿ',
        "circ" => 'ˆ',
        "tilde" => '˜',
        "ensp" => '\u{2002}',
        "emsp" => '\u{2003}',
        "thinsp" => '\u{2009}',
        "zwnj" => '\u{200c}',
        "zwj" => '\u{200d}',
        "ndash" => '–',
        "mdash" => '—',
        "lsquo" => '‘',
        "rsquo" => '’',
        "sbquo" => '‚',
        "ldquo" => '“',
        "rdquo" => '”',
        "bdquo" => '„',
        "dagger" => '†',
        "Dagger" => '‡',
        "bull" => '•',
        "hellip" => '…',
        "permil" => '‰',
        "prime" => '′',
        "Prime" => '″',
        "lsaquo" => '‹',
        "rsaquo" => '›',
        "euro" => '€',
        "trade" => '™',
        "larr" => '←',
        "uarr" => '↑',
        "rarr" => '→',
        "darr" => '↓',
        "harr" => '↔',
        "minus" => '−',
        "infin" => '∞',
        "ne" => '≠',
        "le" => '≤',
        "ge" => '≥',
        "check" => '✓',
        "star" => '☆',
        "starf" => '★',
        "hearts" => '♥',
        _ => return LATIN1.iter().position(|known| *known == name).and_then(|n| char::from_u32(0xa0 + n as u32)),
    })
}

/// The character named by the text between `&` and `;`.
fn entity(name: &str) -> Option<char> {
    let Some(number) = name.strip_prefix('#') else {
        return named(name);
    };
    let (digits, radix) = match number.strip_prefix(['x', 'X']) {
        Some(hex) => (hex, 16),
        None => (number, 10),
    };
    if digits.is_empty() || !digits.chars().all(|digit| digit.is_digit(radix)) {
        return None;
    }
    u32::from_str_radix(digits, radix).ok().filter(|point| *point > 0).and_then(char::from_u32)
}

/// One decoding pass. Unknown entities stay as they were written.
fn decode(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest[1..].bytes().position(|byte| !byte.is_ascii_alphanumeric() && byte != b'#').map(|n| n + 1);
        match end.filter(|end| rest.as_bytes()[*end] == b';').and_then(|end| Some((entity(&rest[1..end])?, end))) {
            Some((character, end)) => {
                output.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                output.push('&');
                rest = &rest[1..];
            }
        }
    }
    output.push_str(rest);
    output
}

fn is_word(byte: Option<&u8>) -> bool {
    byte.is_some_and(u8::is_ascii_alphanumeric)
}

/// Length of the HTML tag or comment at the start of `text`, and whether it ends a line.
fn html_tag(text: &str) -> Option<(usize, bool)> {
    if text.starts_with("<!--") {
        return text[4..].find("-->").map(|end| (end + 7, false));
    }
    let closing = text.starts_with("</");
    let name = &text[1 + usize::from(closing)..];
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let length = text.find('>')? + 1;
    let word = name.bytes().take_while(u8::is_ascii_alphanumeric).count();
    let tag = name[..word].to_ascii_lowercase();
    let breaks = match tag.as_str() {
        "br" => !closing,
        "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => closing,
        _ => false,
    };
    Some((length, breaks))
}

/// Length of the BBCode tag at the start of `text`. Other brackets are part of the text.
fn bbcode_tag(text: &str) -> Option<usize> {
    let name = text[1..].strip_prefix('/').unwrap_or(&text[1..]).to_ascii_lowercase();
    let known = BBCODE
        .iter()
        .any(|tag| name.strip_prefix(tag).is_some_and(|after| *tag == "*" || !is_word(after.as_bytes().first())));
    known.then(|| text.find(']').map(|end| end + 1)).flatten()
}

pub(crate) fn plain_text(raw: &str) -> String {
    let mut text = raw.to_owned();
    for _ in 0..3 {
        let decoded = decode(&text);
        if decoded == text {
            break;
        }
        text = decoded;
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(['<', '[']) {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let tag = if rest.starts_with('<') { html_tag(rest) } else { bbcode_tag(rest).map(|length| (length, false)) };
        let (length, breaks) = tag.unwrap_or_else(|| {
            output.push_str(&rest[..1]);
            (1, false)
        });
        if breaks {
            output.push('\n');
        }
        rest = &rest[length..];
    }
    output.push_str(rest);
    output.replace('\u{a0}', " ").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::plain_text;

    #[test]
    fn texts_from_the_site_become_readable() {
        for (raw, expected) in [
            ("It&#39;s &quot;Caf&eacute;&quot; &#x2014; 5&nbsp;&times; faster", "It's \"Café\" — 5 × faster"),
            // Escaped twice by the site.
            ("Tom &amp;amp; Jerry&amp;#39;s", "Tom & Jerry's"),
            ("one<br />two<BR>three</p><p>four</li>five", "one\ntwo\nthree\nfour\nfive"),
            ("a<!-- hidden <b>x</b> -->b<strong class=\"x\">c</strong>", "abc"),
            ("[b]Bold[/b] [url=https://x.test/a]link[/url] [size=4]big[/size] [*]item", "Bold link big item"),
            // Not markup: brackets, comparisons and unknown entities remain.
            ("[SKSE] Better [Beta] build", "[SKSE] Better [Beta] build"),
            ("fps < 60 and x > 3 & more; &notARealEntity; &#0; &#xD800;", "fps < 60 and x > 3 & more; &notARealEntity; &#0; &#xD800;"),
            ("unfinished <b and [b", "unfinished <b and [b"),
            ("&lt;b&gt;hello&lt;/b&gt;", "hello"),
            ("", ""),
        ] {
            assert_eq!(plain_text(raw), expected, "{raw}");
        }
    }
}
