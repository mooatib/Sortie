//! The folder pattern, for example `{year}/{month}-{day} {tag}`.

use std::path::PathBuf;

use super::date::CivilDate;
use crate::tags::TagSet;

/// Why a pattern text was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    /// A `{name}` that is not `year`, `month`, `day` or `tag`.
    #[error("unknown token {{{0}}} (use {{year}}, {{month}}, {{day}} or {{tag}})")]
    UnknownToken(String),
    /// A `{` with no closing `}`, or a `}` with no opening `{`.
    #[error("unbalanced brace in the pattern")]
    UnbalancedBrace,
    /// The pattern starts at a root or a drive instead of being relative.
    #[error("the pattern must be relative, not an absolute path")]
    Absolute,
    /// A `..` folder, which would leave the target folder.
    #[error("the pattern must not contain a \"..\" folder")]
    ParentSegment,
}

/// What a pattern needs to know about one file.
#[derive(Debug, Clone, Copy)]
pub struct PatternInput<'a> {
    /// The file's date, if known.
    pub date: Option<CivilDate>,
    /// The file's tags. The first one in `TagSet` order is `{tag}`.
    pub tags: &'a TagSet,
}

/// One piece of a folder name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Literal(String),
    Year,
    Month,
    Day,
    Tag,
}

/// A parsed folder pattern: a list of folder names, each a list of parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPattern {
    segments: Vec<Vec<Part>>,
}

impl Default for FolderPattern {
    /// `{year}/{month}-{day} {tag}`.
    fn default() -> Self {
        Self::parse(Self::DEFAULT_TEXT).unwrap_or(Self {
            segments: Vec::new(),
        })
    }
}

impl FolderPattern {
    /// The pattern used until the user changes it.
    pub const DEFAULT_TEXT: &'static str = "{year}/{month}-{day} {tag}";

    /// Parses pattern text. `/` (and `\`) separate folders. An empty pattern is valid and puts
    /// files straight into the base folder.
    pub fn parse(text: &str) -> Result<Self, PatternError> {
        if text.starts_with(['/', '\\']) || has_drive_prefix(text) {
            return Err(PatternError::Absolute);
        }
        let mut segments = Vec::new();
        for raw in text.split(['/', '\\']) {
            if raw.trim() == ".." {
                return Err(PatternError::ParentSegment);
            }
            if raw.is_empty() {
                continue;
            }
            segments.push(parse_segment(raw)?);
        }
        Ok(Self { segments })
    }

    /// The relative folder for one file. Empty segments are dropped, so the result may be
    /// empty. Values are made safe as folder names (see `sanitise`).
    pub fn render(&self, input: &PatternInput<'_>) -> PathBuf {
        let mut path = PathBuf::new();
        for segment in &self.segments {
            let mut text = String::new();
            for part in segment {
                match part {
                    Part::Literal(lit) => text.push_str(lit),
                    Part::Year => match input.date {
                        Some(date) => text.push_str(&date.year.to_string()),
                        None => text.push_str("unknown"),
                    },
                    Part::Month => match input.date {
                        Some(date) => text.push_str(&format!("{:02}", date.month)),
                        None => text.push_str("unknown"),
                    },
                    Part::Day => match input.date {
                        Some(date) => text.push_str(&format!("{:02}", date.day)),
                        None => text.push_str("unknown"),
                    },
                    Part::Tag => text.push_str(input.tags.iter().next().unwrap_or("untagged")),
                }
            }
            let clean = sanitise(&text);
            if !clean.is_empty() {
                path.push(clean);
            }
        }
        path
    }
}

/// True for `C:` style prefixes, which are absolute on Windows.
fn has_drive_prefix(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next()), (Some(l), Some(':')) if l.is_ascii_alphabetic())
}

/// Splits one folder name into literals and tokens.
fn parse_segment(raw: &str) -> Result<Vec<Part>, PatternError> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for n in chars.by_ref() {
                    if n == '}' {
                        closed = true;
                        break;
                    }
                    if n == '{' {
                        return Err(PatternError::UnbalancedBrace);
                    }
                    name.push(n);
                }
                if !closed {
                    return Err(PatternError::UnbalancedBrace);
                }
                let part = match name.as_str() {
                    "year" => Part::Year,
                    "month" => Part::Month,
                    "day" => Part::Day,
                    "tag" => Part::Tag,
                    _ => return Err(PatternError::UnknownToken(name)),
                };
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                parts.push(part);
            }
            '}' => return Err(PatternError::UnbalancedBrace),
            other => literal.push(other),
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    Ok(parts)
}

