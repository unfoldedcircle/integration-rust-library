//! Rules that ask a server for an image at the size the library needs.

use std::sync::Arc;

pub use url::Url;

use super::image::ImageSize;

/// Rewrites the URL of an image so that its server delivers it at about a size. Needs the
/// feature `artwork-download`.
///
/// The library loads an image at its normal size, and asks the rules for a URL of that size
/// first. If the request for that URL fails, the original URL is loaded. The image keeps the
/// name of its original URL or key.
///
/// The driver's rules run first, in the order they were added with
/// [`ArtworkConfig::size_rule`](super::ArtworkConfig::size_rule), then the built-in ones. The
/// first rule that returns `Some` decides: the URL it returns is requested, and the URL itself
/// means that it is requested as it is. `None` leaves the URL to the next rule. A result that is
/// not an http or https URL is ignored.
///
/// A closure is a rule:
///
/// ```
/// use ucr_integration::artwork::{ArtworkConfig, ImageSize, Url};
///
/// // A media server of the driver's devices that takes `?size=`.
/// let config = ArtworkConfig::new().size_rule(|url: &Url, size: ImageSize| {
///     if url.path().starts_with("/art/") {
///         let mut url = url.clone();
///         url.set_query(Some(&format!("size={}", size.width.max(size.height))));
///         Some(url)
///     } else {
///         None
///     }
/// });
/// ```
pub trait SizeRule: Send + Sync + 'static {
    /// The URL of the image at about `size`, the URL itself to request it as it is, or `None`
    /// if the rule does not know the server.
    fn rewrite(&self, url: &Url, size: ImageSize) -> Option<Url>;
}

impl<F> SizeRule for F
where
    F: Fn(&Url, ImageSize) -> Option<Url> + Send + Sync + 'static,
{
    fn rewrite(&self, url: &Url, size: ImageSize) -> Option<Url> {
        self(url, size)
    }
}

/// The rules of a store: those of the driver, then the built-in ones if they are on.
#[derive(Clone)]
pub(crate) struct SizeRules {
    pub(crate) driver: Vec<Arc<dyn SizeRule>>,
    pub(crate) builtin: bool,
}

impl Default for SizeRules {
    fn default() -> Self {
        Self {
            driver: Vec::new(),
            builtin: true,
        }
    }
}

impl std::fmt::Debug for SizeRules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SizeRules")
            .field("driver", &self.driver.len())
            .field("builtin", &self.builtin)
            .finish()
    }
}

/// The same rules: the same driver rules, by identity.
impl PartialEq for SizeRules {
    fn eq(&self, other: &Self) -> bool {
        self.builtin == other.builtin
            && self.driver.len() == other.driver.len()
            && (self.driver.iter())
                .zip(&other.driver)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

impl Eq for SizeRules {}

/// The built-in rules, in order.
const BUILTIN: [fn(&Url, ImageSize) -> Option<Url>; 4] = [plex, jellyfin, google, youtube];

impl SizeRules {
    /// The URL to request instead of `url` for an image of `size`, if a rule has one that
    /// differs.
    pub(crate) fn rewrite(&self, url: &str, size: ImageSize) -> Option<Url> {
        let url = Url::parse(url).ok()?;
        let driver = self.driver.iter().map(|rule| rule.rewrite(&url, size));
        let builtin = (BUILTIN.iter())
            .take(if self.builtin { BUILTIN.len() } else { 0 })
            .map(|rule| rule(&url, size));
        let decided = driver.chain(builtin).flatten().find(web)?;
        (decided != url).then_some(decided)
    }
}

/// Whether the URL is an http or https URL with a host.
fn web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.has_host()
}

/// `width` and `height` scaled down by one factor so that they fit in `size`. A missing one
/// stays missing; a single one is lowered to its side of `size`.
fn fit(width: Option<u32>, height: Option<u32>, size: ImageSize) -> (Option<u32>, Option<u32>) {
    match (width, height) {
        (Some(w), Some(h)) if w > size.width || h > size.height => {
            // The side that is further over sets the factor: it gets the size exactly.
            let (w64, h64) = (u64::from(w), u64::from(h));
            let (box_w, box_h) = (u64::from(size.width), u64::from(size.height));
            let scaled = |side: u64, numerator: u64, denominator: u64| {
                u32::try_from(side * numerator / denominator).map_or(u32::MAX, |side| side.max(1))
            };
            if w64 * box_h >= h64 * box_w {
                (Some(size.width), Some(scaled(h64, box_w, w64)))
            } else {
                (Some(scaled(w64, box_h, h64)), Some(size.height))
            }
        }
        (w, h) => (w.map(|w| w.min(size.width)), h.map(|h| h.min(size.height))),
    }
}

/// The first value of a query parameter, as a number above 0. The name is compared as it is,
/// or without case.
fn param(url: &Url, name: &str, any_case: bool) -> Option<u32> {
    let query = url.query()?;
    let value = query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let same = if any_case {
            key.eq_ignore_ascii_case(name)
        } else {
            key == name
        };
        same.then_some(value)
    })?;
    value.parse().ok().filter(|value| *value > 0)
}

