//! Temporal (TC39 proposal): the shared machinery of the Temporal built-ins. Temporal functions
//! are natives with ids from [`BASE`] up, dispatched by [`dispatch`], so the main `Native`
//! table stays the ECMA-262 built-ins. Temporal objects are `Kind::Temporal` objects whose
//! `data` array holds their internal slots as Numbers.
//!
//! Time arithmetic is exact: time durations are `i128` nanoseconds, well inside its range for
//! every valid duration (|seconds| < 2^53), and a quotient becomes a Number through
//! [`rational_to_f64`], which rounds to nearest once.
//!
//! The `Temporal` global is not defined by default: a host opts in with
//! `Runtime::define_temporal` while the proposal is incompletely implemented. Implemented so
//! far: Duration, Instant, ZonedDateTime and the Plain classes (Date, Time, DateTime, YearMonth, MonthDay),
//! with the iso8601 calendar only.

pub(crate) mod calendar;
pub(crate) mod calendar_math;
pub(crate) mod duration;
pub(crate) mod instant;
pub(crate) mod iso;
mod lunar_calendar_data;
mod now;
mod parse;
mod plain_date;
mod plain_date_time;
mod plain_month_day;
mod plain_time;
mod plain_year_month;
mod relative;
pub(crate) mod time_zone;
mod time_zone_data;
pub(crate) mod zoned_date_time;

use crate::builtins::array_of_values;
use crate::heap::{ATTR_DEFAULT, Kind};
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// The native id of the first Temporal function.
pub(crate) const BASE: u16 = 0x4000;

macro_rules! ops {
    ($($name:ident),* $(,)?) => {
        /// A Temporal built-in function, numbered from [`BASE`] in declaration order, which
        /// groups the functions of each class.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub(crate) enum Op {
            $($name),*
        }

        const OPS: &[Op] = &[$(Op::$name),*];
    };
}

ops! {
    DurationCtor,
    DurationFrom,
    DurationCompare,
    DurationYears,
    DurationMonths,
    DurationWeeks,
    DurationDays,
    DurationHours,
    DurationMinutes,
    DurationSeconds,
    DurationMilliseconds,
    DurationMicroseconds,
    DurationNanoseconds,
    DurationSign,
    DurationBlank,
    DurationWith,
    DurationNegated,
    DurationAbs,
    DurationAdd,
    DurationSubtract,
    DurationRound,
    DurationTotal,
    DurationToString,
    DurationToJson,
    DurationToLocaleString,
    DurationValueOf,
    PlainDateCtor,
    PlainDateFrom,
    PlainDateCompare,
    PlainDateCalendarId,
    PlainDateEra,
    PlainDateEraYear,
    PlainDateYear,
    PlainDateMonth,
    PlainDateMonthCode,
    PlainDateDay,
    PlainDateDayOfWeek,
    PlainDateDayOfYear,
    PlainDateWeekOfYear,
    PlainDateYearOfWeek,
    PlainDateDaysInWeek,
    PlainDateDaysInMonth,
    PlainDateDaysInYear,
    PlainDateMonthsInYear,
    PlainDateInLeapYear,
    PlainDateWith,
    PlainDateWithCalendar,
    PlainDateAdd,
    PlainDateSubtract,
    PlainDateUntil,
    PlainDateSince,
    PlainDateEquals,
    PlainDateToString,
    PlainDateToJson,
    PlainDateToLocaleString,
    PlainDateValueOf,
    PlainDateToPlainDateTime,
    PlainDateToPlainYearMonth,
    PlainDateToPlainMonthDay,
    PlainTimeCtor,
    PlainTimeFrom,
    PlainTimeCompare,
    PlainTimeHour,
    PlainTimeMinute,
    PlainTimeSecond,
    PlainTimeMillisecond,
    PlainTimeMicrosecond,
    PlainTimeNanosecond,
    PlainTimeWith,
    PlainTimeAdd,
    PlainTimeSubtract,
    PlainTimeUntil,
    PlainTimeSince,
    PlainTimeRound,
    PlainTimeEquals,
    PlainTimeToString,
    PlainTimeToJson,
    PlainTimeToLocaleString,
    PlainTimeValueOf,
    PlainDateTimeCtor,
    PlainDateTimeFrom,
    PlainDateTimeCompare,
    PlainDateTimeCalendarId,
    PlainDateTimeEra,
    PlainDateTimeEraYear,
    PlainDateTimeYear,
    PlainDateTimeMonth,
    PlainDateTimeMonthCode,
    PlainDateTimeDay,
    PlainDateTimeHour,
    PlainDateTimeMinute,
    PlainDateTimeSecond,
    PlainDateTimeMillisecond,
    PlainDateTimeMicrosecond,
    PlainDateTimeNanosecond,
    PlainDateTimeDayOfWeek,
    PlainDateTimeDayOfYear,
    PlainDateTimeWeekOfYear,
    PlainDateTimeYearOfWeek,
    PlainDateTimeDaysInWeek,
    PlainDateTimeDaysInMonth,
    PlainDateTimeDaysInYear,
    PlainDateTimeMonthsInYear,
    PlainDateTimeInLeapYear,
    PlainDateTimeWith,
    PlainDateTimeWithPlainTime,
    PlainDateTimeWithCalendar,
    PlainDateTimeAdd,
    PlainDateTimeSubtract,
    PlainDateTimeUntil,
    PlainDateTimeSince,
    PlainDateTimeRound,
    PlainDateTimeEquals,
    PlainDateTimeToString,
    PlainDateTimeToJson,
    PlainDateTimeToLocaleString,
    PlainDateTimeValueOf,
    PlainDateTimeToPlainDate,
    PlainDateTimeToPlainTime,
    PlainYearMonthCtor,
    PlainYearMonthFrom,
    PlainYearMonthCompare,
    PlainYearMonthCalendarId,
    PlainYearMonthEra,
    PlainYearMonthEraYear,
    PlainYearMonthYear,
    PlainYearMonthMonth,
    PlainYearMonthMonthCode,
    PlainYearMonthDaysInYear,
    PlainYearMonthDaysInMonth,
    PlainYearMonthMonthsInYear,
    PlainYearMonthInLeapYear,
    PlainYearMonthWith,
    PlainYearMonthAdd,
    PlainYearMonthSubtract,
    PlainYearMonthUntil,
    PlainYearMonthSince,
    PlainYearMonthEquals,
    PlainYearMonthToString,
    PlainYearMonthToJson,
    PlainYearMonthToLocaleString,
    PlainYearMonthValueOf,
    PlainYearMonthToPlainDate,
    PlainMonthDayCtor,
    PlainMonthDayFrom,
    PlainMonthDayCalendarId,
    PlainMonthDayMonthCode,
    PlainMonthDayDay,
    PlainMonthDayWith,
    PlainMonthDayEquals,
    PlainMonthDayToString,
    PlainMonthDayToJson,
    PlainMonthDayToLocaleString,
    PlainMonthDayValueOf,
    PlainMonthDayToPlainDate,
    InstantCtor,
    InstantFrom,
    InstantFromEpochMilliseconds,
    InstantFromEpochNanoseconds,
    InstantCompare,
    InstantEpochMilliseconds,
    InstantEpochNanoseconds,
    InstantAdd,
    InstantSubtract,
    InstantUntil,
    InstantSince,
    InstantRound,
    InstantEquals,
    InstantToString,
    InstantToJson,
    InstantToLocaleString,
    InstantValueOf,
    DateToTemporalInstant,
    ZonedDateTimeCtor,
    ZonedDateTimeFrom,
    ZonedDateTimeCompare,
    ZonedDateTimeCalendarId,
    ZonedDateTimeTimeZoneId,
    ZonedDateTimeEra,
    ZonedDateTimeEraYear,
    ZonedDateTimeYear,
    ZonedDateTimeMonth,
    ZonedDateTimeMonthCode,
    ZonedDateTimeDay,
    ZonedDateTimeHour,
    ZonedDateTimeMinute,
    ZonedDateTimeSecond,
    ZonedDateTimeMillisecond,
    ZonedDateTimeMicrosecond,
    ZonedDateTimeNanosecond,
    ZonedDateTimeEpochMilliseconds,
    ZonedDateTimeEpochNanoseconds,
    ZonedDateTimeDayOfWeek,
    ZonedDateTimeDayOfYear,
    ZonedDateTimeWeekOfYear,
    ZonedDateTimeYearOfWeek,
    ZonedDateTimeHoursInDay,
    ZonedDateTimeDaysInWeek,
    ZonedDateTimeDaysInMonth,
    ZonedDateTimeDaysInYear,
    ZonedDateTimeMonthsInYear,
    ZonedDateTimeInLeapYear,
    ZonedDateTimeOffsetNanoseconds,
    ZonedDateTimeOffset,
    ZonedDateTimeWith,
    ZonedDateTimeWithPlainTime,
    ZonedDateTimeWithTimeZone,
    ZonedDateTimeWithCalendar,
    ZonedDateTimeAdd,
    ZonedDateTimeSubtract,
    ZonedDateTimeUntil,
    ZonedDateTimeSince,
    ZonedDateTimeRound,
    ZonedDateTimeEquals,
    ZonedDateTimeToString,
    ZonedDateTimeToLocaleString,
    ZonedDateTimeToJson,
    ZonedDateTimeValueOf,
    ZonedDateTimeStartOfDay,
    ZonedDateTimeGetTimeZoneTransition,
    ZonedDateTimeToInstant,
    ZonedDateTimeToPlainDate,
    ZonedDateTimeToPlainTime,
    ZonedDateTimeToPlainDateTime,
    InstantToZonedDateTimeIso,
    PlainDateToZonedDateTime,
    PlainDateTimeToZonedDateTime,
    NowInstant,
    NowTimeZoneId,
    NowZonedDateTimeIso,
    NowPlainDateTimeIso,
    NowPlainDateIso,
    NowPlainTimeIso,
}

