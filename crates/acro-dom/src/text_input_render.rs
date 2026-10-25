use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;

use super::{DEFAULT_MAX_DOCUMENT_STRING_BYTES, Document, NodeId, NodeKind, is_text_input};

impl Document {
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
        let maximum_bytes = maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES);
        if maximum_bytes == 0 {
            return Some(Cow::Borrowed(""));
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
                    return Some(Cow::Borrowed(value));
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
            return Some(Cow::Borrowed(value));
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
        Some(Cow::Owned(rendered))
    }
}