/// The URL with these parameters set: each pair with the name gets the value, and a missing one
/// is appended. The other pairs keep their bytes.
fn with_params(url: &Url, params: &[(&str, u32)], any_case: bool) -> Url {
    let same = |key: &str, name: &str| {
        if any_case {
            key.eq_ignore_ascii_case(name)
        } else {
            key == name
        }
    };
    let mut pairs: Vec<String> = Vec::new();
    let mut set = vec![false; params.len()];
    for pair in url
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
    {
        let key = pair.split_once('=').map_or(pair, |(key, _)| key);
        match params.iter().position(|(name, _)| same(key, name)) {
            Some(index) => {
                pairs.push(format!("{key}={}", params[index].1));
                set[index] = true;
            }
            None => pairs.push(pair.to_owned()),
        }
    }
    for ((name, value), _) in params.iter().zip(&set).filter(|(_, set)| !**set) {
        pairs.push(format!("{name}={value}"));
    }
    let mut url = url.clone();
    url.set_query(Some(&pairs.join("&")));
    url
}

/// Plex: `/photo/:/transcode` with `width` and `height`.
fn plex(url: &Url, size: ImageSize) -> Option<Url> {
    if !url.path().contains("/photo/:/transcode") {
        return None;
    }
    let (width, height) = (param(url, "width", false), param(url, "height", false));
    let (w, h) = fit(width, height, size);
    if (w, h) == (width, height) {
        return None;
    }
    let params: Vec<(&str, u32)> = [("width", w), ("height", h)]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    Some(with_params(url, &params, false))
}

/// Jellyfin and Emby: `…/Items/<id>/Images/<type>[/<index>]` with `maxWidth` and `maxHeight`.
fn jellyfin(url: &Url, size: ImageSize) -> Option<Url> {
    let segments: Vec<&str> = url.path_segments()?.collect();
    let items = segments
        .iter()
        .rposition(|segment| segment.eq_ignore_ascii_case("items"))?;
    let rest = &segments[items + 1..];
    let image = matches!(rest.len(), 3 | 4)
        && !rest[0].is_empty()
        && rest[1].eq_ignore_ascii_case("images")
        && !rest[2].is_empty();
    if !image {
        return None;
    }
    let lowered = |name, side: u32| param(url, name, true).map_or(side, |value| value.min(side));
    let (w, h) = (
        lowered("maxWidth", size.width),
        lowered("maxHeight", size.height),
    );
    if (Some(w), Some(h)) == (param(url, "maxWidth", true), param(url, "maxHeight", true)) {
        return None;
    }
    Some(with_params(url, &[("maxWidth", w), ("maxHeight", h)], true))
}

