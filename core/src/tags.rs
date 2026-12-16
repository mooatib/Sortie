use std::cmp::Ordering;

pub const MAX_TAG_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TagError {
    #[error("a rating is 0 to 5 stars, not {0}")]
    RatingOutOfRange(u8),
    #[error("a tag cannot be empty")]
    EmptyTag,
    #[error("a tag can be at most {MAX_TAG_CHARS} characters")]
    TagTooLong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Rating(u8);

impl Rating {
    pub const MAX: u8 = 5;

    pub fn new(stars: u8) -> Result<Self, TagError> {
        if stars > Self::MAX {
            return Err(TagError::RatingOutOfRange(stars));
        }
        Ok(Self(stars))
    }

    pub fn stars(self) -> u8 {
        self.0
    }

    pub fn to_db(self) -> i64 {
        i64::from(self.0)
    }

    pub fn from_db(value: i64) -> Self {
        u8::try_from(value)
            .ok()
            .and_then(|stars| Self::new(stars).ok())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Label {
    #[default]
    None,
    Red,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl Label {
    pub const COLOURS: [Label; 5] = [
        Label::Red,
        Label::Yellow,
        Label::Green,
        Label::Blue,
        Label::Purple,
    ];

    pub fn to_db(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Red => 1,
            Self::Yellow => 2,
            Self::Green => 3,
            Self::Blue => 4,
            Self::Purple => 5,
        }
    }

    pub fn from_db(value: i64) -> Self {
        match value {
            1 => Self::Red,
            2 => Self::Yellow,
            3 => Self::Green,
            4 => Self::Blue,
            5 => Self::Purple,
            _ => Self::None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        }
    }
}

pub fn normalize_tag(raw: &str) -> Result<String, TagError> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(TagError::EmptyTag);
    }
    if name.chars().count() > MAX_TAG_CHARS {
        return Err(TagError::TagTooLong);
    }
    Ok(name)
}

pub fn tag_key(name: &str) -> String {
    name.to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TagSet {
    names: Vec<String>,
}

impl TagSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_names<I: IntoIterator<Item = String>>(names: I) -> Self {
        let mut set = Self::new();
        for name in names {
            let _ = set.insert(&name);
        }
        set
    }

    pub fn insert(&mut self, raw: &str) -> Result<bool, TagError> {
        let name = normalize_tag(raw)?;
        let key = tag_key(&name);
        match self.search(&key) {
            Ok(_) => Ok(false),
            Err(at) => {
                self.names.insert(at, name);
                Ok(true)
            }
        }
    }

    pub fn remove(&mut self, raw: &str) -> bool {
        match self.search(&tag_key(raw.trim())) {
            Ok(at) => {
                self.names.remove(at);
                true
            }
            Err(_) => false,
        }
    }

    pub fn contains(&self, raw: &str) -> bool {
        self.search(&tag_key(raw.trim())).is_ok()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    fn search(&self, key: &str) -> Result<usize, usize> {
        self.names
            .binary_search_by(|name| -> Ordering { tag_key(name).as_str().cmp(key) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Common<T> {
    Nothing,
    Same(T),
    Mixed,
}

impl<T: PartialEq> Common<T> {
    pub fn merge(self, value: T) -> Self {
        match self {
            Self::Nothing => Self::Same(value),
            Self::Same(seen) if seen == value => Self::Same(seen),
            _ => Self::Mixed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_accepts_zero_to_five_only() {
        for stars in 0..=5 {
            assert_eq!(Rating::new(stars).expect("valid").stars(), stars);
        }
        assert_eq!(Rating::new(6), Err(TagError::RatingOutOfRange(6)));
        assert_eq!(Rating::new(255), Err(TagError::RatingOutOfRange(255)));
    }

    #[test]
    fn rating_and_label_round_trip_through_db_integers() {
        for stars in 0..=5 {
            let rating = Rating::new(stars).expect("valid");
            assert_eq!(Rating::from_db(rating.to_db()), rating);
        }
        assert_eq!(Rating::from_db(9), Rating::default());
        assert_eq!(Rating::from_db(-1), Rating::default());
        for label in Label::COLOURS.into_iter().chain([Label::None]) {
            assert_eq!(Label::from_db(label.to_db()), label);
        }
        assert_eq!(Label::from_db(77), Label::None);
        assert_eq!(Label::None.to_db(), 0);
    }

    #[test]
    fn normalize_trims_and_collapses_whitespace() {
        assert_eq!(normalize_tag("  big \t  sky\n").as_deref(), Ok("big sky"));
        assert_eq!(normalize_tag("Sky").as_deref(), Ok("Sky"), "case is kept");
    }

    #[test]
    fn normalize_rejects_empty_and_too_long() {
        assert_eq!(normalize_tag(""), Err(TagError::EmptyTag));
        assert_eq!(normalize_tag(" \t\u{3000} "), Err(TagError::EmptyTag));
        assert!(normalize_tag(&"a".repeat(MAX_TAG_CHARS)).is_ok());
        assert_eq!(
            normalize_tag(&"a".repeat(MAX_TAG_CHARS + 1)),
            Err(TagError::TagTooLong)
        );
    }

    #[test]
    fn length_counts_characters_not_bytes() {
        assert!(normalize_tag(&"é".repeat(MAX_TAG_CHARS)).is_ok());
        assert_eq!(
            normalize_tag(&"é".repeat(MAX_TAG_CHARS + 1)),
            Err(TagError::TagTooLong)
        );
    }

    #[test]
    fn identity_ignores_case_including_unicode_and_keeps_first_spelling() {
        let mut tags = TagSet::new();
        assert_eq!(tags.insert("Été"), Ok(true));
        assert_eq!(tags.insert("été"), Ok(false));
        assert_eq!(tags.insert("  ÉTÉ "), Ok(false));
        assert_eq!(tags.iter().collect::<Vec<_>>(), vec!["Été"]);
        assert!(tags.contains("été"));
        assert!(tags.remove("ÉTÉ"));
        assert!(tags.is_empty());
        assert!(!tags.remove("été"));
    }

    #[test]
    fn set_is_sorted_and_equal_regardless_of_insert_order() {
        let mut a = TagSet::new();
        let mut b = TagSet::new();
        for name in ["pear", "Apple", "mango"] {
            a.insert(name).expect("valid");
        }
        for name in ["mango", "pear", "Apple"] {
            b.insert(name).expect("valid");
        }
        assert_eq!(a, b);
        assert_eq!(a.iter().collect::<Vec<_>>(), vec!["Apple", "mango", "pear"]);
        assert_eq!(a.insert(""), Err(TagError::EmptyTag));
    }

    #[test]
    fn common_merges_to_same_or_mixed() {
        let c = Common::Nothing.merge(3).merge(3);
        assert_eq!(c, Common::Same(3));
        assert_eq!(c.merge(4), Common::Mixed);
        assert_eq!(Common::Mixed.merge(4), Common::Mixed);
    }
}