const _: () = assert!(OPS.len() < 0x1000);

/// The native id of `op`.
pub(crate) const fn id(op: Op) -> u16 {
    BASE + op as u16
}

/// The `length` of `op`.
pub(crate) fn length(op: Op) -> u8 {
    match op {
        Op::PlainDateCtor | Op::PlainDateTimeCtor => 3,
        Op::PlainYearMonthCtor | Op::PlainMonthDayCtor | Op::ZonedDateTimeCtor => 2,
        Op::PlainYearMonthCompare => 2,
        Op::DurationCompare
        | Op::PlainDateCompare
        | Op::PlainTimeCompare
        | Op::PlainDateTimeCompare
        | Op::InstantCompare
        | Op::ZonedDateTimeCompare => 2,
        Op::DurationFrom
        | Op::DurationWith
        | Op::DurationAdd
        | Op::DurationSubtract
        | Op::DurationRound
        | Op::DurationTotal
        | Op::PlainDateFrom
        | Op::PlainDateWith
        | Op::PlainDateWithCalendar
        | Op::PlainDateAdd
        | Op::PlainDateSubtract
        | Op::PlainDateUntil
        | Op::PlainDateSince
        | Op::PlainDateEquals
        | Op::PlainTimeFrom
        | Op::PlainTimeWith
        | Op::PlainTimeAdd
        | Op::PlainTimeSubtract
        | Op::PlainTimeUntil
        | Op::PlainTimeSince
        | Op::PlainTimeRound
        | Op::PlainTimeEquals
        | Op::PlainDateTimeFrom
        | Op::PlainDateTimeWith
        | Op::PlainDateTimeWithCalendar
        | Op::PlainDateTimeAdd
        | Op::PlainDateTimeSubtract
        | Op::PlainDateTimeUntil
        | Op::PlainDateTimeSince
        | Op::PlainDateTimeRound
        | Op::PlainDateTimeEquals
        | Op::PlainYearMonthFrom
        | Op::PlainYearMonthWith
        | Op::PlainYearMonthAdd
        | Op::PlainYearMonthSubtract
        | Op::PlainYearMonthUntil
        | Op::PlainYearMonthSince
        | Op::PlainYearMonthEquals
        | Op::PlainYearMonthToPlainDate
        | Op::PlainMonthDayFrom
        | Op::PlainMonthDayWith
        | Op::PlainMonthDayEquals
        | Op::PlainMonthDayToPlainDate
        | Op::InstantCtor
        | Op::InstantFrom
        | Op::InstantFromEpochMilliseconds
        | Op::InstantFromEpochNanoseconds
        | Op::InstantAdd
        | Op::InstantSubtract
        | Op::InstantUntil
        | Op::InstantSince
        | Op::InstantRound
        | Op::InstantEquals
        | Op::ZonedDateTimeFrom
        | Op::ZonedDateTimeWith
        | Op::ZonedDateTimeWithTimeZone
        | Op::ZonedDateTimeWithCalendar
        | Op::ZonedDateTimeAdd
        | Op::ZonedDateTimeSubtract
        | Op::ZonedDateTimeUntil
        | Op::ZonedDateTimeSince
        | Op::ZonedDateTimeRound
        | Op::ZonedDateTimeEquals
        | Op::ZonedDateTimeGetTimeZoneTransition
        | Op::InstantToZonedDateTimeIso
        | Op::PlainDateToZonedDateTime
        | Op::PlainDateTimeToZonedDateTime => 1,
        _ => 0,
    }
}

