//! Tables of text without pointers. A pointer in a static table is written when the program is
//! loaded, so a table of `&str` is memory of every process, whether anything reads it or not. Here
//! the compiler joins the strings of a generated table into one text, and keeps where each ends.
//! Nothing of such a table is in memory before the first lookup, and the system can drop it again.

use core::cmp::Ordering;

/// The strings of a table with `COLUMNS` strings in each row. [`texts`] makes one.
pub(crate) struct Texts<const COLUMNS: usize> {
    text: &'static str,
    /// The end of each string in the text; it starts where the one before it ends.
    ends: &'static [[u16; COLUMNS]],
}

impl<const COLUMNS: usize> Texts<COLUMNS> {
    /// `ends` must be ascending and lie on the bounds of characters of `text`.
    pub(crate) const fn new(text: &'static [u8], ends: &'static [[u16; COLUMNS]]) -> Self {
        match core::str::from_utf8(text) {
            Ok(text) => Texts { text, ends },
            Err(_) => panic!("the strings of a table are not text"),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.ends.len()
    }

    /// The string in a row and column.
    pub(crate) fn text(&self, row: usize, column: usize) -> Option<&'static str> {
        let end = *self.ends.get(row)?.get(column)?;
        let start = match (row.checked_sub(1), column.checked_sub(1)) {
            (_, Some(before)) => self.ends[row][before],
            (Some(above), None) => *self.ends[above].last()?,
            (None, None) => 0,
        };
        self.text.get(usize::from(start)..usize::from(end))
    }

    /// The strings in the first column.
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.column(0)
    }

    pub(crate) fn column(&self, column: usize) -> impl Iterator<Item = &'static str> + '_ {
        (0..self.len()).filter_map(move |row| self.text(row, column))
    }

    /// The row whose first string compares as equal, in a table sorted by it.
    pub(crate) fn find_by(&self, compare: impl Fn(&str) -> Ordering) -> Option<usize> {
        let (mut low, mut high) = (0, self.len());
        while low < high {
            let middle = low + (high - low) / 2;
            match compare(self.text(middle, 0)?) {
                Ordering::Less => low = middle + 1,
                Ordering::Greater => high = middle,
                Ordering::Equal => return Some(middle),
            }
        }
        None
    }

    /// The row that starts with `name`, in a table sorted by the first column.
    pub(crate) fn find(&self, name: &str) -> Option<usize> {
        self.find_by(|known| known.cmp(name))
    }

    /// The second string of the row that starts with `name`.
    pub(crate) fn value(&self, name: &str) -> Option<&'static str> {
        self.text(self.find(name)?, 1)
    }
}

/// `texts!(static NAME = TABLE, 0, 1)` packs the fields 0 and 1, which are strings, of the rows of
/// `TABLE`. The table should be a `const`, so that it is not itself in the program.
macro_rules! texts {
    ($vis:vis static $name:ident = $table:expr, $($column:tt),+) => {
        $vis static $name: $crate::packed::Texts<{ [$($column),+].len() }> = {
            const COLUMNS: usize = [$($column),+].len();
            const ROWS: usize = $table.len();
            const BYTES: usize = {
                let table = &$table;
                let (mut bytes, mut row) = (0, 0);
                while row < ROWS {
                    $(bytes += table[row].$column.len();)+
                    row += 1;
                }
                assert!(bytes <= u16::MAX as usize);
                bytes
            };
            const PACKED: ([u8; BYTES], [[u16; COLUMNS]; ROWS]) = {
                let table = &$table;
                let mut text = [0; BYTES];
                let mut ends = [[0; COLUMNS]; ROWS];
                let (mut at, mut row) = (0, 0);
                while row < ROWS {
                    let mut column = 0;
                    $(
                        let bytes = table[row].$column.as_bytes();
                        let mut index = 0;
                        while index < bytes.len() {
                            text[at] = bytes[index];
                            at += 1;
                            index += 1;
                        }
                        ends[row][column] = at as u16;
                        column += 1;
                    )+
                    assert!(column == COLUMNS);
                    row += 1;
                }
                (text, ends)
            };
            static TEXT: [u8; BYTES] = PACKED.0;
            static ENDS: [[u16; COLUMNS]; ROWS] = PACKED.1;
            $crate::packed::Texts::new(&TEXT, &ENDS)
        };
    };
}

/// `values!(static NAME: T = TABLE, 1)` is the field 1, without pointers, of the rows of `TABLE`.
macro_rules! values {
    ($vis:vis static $name:ident: $type:ty = $table:expr, $column:tt) => {
        $vis static $name: [$type; $table.len()] = {
            let table = &$table;
            let mut values = [table[0].$column; $table.len()];
            let mut row = 0;
            while row < values.len() {
                values[row] = table[row].$column;
                row += 1;
            }
            values
        };
    };
}

pub(crate) use {texts, values};

#[cfg(test)]
mod tests {
    const TABLE: [(&str, u8, &str); 4] =
        [("", 3, ""), ("a", 1, "é"), ("bc", 4, ""), ("d", 1, "ef")];
    texts!(static TEXTS = TABLE, 0, 2);
    values!(static VALUES: u8 = TABLE, 1);

    #[test]
    fn a_packed_table_has_the_strings_of_its_source() {
        assert_eq!(TEXTS.len(), TABLE.len());
        for (row, (name, value, other)) in TABLE.into_iter().enumerate() {
            assert_eq!(TEXTS.text(row, 0), Some(name));
            assert_eq!(TEXTS.text(row, 1), Some(other));
            assert_eq!(TEXTS.find(name), Some(row));
            assert_eq!(TEXTS.value(name), Some(other));
            assert_eq!(VALUES[row], value);
        }
        assert_eq!(TEXTS.text(4, 0), None);
        assert_eq!(TEXTS.text(0, 2), None);
        assert_eq!(TEXTS.find("b"), None);
        assert_eq!(TEXTS.find("e"), None);
        assert!(TEXTS.names().eq(["", "a", "bc", "d"]));
    }
}