/// Google's image servers: the `=s<n>` or `=w<n>-h<n>` suffix of the last path segment.
fn google(url: &Url, size: ImageSize) -> Option<Url> {
    let host = url.host_str()?;
    let google = ["googleusercontent.com", "ggpht.com"].iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
    });
    if !google {
        return None;
    }
    let path = url.path();
    let segment_start = path.rfind('/')? + 1;
    let suffix_start = segment_start + path[segment_start..].rfind('=')? + 1;
    let options: Vec<&str> = path[suffix_start..].split('-').collect();
    // `0` asks for the original: larger than any box.
    let number = |option: &str, letter: char| {
        let digits = option.strip_prefix(letter)?;
        let value: u32 = digits.parse().ok()?;
        Some(if value == 0 { u32::MAX } else { value })
    };
    let find = |letter| options.iter().find_map(|option| number(option, letter));
    let longest = size.width.max(size.height);
    let s = find('s').map(|s| s.min(longest));
    let (w, h) = fit(find('w'), find('h'), size);
    let rewritten: Vec<String> = options
        .iter()
        .map(|option| match option.chars().next() {
            Some('s') if number(option, 's').is_some() => format!("s{}", s.unwrap_or(longest)),
            Some('w') if number(option, 'w').is_some() => format!("w{}", w.unwrap_or(size.width)),
            Some('h') if number(option, 'h').is_some() => format!("h{}", h.unwrap_or(size.height)),
            _ => (*option).to_owned(),
        })
        .collect();
    let rewritten = rewritten.join("-");
    if rewritten == path[suffix_start..] {
        return None;
    }
    let mut url = url.clone();
    url.set_path(&format!("{}{rewritten}", &path[..suffix_start]));
    Some(url)
}