/// A Temporal class: its constructor, static functions, prototype getters and methods.
pub(crate) struct ClassSpec {
    pub(crate) name: &'static str,
    pub(crate) constructor: Op,
    pub(crate) statics: &'static [(&'static str, Op)],
    pub(crate) getters: &'static [(&'static str, Op)],
    pub(crate) methods: &'static [(&'static str, Op)],
}

/// The `class` of each Temporal class in `Kind::Temporal`, which indexes [`CLASSES`] and
/// `Realm::temporal_protos`.
pub(crate) const DURATION: u8 = 0;
pub(crate) const PLAIN_DATE: u8 = 1;
pub(crate) const PLAIN_TIME: u8 = 2;
pub(crate) const PLAIN_DATE_TIME: u8 = 3;
pub(crate) const PLAIN_YEAR_MONTH: u8 = 4;
pub(crate) const PLAIN_MONTH_DAY: u8 = 5;
pub(crate) const INSTANT: u8 = 6;
pub(crate) const ZONED_DATE_TIME: u8 = 7;

pub(crate) const CLASS_COUNT: usize = 8;

pub(crate) const CLASSES: [ClassSpec; CLASS_COUNT] = [
    ClassSpec {
        name: "Duration",
        constructor: Op::DurationCtor,
        statics: &[("from", Op::DurationFrom), ("compare", Op::DurationCompare)],
        getters: &[
            ("years", Op::DurationYears),
            ("months", Op::DurationMonths),
            ("weeks", Op::DurationWeeks),
            ("days", Op::DurationDays),
            ("hours", Op::DurationHours),
            ("minutes", Op::DurationMinutes),
            ("seconds", Op::DurationSeconds),
            ("milliseconds", Op::DurationMilliseconds),
            ("microseconds", Op::DurationMicroseconds),
            ("nanoseconds", Op::DurationNanoseconds),
            ("sign", Op::DurationSign),
            ("blank", Op::DurationBlank),
        ],
        methods: &[
            ("with", Op::DurationWith),
            ("negated", Op::DurationNegated),
            ("abs", Op::DurationAbs),
            ("add", Op::DurationAdd),
            ("subtract", Op::DurationSubtract),
            ("round", Op::DurationRound),
            ("total", Op::DurationTotal),
            ("toString", Op::DurationToString),
            ("toJSON", Op::DurationToJson),
            ("toLocaleString", Op::DurationToLocaleString),
            ("valueOf", Op::DurationValueOf),
        ],
    },
    ClassSpec {
        name: "PlainDate",
        constructor: Op::PlainDateCtor,
        statics: &[
            ("from", Op::PlainDateFrom),
            ("compare", Op::PlainDateCompare),
        ],
        getters: &[
            ("calendarId", Op::PlainDateCalendarId),
            ("era", Op::PlainDateEra),
            ("eraYear", Op::PlainDateEraYear),
            ("year", Op::PlainDateYear),
            ("month", Op::PlainDateMonth),
            ("monthCode", Op::PlainDateMonthCode),
            ("day", Op::PlainDateDay),
            ("dayOfWeek", Op::PlainDateDayOfWeek),
            ("dayOfYear", Op::PlainDateDayOfYear),
            ("weekOfYear", Op::PlainDateWeekOfYear),
            ("yearOfWeek", Op::PlainDateYearOfWeek),
            ("daysInWeek", Op::PlainDateDaysInWeek),
            ("daysInMonth", Op::PlainDateDaysInMonth),
            ("daysInYear", Op::PlainDateDaysInYear),
            ("monthsInYear", Op::PlainDateMonthsInYear),
            ("inLeapYear", Op::PlainDateInLeapYear),
        ],
        methods: &[
            ("with", Op::PlainDateWith),
            ("withCalendar", Op::PlainDateWithCalendar),
            ("add", Op::PlainDateAdd),
            ("subtract", Op::PlainDateSubtract),
            ("until", Op::PlainDateUntil),
            ("since", Op::PlainDateSince),
            ("equals", Op::PlainDateEquals),
            ("toPlainDateTime", Op::PlainDateToPlainDateTime),
            ("toZonedDateTime", Op::PlainDateToZonedDateTime),
            ("toPlainYearMonth", Op::PlainDateToPlainYearMonth),
            ("toPlainMonthDay", Op::PlainDateToPlainMonthDay),
            ("toString", Op::PlainDateToString),
            ("toJSON", Op::PlainDateToJson),
            ("toLocaleString", Op::PlainDateToLocaleString),
            ("valueOf", Op::PlainDateValueOf),
        ],
    },
    ClassSpec {
        name: "PlainTime",
        constructor: Op::PlainTimeCtor,
        statics: &[
            ("from", Op::PlainTimeFrom),
            ("compare", Op::PlainTimeCompare),
        ],
        getters: &[
            ("hour", Op::PlainTimeHour),
            ("minute", Op::PlainTimeMinute),
            ("second", Op::PlainTimeSecond),
            ("millisecond", Op::PlainTimeMillisecond),
            ("microsecond", Op::PlainTimeMicrosecond),
            ("nanosecond", Op::PlainTimeNanosecond),
        ],
        methods: &[
            ("with", Op::PlainTimeWith),
            ("add", Op::PlainTimeAdd),
            ("subtract", Op::PlainTimeSubtract),
            ("until", Op::PlainTimeUntil),
            ("since", Op::PlainTimeSince),
            ("round", Op::PlainTimeRound),
            ("equals", Op::PlainTimeEquals),
            ("toString", Op::PlainTimeToString),
            ("toJSON", Op::PlainTimeToJson),
            ("toLocaleString", Op::PlainTimeToLocaleString),
            ("valueOf", Op::PlainTimeValueOf),
        ],
    },
    ClassSpec {
        name: "PlainDateTime",
        constructor: Op::PlainDateTimeCtor,
        statics: &[
            ("from", Op::PlainDateTimeFrom),
            ("compare", Op::PlainDateTimeCompare),
        ],
        getters: &[
            ("calendarId", Op::PlainDateTimeCalendarId),
            ("era", Op::PlainDateTimeEra),
            ("eraYear", Op::PlainDateTimeEraYear),
            ("year", Op::PlainDateTimeYear),
            ("month", Op::PlainDateTimeMonth),
            ("monthCode", Op::PlainDateTimeMonthCode),
            ("day", Op::PlainDateTimeDay),
            ("hour", Op::PlainDateTimeHour),
            ("minute", Op::PlainDateTimeMinute),
            ("second", Op::PlainDateTimeSecond),
            ("millisecond", Op::PlainDateTimeMillisecond),
            ("microsecond", Op::PlainDateTimeMicrosecond),
            ("nanosecond", Op::PlainDateTimeNanosecond),
            ("dayOfWeek", Op::PlainDateTimeDayOfWeek),
            ("dayOfYear", Op::PlainDateTimeDayOfYear),
            ("weekOfYear", Op::PlainDateTimeWeekOfYear),
            ("yearOfWeek", Op::PlainDateTimeYearOfWeek),
            ("daysInWeek", Op::PlainDateTimeDaysInWeek),
            ("daysInMonth", Op::PlainDateTimeDaysInMonth),
            ("daysInYear", Op::PlainDateTimeDaysInYear),
            ("monthsInYear", Op::PlainDateTimeMonthsInYear),
            ("inLeapYear", Op::PlainDateTimeInLeapYear),
        ],
        methods: &[
            ("with", Op::PlainDateTimeWith),
            ("withPlainTime", Op::PlainDateTimeWithPlainTime),
            ("withCalendar", Op::PlainDateTimeWithCalendar),
            ("add", Op::PlainDateTimeAdd),
            ("subtract", Op::PlainDateTimeSubtract),
            ("until", Op::PlainDateTimeUntil),
            ("since", Op::PlainDateTimeSince),
            ("round", Op::PlainDateTimeRound),
            ("equals", Op::PlainDateTimeEquals),
            ("toString", Op::PlainDateTimeToString),
            ("toJSON", Op::PlainDateTimeToJson),
            ("toLocaleString", Op::PlainDateTimeToLocaleString),
            ("valueOf", Op::PlainDateTimeValueOf),
            ("toPlainDate", Op::PlainDateTimeToPlainDate),
            ("toPlainTime", Op::PlainDateTimeToPlainTime),
            ("toZonedDateTime", Op::PlainDateTimeToZonedDateTime),
        ],
    },
    ClassSpec {
        name: "PlainYearMonth",
        constructor: Op::PlainYearMonthCtor,
        statics: &[
            ("from", Op::PlainYearMonthFrom),
            ("compare", Op::PlainYearMonthCompare),
        ],
        getters: &[
            ("calendarId", Op::PlainYearMonthCalendarId),
            ("era", Op::PlainYearMonthEra),
            ("eraYear", Op::PlainYearMonthEraYear),
            ("year", Op::PlainYearMonthYear),
            ("month", Op::PlainYearMonthMonth),
            ("monthCode", Op::PlainYearMonthMonthCode),
            ("daysInYear", Op::PlainYearMonthDaysInYear),
            ("daysInMonth", Op::PlainYearMonthDaysInMonth),
            ("monthsInYear", Op::PlainYearMonthMonthsInYear),
            ("inLeapYear", Op::PlainYearMonthInLeapYear),
        ],
        methods: &[
            ("with", Op::PlainYearMonthWith),
            ("add", Op::PlainYearMonthAdd),
            ("subtract", Op::PlainYearMonthSubtract),
            ("until", Op::PlainYearMonthUntil),
            ("since", Op::PlainYearMonthSince),
            ("equals", Op::PlainYearMonthEquals),
            ("toString", Op::PlainYearMonthToString),
            ("toLocaleString", Op::PlainYearMonthToLocaleString),
            ("toJSON", Op::PlainYearMonthToJson),
            ("valueOf", Op::PlainYearMonthValueOf),
            ("toPlainDate", Op::PlainYearMonthToPlainDate),
        ],
    },
    ClassSpec {
        name: "PlainMonthDay",
        constructor: Op::PlainMonthDayCtor,
        statics: &[("from", Op::PlainMonthDayFrom)],
        getters: &[
            ("calendarId", Op::PlainMonthDayCalendarId),
            ("monthCode", Op::PlainMonthDayMonthCode),
            ("day", Op::PlainMonthDayDay),
        ],
        methods: &[
            ("with", Op::PlainMonthDayWith),
            ("equals", Op::PlainMonthDayEquals),
            ("toString", Op::PlainMonthDayToString),
            ("toLocaleString", Op::PlainMonthDayToLocaleString),
            ("toJSON", Op::PlainMonthDayToJson),
            ("valueOf", Op::PlainMonthDayValueOf),
            ("toPlainDate", Op::PlainMonthDayToPlainDate),
        ],
    },
    ClassSpec {
        name: "Instant",
        constructor: Op::InstantCtor,
        statics: &[
            ("from", Op::InstantFrom),
            ("fromEpochMilliseconds", Op::InstantFromEpochMilliseconds),
            ("fromEpochNanoseconds", Op::InstantFromEpochNanoseconds),
            ("compare", Op::InstantCompare),
        ],
        getters: &[
            ("epochMilliseconds", Op::InstantEpochMilliseconds),
            ("epochNanoseconds", Op::InstantEpochNanoseconds),
        ],
        methods: &[
            ("add", Op::InstantAdd),
            ("subtract", Op::InstantSubtract),
            ("until", Op::InstantUntil),
            ("since", Op::InstantSince),
            ("round", Op::InstantRound),
            ("equals", Op::InstantEquals),
            ("toString", Op::InstantToString),
            ("toLocaleString", Op::InstantToLocaleString),
            ("toJSON", Op::InstantToJson),
            ("valueOf", Op::InstantValueOf),
            ("toZonedDateTimeISO", Op::InstantToZonedDateTimeIso),
        ],
    },
    ClassSpec {
        name: "ZonedDateTime",
        constructor: Op::ZonedDateTimeCtor,
        statics: &[
            ("from", Op::ZonedDateTimeFrom),
            ("compare", Op::ZonedDateTimeCompare),
        ],
        getters: &[
            ("calendarId", Op::ZonedDateTimeCalendarId),
            ("timeZoneId", Op::ZonedDateTimeTimeZoneId),
            ("era", Op::ZonedDateTimeEra),
            ("eraYear", Op::ZonedDateTimeEraYear),
            ("year", Op::ZonedDateTimeYear),
            ("month", Op::ZonedDateTimeMonth),
            ("monthCode", Op::ZonedDateTimeMonthCode),
            ("day", Op::ZonedDateTimeDay),
            ("hour", Op::ZonedDateTimeHour),
            ("minute", Op::ZonedDateTimeMinute),
            ("second", Op::ZonedDateTimeSecond),
            ("millisecond", Op::ZonedDateTimeMillisecond),
            ("microsecond", Op::ZonedDateTimeMicrosecond),
            ("nanosecond", Op::ZonedDateTimeNanosecond),
            ("epochMilliseconds", Op::ZonedDateTimeEpochMilliseconds),
            ("epochNanoseconds", Op::ZonedDateTimeEpochNanoseconds),
            ("dayOfWeek", Op::ZonedDateTimeDayOfWeek),
            ("dayOfYear", Op::ZonedDateTimeDayOfYear),
            ("weekOfYear", Op::ZonedDateTimeWeekOfYear),
            ("yearOfWeek", Op::ZonedDateTimeYearOfWeek),
            ("hoursInDay", Op::ZonedDateTimeHoursInDay),
            ("daysInWeek", Op::ZonedDateTimeDaysInWeek),
            ("daysInMonth", Op::ZonedDateTimeDaysInMonth),
            ("daysInYear", Op::ZonedDateTimeDaysInYear),
            ("monthsInYear", Op::ZonedDateTimeMonthsInYear),
            ("inLeapYear", Op::ZonedDateTimeInLeapYear),
            ("offsetNanoseconds", Op::ZonedDateTimeOffsetNanoseconds),
            ("offset", Op::ZonedDateTimeOffset),
        ],
        methods: &[
            ("with", Op::ZonedDateTimeWith),
            ("withPlainTime", Op::ZonedDateTimeWithPlainTime),
            ("withTimeZone", Op::ZonedDateTimeWithTimeZone),
            ("withCalendar", Op::ZonedDateTimeWithCalendar),
            ("add", Op::ZonedDateTimeAdd),
            ("subtract", Op::ZonedDateTimeSubtract),
            ("until", Op::ZonedDateTimeUntil),
            ("since", Op::ZonedDateTimeSince),
            ("round", Op::ZonedDateTimeRound),
            ("equals", Op::ZonedDateTimeEquals),
            ("toString", Op::ZonedDateTimeToString),
            ("toLocaleString", Op::ZonedDateTimeToLocaleString),
            ("toJSON", Op::ZonedDateTimeToJson),
            ("valueOf", Op::ZonedDateTimeValueOf),
            ("startOfDay", Op::ZonedDateTimeStartOfDay),
            (
                "getTimeZoneTransition",
                Op::ZonedDateTimeGetTimeZoneTransition,
            ),
            ("toInstant", Op::ZonedDateTimeToInstant),
            ("toPlainDate", Op::ZonedDateTimeToPlainDate),
            ("toPlainTime", Op::ZonedDateTimeToPlainTime),
            ("toPlainDateTime", Op::ZonedDateTimeToPlainDateTime),
        ],
    },
];

