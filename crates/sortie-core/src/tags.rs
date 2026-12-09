//! Star ratings, colour labels and free-text tags (TAG-02, TAG-03, TAG-04).
//! Pure data and validation: no database and no UI.

use std::cmp::Ordering;

/// Longest tag name, in characters, after normalisation.
pub const MAX_TAG_CHARS: usize = 64;

/// Why a rating or a tag name was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TagError {
    /// A rating above 5.
    #[error("a rating is 0 to 5 stars, not {0}")]
    RatingOutOfRange(u8),
    /// A tag name with nothing in it after trimming.
    #[error("a tag cannot be empty")]
    EmptyTag,
    /// A tag name longer than `MAX_TAG_CHARS`.
    #[error("a tag can be at most {MAX_TAG_CHARS} characters")]
    TagTooLong,
}

/// A star rating from 0 (none) to 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Rating(u8);

impl Rating {
    /// The most stars a file can have.
    pub const MAX: u8 = 5;

    /// A rating of `stars`, which must be 0 to 5.
    pub fn new(stars: u8) -> Result<Self, TagError> {
        if stars > Self::MAX {
            return Err(TagError::RatingOutOfRange(stars));
        }
        Ok(Self(stars))
    }

    /// The number of stars, 0 to 5.
    pub fn stars(self) -> u8 {
        self.0
    }

    /// Integer used in the database.
    pub fn to_db(self) -> i64 {
        i64::from(self.0)
    }

    /// Reads the integer from the database. Out-of-range values count as no rating.
    pub fn from_db(value: i64) -> Self {
        u8::try_from(value)
            .ok()
            .and_then(|stars| Self::new(stars).ok())
            .unwrap_or_default()
    }
}

/// A colour label. `None` means no label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Label {
    /// No label.
    #[default]
    None,
    /// Red.
    Red,
    /// Yellow.
    Yellow,
    /// Green.
    Green,
    /// Blue.
    Blue,
    /// Purple.
    Purple,
}

impl Label {
    /// Every real colour, in key order.
    pub const COLOURS: [Label; 5] = [
        Label::Red,
        Label::Yellow,
        Label::Green,
        Label::Blue,
        Label::Purple,
    ];

    /// Integer used in the database. 0 is no label.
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

    /// Reads the integer from the database. Unknown values count as no label.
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

    /// Display name.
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

/// Cleans up a typed tag name: trims it and collapses runs of whitespace into one space.
/// Rejects an empty name and one longer than `MAX_TAG_CHARS` characters. Case is kept, because
/// the first spelling a file or the database sees is the one that is shown.
pub fn normalize_tag(raw: &str) -> Result<String, TagError> {
    // `split_whitespace` already trims and treats any run of Unicode whitespace as one gap.
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(TagError::EmptyTag);
    }
    if name.chars().count() > MAX_TAG_CHARS {
        return Err(TagError::TagTooLong);
    }
    Ok(name)
}

/// The key two tag names are compared by: case-insensitive.
pub fn tag_key(name: &str) -> String {
    name.to_lowercase()
}

/// The tags of one file. Names are normalised, unique ignoring case (the first spelling wins),
/// and always kept in case-insensitive alphabetical order, so equal sets compare equal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TagSet {
    names: Vec<String>,
}

impl TagSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a set from stored names, skipping invalid ones and case duplicates.
    pub fn from_names<I: IntoIterator<Item = String>>(names: I) -> Self {
        let mut set = Self::new();
        for name in names {
            // A bad name in the database is dropped rather than failing the whole load.
            let _ = set.insert(&name);
        }
        set
    }

    /// Adds a tag. Returns `Ok(true)` if it was new, `Ok(false)` if the set already had it
    /// (in any case), and an error if the name is invalid.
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

    /// Removes a tag, ignoring case. Returns true if it was there.
    pub fn remove(&mut self, raw: &str) -> bool {
        match self.search(&tag_key(raw.trim())) {
            Ok(at) => {
                self.names.remove(at);
                true
            }
            Err(_) => false,
        }
    }

    /// True if the set has the tag, ignoring case.
    pub fn contains(&self, raw: &str) -> bool {
        self.search(&tag_key(raw.trim())).is_ok()
    }

    /// The names, in alphabetical order, with their stored spelling.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// Number of tags.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// True if there are no tags.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Binary search by case-insensitive key. `Err` holds the insertion point.
    fn search(&self, key: &str) -> Result<usize, usize> {
        self.names
            .binary_search_by(|name| -> Ordering { tag_key(name).as_str().cmp(key) })
    }
}

/// A value shared by every selected file, or a sign that they differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Common<T> {
    /// No file is selected.
    Nothing,
    /// Every selected file has this value.
    Same(T),
    /// The files differ.
    Mixed,
}

impl<T: PartialEq> Common<T> {
    /// Folds one more file's value in.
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
        // 64 two-byte characters: 128 bytes, but allowed.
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
