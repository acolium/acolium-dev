//! The bytes of large ArrayBuffers. Each has an allocation of its own, so a collection never moves
//! it and an arena never grows by it. Smaller ones are runs in the heap's arena of words.

/// The bytes from which on a buffer gets a block.
pub(crate) const BLOCK_BYTES: u32 = 4096;

/// The words that a write past the ones in use adds at least, if the buffer has them.
const ADDED_WORDS: usize = 512;

struct Block {
    /// The first words of the buffer. Those past them are zero, and their memory is not touched
    /// before something is written there. There is room for all of them.
    words: Vec<u64>,
    /// The words that the buffer has.
    count: usize,
    /// The handle of the record that has the block, or `NO_OWNER`.
    owner: u32,
    /// The first word that something may have written to, so that the ones before it are zero.
    first_written: usize,
}

const NO_OWNER: u32 = u32::MAX;

impl Block {
    /// Has at least `count` words in use, or all.
    fn extend(&mut self, count: usize) {
        if count > self.words.len() {
            self.words.resize(count.min(self.count), 0);
        }
    }
}

#[derive(Default)]
pub(crate) struct Blocks {
    blocks: Vec<Block>,
    /// Blocks without an owner that keep their memory for the next buffers, the latest last.
    spare: Vec<u32>,
    /// Blocks without an owner and memory. Both lists have room for every block.
    free: Vec<u32>,
    bytes: usize,
    spare_bytes: usize,
    /// The bytes that buffers got since the last collection.
    new_bytes: usize,
    credit: usize,
}

impl Blocks {
    /// The bytes of all blocks.
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    /// The bytes of the blocks that no buffer has.
    pub(crate) fn spare_bytes(&self) -> usize {
        self.spare_bytes
    }

    pub(crate) fn new_bytes(&self) -> usize {
        self.new_bytes
    }

    /// Takes the blocks that exist as those from before the last collection. The next one can wait
    /// for `credit` bytes more.
    pub(crate) fn age(&mut self, credit: usize) {
        self.new_bytes = 0;
        self.credit = credit;
    }

    pub(crate) fn credit(&self) -> usize {
        self.credit
    }

    /// The bytes that a block of `count` words adds, of which there are none if one is left over.
    pub(crate) fn cost(&self, count: usize) -> usize {
        self.find_spare(count).map_or(count * 8, |_| 0)
    }

    fn find_spare(&self, count: usize) -> Option<usize> {
        self.spare.iter().rposition(|&index| {
            let capacity = self.blocks[index as usize].words.capacity();
            (count..=count + count / 4).contains(&capacity)
        })
    }

    /// Gives `owner` a block of `count` words, all zero, or nothing without memory for it.
    pub(crate) fn add(&mut self, owner: u32, count: usize) -> Option<u32> {
        if let Some(at) = self.find_spare(count) {
            let index = self.spare.remove(at);
            let block = self.blocks.get_mut(index as usize)?;
            self.spare_bytes -= block.words.capacity() * 8;
            self.new_bytes += block.words.capacity() * 8;
            block.words.truncate(block.first_written.min(count));
            block.first_written = usize::MAX;
            block.count = count;
            block.owner = owner;
            return Some(index);
        }
        let mut words = Vec::new();
        words.try_reserve_exact(count).ok()?;
        let bytes = words.capacity() * 8;
        let block = Block {
            words,
            count,
            owner,
            first_written: usize::MAX,
        };
        let index = match self.free.pop() {
            Some(index) => {
                *self.blocks.get_mut(index as usize)? = block;
                index
            }
            None => {
                self.blocks.try_reserve(1).ok()?;
                let all = self.blocks.len() + 1;
                self.spare.try_reserve(all - self.spare.len()).ok()?;
                self.free.try_reserve(all - self.free.len()).ok()?;
                self.blocks.push(block);
                u32::try_from(self.blocks.len() - 1).ok()?
            }
        };
        self.bytes += bytes;
        self.new_bytes += bytes;
        Some(index)
    }

    /// The bytes that [`Blocks::resize`] adds.
    pub(crate) fn growth(&self, index: u32, count: usize) -> usize {
        let capacity = self
            .blocks
            .get(index as usize)
            .map_or(0, |block| block.words.capacity());
        if count <= capacity {
            0
        } else {
            // What grows once may grow again.
            (count.max(capacity + capacity / 2) - capacity) * 8
        }
    }