/// The functions of the Temporal.Now namespace object.
pub(crate) const NOW_FUNCTIONS: [(&str, Op); 6] = [
    ("instant", Op::NowInstant),
    ("timeZoneId", Op::NowTimeZoneId),
    ("zonedDateTimeISO", Op::NowZonedDateTimeIso),
    ("plainDateTimeISO", Op::NowPlainDateTimeIso),
    ("plainDateISO", Op::NowPlainDateIso),
    ("plainTimeISO", Op::NowPlainTimeIso),
];

/// Whether the Temporal function with native id `id` has [[Construct]].
pub(crate) fn is_constructible_id(id: u16) -> bool {
    op_of(id).is_some_and(|op| CLASSES.iter().any(|class| class.constructor == op))
}

fn op_of(id: u16) -> Option<Op> {
    OPS.get(usize::from(id.checked_sub(BASE)?)).copied()
}

/// Runs the Temporal function with native id `id`.
#[cold]
#[inline(never)]
pub(crate) fn dispatch(
    vm: &mut Vm,
    id: u16,
    this: Value,
    args: &[Value],
    construct: bool,
) -> VmResult<Value> {
    let Some(op) = op_of(id) else {
        return Err(Exn(&Failure::Internal("unknown native function")));
    };
    if construct && !is_constructible_id(id) {
        return Err(vm.throw_error(ErrorKind::Type, "value is not a constructor"));
    }
    // Hosts with Intl have its formats for the types that it knows. Other receivers get the
    // error of the class below.
    let class = match op {
        Op::PlainDateToLocaleString => Some(PLAIN_DATE),
        Op::PlainTimeToLocaleString => Some(PLAIN_TIME),
        Op::PlainDateTimeToLocaleString => Some(PLAIN_DATE_TIME),
        Op::PlainYearMonthToLocaleString => Some(PLAIN_YEAR_MONTH),
        Op::PlainMonthDayToLocaleString => Some(PLAIN_MONTH_DAY),
        Op::InstantToLocaleString => Some(INSTANT),
        Op::ZonedDateTimeToLocaleString => Some(ZONED_DATE_TIME),
        _ => None,
    };
    if let Some(class) = class.filter(|_| vm.realm.intl_defined) {
        if slots::<1>(vm, this, class)?.is_some() {
            return crate::intl::format_temporal(vm, this, args);
        }
    }
    if op < Op::PlainDateCtor {
        duration::dispatch(vm, op, this, args, construct)
    } else if op < Op::PlainTimeCtor {
        plain_date::dispatch(vm, op, this, args, construct)
    } else if op < Op::PlainDateTimeCtor {
        plain_time::dispatch(vm, op, this, args, construct)
    } else if op < Op::PlainYearMonthCtor {
        plain_date_time::dispatch(vm, op, this, args, construct)
    } else if op < Op::PlainMonthDayCtor {
        plain_year_month::dispatch(vm, op, this, args, construct)
    } else if op < Op::InstantCtor {
        plain_month_day::dispatch(vm, op, this, args, construct)
    } else if op < Op::ZonedDateTimeCtor {
        instant::dispatch(vm, op, this, args, construct)
    } else if op < Op::NowInstant {
        zoned_date_time::dispatch(vm, op, this, args, construct)
    } else {
        now::dispatch(vm, op, args)
    }
}

