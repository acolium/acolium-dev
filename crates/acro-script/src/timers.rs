use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::engine::{self, Coerced, Ctx, Function, Persistent, Result};

pub(crate) const MAX_ACTIVE_TIMERS: usize = 64;
pub(crate) const MAX_TIMEOUT_DELAY_MILLIS: f64 = 2_147_483_647.0;

static NEXT_REGISTRY_ID: AtomicU64 = AtomicU64::new(1);

const TIMER_CALLBACK_APPLY: &str =
    "((apply) => (callback, receiver) => apply(callback, receiver, []))(Reflect.apply)";

/// Identifies one active timeout, including its incarnation when an ID is reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptTimer {
    registry_id: u64,
    id: u32,
    token: u64,
}

impl ScriptTimer {
    /// Returns the positive JavaScript-visible timeout identifier.
    #[must_use]
    pub const fn id(self) -> u32 {
        self.id
    }
}

pub(crate) struct DueTimer {
    pub(crate) callback: Persistent<Function<'static>>,
}

struct TimerEntry {
    key: ScriptTimer,
    deadline: Duration,
    nesting_level: u8,
    callback: Persistent<Function<'static>>,
}

pub(crate) struct TimerRegistry {
    origin: Instant,
    registry_id: Option<u64>,
    entries: [Option<TimerEntry>; MAX_ACTIVE_TIMERS],
    next_token: Option<u64>,
    running_nesting_level: Option<u8>,
    active: bool,
}

impl TimerRegistry {
    pub(crate) fn new() -> Self {
        Self {
            origin: Instant::now(),
            registry_id: NEXT_REGISTRY_ID
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .ok(),
            entries: std::array::from_fn(|_| None),
            next_token: Some(1),
            running_nesting_level: None,
            active: false,
        }
    }

    pub(crate) fn activate(&mut self) {
        self.active = true;
    }

    pub(crate) fn clear_all(&mut self) {
        for entry in &mut self.entries {
            *entry = None;
        }
        self.running_nesting_level = None;
        self.active = false;
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.origin.elapsed()
    }

    pub(crate) fn schedule<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        callback: Function<'js>,
        requested_delay_ms: f64,
        now: Duration,
    ) -> u32 {
        if !self.active {
            return 0;
        }
        let Some(registry_id) = self.registry_id else {
            return 0;
        };

        let Some(slot) = self.entries.iter().position(Option::is_none) else {
            return 0;
        };
        let Some(token) = self.next_token else {
            return 0;
        };
        self.next_token = token.checked_add(1);

        let id = self
            .entries
            .iter()
            .enumerate()
            .find_map(|(index, entry)| entry.is_none().then_some(index as u32 + 1))
            .expect("a free timer slot has an unused positive ID");
        let nesting_level = self.running_nesting_level.unwrap_or(0);
        let delay = timeout_delay(requested_delay_ms, nesting_level);
        self.entries[slot] = Some(TimerEntry {
            key: ScriptTimer {
                registry_id,
                id,
                token,
            },
            deadline: now.saturating_add(delay),
            nesting_level: nesting_level.saturating_add(1),
            callback: Persistent::save(ctx, callback),
        });
        id
    }

    pub(crate) fn cancel(&mut self, id: u32) -> bool {
        let Some(slot) = self
            .entries
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|entry| entry.key.id == id))
        else {
            return false;
        };
        self.entries[slot] = None;
        true
    }

    pub(crate) fn next_delay(&self, now: Duration) -> Option<Duration> {
        self.earliest()
            .map(|entry| entry.deadline.saturating_sub(now))
    }

    pub(crate) fn due_key(&self, now: Duration) -> Option<ScriptTimer> {
        self.earliest()
            .filter(|entry| entry.deadline <= now)
            .map(|entry| entry.key)
    }

    pub(crate) fn take_due(&mut self, key: ScriptTimer, now: Duration) -> Option<DueTimer> {
        let slot = self.entries.iter().position(|entry| {
            entry
                .as_ref()
                .is_some_and(|entry| entry.key == key && entry.deadline <= now)
        })?;
        let entry = self.entries[slot]
            .take()
            .expect("the matching due timer occupies its selected slot");
        self.running_nesting_level = Some(entry.nesting_level);
        Some(DueTimer {
            callback: entry.callback,
        })
    }

    pub(crate) fn finish_callback(&mut self) {
        self.running_nesting_level = None;
    }

    fn earliest(&self) -> Option<&TimerEntry> {
        self.entries
            .iter()
            .filter_map(Option::as_ref)
            .min_by_key(|entry| (entry.deadline, entry.key.token))
    }
}

