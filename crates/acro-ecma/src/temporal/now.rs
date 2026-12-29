//! Temporal.Now: the current time, in UTC or the time zone asked for.

use super::calendar::{self, Calendar};
use super::instant;
use super::plain_date;
use super::plain_date_time;
use super::plain_time;
use super::time_zone::Zone;
use super::zoned_date_time::{self, ZonedDateTime};
use super::{Op, string_value};
use crate::builtins::arg;
use crate::value::Value;
use crate::vm::{Vm, VmResult};

/// SystemTimeZoneIdentifier. The engine does not ask the host for its time zone, and Date uses
/// UTC as well.
fn system_zone() -> Zone {
    Zone::utc()
}

/// SystemUTCEpochNanoseconds, clamped to the valid range.
fn system_nanoseconds() -> i128 {
    let now = std::time::SystemTime::now();
    let nanoseconds = match now.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => after.as_nanos() as i128,
        Err(before) => -(before.duration().as_nanos() as i128),
    };
    nanoseconds.clamp(-instant::LIMIT, instant::LIMIT)
}

/// SystemDateTime's time zone: the system zone for `undefined`, else the zone it names.
fn zone_of(vm: &mut Vm, zone_like: Value) -> VmResult<Zone> {
    if zone_like.is_undefined() {
        Ok(system_zone())
    } else {
        calendar::to_zone(vm, zone_like)
    }
}

/// The current time in the time zone `zone_like` names.
fn system_zoned(vm: &mut Vm, zone_like: Value) -> VmResult<ZonedDateTime> {
    let zone = zone_of(vm, zone_like)?;
    Ok(ZonedDateTime {
        nanoseconds: system_nanoseconds(),
        zone,
        calendar: Calendar::Iso8601,
    })
}

/// Runs the Temporal.Now function `op`.
pub(super) fn dispatch(vm: &mut Vm, op: Op, args: &[Value]) -> VmResult<Value> {
    match op {
        Op::NowInstant => instant::create(vm, system_nanoseconds()),
        Op::NowTimeZoneId => string_value(vm, &system_zone().id()),
        Op::NowZonedDateTimeIso => {
            let zoned = system_zoned(vm, arg(args, 0))?;
            zoned_date_time::create(vm, zoned)
        }
        Op::NowPlainDateTimeIso => {
            let zoned = system_zoned(vm, arg(args, 0))?;
            plain_date_time::create(vm, zoned.wall(), Calendar::Iso8601)
        }
        Op::NowPlainDateIso => {
            let zoned = system_zoned(vm, arg(args, 0))?;
            plain_date::create(vm, zoned.wall().date, Calendar::Iso8601)
        }
        Op::NowPlainTimeIso => {
            let zoned = system_zoned(vm, arg(args, 0))?;
            plain_time::create(vm, zoned.wall().time)
        }
        _ => Err(crate::vm::Exn(&crate::vm::Failure::Internal(
            "not a Temporal.Now function",
        ))),
    }
}
