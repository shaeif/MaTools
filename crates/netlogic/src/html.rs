//! Reading what little the IP Scanner needs from a web page: its title.

/// The longest title kept, in characters.
const MAX_TITLE: usize = 120;

/// The text of the page's `<title>`, entities decoded and spaces
/// collapsed. `None` if there is none or it is empty.
pub fn title(page: &[u8]) -> Option<String> {
    let page = String::from_utf8_lossy(page);
    let lower = page.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start
        + lower[start..]
            .find("</title")
            .unwrap_or(lower.len() - start);
    let text = decode(&page[start..end]);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    Some(if text.chars().count() > MAX_TITLE {
        format!("{}…", text.chars().take(MAX_TITLE).collect::<String>())
    } else {
        text
    })
}

/// Decodes the common named entities and numeric ones.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|&end| end <= 10);
        let decoded = end.and_then(|end| {
            let entity = &rest[1..end];
            let c = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let number = entity.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_found_whatever_its_case_and_attributes() {
        let page = b"<!DOCTYPE html><HTML><head><TITLE id=t>\n  GS308E   Switch\n</TITLE></head>";

        assert_eq!(title(page), Some("GS308E Switch".into()));
    }

    #[test]
    fn entities_are_decoded() {
        assert_eq!(
            title(b"<title>HP LaserJet &amp; Fax &#8211; &quot;Lab&quot; &#x2F; &copy;</title>"),
            Some("HP LaserJet & Fax \u{2013} \"Lab\" / &copy;".into())
        );
    }

    #[test]
    fn pages_without_a_title_have_none() {
        assert_eq!(title(b"<html><body>Login</body></html>"), None);
        assert_eq!(title(b"<title>   </title>"), None);
        assert_eq!(title(b""), None);
    }

    #[test]
    fn a_long_or_unclosed_title_is_cut() {
        let long = format!("<title>{}", "x".repeat(300));

        assert_eq!(
            title(long.as_bytes()).unwrap().chars().count(),
            MAX_TITLE + 1
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_do_not_stop_it() {
        assert_eq!(title(b"<title>Caf\xe9</title>"), Some("Caf\u{fffd}".into()));
    }
}
