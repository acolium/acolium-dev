//! Shared Data Blocks (ECMA-262 6.2.9): the bytes of a SharedArrayBuffer, which several agents,
//! each with its own runtime and thread, can hold at once.
//!
//! A block keeps its bytes behind a mutex, so every access is sequentially consistent and an
//! Atomics read-modify-write is indivisible. A runtime refers to the blocks its buffers use
//! through `Vm::shared_blocks`, which the collector prunes once no buffer uses an entry.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::heap::Kind;
use crate::value::ObjRef;
use crate::vm::{Exn, Vm, VmResult};

/// A handle on the bytes of a SharedArrayBuffer, which a host passes between runtimes (agents)
/// on any thread.
#[derive(Clone)]
pub struct SharedMemory(pub(crate) Arc<SharedBlock>);

impl SharedMemory {
    /// The current byte length.
    #[must_use]
    pub fn byte_length(&self) -> usize {
        self.0.lock().bytes.len()
    }

    /// Whether `other` is a handle on the same bytes.
    #[must_use]
    pub fn same_memory(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl core::fmt::Debug for SharedMemory {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("SharedMemory")
            .field("byte_length", &self.byte_length())
            .finish()
    }
}

pub(crate) struct SharedBlock {
    state: Mutex<BlockState>,
}

pub(crate) struct BlockState {
    pub(crate) bytes: Vec<u8>,
}

impl SharedBlock {
    /// Locks the block. A thread that panicked while holding the lock leaves the bytes as they
    /// were, which are still valid bytes, so the poison is ignored.
    pub(crate) fn lock(&self) -> MutexGuard<'_, BlockState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Vm {
    /// A new block of `length` zero bytes, entered in this runtime's
    /// table. Returns its index there.
    pub(crate) fn new_shared_block(&mut self, length: usize) -> VmResult<u32> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(length)
            .map_err(|_| Exn::OutOfMemory)?;
        bytes.resize(length, 0);
        let block = Arc::new(SharedBlock {
            state: Mutex::new(BlockState { bytes }),
        });
        self.enter_shared_block(block)
    }

    /// Enters a block in this runtime's table, charging its bytes to this heap while it stays.
    pub(crate) fn enter_shared_block(&mut self, block: Arc<SharedBlock>) -> VmResult<u32> {
        let charge = block.lock().bytes.len();
        self.shared_blocks
            .try_reserve(1)
            .map_err(|_| Exn::OutOfMemory)?;
        self.heap.charge_external(charge)?;
        let index = match self.shared_blocks.iter().position(Option::is_none) {
            Some(index) => {
                self.shared_blocks[index] = Some((block, charge));
                index
            }
            None => {
                self.shared_blocks.push(Some((block, charge)));
                self.shared_blocks.len() - 1
            }
        };
        u32::try_from(index).map_err(|_| Exn::OutOfMemory)
    }

    /// The block under a SharedArrayBuffer, or `None` for any other object.
    pub(crate) fn shared_block(&self, buffer: ObjRef) -> VmResult<Option<&SharedBlock>> {
        let Kind::ArrayBuffer {
            shared: true,
            block,
            ..
        } = self.heap.object(buffer)?.kind
        else {
            return Ok(None);
        };
        let entry = self
            .shared_blocks
            .get(block as usize)
            .and_then(Option::as_ref)
            .ok_or(Exn::Internal("missing shared block"))?;
        Ok(Some(&entry.0))
    }

    /// Grows the block under a growable SharedArrayBuffer to `length` bytes, unless it already
    /// holds more; returns whether it grew or already had that length. The length is read and
    /// changed under the block's lock, as other agents may grow it too.
    pub(crate) fn grow_shared_block(&mut self, buffer: ObjRef, length: usize) -> VmResult<bool> {
        let Kind::ArrayBuffer {
            shared: true,
            block,
            ..
        } = self.heap.object(buffer)?.kind
        else {
            return Err(Exn::Internal("grow of a non-shared buffer"));
        };
        let Some(Some((entry, charge))) = self.shared_blocks.get(block as usize) else {
            return Err(Exn::Internal("missing shared block"));
        };
        let entry = Arc::clone(entry);
        let charge = *charge;
        let mut state = entry.lock();
        let current = state.bytes.len();
        if length < current {
            return Ok(false);
        }
        let added = length.saturating_sub(charge);
        self.heap.charge_external(added)?;
        if state.bytes.try_reserve_exact(length - current).is_err() {
            self.heap.release_external(added);
            return Err(Exn::OutOfMemory);
        }
        state.bytes.resize(length, 0);
        drop(state);
        if let Some(Some((_, charge))) = self.shared_blocks.get_mut(block as usize) {
            *charge += added;
        }
        Ok(true)
    }

    /// Drops the table entries that no SharedArrayBuffer of this heap uses any more, after a
    /// collection.
    pub(crate) fn reclaim_shared_blocks(&mut self) {
        if self.shared_blocks.iter().all(Option::is_none) {
            return;
        }
        let mut live = Vec::new();
        if live.try_reserve_exact(self.shared_blocks.len()).is_err() {
            return;
        }
        live.resize(self.shared_blocks.len(), false);
        for index in self.heap.live_shared_blocks() {
            if let Some(flag) = live.get_mut(index as usize) {
                *flag = true;
            }
        }
        for (entry, live) in self.shared_blocks.iter_mut().zip(live) {
            if !live {
                if let Some((_, charge)) = entry.take() {
                    self.heap.release_external(charge);
                }
            }
        }
    }
}
