//! Text helpers shared by importers.

/// Declares a struct of regular expressions that are compiled once, by `new()`,
/// so that an invalid pattern is an error of the import and not a panic.
macro_rules! patterns {
    ($name:ident { $($field:ident = $pattern:expr),* $(,)? }) => {
        struct $name {
            $($field: regex::Regex,)*
        }

        impl $name {
            fn new() -> Result<Self, regex::Error> {
                Ok(Self {
                    $($field: regex::Regex::new($pattern)?,)*
                })
            }
        }
    };
}
pub(crate) use patterns;

/// HTML tags removed by [`clean_text`]. Anything else in angle brackets, such as
/// the placeholders `<carriage>` or `<pos>`, is kept.
const HTML_TAGS: &[&str] = &[
    "a",
    "b",
    "i",
    "u",
    "p",
    "em",
    "strong",
    "code",
    "span",
    "div",
    "sup",
    "sub",
    "ul",
    "ol",
    "li",
    "img",
    "table",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
    "pre",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "kbd",
    "small",
    "dl",
    "dt",
    "dd",
    "hr",
    "blockquote",
    "figure",
    "figcaption",
    "svg",
    "path",
];

/// Name of the HTML tag at the start of `text` ("<br/>" -> "br", "</td>" -> "td").
fn tag_name(text: &str) -> Option<String> {
    let inner = text.strip_prefix('<')?;
    let inner = inner.strip_prefix('/').unwrap_or(inner);
    let name: String = inner
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let rest = &inner[name.len()..];
    let ends_tag =
        rest.starts_with('>') || rest.starts_with("/>") || rest.starts_with(char::is_whitespace);
    (!name.is_empty() && ends_tag).then(|| name.to_ascii_lowercase())
}

/// Converts documentation markup to plain text: `<br/>` -> newline, other tags removed,
/// common entities decoded, whitespace collapsed per line.
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('>').map(|e| e + 1);
        match (tag_name(rest), end) {
            (Some(name), Some(end)) if name == "br" => {
                out.push('\n');
                rest = &rest[end..];
            }
            (Some(name), Some(end)) if HTML_TAGS.contains(&name.as_str()) => rest = &rest[end..],
            _ => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    let text = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    text.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Parses "1-30" / "-5-5" / "0.0-1.0" into (min, max).
pub fn parse_range(text: &str) -> Option<(f64, f64)> {
    let text = text.trim();
    let split = text.char_indices().skip(1).find(|&(_, c)| c == '-')?.0;
    let (min, max) = (text[..split].trim(), text[split + 1..].trim());
    Some((min.parse().ok()?, max.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("1-30"), Some((1.0, 30.0)));
        assert_eq!(parse_range("-5-5"), Some((-5.0, 5.0)));
        assert_eq!(parse_range("abc"), None);
    }

    #[test]
    fn markup() {
        assert_eq!(
            clean_text("Target temperature.<br/>With `AUTOTEMP`  this"),
            "Target temperature.\nWith `AUTOTEMP` this"
        );
        assert_eq!(
            clean_text("<b>Use</b> `<carriage>` here"),
            "Use `<carriage>` here"
        );
    }
}