fn timeout_delay(requested_delay_ms: f64, nesting_level: u8) -> Duration {
    let mut delay_ms = if requested_delay_ms.is_finite() && requested_delay_ms > 0.0 {
        requested_delay_ms.trunc().min(MAX_TIMEOUT_DELAY_MILLIS)
    } else {
        0.0
    };
    if nesting_level > 5 && delay_ms < 4.0 {
        delay_ms = 4.0;
    }
    Duration::from_secs_f64(delay_ms / 1_000.0)
}

pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    timers: Rc<RefCell<TimerRegistry>>,
) -> Result<Persistent<Function<'static>>> {
    let apply_callback: Function = ctx.eval(TIMER_CALLBACK_APPLY)?;

    let set_timers = Rc::clone(&timers);
    ctx.globals().set(
        "setTimeout",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, callback: Function<'js>, delay: Option<Coerced<f64>>| {
                let delay = delay.map_or(0.0, |value| *value);
                let mut timers = set_timers.borrow_mut();
                let now = timers.elapsed();
                Ok::<u32, engine::Error>(timers.schedule(&ctx, callback, delay, now))
            },
        )?,
    )?;

    ctx.globals().set(
        "clearTimeout",
        Function::new(
            ctx.clone(),
            move |_ctx: Ctx<'js>, id: Option<Coerced<f64>>| {
                if let Some(id) = id.and_then(|value| timer_id(*value)) {
                    timers.borrow_mut().cancel(id);
                }
            },
        )?,
    )?;

    Ok(Persistent::save(ctx, apply_callback))
}