// -------------------------------------------------------------------------------- objects

/// CreateTemporal...: a Temporal object of `class` whose internal slots are `slots`, with the
/// realm's prototype of that class.
pub(crate) fn alloc(vm: &mut Vm, class: u8, slots: &[f64]) -> VmResult<Value> {
    // The largest class, Temporal.Duration, has ten slots.
    let mut values = [Value::UNDEFINED; 10];
    debug_assert!(slots.len() <= values.len());
    for (value, &slot) in values.iter_mut().zip(slots) {
        *value = Value::number(slot + 0.0);
    }
    let data = array_of_values(vm, &values[..slots.len()])?;
    let data = data
        .as_object()
        .ok_or(Exn(&Failure::Internal("temporal data")))?;
    let proto = Value::object(vm.realm.temporal_protos[usize::from(class)]);
    let object = vm.heap.alloc_object(
        proto,
        Kind::Temporal {
            class,
            data: data.0,
        },
    )?;
    Ok(Value::object(object))
}

/// The internal slots of a Temporal object of `class`, or `None` for any other value.
pub(crate) fn slots<const N: usize>(
    vm: &Vm,
    value: Value,
    class: u8,
) -> VmResult<Option<[f64; N]>> {
    let Some(object) = value.as_object() else {
        return Ok(None);
    };
    let Kind::Temporal { class: found, data } = vm.heap.object(object)?.kind else {
        return Ok(None);
    };
    if found != class {
        return Ok(None);
    }
    let mut slots = [0.0; N];
    for (index, slot) in slots.iter_mut().enumerate() {
        *slot = vm
            .array_entry(ObjRef(data), index as u32)?
            .as_number()
            .unwrap_or(0.0);
    }
    Ok(Some(slots))
}