/// YouTube thumbnails: `sddefault` to `hqdefault`, the same picture with the same bars, when
/// the box is no larger than `hqdefault`.
fn youtube(url: &Url, size: ImageSize) -> Option<Url> {
    if !matches!(url.host_str()?, "i.ytimg.com" | "img.youtube.com")
        || (size.width > 480 && size.height > 360)
    {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.collect();
    let file = match segments.as_slice() {
        ["vi", _, "sddefault.jpg"] => "hqdefault.jpg",
        ["vi_webp", _, "sddefault.webp"] => "hqdefault.webp",
        _ => return None,
    };
    let mut url = url.clone();
    url.path_segments_mut().ok()?.pop().push(file);
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: ImageSize = ImageSize {
        width: 480,
        height: 480,
    };

    fn builtin(url: &str) -> Option<String> {
        SizeRules::default().rewrite(url, BOX).map(String::from)
    }

    #[test]
    fn plex_fits_both_sides_and_never_enlarges() {
        let plex = "https://192.0.2.5:32400/photo/:/transcode";
        for (query, expected) in [
            (
                "width=1000&height=1500&url=%2Flibrary%2Fmetadata%2F1%2Fthumb&X-Plex-Token=t",
                Some("width=320&height=480&url=%2Flibrary%2Fmetadata%2F1%2Fthumb&X-Plex-Token=t"),
            ),
            (
                "url=%2Fa&height=2000&width=3000",
                Some("url=%2Fa&height=320&width=480"),
            ),
            ("width=1000&url=%2Fa", Some("width=480&url=%2Fa")),
            ("height=900", Some("height=480")),
            ("width=200&height=300", None),
            ("width=200", None),
            ("url=%2Fa", None),
            ("width=abc&height=0", None),
        ] {
            let url = format!("{plex}?{query}");
            let expected = expected.map(|query| format!("{plex}?{query}"));
            assert_eq!(builtin(&url), expected, "{query}");
        }
        // Not a transcode URL.
        assert_eq!(
            builtin("http://192.0.2.5:32400/library/metadata/1/thumb?width=2000"),
            None
        );
    }

    #[test]
    fn jellyfin_and_emby_get_a_maximum() {
        for (url, expected) in [
            (
                "http://192.0.2.5:8096/Items/abc/Images/Primary",
                Some("http://192.0.2.5:8096/Items/abc/Images/Primary?maxWidth=480&maxHeight=480"),
            ),
            (
                "http://192.0.2.5:8096/emby/items/abc/images/Backdrop/0?tag=x&MaxWidth=1920",
                Some(
                    "http://192.0.2.5:8096/emby/items/abc/images/Backdrop/0?tag=x&MaxWidth=480&maxHeight=480",
                ),
            ),
            (
                "http://192.0.2.5/jellyfin/Items/abc/Images/Primary?maxWidth=300&maxHeight=200",
                None,
            ),
            // The old route with sizes in the path, and other paths.
            (
                "http://192.0.2.5/Items/abc/Images/Primary/0/tag/jpg/1920/1080/0/0",
                None,
            ),
            ("http://192.0.2.5/Items/abc", None),
            ("http://192.0.2.5/Users/x/Images/Primary", None),
        ] {
            assert_eq!(builtin(url).as_deref(), expected, "{url}");
        }
    }

    #[test]
    fn google_suffixes_are_lowered() {
        let play = "https://play-lh.googleusercontent.com/AbC_d";
        for (suffix, expected) in [
            ("=s512-rw", Some("=s480-rw")),
            ("=s0", Some("=s480")),
            ("=w1024-h2048-rw", Some("=w240-h480-rw")),
            ("=w960", Some("=w480")),
            ("=s96-c", None),
            ("=w240-h480-rw", None),
            ("=rw", None),
            ("", None),
        ] {
            let url = format!("{play}{suffix}");
            let expected = expected.map(|suffix| format!("{play}{suffix}"));
            assert_eq!(builtin(&url), expected, "{suffix}");
        }
        assert_eq!(
            builtin("https://yt3.ggpht.com/x/y=s900-c-k-no").as_deref(),
            Some("https://yt3.ggpht.com/x/y=s480-c-k-no")
        );
        // Another host, and `=` only in an earlier segment.
        assert_eq!(
            builtin("https://googleusercontent.com.example/a=s900"),
            None
        );
        assert_eq!(builtin("https://notggpht.com/a=s900"), None);
        assert_eq!(builtin("https://lh3.googleusercontent.com/a=s900/b"), None);
    }

    #[test]
    fn youtube_uses_the_smaller_thumbnail_with_the_same_bars() {
        for (url, expected) in [
            (
                "https://i.ytimg.com/vi/abc/sddefault.jpg",
                Some("https://i.ytimg.com/vi/abc/hqdefault.jpg"),
            ),
            (
                "https://i.ytimg.com/vi_webp/abc/sddefault.webp?v=1",
                Some("https://i.ytimg.com/vi_webp/abc/hqdefault.webp?v=1"),
            ),
            (
                "https://img.youtube.com/vi/abc/sddefault.jpg",
                Some("https://img.youtube.com/vi/abc/hqdefault.jpg"),
            ),
            // Without bars: kept.
            ("https://i.ytimg.com/vi/abc/maxresdefault.jpg", None),
            ("https://i.ytimg.com/vi/abc/hq720.jpg", None),
            ("https://example.com/vi/abc/sddefault.jpg", None),
        ] {
            assert_eq!(builtin(url).as_deref(), expected, "{url}");
        }
        // A larger box gets more from `sddefault`.
        let large = ImageSize::new(800, 800);
        let url = "https://i.ytimg.com/vi/abc/sddefault.jpg";
        assert_eq!(SizeRules::default().rewrite(url, large), None);
    }

    #[test]
    fn the_rules_of_the_driver_come_first() {
        let plex = "http://192.0.2.5/photo/:/transcode?width=1000&height=1000";
        let to = |url: &'static str| move |_: &Url, _: ImageSize| Url::parse(url).ok();
        let none = |_: &Url, _: ImageSize| -> Option<Url> { None };
        let rules = |driver: Vec<Arc<dyn SizeRule>>, builtin| SizeRules { driver, builtin };

        // `None` leaves it to the next rule.
        let passing = rules(vec![Arc::new(none)], true);
        assert!(passing.rewrite(plex, BOX).is_some());
        // The URL itself: requested as it is.
        let keeping = rules(vec![Arc::new(to(plex)), Arc::new(to("http://x/1"))], true);
        assert_eq!(keeping.rewrite(plex, BOX), None);
        // Another URL.
        let own = rules(vec![Arc::new(to("http://192.0.2.9/small.jpg"))], true);
        assert_eq!(
            own.rewrite(plex, BOX).unwrap().as_str(),
            "http://192.0.2.9/small.jpg"
        );
        // Not a web URL: ignored.
        let ftp = rules(vec![Arc::new(to("ftp://192.0.2.9/a"))], false);
        assert_eq!(ftp.rewrite(plex, BOX), None);
        // The built-in rules off.
        assert_eq!(rules(Vec::new(), false).rewrite(plex, BOX), None);
        // Not a URL.
        assert_eq!(SizeRules::default().rewrite("not a url", BOX), None);
    }
}
