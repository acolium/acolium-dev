use std::borrow::Cow;
use std::fmt;

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;
use percent_encoding::percent_decode_str;
use url::Url;

pub const MAX_NAVIGATION_URL_BYTES: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationUrlError {
    TooLong,
    InvalidUrl,
    UnsupportedScheme,
    Credentials,
    ControlCharacter,
}

impl fmt::Display for NavigationUrlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::TooLong => "URL exceeds the supported byte limit",
            Self::InvalidUrl => "URL is invalid",
            Self::UnsupportedScheme => "only HTTPS URLs are supported",
            Self::Credentials => "URLs with embedded credentials are unsupported",
            Self::ControlCharacter => "URL contains a control character",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for NavigationUrlError {}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NavigationUrl(Url);

impl NavigationUrl {
    pub fn parse(input: &str) -> Result<Self, NavigationUrlError> {
        validate_input(input)?;
        let url = Url::parse(input).map_err(|_| NavigationUrlError::InvalidUrl)?;
        Self::from_url(url, has_raw_userinfo(input))
    }

    pub fn resolve(&self, reference: &str) -> Result<Self, NavigationUrlError> {
        validate_input(reference)?;
        let url = self
            .0
            .join(reference)
            .map_err(|_| NavigationUrlError::InvalidUrl)?;
        Self::from_url(url, has_raw_userinfo(reference))
    }

    /// Resolves a direct HTML `<head>` child `<base href>` against this page URL.
    #[must_use]
    pub fn document_base_url(&self, document: &Document) -> Self {
        let Some(head) = html_head(document) else {
            return self.clone();
        };
        for node_id in document.children(head) {
            let Some(node) = document.node(node_id) else {
                continue;
            };
            if let NodeKind::Element(element) = node.kind() {
                if element.tag_name.eq_ignore_ascii_case("base") {
                    if let Some(href) = element
                        .attributes
                        .iter()
                        .find(|attribute| attribute.name.eq_ignore_ascii_case("href"))
                    {
                        return self.resolve(&href.value).unwrap_or_else(|_| self.clone());
                    }
                }
            }
        }

        self.clone()
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    #[must_use]
    pub fn as_url(&self) -> &Url {
        &self.0
    }

    /// Decodes the URL fragment for lookup against DOM identifiers.
    #[must_use]
    pub fn decoded_fragment(&self) -> Option<Cow<'_, str>> {
        self.0.fragment().map(
            |fragment| match percent_decode_str(fragment).decode_utf8_lossy() {
                Cow::Borrowed(fragment) => {
                    Cow::Borrowed(fragment.strip_prefix('\u{feff}').unwrap_or(fragment))
                }
                Cow::Owned(mut fragment) => {
                    if fragment.starts_with('\u{feff}') {
                        fragment.drain(..'\u{feff}'.len_utf8());
                    }
                    Cow::Owned(fragment)
                }
            },
        )
    }

    fn from_url(url: Url, has_raw_userinfo: bool) -> Result<Self, NavigationUrlError> {
        if url.scheme() != "https" {
            return Err(NavigationUrlError::UnsupportedScheme);
        }
        if url.host_str().is_none() {
            return Err(NavigationUrlError::InvalidUrl);
        }
        if has_raw_userinfo
            || !url.username().is_empty()
            || url.password().is_some()
            || url.authority().contains('@')
        {
            return Err(NavigationUrlError::Credentials);
        }
        if url.as_str().len() > MAX_NAVIGATION_URL_BYTES {
            return Err(NavigationUrlError::TooLong);
        }
        Ok(Self(url))
    }
}

fn html_head(document: &Document) -> Option<NodeId> {
    let html = document.children(document.root()).find(|node_id| {
        matches!(document.node(*node_id).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
    })?;
    document.children(html).find(|node_id| {
        matches!(document.node(*node_id).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("head"))
    })
}

fn validate_input(input: &str) -> Result<(), NavigationUrlError> {
    if input.len() > MAX_NAVIGATION_URL_BYTES {
        return Err(NavigationUrlError::TooLong);
    }
    if input.bytes().any(|byte| byte <= 0x1f || byte == 0x7f) {
        return Err(NavigationUrlError::ControlCharacter);
    }
    Ok(())
}

fn has_raw_userinfo(input: &str) -> bool {
    let authority = if let Some(after_scheme) = input
        .split_once(':')
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("https"))
        .map(|(_, rest)| rest)
    {
        after_scheme.trim_start_matches('/')
    } else if let Some(after_slashes) = input.strip_prefix("//") {
        after_slashes
    } else {
        return false;
    };
    authority
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|authority| authority.contains('@'))
}
