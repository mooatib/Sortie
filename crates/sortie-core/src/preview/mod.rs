//! Previews of image files: decoding to pixels, and a cache of the results.

pub mod cache;
pub mod decode;
pub mod raw;

pub use cache::{PreviewCache, neighbours};
pub use decode::{Pixels, decode, is_supported};
