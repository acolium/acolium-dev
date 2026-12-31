//! Where in the source the instructions of a function come from, for the call lists of errors.
//!
//! The compiler notes a byte offset of the source before the instructions that may fail or call.
//! The finished table holds, for each note, the distance in instructions from the one before, that
//! in lines, and then that in columns, or the column itself on another line. Each is a
//! variable-length number, so that most notes take three bytes.

/// The start of each line of a source but the first.
pub(crate) struct Lines(pub Vec<u32>);

impl Lines {
    /// The lines of `source`, in a buffer that is empty.
    pub(crate) fn new(source: &str, mut starts: Vec<u32>) -> Self {
        starts.extend(source.match_indices('\n').map(|(at, _)| at as u32 + 1));
        Self(starts)
    }

    /// The line and the column in bytes of `offset`, from zero. `near` is a line to try first.
    fn place(&self, offset: u32, near: u32) -> (u32, u32) {
        let start = |line: u32| match line.checked_sub(1) {
            None => Some(0),
            Some(index) => self.0.get(index as usize).copied(),
        };
        let within = |line: u32| {
            start(line).is_some_and(|start| start <= offset)
                && start(line + 1).is_none_or(|next| offset < next)
        };
        let line = if within(near) {
            near
        } else {
            self.0.partition_point(|&start| start <= offset) as u32
        };
        (line, offset - start(line).unwrap_or(0))
    }
}

/// The table of one function.
#[derive(Clone, Debug, Default)]
pub struct Positions(Box<[u8]>);

fn write(bytes: &mut Vec<u8>, mut number: u32) {
    while number >= 0x80 {
        bytes.push(number as u8 | 0x80);
        number >>= 7;
    }
    bytes.push(number as u8);
}

/// A signed number whose sign is the lowest bit, so that small ones are short.
fn write_signed(bytes: &mut Vec<u8>, number: i32) {
    write(bytes, ((number << 1) ^ (number >> 31)) as u32);
}

fn read(bytes: &mut core::slice::Iter<'_, u8>) -> Option<u32> {
    let mut number = 0;
    for shift in (0..32).step_by(7) {
        let byte = *bytes.next()?;
        number |= u32::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(number);
        }
    }
    None
}

fn read_signed(bytes: &mut core::slice::Iter<'_, u8>) -> Option<i32> {
    let number = read(bytes)?;
    Some((number >> 1) as i32 ^ -((number & 1) as i32))
}

impl Positions {
    /// The table of `notes`, each an instruction and an offset, in the order of the instructions.
    /// `buffer` is empty, and is so again.
    pub(crate) fn new(notes: &[(u32, u32)], lines: &Lines, buffer: &mut Vec<u8>) -> Self {
        let (mut pc, mut line, mut column) = (0, 0, 0);
        for &(at, offset) in notes {
            let (new_line, new_column) = lines.place(offset, line);
            if at < pc || (new_line, new_column) == (line, column) {
                continue;
            }
            write(buffer, at - pc);
            write_signed(buffer, new_line.wrapping_sub(line) as i32);
            if new_line == line {
                write_signed(buffer, new_column.wrapping_sub(column) as i32);
            } else {
                write(buffer, new_column);
            }
            (pc, line, column) = (at, new_line, new_column);
        }
        let table = Self(Box::from(buffer.as_slice()));
        buffer.clear();
        table
    }

    /// The bytes that count towards the heap limit.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.0.len()
    }

    /// The line and the column, from one, of the instruction `pc`: those of the last note up to it.
    #[must_use]
    pub fn at(&self, pc: u32) -> (u32, u32) {
        let mut bytes = self.0.iter();
        let (mut at, mut line, mut column) = (0u32, 0u32, 0u32);
        while let Some(distance) = read(&mut bytes) {
            at = at.saturating_add(distance);
            if at > pc {
                break;
            }
            let Some(lines) = read_signed(&mut bytes) else {
                break;
            };
            let new_column = if lines == 0 {
                read_signed(&mut bytes).map(|columns| column.wrapping_add_signed(columns))
            } else {
                line = line.wrapping_add_signed(lines);
                read(&mut bytes)
            };
            column = new_column.unwrap_or(column);
        }
        (line.saturating_add(1), column.saturating_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, Positions};

    #[test]
    fn a_table_gives_the_last_note_up_to_an_instruction() {
        let long = "x".repeat(40_000);
        let source = format!("a\nbcd\n\n{long}\ne");
        let lines = Lines::new(&source, Vec::new());
        let end = source.len() as u32 - 1;
        let notes = [
            (1, 0),
            (2, 3),
            (2, 4),
            (300, 7),
            (301, 39_000),
            (90_000, end),
            (90_001, 2),
        ];
        let mut buffer = Vec::new();
        let table = Positions::new(&notes, &lines, &mut buffer);
        assert!(buffer.is_empty());
        let places =
            [0, 1, 2, 299, 300, 301, 89_999, 90_000, 90_001, u32::MAX].map(|pc| table.at(pc));
        assert_eq!(
            places,
            [
                (1, 1),
                (1, 1),
                (2, 3),
                (2, 3),
                (4, 1),
                (4, 38_994),
                (4, 38_994),
                (5, 1),
                (2, 1),
                (2, 1)
            ]
        );
        assert_eq!(Positions::default().at(7), (1, 1));
    }
}
