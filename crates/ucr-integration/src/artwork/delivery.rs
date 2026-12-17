//! How a Remote gets the artwork a driver reports.
//!
//! An update carries a reference, `uc-artwork:<name>/<size>`. When a message is sent to a
//! Remote, the reference becomes the URL `<base>/artwork/<name>/<size>`, with the base of that
//! Remote's connection.

use std::net::SocketAddr;
use std::sync::Arc;

use serde_json::{Map, Value};
use uc_api::ws::WsMessage;
use url::Url;

use super::image::{ImageSize, PreferredSizes};

/// What starts a reference.
const REFERENCE: &str = "uc-artwork:";
/// The image attributes of a media player, the normal size first.
pub(crate) const PLAYER_IMAGES: [&str; 4] = [
    "media_image_url",
    "media_image_url_small",
    "media_image_url_medium",
    "media_image_url_large",
];
/// The image of a media item.
const THUMBNAIL: &str = "thumbnail";
/// The messages that can carry artwork.
const MESSAGES: [&str; 4] = [
    "entity_change",
    "entity_states",
    "media_browse",
    "media_search",
];

/// Artwork to report for a media player or a media item. Get it from an
/// [`ArtworkStore`](super::ArtworkStore).
///
/// It has no URL to read: each Remote gets the form it can show, such as a URL with the address
/// it is connected to.
#[derive(Clone, PartialEq, Eq)]
pub struct Artwork(pub(crate) Form);

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Form {
    /// In the cache, sent as a URL. `all_sizes`: in all sizes of a media player.
    Reference { name: Arc<str>, all_sizes: bool },
    /// A data URI, or none if the image has no base64 form.
    Embedded(Option<Arc<str>>),
}

impl std::fmt::Debug for Artwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not the data.
        match &self.0 {
            Form::Reference { name, .. } => write!(f, "Artwork({name})"),
            Form::Embedded(Some(uri)) => write!(f, "Artwork(base64, {} characters)", uri.len()),
            Form::Embedded(None) => write!(f, "Artwork(none)"),
        }
    }
}

impl Artwork {
    pub(crate) fn reference(name: impl Into<Arc<str>>, all_sizes: bool) -> Self {
        let name = name.into();
        Self(Form::Reference { name, all_sizes })
    }

    /// The image attributes of a media player. Base64 is sent once, as the normal image: the
    /// other sizes are cleared.
    pub(crate) fn player_attributes(&self) -> Vec<(&'static str, Value)> {
        let [normal, sizes @ ..] = PLAYER_IMAGES;
        match &self.0 {
            Form::Reference { name, all_sizes } => {
                let mut attributes = vec![(normal, reference(name, Size::Normal).into())];
                if *all_sizes {
                    let sized = sizes
                        .into_iter()
                        .zip([Size::Small, Size::Medium, Size::Large]);
                    attributes.extend(
                        sized.map(|(attribute, size)| (attribute, reference(name, size).into())),
                    );
                }
                attributes
            }
            Form::Embedded(uri) => {
                let uri = uri.as_deref().map_or(Value::Null, Value::from);
                let cleared = sizes.into_iter().map(|attribute| (attribute, Value::Null));
                [(normal, uri)].into_iter().chain(cleared).collect()
            }
        }
    }

    /// The thumbnail of a media item, if the artwork has a form for it.
    pub(crate) fn thumbnail(&self) -> Option<String> {
        match &self.0 {
            Form::Reference { name, .. } => Some(reference(name, Size::Normal)),
            Form::Embedded(uri) => uri.as_deref().map(str::to_owned),
        }
    }
}

fn reference(name: &str, size: Size) -> String {
    format!("{REFERENCE}{name}/{}", size.as_str())
}

/// The sizes of artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Normal,
    Small,
    Medium,
    Large,
}