/// Whether `value` is any Temporal object.
pub(crate) fn is_temporal_object(vm: &Vm, value: Value) -> VmResult<bool> {
    let Some(object) = value.as_object() else {
        return Ok(false);
    };
    Ok(matches!(
        vm.heap.object(object)?.kind,
        Kind::Temporal { .. }
    ))
}

/// The TypeError of a Temporal method called on a receiver of the wrong class.
pub(crate) fn incompatible(vm: &mut Vm, class: &str, method: &str) -> Exn {
    let message = format!("Temporal.{class}.prototype.{method} called on incompatible receiver");
    vm.throw_error(ErrorKind::Type, &message)
}

// ---------------------------------------------------------------------------------- units

/// A Temporal unit, from the largest to the smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Unit {
    Year,
    Month,
    Week,
    Day,
    Hour,
    Minute,
    Second,
    Millisecond,
    Microsecond,
    Nanosecond,
}

impl Unit {
    pub(crate) const ALL: [Unit; 10] = [
        Unit::Year,
        Unit::Month,
        Unit::Week,
        Unit::Day,
        Unit::Hour,
        Unit::Minute,
        Unit::Second,
        Unit::Millisecond,
        Unit::Microsecond,
        Unit::Nanosecond,
    ];

    pub(crate) fn names(self) -> (&'static str, &'static str) {
        match self {
            Unit::Year => ("year", "years"),
            Unit::Month => ("month", "months"),
            Unit::Week => ("week", "weeks"),
            Unit::Day => ("day", "days"),
            Unit::Hour => ("hour", "hours"),
            Unit::Minute => ("minute", "minutes"),
            Unit::Second => ("second", "seconds"),
            Unit::Millisecond => ("millisecond", "milliseconds"),
            Unit::Microsecond => ("microsecond", "microseconds"),
            Unit::Nanosecond => ("nanosecond", "nanoseconds"),
        }
    }

    /// Whether the unit is a date unit (years to days) rather than a time unit.
    pub(crate) fn is_date(self) -> bool {
        self <= Unit::Day
    }

    /// IsCalendarUnit: years, months and weeks, whose length depends on a date.
    pub(crate) fn is_calendar(self) -> bool {
        self <= Unit::Week
    }

    /// The length of a time unit, or of a 24-hour day, in nanoseconds.
    pub(crate) fn nanoseconds(self) -> i128 {
        match self {
            Unit::Year | Unit::Month | Unit::Week | Unit::Day => NS_PER_DAY,
            Unit::Hour => 3_600_000_000_000,
            Unit::Minute => 60_000_000_000,
            Unit::Second => 1_000_000_000,
            Unit::Millisecond => 1_000_000,
            Unit::Microsecond => 1_000,
            Unit::Nanosecond => 1,
        }
    }

    /// MaximumTemporalDurationRoundingIncrement: `None` for date units.
    pub(crate) fn maximum_increment(self) -> Option<u64> {
        match self {
            Unit::Year | Unit::Month | Unit::Week | Unit::Day => None,
            Unit::Hour => Some(24),
            Unit::Minute | Unit::Second => Some(60),
            Unit::Millisecond | Unit::Microsecond | Unit::Nanosecond => Some(1000),
        }
    }
}

pub(crate) const NS_PER_DAY: i128 = 86_400_000_000_000;

/// The value of a unit-valued option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnitOption {
    Unset,
    Auto,
    Unit(Unit),
}

/// Which units ValidateTemporalUnitValue accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnitGroup {
    Date,
    Time,
    DateTime,
}

// -------------------------------------------------------------------------------- options

/// GetOptionsObject: an empty object with a null prototype for undefined, the object itself,
/// or a TypeError.
pub(crate) fn options_object(vm: &mut Vm, options: Value) -> VmResult<Value> {
    if options.is_undefined() {
        let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
        return Ok(Value::object(object));
    }
    if options.as_object().is_some() {
        return Ok(options);
    }
    Err(vm.throw_error(ErrorKind::Type, "options must be an object"))
}

/// An options object with only `key` set to the string `value`, as `round` and `total` make
/// from a string argument.
pub(crate) fn options_with(vm: &mut Vm, key: &str, value: Value) -> VmResult<Value> {
    let object = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    let atom = vm.heap.intern_str(key)?;
    vm.heap
        .add_property_with(object, atom, value, ATTR_DEFAULT)?;
    Ok(Value::object(object))
}

pub(crate) fn get(vm: &mut Vm, object: Value, key: &str) -> VmResult<Value> {
    let atom = vm.heap.intern_str(key)?;
    vm.get_named_uncached(object, atom)
}

/// GetOption with the string type: the index of the value in `allowed`, `default` when the
/// property is undefined, or a RangeError for any other string.
pub(crate) fn string_option(
    vm: &mut Vm,
    options: Value,
    key: &str,
    allowed: &[&str],
    default: Option<usize>,
) -> VmResult<Option<usize>> {
    let value = get(vm, options, key)?;
    if value.is_undefined() {
        return Ok(default);
    }
    let text = vm.coerce_js_string(value)?.to_rust_string();
    match allowed.iter().position(|&name| name == text) {
        Some(index) => Ok(Some(index)),
        None => {
            let message = format!("{text} is not a valid value for {key}");
            Err(vm.throw_error(ErrorKind::Range, &message))
        }
    }
}

