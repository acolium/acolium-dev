//! Shared Data Blocks (ECMA-262 6.2.9): the bytes of a SharedArrayBuffer, which several agents,
//! each with its own runtime and thread, can hold at once.
//!
//! A block keeps its bytes behind a mutex, so every access is sequentially consistent and an
//! Atomics read-modify-write is indivisible. A runtime refers to the blocks its buffers use
//! through `Vm::shared_blocks`, which the collector prunes once no buffer uses an entry.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

use crate::heap::Kind;
use crate::value::{ObjRef, Value};
use crate::vm::{Exn, Failure, Vm, VmResult};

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
    /// The maximum byte length of a growable buffer.
    max: Option<usize>,
}

pub(crate) struct BlockState {
    pub(crate) bytes: Vec<u8>,
    /// The WaiterList of every byte index, in the order the waiters began waiting.
    waiters: VecDeque<WaiterRecord>,
}

/// A waiter of `Atomics.wait` or `Atomics.waitAsync` on a byte index of a block.
struct WaiterRecord {
    byte_index: usize,
    agent: Arc<AgentSignal>,
    token: u64,
}

/// How other agents wake an agent: `Atomics.notify` puts the token of each waiter it removes
/// in its agent's list and signals the condition variable.
#[derive(Default)]
pub(crate) struct AgentSignal {
    notified: Mutex<Vec<u64>>,
    wake: Condvar,
}

impl AgentSignal {
    fn notified(&self) -> MutexGuard<'_, Vec<u64>> {
        self.notified
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Removes `token` from the notified list; whether it was there.
    pub(crate) fn take(&self, token: u64) -> bool {
        let mut notified = self.notified();
        match notified.iter().position(|&entry| entry == token) {
            Some(position) => {
                notified.swap_remove(position);
                true
            }
            None => false,
        }
    }

    /// Every notified token, in no particular order.
    pub(crate) fn take_all(&self) -> Vec<u64> {
        core::mem::take(&mut *self.notified())
    }

    /// Whether another agent has notified a waiter of this agent.
    pub(crate) fn any_notified(&self) -> bool {
        !self.notified().is_empty()
    }

