use std::fmt;

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;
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

    /// Resolves the first document `<base href>` in tree order against this page URL.
    #[must_use]
    pub fn document_base_url(&self, document: &Document) -> Self {
        let mut next = document
            .node(document.root())
            .and_then(|node| node.first_child());

        while let Some(node_id) = next {
            let Some(node) = document.node(node_id) else {
                break;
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
            next = node
                .first_child()
                .or_else(|| next_after_subtree(document, node_id));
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

fn next_after_subtree(document: &Document, node_id: NodeId) -> Option<NodeId> {
    let mut current = node_id;
    loop {
        let node = document.node(current)?;
        if let Some(next_sibling) = node.next_sibling() {
            return Some(next_sibling);
        }
        let parent = node.parent()?;
        if parent == document.root() {
            return None;
        }
        current = parent;
    }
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