impl Size {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Normal, Self::Small, Self::Medium, Self::Large]
            .into_iter()
            .find(|size| size.as_str() == text)
    }

    pub(crate) fn dimensions(self) -> ImageSize {
        let sizes = PreferredSizes::STANDARD;
        match self {
            Self::Normal => sizes.normal,
            Self::Small => sizes.small,
            Self::Medium => sizes.medium,
            Self::Large => sizes.large,
        }
    }
}

/// The names of the artwork in the image attributes of a media player.
pub(crate) fn names_in(attributes: &Map<String, Value>) -> impl Iterator<Item = &str> {
    PLAYER_IMAGES.into_iter().filter_map(|attribute| {
        let reference = attributes
            .get(attribute)?
            .as_str()?
            .strip_prefix(REFERENCE)?;
        reference.split_once('/').map(|(name, _)| name)
    })
}

/// Replaces the references in a message for a Remote with URLs under `base`. Every other
/// value stays as it is.
pub(crate) fn complete(message: &mut WsMessage, base: &str) {
    if !message
        .msg
        .as_deref()
        .is_some_and(|msg| MESSAGES.contains(&msg))
    {
        return;
    }
    if let Some(data) = &mut message.msg_data {
        replace(data, base);
    }
}

fn replace(value: &mut Value, base: &str) {
    match value {
        Value::Object(map) => {
            for (name, value) in map {
                if !PLAYER_IMAGES.contains(&name.as_str()) && name != THUMBNAIL {
                    replace(value, base);
                } else if let Value::String(text) = value
                    && let Some(path) = text.strip_prefix(REFERENCE)
                {
                    *text = format!("{base}/artwork/{path}");
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(|value| replace(value, base)),
        _ => {}
    }
}

/// The base of the artwork URLs for a connection: the scheme of the listener and the `Host`
/// header of its request, or the local address of the connection if the header is missing or
/// not a host with an optional port.
pub(crate) fn connection_base(secure: bool, host: Option<&str>, local: SocketAddr) -> String {
    let scheme = if secure { "https" } else { "http" };
    let host = host.filter(|host| {
        let plain = !host.contains(['/', '\\', '@', '?', '#']) && !host.is_empty();
        let url = Url::parse(&format!("{scheme}://{host}"));
        plain && url.is_ok_and(|url| url.host_str().is_some() && url.path() == "/")
    });
    match host {
        Some(host) => format!("{scheme}://{host}"),
        None => format!("{scheme}://{local}"),
    }
}

/// A base set by the driver or the environment, without a slash at the end: an http or https
/// URL with a host, and optionally a port and a path. `None` for anything else, such as a URL
/// with user information, a query or a fragment.
pub(crate) fn check_base(base: &str) -> Option<String> {
    let url = Url::parse(base).ok()?;
    let usable = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    usable.then(|| url.as_str().trim_end_matches('/').to_owned())
}

/// The name and size of the path of an artwork URL, which ends with
/// `/artwork/<name>/<size>`. Names have only letters, digits and `-`.
pub(crate) fn parse_path(path: &str) -> Option<(&str, Size)> {
    let (rest, size) = path.rsplit_once('/')?;
    let (rest, name) = rest.rsplit_once('/')?;
    let valid = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (rest.ends_with("/artwork") || rest == "artwork")
        .then_some(())
        .filter(|()| valid)
        .and_then(|()| Some((name, Size::parse(size)?)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::media::MediaAnswer;
    use crate::protocol::entity::EntityState;
    use crate::protocol::outgoing;

    fn state(attributes: &Map<String, Value>) -> EntityState<'_> {
        EntityState {
            entity_type: "media_player",
            entity_id: "player",
            attributes,
        }
    }

    fn attributes(artwork: &Artwork) -> Map<String, Value> {
        let attributes = artwork.player_attributes().into_iter();
        attributes
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    }

    #[test]
    fn references_become_urls_of_the_connection() {
        let artwork = Artwork::reference("abc", true);
        let attributes = attributes(&artwork);
        let mut change = outgoing::entity_change(&state(&attributes));
        complete(&mut change, "http://127.0.0.1:9090");
        let data = change.msg_data.unwrap();
        assert_eq!(
            data["attributes"],
            json!({
                "media_image_url": "http://127.0.0.1:9090/artwork/abc/normal",
                "media_image_url_small": "http://127.0.0.1:9090/artwork/abc/small",
                "media_image_url_medium": "http://127.0.0.1:9090/artwork/abc/medium",
                "media_image_url_large": "http://127.0.0.1:9090/artwork/abc/large",
            })
        );

        let mut states = outgoing::entity_states(4, &[state(&attributes)]);
        complete(&mut states, "https://nas.example:9999");
        assert_eq!(
            states.msg_data.unwrap()[0]["attributes"]["media_image_url"],
            "https://nas.example:9999/artwork/abc/normal"
        );
    }

    #[test]
    fn thumbnails_of_browse_and_search_answers() {
        let thumbnail = Artwork::reference("abc", false).thumbnail().unwrap();
        let item = json!({ "media_id": "1", "title": "A", "thumbnail": thumbnail });
        let browse = json!({ "media": { "media_id": "root", "title": "R", "items": [item] } });
        let mut answer = outgoing::media(1, MediaAnswer::Browse(browse));
        complete(&mut answer, "http://host:1");
        let data = answer.msg_data.unwrap();
        assert_eq!(
            data["media"]["items"][0]["thumbnail"],
            "http://host:1/artwork/abc/normal"
        );

        let search = json!({ "media": [item] });
        let mut answer = outgoing::media(1, MediaAnswer::Search(search));
        complete(&mut answer, "http://host:1");
        assert_eq!(
            answer.msg_data.unwrap()["media"][0]["thumbnail"],
            "http://host:1/artwork/abc/normal"
        );
    }

    #[test]
    fn values_of_the_driver_stay_as_they_are() {
        let attributes = json!({
            "media_image_url": "http://192.0.2.5/cover.jpg?t=1",
            "media_image_url_small": "data:image/png;base64,AA==",
            "media_title": "uc-artwork:abc/normal",
        });
        let attributes = attributes.as_object().unwrap().clone();
        let mut change = outgoing::entity_change(&state(&attributes));
        let before = change.msg_data.clone();
        complete(&mut change, "http://127.0.0.1:9090");
        assert_eq!(change.msg_data, before);

        // Other messages are not looked at.
        let mut other = WsMessage {
            msg: Some("driver_metadata".into()),
            msg_data: Some(json!({ "media_image_url": "uc-artwork:abc/normal" })),
            ..WsMessage::default()
        };
        let before = other.msg_data.clone();
        complete(&mut other, "http://127.0.0.1:9090");
        assert_eq!(other.msg_data, before);
    }

    #[test]
    fn base64_is_sent_once() {
        let embedded = Artwork(Form::Embedded(Some("data:image/jpeg;base64,AA==".into())));
        assert_eq!(
            Value::Object(attributes(&embedded)),
            json!({
                "media_image_url": "data:image/jpeg;base64,AA==",
                "media_image_url_small": null,
                "media_image_url_medium": null,
                "media_image_url_large": null,
            })
        );
        let none = Artwork(Form::Embedded(None));
        assert!(attributes(&none).values().all(Value::is_null));
        assert_eq!(none.thumbnail(), None);
        assert_eq!(attributes(&Artwork::reference("abc", false)).len(), 1);
    }

    #[test]
    fn names_in_use() {
        let attributes = json!({
            "media_image_url": "uc-artwork:abc/normal",
            "media_image_url_small": "uc-artwork:abc/small",
            "media_image_url_large": "http://host/x.jpg",
            "thumbnail": "uc-artwork:other/normal",
        });
        let names: Vec<&str> = names_in(attributes.as_object().unwrap()).collect();
        assert_eq!(names, ["abc", "abc"]);
    }

    #[test]
    fn the_base_of_a_connection() {
        let local: SocketAddr = "192.0.2.1:9090".parse().unwrap();
        let base = |secure, host| connection_base(secure, host, local);
        assert_eq!(base(false, Some("nas.example")), "http://nas.example");
        assert_eq!(
            base(false, Some("127.0.0.1:19090")),
            "http://127.0.0.1:19090"
        );
        assert_eq!(base(true, Some("[::1]:9443")), "https://[::1]:9443");
        for invalid in [
            "",
            "a b",
            "user@host",
            "host/path",
            "host:port",
            "[::1",
            "h?x",
        ] {
            assert_eq!(
                base(false, Some(invalid)),
                "http://192.0.2.1:9090",
                "{invalid}"
            );
        }
        assert_eq!(base(true, None), "https://192.0.2.1:9090");
        let local6: SocketAddr = "[::1]:9090".parse().unwrap();
        assert_eq!(connection_base(false, None, local6), "http://[::1]:9090");
    }

    #[test]
    fn a_base_that_is_set() {
        assert_eq!(
            check_base("https://nas.example:8443/driver/").as_deref(),
            Some("https://nas.example:8443/driver")
        );
        assert_eq!(
            check_base("http://192.0.2.10:8080").as_deref(),
            Some("http://192.0.2.10:8080")
        );
        for invalid in [
            "nas.example",
            "ftp://192.0.2.10",
            "http://user:pw@host",
            "http://host/?q=1",
            "http://host/#x",
            "",
        ] {
            assert_eq!(check_base(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn paths_of_artwork() {
        assert_eq!(
            parse_path("/artwork/ab-12/normal"),
            Some(("ab-12", Size::Normal))
        );
        assert_eq!(
            parse_path("/driver/artwork/ab/small"),
            Some(("ab", Size::Small))
        );
        for invalid in [
            "/artwork/../config.json",
            "/artwork/ab/huge",
            "/artwork//normal",
            "/artwork/a.b/normal",
            "/other/ab/normal",
            "/artwork/ab",
            "/",
        ] {
            assert_eq!(parse_path(invalid), None, "{invalid}");
        }
    }

    mod properties {
        use proptest::prelude::*;

        use super::*;

        fn size() -> impl Strategy<Value = Size> {
            prop_oneof![
                Just(Size::Normal),
                Just(Size::Small),
                Just(Size::Medium),
                Just(Size::Large),
            ]
        }

        proptest! {
            /// A Host header of a request cannot add a path, user information, a query or a
            /// fragment to the URLs of the artwork.
            #[test]
            fn a_connection_base_is_only_a_scheme_and_a_host(
                secure in any::<bool>(),
                host in proptest::option::of(".{0,40}"),
            ) {
                let local = SocketAddr::from(([192, 168, 1, 20], 9090));
                let base = connection_base(secure, host.as_deref(), local);
                let url = Url::parse(&base).unwrap();
                prop_assert_eq!(url.scheme(), if secure { "https" } else { "http" });
                prop_assert!(url.host_str().is_some());
                prop_assert_eq!(url.path(), "/");
                prop_assert!(url.username().is_empty() && url.password().is_none());
                prop_assert!(url.query().is_none() && url.fragment().is_none());
                prop_assert!(!base.ends_with('/'));
            }

            #[test]
            fn any_path_is_read_without_panic(path in ".{0,60}") {
                if let Some((name, _)) = parse_path(&path) {
                    prop_assert!(!name.is_empty());
                    prop_assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
                }
            }

            #[test]
            fn the_path_of_an_artwork_url_is_read_back(
                prefix in "(/[a-z0-9._-]{1,8}){0,3}",
                name in "[A-Za-z0-9-]{1,40}",
                size in size(),
            ) {
                let path = format!("{prefix}/artwork/{name}/{}", size.as_str());
                prop_assert_eq!(parse_path(&path), Some((name.as_str(), size)));
            }
        }
    }
}
