use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;

use super::{
    DEFAULT_MAX_DOCUMENT_STRING_BYTES, Document, NodeId, NodeKind, is_button_input, is_reset_input,
    is_text_input,
};

impl Document {
    /// Returns a button-like input's bounded label for layout rendering.
    ///
    /// The `value` attribute supplies the label when present. Reset inputs default to `Reset`;
    /// button inputs default to an empty label.
    #[must_use]
    pub fn button_input_render_value_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<Cow<'_, str>> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !is_button_input(element) {
            return None;
        }
        let default_value = if is_reset_input(element) { "Reset" } else { "" };
        let value = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("value"))
            .map_or(default_value, |attribute| attribute.value.as_ref());
        Some(cap_rendered_text_cow(
            render_text_input_source_cow(value, maximum_bytes),
            maximum_bytes,
        ))
    }

    /// Returns a reset input's bounded button label for layout rendering.
    #[must_use]
    pub fn reset_input_render_value_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<Cow<'_, str>> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !is_reset_input(element) {
            return None;
        }
        self.button_input_render_value_cow(id, maximum_bytes)
    }

    /// Returns a text input value suitable for bounded layout rendering.
    ///
    /// Dirty values and clean defaults without CR/LF in the requested prefix are borrowed. When
    /// removing CR/LF is necessary, only the requested prefix is materialized and it ends at a
    /// grapheme boundary. Callers must still apply their own prefix limit to borrowed values.
    #[must_use]
    pub fn text_input_render_value_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<Cow<'_, str>> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !is_text_input(element) {
            return None;
        }
        if let Some(value) = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref)
        {
            return Some(Cow::Borrowed(value));
        }

        let value = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("value"))
            .map_or("", |attribute| attribute.value.as_ref());
        Some(render_text_input_source_cow(value, maximum_bytes))
    }

    /// Returns a supported text input's live value or placeholder for rendering.
    ///
    /// The second tuple item is true when the text is a placeholder. Placeholder text is not
    /// exposed as the input's value. Clean defaults containing only CR/LF are treated as empty
    /// after value sanitization.
    #[must_use]
    pub fn text_input_render_value_or_placeholder_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<(Cow<'_, str>, bool)> {
        let value = self.text_input_render_value_cow(id, maximum_bytes)?;
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        let sanitized_value_is_empty = if maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES) == 0
        {
            let dirty_value = self
                .text_input_values
                .get(id.index())
                .and_then(Option::as_deref);
            dirty_value.map_or_else(
                || {
                    element
                        .attributes
                        .iter()
                        .find(|attribute| attribute.name.eq_ignore_ascii_case("value"))
                        .is_none_or(|attribute| {
                            attribute
                                .value
                                .bytes()
                                .all(|byte| matches!(byte, b'\r' | b'\n'))
                        })
                },
                str::is_empty,
            )
        } else {
            value.is_empty()
        };
        if !sanitized_value_is_empty {
            return Some((value, false));
        }

        let Some(placeholder) = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("placeholder"))
        else {
            return Some((value, false));
        };
        Some((
            render_text_input_source_cow(placeholder.value.as_ref(), maximum_bytes),
            true,
        ))
    }

    /// Returns a supported textarea's live value or placeholder for rendering.
    ///
    /// The second tuple item is true when the text is a placeholder. Placeholder text is not
    /// exposed as the textarea's value. A zero-byte request checks the live value without building
    /// a normalized copy of the textarea's default text.
    #[must_use]
    pub fn textarea_render_value_or_placeholder_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<(Cow<'_, str>, bool)> {
        let maximum_bytes = maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES);
        let (value, live_value_is_empty) = if maximum_bytes == 0 {
            (Cow::Borrowed(""), self.textarea_live_value_is_empty(id)?)
        } else {
            let value = self.textarea_render_value_cow(id, maximum_bytes)?;
            let live_value_is_empty = value.is_empty();
            (value, live_value_is_empty)
        };
        if !live_value_is_empty {
            return Some((value, false));
        }

        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        let Some(placeholder) = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("placeholder"))
        else {
            return Some((value, false));
        };
        Some((
            render_text_input_source_cow(placeholder.value.as_ref(), maximum_bytes),
            true,
        ))
    }

    /// Returns a supported text control's live value or placeholder for rendering.
    #[must_use]
    pub fn text_control_render_value_or_placeholder_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<(Cow<'_, str>, bool)> {
        self.text_input_render_value_or_placeholder_cow(id, maximum_bytes)
            .or_else(|| self.textarea_render_value_or_placeholder_cow(id, maximum_bytes))
    }

    fn textarea_live_value_is_empty(&self, id: NodeId) -> Option<bool> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !element.tag_name.eq_ignore_ascii_case("textarea") {
            return None;
        }
        if let Some(value) = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref)
        {
            return Some(value.is_empty());
        }

        let mut current = node.first_child;
        while let Some(node_id) = current {
            if matches!(
                self.nodes.get(node_id.index()).map(|node| &node.kind),
                Some(NodeKind::Text(text)) if !text.is_empty()
            ) {
                return Some(false);
            }
            current = self.next_node_within_subtree(node_id, id);
        }
        Some(true)
    }
}