/// Makes text safe as one folder name on every platform: separators and `<>:"|?*` and control
/// characters become `_`, and leading/trailing spaces and trailing dots are removed (Windows
/// drops them silently). A result of nothing, `.` or `..` becomes empty, so the caller drops it.
fn sanitise(text: &str) -> String {
    let replaced: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "/\\<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_matches(' ').trim_end_matches(['.', ' ']);
    if trimmed == "." || trimmed == ".." {
        return String::new();
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn tags(names: &[&str]) -> TagSet {
        TagSet::from_names(names.iter().map(|n| n.to_string()))
    }

    fn render(pattern: &str, date: Option<CivilDate>, names: &[&str]) -> PathBuf {
        let tags = tags(names);
        FolderPattern::parse(pattern)
            .unwrap()
            .render(&PatternInput { date, tags: &tags })
    }

    fn day(y: i32, m: u32, d: u32) -> Option<CivilDate> {
        CivilDate::new(y, m, d)
    }

    #[test]
    fn default_pattern_renders_year_and_month_day_tag() {
        let path = render(FolderPattern::DEFAULT_TEXT, day(2024, 3, 9), &["Paris"]);
        assert_eq!(path, Path::new("2024").join("03-09 Paris"));
    }

    #[test]
    fn default_impl_is_the_default_text() {
        assert_eq!(
            FolderPattern::default(),
            FolderPattern::parse(FolderPattern::DEFAULT_TEXT).unwrap()
        );
    }

    #[test]
    fn untagged_and_unknown_date_use_placeholders() {
        let path = render(FolderPattern::DEFAULT_TEXT, None, &[]);
        assert_eq!(path, Path::new("unknown").join("unknown-unknown untagged"));
    }

    #[test]
    fn month_and_day_have_two_digits() {
        assert_eq!(
            render("{month}{day}", day(2024, 1, 2), &[]),
            Path::new("0102")
        );
    }

    #[test]
    fn tag_is_the_first_in_tagset_order() {
        let set = tags(&["zebra", "apple"]);
        let first = set.iter().next().unwrap().to_string();
        assert_eq!(
            render("{tag}", None, &["zebra", "apple"]),
            Path::new(&first)
        );
    }

    #[test]
    fn unknown_token_is_an_error() {
        assert_eq!(
            FolderPattern::parse("{colour}"),
            Err(PatternError::UnknownToken("colour".into()))
        );
        assert_eq!(
            FolderPattern::parse("{Year}"),
            Err(PatternError::UnknownToken("Year".into()))
        );
    }

    #[test]
    fn unbalanced_braces_are_errors() {
        for bad in ["{year", "year}", "{ye{ar}", "a/{tag"] {
            assert_eq!(
                FolderPattern::parse(bad),
                Err(PatternError::UnbalancedBrace),
                "{bad}"
            );
        }
    }

    #[test]
    fn absolute_patterns_are_errors() {
        for bad in ["/photos", "\\photos", "C:/photos", "c:photos"] {
            assert_eq!(FolderPattern::parse(bad), Err(PatternError::Absolute));
        }
    }

    #[test]
    fn parent_segments_are_errors() {
        for bad in ["..", "a/../b", "{year}/..", "a\\..\\b"] {
            assert_eq!(FolderPattern::parse(bad), Err(PatternError::ParentSegment));
        }
    }

    #[test]
    fn empty_pattern_renders_no_folder() {
        assert_eq!(render("", None, &[]), PathBuf::new());
        assert_eq!(render("a//", None, &[]), Path::new("a"));
    }

    #[test]
    fn empty_segments_are_dropped() {
        assert_eq!(render("a//b/", None, &[]), Path::new("a").join("b"));
        // A segment that renders to nothing disappears too.
        assert_eq!(render("a/{tag}/b", None, &["."]), Path::new("a").join("b"));
    }

    #[test]
    fn tag_values_cannot_escape_the_folder() {
        assert_eq!(render("{tag}", None, &["a/b"]), Path::new("a_b"));
        assert_eq!(render("{tag}", None, &["a\\b"]), Path::new("a_b"));
        assert_eq!(render("{tag}", None, &[".."]), PathBuf::new());
        assert_eq!(
            render("x/{tag}", None, &["../.."]),
            Path::new("x").join(".._")
        );
    }

    #[test]
    fn forbidden_characters_become_underscores() {
        assert_eq!(
            render("{tag}", None, &["a<b>c:d\"e|f?g*h"]),
            Path::new("a_b_c_d_e_f_g_h")
        );
    }

    #[test]
    fn control_characters_are_replaced() {
        assert_eq!(render("a\u{7}b", None, &[]), Path::new("a_b"));
    }

    #[test]
    fn trailing_dots_and_spaces_are_removed() {
        assert_eq!(render("{tag}", None, &["trip. . "]), Path::new("trip"));
        assert_eq!(render("{tag}", None, &["  x  "]), Path::new("x"));
        assert_eq!(render("{tag}", None, &["..."]), PathBuf::new());
    }

    #[test]
    fn literal_text_is_sanitised_too() {
        assert_eq!(render("ab:c", None, &[]), Path::new("ab_c"));
    }

    #[test]
    fn rendered_path_is_always_relative_and_has_no_parent() {
        for tag in ["/etc", "..", "../x", "C:\\x", "a/../../b"] {
            let path = render("{tag}/{year}", day(2020, 1, 1), &[tag]);
            assert!(path.is_relative(), "{tag}");
            assert!(
                path.components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
                "{tag}: {path:?}"
            );
        }
    }
}