/// A rounding mode of Temporal and Intl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundingMode {
    Ceil,
    Floor,
    Expand,
    Trunc,
    HalfCeil,
    HalfFloor,
    HalfExpand,
    HalfTrunc,
    HalfEven,
}

impl RoundingMode {
    /// NegateRoundingMode.
    pub(crate) fn negate(self) -> RoundingMode {
        match self {
            RoundingMode::Ceil => RoundingMode::Floor,
            RoundingMode::Floor => RoundingMode::Ceil,
            RoundingMode::HalfCeil => RoundingMode::HalfFloor,
            RoundingMode::HalfFloor => RoundingMode::HalfCeil,
            mode => mode,
        }
    }
}

const ROUNDING_MODES: [(&str, RoundingMode); 9] = [
    ("ceil", RoundingMode::Ceil),
    ("floor", RoundingMode::Floor),
    ("expand", RoundingMode::Expand),
    ("trunc", RoundingMode::Trunc),
    ("halfCeil", RoundingMode::HalfCeil),
    ("halfFloor", RoundingMode::HalfFloor),
    ("halfExpand", RoundingMode::HalfExpand),
    ("halfTrunc", RoundingMode::HalfTrunc),
    ("halfEven", RoundingMode::HalfEven),
];

/// GetRoundingModeOption.
pub(crate) fn rounding_mode_option(
    vm: &mut Vm,
    options: Value,
    fallback: RoundingMode,
) -> VmResult<RoundingMode> {
    let names: Vec<&str> = ROUNDING_MODES.iter().map(|(name, _)| *name).collect();
    let index = string_option(vm, options, "roundingMode", &names, None)?;
    Ok(index.map_or(fallback, |index| ROUNDING_MODES[index].1))
}

/// The position of a rounding mode in [`ROUNDING_MODES`].
pub(crate) fn rounding_mode_index(mode: RoundingMode) -> usize {
    ROUNDING_MODES
        .iter()
        .position(|&(_, known)| known == mode)
        .unwrap_or_default()
}

/// The rounding mode at a position that [`rounding_mode_index`] gave.
pub(crate) fn rounding_mode_at(index: usize) -> RoundingMode {
    ROUNDING_MODES
        .get(index)
        .map_or(RoundingMode::HalfExpand, |entry| entry.1)
}

pub(crate) fn rounding_mode_name(mode: RoundingMode) -> &'static str {
    ROUNDING_MODES[rounding_mode_index(mode)].0
}

/// GetRoundingIncrementOption: an integer from 1 to 10^9.
pub(crate) fn rounding_increment_option(vm: &mut Vm, options: Value) -> VmResult<u64> {
    let value = get(vm, options, "roundingIncrement")?;
    if value.is_undefined() {
        return Ok(1);
    }
    let number = vm.coerce_number(value)?;
    if !number.is_finite() {
        return Err(vm.throw_error(ErrorKind::Range, "roundingIncrement must be finite"));
    }
    let integer = number.trunc();
    if !(1.0..=1e9).contains(&integer) {
        return Err(vm.throw_error(ErrorKind::Range, "roundingIncrement is out of range"));
    }
    Ok(integer as u64)
}

/// ValidateTemporalRoundingIncrement with an exclusive maximum of `dividend`.
pub(crate) fn validate_increment(vm: &mut Vm, increment: u64, dividend: u64) -> VmResult<()> {
    if increment >= dividend || !dividend.is_multiple_of(increment) {
        return Err(vm.throw_error(
            ErrorKind::Range,
            "roundingIncrement does not divide the next larger unit",
        ));
    }
    Ok(())
}

/// GetTemporalFractionalSecondDigitsOption: `None` for "auto", or a digit count up to 9.
pub(crate) fn fractional_second_digits_option(vm: &mut Vm, options: Value) -> VmResult<Option<u8>> {
    let value = get(vm, options, "fractionalSecondDigits")?;
    if value.is_undefined() {
        return Ok(None);
    }
    let Some(number) = value.as_number() else {
        let text = vm.coerce_js_string(value)?.to_rust_string();
        if text != "auto" {
            return Err(vm.throw_error(
                ErrorKind::Range,
                "fractionalSecondDigits must be \"auto\" or 0 to 9",
            ));
        }
        return Ok(None);
    };
    if !number.is_finite() {
        return Err(vm.throw_error(ErrorKind::Range, "fractionalSecondDigits must be finite"));
    }
    let digits = number.floor();
    if !(0.0..=9.0).contains(&digits) {
        return Err(vm.throw_error(ErrorKind::Range, "fractionalSecondDigits is out of range"));
    }
    Ok(Some(digits as u8))
}

/// GetTemporalUnitValuedOption: singular or plural unit names and "auto".
pub(crate) fn unit_option(vm: &mut Vm, options: Value, key: &str) -> VmResult<UnitOption> {
    let mut names: Vec<&str> = Vec::with_capacity(21);
    for unit in Unit::ALL {
        let (singular, plural) = unit.names();
        names.push(singular);
        names.push(plural);
    }
    names.push("auto");
    Ok(match string_option(vm, options, key, &names, None)? {
        None => UnitOption::Unset,
        Some(20) => UnitOption::Auto,
        Some(index) => UnitOption::Unit(Unit::ALL[index / 2]),
    })
}

/// ValidateTemporalUnitValue with `auto` allowed when `allow_auto` is true.
pub(crate) fn validate_unit(
    vm: &mut Vm,
    value: UnitOption,
    group: UnitGroup,
    allow_auto: bool,
) -> VmResult<()> {
    let valid = match value {
        UnitOption::Unset => true,
        UnitOption::Auto => allow_auto,
        UnitOption::Unit(unit) => match group {
            UnitGroup::Date => unit <= Unit::Day,
            UnitGroup::Time => unit >= Unit::Hour,
            UnitGroup::DateTime => true,
        },
    };
    if valid {
        return Ok(());
    }
    Err(vm.throw_error(ErrorKind::Range, "invalid unit for this operation"))
}

/// GetTemporalOverflowOption: whether "overflow" is "reject" (rather than "constrain").
pub(crate) fn overflow_option(vm: &mut Vm, options: Value) -> VmResult<bool> {
    let index = string_option(vm, options, "overflow", &["constrain", "reject"], Some(0))?;
    Ok(index == Some(1))
}