fn render_text_input_source_cow(value: &str, maximum_bytes: usize) -> Cow<'_, str> {
    let maximum_bytes = maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES);
    if maximum_bytes == 0 {
        return Cow::Borrowed("");
    }

    let capacity_limit = maximum_bytes.saturating_add(4);
    let mut rendered = None;
    let mut rendered_bytes = 0_usize;
    let mut overflow_character = None;
    for (source_index, character) in value.char_indices() {
        if matches!(character, '\r' | '\n') {
            if rendered.is_none() {
                let mut prefix = String::new();
                prefix.reserve_exact(source_index);
                prefix.push_str(&value[..source_index]);
                rendered = Some(prefix);
            }
            continue;
        }

        let next_bytes = rendered_bytes.saturating_add(character.len_utf8());
        if next_bytes > maximum_bytes {
            if rendered.is_none() {
                return Cow::Borrowed(value);
            }
            overflow_character = Some(character);
            break;
        }
        if let Some(prefix) = rendered.as_mut() {
            if next_bytes > prefix.capacity() {
                let next_capacity = prefix
                    .capacity()
                    .saturating_mul(2)
                    .max(next_bytes)
                    .min(capacity_limit);
                prefix.reserve_exact(next_capacity.saturating_sub(prefix.len()));
            }
            prefix.push(character);
        }
        rendered_bytes = next_bytes;
    }

    let Some(mut rendered) = rendered else {
        return Cow::Borrowed(value);
    };
    if let Some(character) = overflow_character {
        let prefix_end = rendered.len();
        let probe_bytes = prefix_end.saturating_add(character.len_utf8());
        if probe_bytes > rendered.capacity() {
            rendered.reserve_exact(probe_bytes.saturating_sub(prefix_end));
        }
        rendered.push(character);
        let complete_grapheme_end = rendered
            .grapheme_indices(true)
            .take_while(|(start, grapheme)| start + grapheme.len() <= prefix_end)
            .map(|(start, grapheme)| start + grapheme.len())
            .last()
            .unwrap_or(0);
        rendered.truncate(complete_grapheme_end);
    }
    Cow::Owned(rendered)
}

fn cap_rendered_text_cow(rendered: Cow<'_, str>, maximum_bytes: usize) -> Cow<'_, str> {
    let maximum_bytes = maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES);
    if rendered.len() <= maximum_bytes {
        return rendered;
    }
    let prefix_end = rendered
        .grapheme_indices(true)
        .take_while(|(start, grapheme)| start.saturating_add(grapheme.len()) <= maximum_bytes)
        .map(|(start, grapheme)| start + grapheme.len())
        .last()
        .unwrap_or(0);
    match rendered {
        Cow::Borrowed(value) => Cow::Borrowed(&value[..prefix_end]),
        Cow::Owned(mut value) => {
            value.truncate(prefix_end);
            Cow::Owned(value)
        }
    }
}