    /// Sleeps until `token` is notified (returning true) or `until` passes (false).
    pub(crate) fn sleep_for(&self, token: u64, until: Instant) -> bool {
        let mut notified = self.notified();
        loop {
            if let Some(position) = notified.iter().position(|&entry| entry == token) {
                notified.swap_remove(position);
                return true;
            }
            let now = Instant::now();
            if now >= until {
                return false;
            }
            notified = self
                .wake
                .wait_timeout(notified, until - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// Sleeps until any waiter of this agent is notified or `until` passes.
    pub(crate) fn sleep_until_notified(&self, until: Instant) {
        let mut notified = self.notified();
        while notified.is_empty() {
            let now = Instant::now();
            if now >= until {
                return;
            }
            notified = self
                .wake
                .wait_timeout(notified, until - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}

impl SharedBlock {
    /// Compares the `size` bytes at `byte_index` with `expected`, and when they are equal and
    /// `enlist` is set, adds a waiter there, all in one critical section; whether they were
    /// equal.
    pub(crate) fn compare_and_enlist(
        &self,
        byte_index: usize,
        size: usize,
        expected: &[u8],
        enlist: Option<(&Arc<AgentSignal>, u64)>,
    ) -> bool {
        let mut state = self.lock();
        let equal = state
            .bytes
            .get(byte_index..byte_index + size)
            .is_some_and(|bytes| bytes == &expected[..size]);
        if equal {
            if let Some((agent, token)) = enlist {
                state.waiters.push_back(WaiterRecord {
                    byte_index,
                    agent: Arc::clone(agent),
                    token,
                });
            }
        }
        equal
    }

    /// Removes up to `count` waiters on `byte_index`, first come first served. The tokens of
    /// waiters of other agents go to their agents, which are woken; those of `own` are
    /// returned, in order, as the second list. Returns how many were removed.
    pub(crate) fn notify(
        &self,
        byte_index: usize,
        count: f64,
        own: &Arc<AgentSignal>,
    ) -> (usize, Vec<u64>) {
        let mut state = self.lock();
        let mut removed = 0usize;
        let mut mine = Vec::new();
        let mut position = 0;
        while position < state.waiters.len() && (removed as f64) < count {
            if state.waiters[position].byte_index != byte_index {
                position += 1;
                continue;
            }
            let Some(waiter) = state.waiters.remove(position) else {
                break;
            };
            removed += 1;
            if Arc::ptr_eq(&waiter.agent, own) {
                mine.push(waiter.token);
            } else {
                waiter.agent.notified().push(waiter.token);
                waiter.agent.wake.notify_all();
            }
        }
        (removed, mine)
    }

    /// Removes the waiter `token` of `agent`; false when `notify` already removed it. Every
    /// agent numbers its waiters from zero, so the token alone does not identify a waiter.
    pub(crate) fn remove_waiter(&self, agent: &Arc<AgentSignal>, token: u64) -> bool {
        let mut state = self.lock();
        match state
            .waiters
            .iter()
            .position(|waiter| waiter.token == token && Arc::ptr_eq(&waiter.agent, agent))
        {
            Some(position) => {
                state.waiters.remove(position);
                true
            }
            None => false,
        }
    }

    /// Replaces the `size` bytes at `start` with what `update` makes of them, unless it gives
    /// `None`, in one critical section; returns the bytes as they were.
    pub(crate) fn update(
        &self,
        start: usize,
        size: usize,
        update: impl FnOnce([u8; 8]) -> Option<[u8; 8]>,
    ) -> [u8; 8] {
        let mut state = self.lock();
        let mut old = [0u8; 8];
        let end = (start + size).min(state.bytes.len());
        if start >= end {
            return old;
        }
        old[..end - start].copy_from_slice(&state.bytes[start..end]);
        if let Some(new) = update(old) {
            state.bytes[start..end].copy_from_slice(&new[..end - start]);
        }
        old
    }

    /// Locks the block. A thread that panicked while holding the lock leaves the bytes as they
    /// were, which are still valid bytes, so the poison is ignored.
    pub(crate) fn lock(&self) -> MutexGuard<'_, BlockState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Vm {
    /// A new block of `length` zero bytes, which may grow to `max`, entered in this runtime's
    /// table. Returns its index there.
    pub(crate) fn new_shared_block(&mut self, length: usize, max: Option<usize>) -> VmResult<u32> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(length)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        bytes.resize(length, 0);
        let block = Arc::new(SharedBlock {
            state: Mutex::new(BlockState {
                bytes,
                waiters: VecDeque::new(),
            }),
            max,
        });
        self.enter_shared_block(block)
    }

    /// Enters a block in this runtime's table, charging its bytes to this heap while it stays.
    pub(crate) fn enter_shared_block(&mut self, block: Arc<SharedBlock>) -> VmResult<u32> {
        let charge = block.lock().bytes.len();
        self.shared_blocks
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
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
        u32::try_from(index).map_err(|_| Exn::OUT_OF_MEMORY)
    }

    /// A new SharedArrayBuffer of this realm over the bytes of `memory`.
    pub(crate) fn shared_array_buffer(&mut self, memory: &SharedMemory) -> VmResult<Value> {
        let block = self.enter_shared_block(Arc::clone(&memory.0))?;
        let proto = Value::object(self.realm.shared_array_buffer_proto);
        let max = memory.0.max;
        let buffer = self.heap.alloc_object(
            proto,
            Kind::ArrayBuffer {
                resizable: max.is_some(),
                detached: false,
                shared: true,
                immutable: false,
                block,
            },
        )?;
        if let Some(max) = max {
            self.heap.add_property_with(
                buffer,
                crate::heap::names::BUFFER_MAX,
                Value::number(max as f64),
                0,
            )?;
        }
        Ok(Value::object(buffer))
    }

    /// The handle on the bytes of `value` when it is a SharedArrayBuffer.
    pub(crate) fn shared_memory_of(&self, value: Value) -> VmResult<Option<SharedMemory>> {
        let Some(buffer) = value.as_object() else {
            return Ok(None);
        };
        Ok(self.shared_block_arc(buffer)?.map(SharedMemory))
    }

    /// The block under a SharedArrayBuffer, shared, or `None` for any other object.
    pub(crate) fn shared_block_arc(&self, buffer: ObjRef) -> VmResult<Option<Arc<SharedBlock>>> {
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
            .ok_or(Exn(&Failure::Internal("missing shared block")))?;
        Ok(Some(Arc::clone(&entry.0)))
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
            .ok_or(Exn(&Failure::Internal("missing shared block")))?;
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
            return Err(Exn(&Failure::Internal("grow of a non-shared buffer")));
        };
        let Some(Some((entry, charge))) = self.shared_blocks.get(block as usize) else {
            return Err(Exn(&Failure::Internal("missing shared block")));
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
            return Err(Exn::OUT_OF_MEMORY);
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