fn timer_id(value: f64) -> Option<u32> {
    if !value.is_finite() {
        return None;
    }
    let id = value.trunc();
    (id >= 1.0 && id <= MAX_ACTIVE_TIMERS as f64).then_some(id as u32)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::engine::{Context, Function, Runtime};

    use super::{MAX_ACTIVE_TIMERS, TimerRegistry, timeout_delay};

    #[test]
    fn truncates_delays_and_clamps_deep_zero_delay_nesting() {
        assert_eq!(timeout_delay(-1.0, 0), Duration::ZERO);
        assert_eq!(timeout_delay(-0.5, 0), Duration::ZERO);
        assert_eq!(timeout_delay(f64::NAN, 0), Duration::ZERO);
        assert_eq!(timeout_delay(f64::INFINITY, 0), Duration::ZERO);
        assert_eq!(timeout_delay(f64::NEG_INFINITY, 0), Duration::ZERO);
        assert_eq!(timeout_delay(0.5, 0), Duration::ZERO);
        assert_eq!(timeout_delay(1.9, 0), Duration::from_millis(1));
        assert_eq!(
            timeout_delay(2_147_483_648.0, 0),
            Duration::from_millis(2_147_483_647)
        );
        assert_eq!(timeout_delay(0.0, 5), Duration::ZERO);
        assert_eq!(timeout_delay(0.0, 6), Duration::from_millis(4));
    }

    #[test]
    fn orders_equal_deadlines_and_reuses_cancelled_ids_without_reusing_tokens() {
        let runtime = Runtime::new().expect("runtime starts");
        let context = Context::full(&runtime).expect("context starts");
        context.with(|ctx| {
            let mut timers = TimerRegistry::new();
            timers.activate();
            let now = Duration::from_secs(3);
            let first: Function = ctx.eval("() => 1").expect("callback compiles");
            let second: Function = ctx.eval("() => 2").expect("callback compiles");
            let first_id = timers.schedule(&ctx, first, 10.0, now);
            let second_id = timers.schedule(&ctx, second, 10.0, now);
            assert_eq!(first_id, 1);
            assert_eq!(second_id, 2);
            assert_eq!(timers.due_key(now + Duration::from_millis(9)), None);
            let first_key = timers.due_key(now + Duration::from_millis(10)).unwrap();
            assert_eq!(first_key.id, first_id);
            assert!(timers.cancel(first_id));

            let replacement: Function = ctx.eval("() => 3").expect("callback compiles");
            let replacement_id = timers.schedule(&ctx, replacement, 10.0, now);
            assert_eq!(replacement_id, first_id);
            let replacement_key = timers.due_key(now + Duration::from_millis(10)).unwrap();
            assert_eq!(replacement_key.id, second_id);
            let second_timer = timers
                .take_due(replacement_key, now + Duration::from_millis(10))
                .expect("older equal-deadline timer is first");
            drop(second_timer);
            timers.finish_callback();
            let replacement_key = timers.due_key(now + Duration::from_millis(10)).unwrap();
            assert_ne!(replacement_key.token, first_key.token);
            assert_eq!(replacement_key.id, replacement_id);
        });
    }

    #[test]
    fn enforces_the_fixed_active_timer_capacity() {
        let runtime = Runtime::new().expect("runtime starts");
        let context = Context::full(&runtime).expect("context starts");
        context.with(|ctx| {
            let mut timers = TimerRegistry::new();
            timers.activate();
            for expected_id in 1..=MAX_ACTIVE_TIMERS as u32 {
                let callback: Function = ctx.eval("() => {}").expect("callback compiles");
                assert_eq!(
                    timers.schedule(&ctx, callback, 100.0, Duration::ZERO),
                    expected_id
                );
            }
            let callback: Function = ctx.eval("() => {}").expect("callback compiles");
            assert_eq!(timers.schedule(&ctx, callback, 100.0, Duration::ZERO), 0);
            assert!(timers.cancel(1));
            let callback: Function = ctx.eval("() => {}").expect("callback compiles");
            assert_eq!(timers.schedule(&ctx, callback, 100.0, Duration::ZERO), 1);
        });
    }

    #[test]
    fn nested_zero_delay_timers_eventually_receive_the_minimum_delay() {
        let runtime = Runtime::new().expect("runtime starts");
        let context = Context::full(&runtime).expect("context starts");
        context.with(|ctx| {
            let mut timers = TimerRegistry::new();
            timers.activate();
            let now = Duration::ZERO;
            let callback: Function = ctx.eval("() => {}").expect("callback compiles");
            let id = timers.schedule(&ctx, callback, 0.0, now);
            assert_eq!(id, 1);

            for nesting_level in 1..=6 {
                let timer = timers.due_key(now).expect("nested zero-delay timer is due");
                let callback = timers
                    .take_due(timer, now)
                    .expect("timer callback is available");
                drop(callback);
                let callback: Function = ctx.eval("() => {}").expect("callback compiles");
                assert_eq!(timers.schedule(&ctx, callback, 0.0, now), id);
                timers.finish_callback();
                let expected_delay = if nesting_level == 6 {
                    Duration::from_millis(4)
                } else {
                    Duration::ZERO
                };
                assert_eq!(timers.next_delay(now), Some(expected_delay));
            }
        });
    }

    #[test]
    fn timer_handles_cannot_dispatch_on_another_registry() {
        let runtime = Runtime::new().expect("runtime starts");
        let context = Context::full(&runtime).expect("context starts");
        context.with(|ctx| {
            let now = Duration::ZERO;
            let mut first = TimerRegistry::new();
            let mut second = TimerRegistry::new();
            first.activate();
            second.activate();
            let first_callback: Function = ctx.eval("() => 1").expect("callback compiles");
            let second_callback: Function = ctx.eval("() => 2").expect("callback compiles");
            assert_eq!(first.schedule(&ctx, first_callback, 1.0, now), 1);
            assert_eq!(second.schedule(&ctx, second_callback, 1.0, now), 1);
            let first_key = first
                .due_key(now + Duration::from_millis(1))
                .expect("first registry timer is due");

            assert!(
                second
                    .take_due(first_key, now + Duration::from_millis(1))
                    .is_none()
            );
            assert!(second.due_key(now + Duration::from_millis(1)).is_some());
        });
    }

    #[test]
    fn clears_pending_callback_roots_on_generation_retirement() {
        let runtime = Runtime::new().expect("runtime starts");
        let context = Context::full(&runtime).expect("context starts");
        let mut timers = TimerRegistry::new();
        context.with(|ctx| {
            timers.activate();
            let callback: Function = ctx
                .eval("globalThis.timerCallback = () => {}; globalThis.timerWeak = new WeakRef(timerCallback); timerCallback")
                .expect("callback compiles");
            assert_eq!(timers.schedule(&ctx, callback, 100.0, Duration::ZERO), 1);
            ctx.eval::<(), _>("globalThis.timerCallback = null")
                .expect("external reference releases");
            assert!(timers.next_delay(Duration::ZERO).is_some());
        });
        runtime.run_gc();
        context.with(|ctx| {
            assert!(
                ctx.eval::<bool, _>("timerWeak.deref() !== undefined")
                    .expect("weak reference evaluates")
            );
        });
        timers.clear_all();
        runtime.run_gc();
        context.with(|ctx| {
            assert!(
                ctx.eval::<bool, _>("timerWeak.deref() === undefined")
                    .expect("weak reference evaluates")
            );
        });
    }
}
