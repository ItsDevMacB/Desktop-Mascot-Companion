//! What is known of what is playing. Telling music from video is up to lib/media.luau.

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Playing {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The address of the page, as far as it is known.
    pub url: String,
    /// "music" or "video", when it is known for sure.
    pub kind: Option<&'static str>,
}