/// How a calendar annotation is shown (GetTemporalShowCalendarNameOption).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShowCalendar {
    Auto,
    Always,
    Never,
    Critical,
}

/// GetTemporalShowCalendarNameOption.
pub(crate) fn show_calendar_option(vm: &mut Vm, options: Value) -> VmResult<ShowCalendar> {
    let names = ["auto", "always", "never", "critical"];
    let index = string_option(vm, options, "calendarName", &names, Some(0))?;
    Ok(match index {
        Some(1) => ShowCalendar::Always,
        Some(2) => ShowCalendar::Never,
        Some(3) => ShowCalendar::Critical,
        _ => ShowCalendar::Auto,
    })
}

/// ToIntegerWithTruncation: a RangeError for NaN and infinities.
pub(crate) fn to_integer_with_truncation(vm: &mut Vm, value: Value) -> VmResult<f64> {
    let number = vm.coerce_number(value)?;
    if !number.is_finite() {
        return Err(vm.throw_error(ErrorKind::Range, "value must be a finite number"));
    }
    Ok(number.trunc() + 0.0)
}

/// ToPositiveIntegerWithTruncation.
pub(crate) fn to_positive_integer_with_truncation(vm: &mut Vm, value: Value) -> VmResult<f64> {
    let integer = to_integer_with_truncation(vm, value)?;
    if integer <= 0.0 {
        return Err(vm.throw_error(ErrorKind::Range, "value must be a positive integer"));
    }
    Ok(integer)
}

/// ToIntegerIfIntegral: a RangeError unless the value converts to an integral Number.
pub(crate) fn to_integer_if_integral(vm: &mut Vm, value: Value) -> VmResult<f64> {
    let number = vm.coerce_number(value)?;
    if !number.is_finite() || number.trunc() != number {
        return Err(vm.throw_error(ErrorKind::Range, "value must be an integer"));
    }
    // ℝ of -0 is 0.
    Ok(number + 0.0)
}

/// FormatOffsetTimeZoneIdentifier: `+HH:MM` for an offset of whole minutes.
pub(crate) fn format_offset_minutes(nanoseconds: i64) -> String {
    let sign = if nanoseconds < 0 { '-' } else { '+' };
    let minutes = nanoseconds.unsigned_abs() / 60_000_000_000;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// FormatUTCOffsetNanoseconds for an offset of whole seconds: seconds only when there are any.
pub(crate) fn format_offset(nanoseconds: i128) -> String {
    let mut text = format_offset_minutes(nanoseconds as i64);
    let seconds = nanoseconds.unsigned_abs() / 1_000_000_000 % 60;
    if seconds != 0 {
        text.push_str(&format!(":{seconds:02}"));
    }
    text
}

/// FormatDateTimeUTCOffsetRounded: an offset rounded to the nearest minute.
pub(crate) fn format_offset_rounded(nanoseconds: i128) -> String {
    let rounded = round_to_increment(nanoseconds, 60_000_000_000, RoundingMode::HalfExpand);
    format_offset_minutes(rounded as i64)
}

pub(crate) fn string_value(vm: &mut Vm, text: &str) -> VmResult<Value> {
    vm.alloc_string_value(JsStr::from_str_lossless(text))
}

// ------------------------------------------------------------------------------- rounding

/// The rounding of a magnitude between two integers, after the sign is taken out.
#[derive(Clone, Copy)]
pub(crate) enum UnsignedRounding {
    Zero,
    Infinity,
    HalfZero,
    HalfInfinity,
    HalfEven,
}

pub(crate) fn unsigned_rounding(mode: RoundingMode, negative: bool) -> UnsignedRounding {
    use RoundingMode as M;
    use UnsignedRounding as U;
    match (mode, negative) {
        (M::Ceil, false) | (M::Floor, true) | (M::Expand, _) => U::Infinity,
        (M::Ceil, true) | (M::Floor, false) | (M::Trunc, _) => U::Zero,
        (M::HalfCeil, false) | (M::HalfFloor, true) | (M::HalfExpand, _) => U::HalfInfinity,
        (M::HalfCeil, true) | (M::HalfFloor, false) | (M::HalfTrunc, _) => U::HalfZero,
        (M::HalfEven, _) => U::HalfEven,
    }
}

/// RoundNumberToIncrement on an exact integer: `x` rounded to a multiple of `increment`.
pub(crate) fn round_to_increment(x: i128, increment: i128, mode: RoundingMode) -> i128 {
    let quotient = x / increment;
    let remainder = x % increment;
    if remainder == 0 {
        return x;
    }
    let negative = x < 0;
    let lower = quotient.abs();
    let upper = lower + 1;
    let twice = remainder.abs() * 2;
    let chosen = match unsigned_rounding(mode, negative) {
        UnsignedRounding::Zero => lower,
        UnsignedRounding::Infinity => upper,
        UnsignedRounding::HalfZero => {
            if twice > increment {
                upper
            } else {
                lower
            }
        }
        UnsignedRounding::HalfInfinity => {
            if twice >= increment {
                upper
            } else {
                lower
            }
        }
        UnsignedRounding::HalfEven => match twice.cmp(&increment) {
            core::cmp::Ordering::Greater => upper,
            core::cmp::Ordering::Less => lower,
            core::cmp::Ordering::Equal if lower % 2 == 0 => lower,
            core::cmp::Ordering::Equal => upper,
        },
    };
    let magnitude = chosen * increment;
    if negative { -magnitude } else { magnitude }
}

/// The Number nearest to `numerator / denominator`, rounded once (half to even).
pub(crate) fn rational_to_f64(numerator: i128, denominator: i128) -> f64 {
    debug_assert!(denominator > 0);
    if numerator % denominator == 0 {
        return (numerator / denominator) as f64;
    }
    let negative = numerator < 0;
    let magnitude = numerator.unsigned_abs();
    let denominator = denominator.unsigned_abs();
    // Scale the dividend to 120 bits, so the quotient keeps far more than 53 significant
    // bits; the lowest bit then records whether any remainder was dropped.
    let shift = 120u32.saturating_sub(128 - magnitude.leading_zeros());
    let scaled = magnitude << shift;
    let mut quotient = scaled / denominator;
    if !scaled.is_multiple_of(denominator) {
        quotient |= 1;
    }
    let value = quotient as f64 * f64::from_bits(u64::from(1023 - shift) << 52);
    if negative { -value } else { value }
}