    /// Changes the number of words of a block. New ones are zero.
    pub(crate) fn resize(&mut self, index: u32, count: usize) -> Option<()> {
        let growth = self.growth(index, count);
        let block = self.blocks.get_mut(index as usize)?;
        if growth != 0 {
            let before = block.words.capacity();
            let capacity = before + growth / 8;
            block
                .words
                .try_reserve_exact(capacity - block.words.len())
                .ok()?;
            self.bytes += (block.words.capacity() - before) * 8;
        }
        block.words.truncate(count);
        block.count = count;
        Some(())
    }

    /// The words up to the last one that was written to, or a few more.
    #[inline]
    pub(crate) fn words(&self, index: u32) -> &[u64] {
        self.blocks
            .get(index as usize)
            .map_or(&[], |block| &block.words)
    }

    /// All words, for a reader that takes them as a slice.
    pub(crate) fn all_words(&mut self, index: u32) -> &[u64] {
        match self.blocks.get_mut(index as usize) {
            Some(block) => {
                block.extend(block.count);
                &block.words
            }
            None => &[],
        }
    }

    /// Whether a block has `words` words.
    pub(crate) fn has(&self, index: u32, words: usize) -> bool {
        let block = self.blocks.get(index as usize);
        block.is_some_and(|block| words <= block.count)
    }

    /// Writes `value` to the words from `start` to `end`.
    pub(crate) fn fill(&mut self, index: u32, start: usize, end: usize, value: u64) {
        let Some(block) = self.blocks.get_mut(index as usize) else {
            return;
        };
        let end = end.min(block.count);
        if start >= end {
            return;
        }
        block.extend(start);
        block.first_written = block.first_written.min(start);
        if let Some(words) = block.words.get_mut(start..end) {
            words.fill(value);
        } else {
            // This writes the words that were not in use only once.
            block.words.truncate(start);
            block.words.resize(end, value);
        }
    }

    pub(crate) fn words_mut(&mut self, index: u32) -> &mut [u64] {
        match self.blocks.get_mut(index as usize) {
            Some(block) => {
                block.extend(block.count);
                block.first_written = 0;
                &mut block.words
            }
            None => &mut [],
        }
    }

    /// One word to write to.
    #[inline]
    pub(crate) fn word_mut(&mut self, index: u32, at: usize) -> Option<&mut u64> {
        let block = self.blocks.get_mut(index as usize)?;
        if at >= block.words.len() {
            block.extend((at + 1).next_multiple_of(ADDED_WORDS));
        }
        let word = block.words.get_mut(at)?;
        block.first_written = block.first_written.min(at);
        Some(word)
    }

    /// Takes the words of a block out, for a copy between two of them. `put` gives them back.
    pub(crate) fn take(&mut self, index: u32) -> Vec<u64> {
        self.blocks
            .get_mut(index as usize)
            .map_or_else(Vec::new, |block| core::mem::take(&mut block.words))
    }

    pub(crate) fn put(&mut self, index: u32, words: Vec<u64>) {
        if let Some(block) = self.blocks.get_mut(index as usize) {
            block.words = words;
        }
    }

    /// The bytes of the blocks whose owners are not alive.
    pub(crate) fn dead_bytes(&self, alive: impl Fn(u32) -> bool) -> usize {
        let dead = |block: &&Block| block.owner != NO_OWNER && !alive(block.owner);
        let dead = self.blocks.iter().filter(dead);
        dead.map(|block| block.words.capacity() * 8).sum()
    }

    /// Follows the owners to their new handles, `NO_OBJECT` for those that died. At most `keep`
    /// bytes of spare blocks stay. This allocates nothing.
    pub(crate) fn collect(&mut self, new_owner: impl Fn(u32) -> u32, keep: usize) {
        for (index, block) in self.blocks.iter_mut().enumerate() {
            if block.owner == NO_OWNER {
                continue;
            }
            block.owner = new_owner(block.owner);
            if block.owner == NO_OWNER {
                self.spare_bytes += block.words.capacity() * 8;
                self.spare.push(index as u32);
            }
        }
        if self.spare_bytes <= keep {
            return;
        }
        let mut drop_first = 0;
        for &index in &self.spare {
            if self.spare_bytes <= keep {
                break;
            }
            let words = core::mem::take(&mut self.blocks[index as usize].words);
            self.spare_bytes -= words.capacity() * 8;
            self.bytes -= words.capacity() * 8;
            self.free.push(index);
            drop_first += 1;
        }
        self.spare.drain(..drop_first);
    }
}
