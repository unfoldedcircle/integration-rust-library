//! The position in the media of a media player.
//!
//! A Remote shows the position of a media player that plays as the last `media_position` it
//! received plus the time since its `media_position_updated_at`, or since it received the
//! position, within the duration. A driver therefore reports the position only when it
//! jumps. A position the library kept and sends later is counted on in the same way, and a
//! change of the state without a position continues from the counted position, as the
//! Remote does.
//!
//! This is the one place of the engine that knows attributes of an entity type.

use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use tokio::time::Instant;

const MEDIA_PLAYER: &str = "media_player";
const STATE: &str = "state";
const PLAYING: &str = "PLAYING";
const POSITION: &str = "media_position";
const UPDATED_AT: &str = "media_position_updated_at";
const DURATION: &str = "media_duration";

/// The time, as the engine loop reads it for the core.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Now {
    /// For time spans while the wall clock goes back.
    pub(crate) instant: Instant,
    /// For timestamps, and for time spans: it also runs while the system is suspended.
    pub(crate) wall: SystemTime,
}

impl Now {
    pub(crate) fn read() -> Self {
        Self {
            instant: Instant::now(),
            wall: SystemTime::now(),
        }
    }
}

/// When the kept position of a media player was right: the count goes on from here.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    /// When the position was right, by the wall clock.
    at: SystemTime,
    /// When the mark was taken.
    taken: Now,
}

impl Mark {
    /// The whole seconds since the position was right; none before that time.
    fn seconds(&self, now: Now) -> u64 {
        // The wall clock runs while the system is suspended; the instant if it went back.
        let since_taken = now
            .wall
            .duration_since(self.taken.wall)
            .unwrap_or_else(|_| now.instant.saturating_duration_since(self.taken.instant));
        let since_taken = since_taken.as_millis().cast_signed();
        let lead = match self.taken.wall.duration_since(self.at) {
            Ok(before) => before.as_millis().cast_signed(),
            Err(ahead) => -ahead.duration().as_millis().cast_signed(),
        };
        u64::try_from((since_taken + lead) / 1_000).unwrap_or(0)
    }
}

/// Follows a change of a media player: a new position or time starts the count from that
/// report, at the reported time if it came with the change and can be read, otherwise now. A
/// change of the state without one continues from the counted position. `changed`
/// is what changed, `attributes` are all attributes of the entity, already changed, and
/// `was_playing` whether it played before.
pub(crate) fn follow(
    entity_type: &str,
    changed: &Map<String, Value>,
    attributes: &mut Map<String, Value>,
    mark: &mut Option<Mark>,
    was_playing: bool,
    now: Now,
) {
    if entity_type != MEDIA_PLAYER {
        return;
    }
    if changed.contains_key(POSITION) || changed.contains_key(UPDATED_AT) {
        // A time that did not change belongs to an older position.
        let reported = changed.get(UPDATED_AT).and_then(Value::as_str);
        let at = reported.and_then(parse_timestamp).unwrap_or(now.wall);
        *mark = Some(Mark { at, taken: now });
        return;
    }
    if !changed.contains_key(STATE) {
        return;
    }
    if was_playing
        && let Some(mark) = *mark
        && let Some(position) = attributes.get(POSITION).and_then(Value::as_u64)
    {
        let counted = advance(position, mark.seconds(now), duration(attributes));
        if let Some(position) = attributes.get_mut(POSITION) {
            *position = counted.into();
        }
    }
    if let Some(time) = attributes.get_mut(UPDATED_AT) {
        *time = timestamp(now.wall).into();
    }
    *mark = Some(Mark {
        at: now.wall,
        taken: now,
    });
}

fn duration(attributes: &Map<String, Value>) -> Option<u64> {
    attributes.get(DURATION).and_then(Value::as_u64)
}

/// The position after `seconds`, at most the duration if there is one.
fn advance(position: u64, seconds: u64, duration: Option<u64>) -> u64 {
    let position = position.saturating_add(seconds);
    match duration.filter(|duration| *duration > 0) {
        Some(duration) => position.min(duration),
        None => position,
    }
}

/// Completes the changed attributes of an entity, so that the position and its time are
/// sent together. `attributes` are all attributes of the entity.
pub(crate) fn keep_pair(
    entity_type: &str,
    changed: &mut Map<String, Value>,
    attributes: &Map<String, Value>,
) {
    if entity_type != MEDIA_PLAYER {
        return;
    }
    let missing = match (
        changed.contains_key(POSITION),
        changed.contains_key(UPDATED_AT),
    ) {
        (true, false) => UPDATED_AT,
        (false, true) => POSITION,
        _ => return,
    };
    if let Some(value) = attributes.get(missing) {
        changed.insert(missing.to_owned(), value.clone());
    }
}

/// Counts the position in attributes that are about to be sent on to now, if the entity
/// plays. `mark` is when the position was right.
pub(crate) fn count_on(
    entity_type: &str,
    attributes: &mut Map<String, Value>,
    mark: Option<Mark>,
    now: Now,
) {
    if entity_type != MEDIA_PLAYER || attributes.get(STATE).and_then(Value::as_str) != Some(PLAYING)
    {
        return;
    }
    let (Some(position), Some(mark)) = (attributes.get(POSITION).and_then(Value::as_u64), mark)
    else {
        return;
    };
    let seconds = mark.seconds(now);
    if seconds == 0 {
        return;
    }
    let counted = advance(position, seconds, duration(attributes));
    if let Some(value) = attributes.get_mut(POSITION) {
        *value = counted.into();
    }
    // The time of the counted position: the start of the media stays where it was.
    if let Some(time) = attributes.get_mut(UPDATED_AT) {
        *time = timestamp(mark.at + Duration::from_secs(seconds)).into();
    }
}

/// The time as UTC in ISO 8601 with milliseconds, such as `2026-12-11T10:00:00.000Z`. A time
/// before 1970 is given as 1970.
fn timestamp(time: SystemTime) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let seconds = since_epoch.as_secs();
    let (days, of_day) = (seconds / 86_400, seconds % 86_400);
    // Days to a date of the Gregorian calendar, with years that start in March so that the
    // leap day is the last one ("civil_from_days" by Howard Hinnant).
    let days = days + 719_468;
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let mut text = String::with_capacity(24);
    let _ = write!(
        text,
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60,
        since_epoch.subsec_millis()
    );
    text
}

/// Reads a date and time of RFC 3339, such as `2026-12-11T10:00:00.250Z` or
/// `2026-12-11T11:00:00+01:00`. Fractions of a second beyond milliseconds are dropped.
fn parse_timestamp(text: &str) -> Option<SystemTime> {
    let bytes = text.as_bytes();
    let number = |range: std::ops::Range<usize>| -> Option<u64> {
        let digits = bytes.get(range)?;
        digits.iter().try_fold(0_u64, |value, digit| {
            digit
                .is_ascii_digit()
                .then(|| value * 10 + u64::from(digit - b'0'))
        })
    };
    let separators = [(4, b'-'), (7, b'-'), (13, b':'), (16, b':')];
    if separators
        .iter()
        .any(|&(at, byte)| bytes.get(at) != Some(&byte))
        || !matches!(bytes.get(10), Some(b'T' | b't' | b' '))
    {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    // A leap second counts as the last second of its minute.
    let second = second.min(59);
    let mut rest = &text[19..];
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        for (digit, scale) in fraction.bytes().take(digits).zip([100, 10, 1]) {
            millis += u64::from(digit - b'0') * scale;
        }
        rest = &fraction[digits..];
    }
    let offset: i64 = match rest.as_bytes() {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
            let digits = [*h1, *h2, *m1, *m2];
            if !digits.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let [h1, h2, m1, m2] = digits.map(|digit| i64::from(digit - b'0'));
            let minutes = (h1 * 10 + h2) * 60 + m1 * 10 + m2;
            if *sign == b'-' { -minutes } else { minutes }
        }
        _ => return None,
    };
    // A date of the Gregorian calendar to days since 1970 ("days_from_civil").
    let year = year - u64::from(month <= 2);
    let (era, year_of_era) = (year / 400, year % 400);
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = (era * 146_097 + day_of_era).checked_sub(719_468)?;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    let seconds = i64::try_from(seconds).ok()? - offset * 60;
    let since_epoch =
        Duration::from_secs(u64::try_from(seconds).ok()?) + Duration::from_millis(millis);
    Some(UNIX_EPOCH + since_epoch)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// 2026-12-12T10:00:00.250Z.
    const T0: u64 = 1_797_069_600_250;

    fn map(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    /// The time `millis` after T0, by both clocks.
    fn time(start: Instant, millis: u64) -> Now {
        Now {
            instant: start + Duration::from_millis(millis),
            wall: UNIX_EPOCH + Duration::from_millis(T0 + millis),
        }
    }

    /// A position that was right at T0.
    fn mark(start: Instant) -> Mark {
        let taken = time(start, 0);
        Mark {
            at: taken.wall,
            taken,
        }
    }

    /// The attributes as they are sent `millis` after a report at T0.
    fn after_millis(millis: u64, attributes: Value) -> Value {
        let start = Instant::now();
        let mut attributes = map(attributes);
        count_on(
            MEDIA_PLAYER,
            &mut attributes,
            Some(mark(start)),
            time(start, millis),
        );
        attributes.into()
    }

    fn after(seconds: u64, attributes: Value) -> Value {
        after_millis(seconds * 1_000, attributes)
    }

    #[test]
    fn a_position_is_counted_on_while_the_media_plays() {
        assert_eq!(
            after(60, json!({ "state": "PLAYING", "media_position": 100 })),
            json!({ "state": "PLAYING", "media_position": 160 })
        );
        // Up to the duration, if there is one; live media without one counts on.
        let playing = |duration: Value| json!({ "state": "PLAYING", "media_position": 100, "media_duration": duration });
        assert_eq!(after(60, playing(json!(120)))["media_position"], 120);
        assert_eq!(after(60, playing(json!(0)))["media_position"], 160);
        assert_eq!(after(60, playing(json!(null)))["media_position"], 160);
    }

    #[test]
    fn a_position_that_does_not_run_is_left_alone() {
        for attributes in [
            json!({ "state": "PAUSED", "media_position": 100 }),
            json!({ "state": "UNAVAILABLE", "media_position": 100 }),
            json!({ "media_position": 100 }),
            json!({ "state": "PLAYING" }),
            json!({ "state": "PLAYING", "media_position": "100" }),
            json!({ "state": "PLAYING", "media_position": 12.5 }),
        ] {
            assert_eq!(after(60, attributes.clone()), attributes);
        }
        // Less than a second, another entity type, or a time that is not known.
        let playing = json!({ "state": "PLAYING", "media_position": 100 });
        assert_eq!(after_millis(999, playing.clone()), playing);
        let start = Instant::now();
        let later = time(start, 60_000);
        let mut attributes = map(playing.clone());
        count_on("light", &mut attributes, Some(mark(start)), later);
        count_on(MEDIA_PLAYER, &mut attributes, None, later);
        // A position that is right only in the future.
        let ahead = Mark {
            at: later.wall,
            taken: time(start, 0),
        };
        count_on(
            MEDIA_PLAYER,
            &mut attributes,
            Some(ahead),
            time(start, 30_000),
        );
        assert_eq!(Value::from(attributes), playing);
    }

    #[test]
    fn a_counted_position_keeps_the_start_of_the_media() {
        let sent = after_millis(
            60_700,
            json!({
                "state": "PLAYING", "media_position": 100,
                "media_position_updated_at": "2026-12-12T10:00:00.250Z"
            }),
        );
        assert_eq!(sent["media_position"], 160);
        // Whole seconds after the report, not the time of the send.
        assert_eq!(
            sent["media_position_updated_at"],
            "2026-12-12T10:01:00.250Z"
        );
        // A position that is not counted on keeps its time.
        let paused = json!({
            "state": "PAUSED", "media_position": 100,
            "media_position_updated_at": "2026-12-11T09:59:00.000Z"
        });
        assert_eq!(after(60, paused.clone()), paused);
    }

    #[test]
    fn the_count_follows_the_wall_clock() {
        let start = Instant::now();
        let playing = json!({ "state": "PLAYING", "media_position": 100 });
        let counted = |now: Now| {
            let mut attributes = map(playing.clone());
            count_on(MEDIA_PLAYER, &mut attributes, Some(mark(start)), now);
            attributes[POSITION].clone()
        };
        // Suspended for two minutes: the instant stood still.
        let suspended = Now {
            instant: start + Duration::from_secs(1),
            wall: UNIX_EPOCH + Duration::from_millis(T0 + 120_000),
        };
        assert_eq!(counted(suspended), 220);
        // The wall clock went back an hour: the instant counts.
        let back = Now {
            instant: start + Duration::from_secs(60),
            wall: UNIX_EPOCH + Duration::from_millis(T0 - 3_600_000),
        };
        assert_eq!(counted(back), 160);
    }

    #[test]
    fn a_report_starts_the_count_at_its_time() {
        let start = Instant::now();
        let now = time(start, 0);
        let mut mark = None;
        // The device measured the position ten seconds ago.
        let mut attributes = map(json!({
            "state": "PLAYING", "media_position": 100,
            "media_position_updated_at": "2026-12-12T09:59:50.250Z"
        }));
        let changed = attributes.clone();
        follow(
            MEDIA_PLAYER,
            &changed,
            &mut attributes,
            &mut mark,
            false,
            now,
        );
        count_on(MEDIA_PLAYER, &mut attributes, mark, time(start, 50_000));
        assert_eq!(attributes[POSITION], 160);

        // A time that cannot be read counts from now.
        let mut attributes = map(json!({
            "state": "PLAYING", "media_position": 100, "media_position_updated_at": "soon"
        }));
        let changed = attributes.clone();
        follow(
            MEDIA_PLAYER,
            &changed,
            &mut attributes,
            &mut mark,
            false,
            now,
        );
        count_on(MEDIA_PLAYER, &mut attributes, mark, time(start, 50_000));
        assert_eq!(attributes[POSITION], 150);

        // A new position with the time of an older one counts from now.
        let mut attributes = map(json!({
            "state": "PLAYING", "media_position": 100,
            "media_position_updated_at": "2026-12-12T09:59:50.250Z"
        }));
        let changed = map(json!({ "media_position": 100 }));
        follow(
            MEDIA_PLAYER,
            &changed,
            &mut attributes,
            &mut mark,
            false,
            now,
        );
        count_on(MEDIA_PLAYER, &mut attributes, mark, time(start, 50_000));
        assert_eq!(attributes[POSITION], 150);
    }

    #[test]
    fn a_change_of_the_state_continues_from_the_counted_position() {
        let start = Instant::now();
        let mut mark = Some(mark(start));
        let mut attributes = map(json!({
            "state": "BUFFERING", "media_position": 100, "media_duration": 3_600,
            "media_position_updated_at": "2026-12-12T10:00:00.250Z"
        }));
        let later = time(start, 30_000);
        let changed = map(json!({ "state": "BUFFERING" }));
        follow(
            MEDIA_PLAYER,
            &changed,
            &mut attributes,
            &mut mark,
            true,
            later,
        );
        assert_eq!(attributes[POSITION], 130);
        assert_eq!(attributes[UPDATED_AT], "2026-12-12T10:00:30.250Z");

        // It does not run while it buffers, and runs on from there when it plays again.
        let playing = time(start, 50_000);
        attributes.insert(STATE.to_owned(), PLAYING.into());
        let changed = map(json!({ "state": "PLAYING" }));
        follow(
            MEDIA_PLAYER,
            &changed,
            &mut attributes,
            &mut mark,
            false,
            playing,
        );
        assert_eq!(attributes[POSITION], 130);
        count_on(MEDIA_PLAYER, &mut attributes, mark, time(start, 60_000));
        assert_eq!(attributes[POSITION], 140);

        // Other changes leave the count alone.
        let before = mark.unwrap().at;
        let changed = map(json!({ "volume": 20 }));
        follow(
            MEDIA_PLAYER,
            &changed,
            &mut attributes,
            &mut mark,
            true,
            time(start, 90_000),
        );
        assert_eq!(mark.unwrap().at, before);
    }

    #[test]
    fn the_position_and_its_time_are_sent_together() {
        let all = map(json!({
            "state": "PLAYING", "volume": 20, "media_position": 0,
            "media_position_updated_at": "2026-12-11T10:00:00.000Z"
        }));
        let completed = |changed: Value| {
            let mut changed = map(changed);
            keep_pair(MEDIA_PLAYER, &mut changed, &all);
            Value::from(changed)
        };
        let pair = json!({
            "media_position": 0, "media_position_updated_at": "2026-12-11T10:00:00.000Z"
        });
        assert_eq!(completed(json!({ "media_position": 0 })), pair);
        assert_eq!(
            completed(json!({ "media_position_updated_at": "2026-12-11T10:00:00.000Z" })),
            pair
        );
        assert_eq!(completed(pair.clone()), pair);
        assert_eq!(completed(json!({ "volume": 20 })), json!({ "volume": 20 }));

        // An entity without a time, and another entity type.
        let mut changed = map(json!({ "media_position": 5 }));
        keep_pair(
            MEDIA_PLAYER,
            &mut changed,
            &map(json!({ "media_position": 5 })),
        );
        assert_eq!(Value::from(changed.clone()), json!({ "media_position": 5 }));
        keep_pair("light", &mut changed, &all);
        assert_eq!(Value::from(changed), json!({ "media_position": 5 }));
    }

    #[test]
    fn timestamps_of_rfc_3339_are_read() {
        let millis = |text: &str| {
            parse_timestamp(text).map(|time| time.duration_since(UNIX_EPOCH).unwrap().as_millis())
        };
        assert_eq!(millis("2026-12-12T10:00:00.250Z"), Some(u128::from(T0)));
        assert_eq!(millis("2026-12-12T11:00:00.25+01:00"), Some(u128::from(T0)));
        assert_eq!(
            millis("2026-12-12t09:30:00.250999-00:30"),
            Some(u128::from(T0))
        );
        assert_eq!(millis("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(millis("2024-02-29 23:59:60Z"), Some(1_709_251_199_000));
        for text in [
            "",
            "now",
            "2026-12-12",
            "2026-12-12T10:00:00",
            "2026-12-12T10:00:00.Z",
            "2026-13-12T10:00:00Z",
            "2026-12-12T24:00:00Z",
            "2026-12-12T10:00:00+0100",
            "1969-12-31T23:59:59Z",
            "2026-12-12T10:00:00Zx",
        ] {
            assert_eq!(millis(text), None, "{text}");
        }
        // What the library writes, it reads.
        let now = SystemTime::UNIX_EPOCH + Duration::from_millis(T0);
        assert_eq!(parse_timestamp(&timestamp(now)), Some(now));
    }

    #[test]
    fn timestamps_are_utc_with_milliseconds() {
        let at = |millis: u64| timestamp(UNIX_EPOCH + Duration::from_millis(millis));
        assert_eq!(at(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(at(951_782_399_999), "2000-02-28T23:59:59.999Z");
        assert_eq!(at(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(at(1_709_251_199_000), "2024-02-29T23:59:59.000Z");
        assert_eq!(at(1_709_251_200_000), "2024-03-01T00:00:00.000Z");
        assert_eq!(at(1_742_283_000_000), "2025-03-18T07:30:00.000Z");
        assert_eq!(at(4_102_444_800_000), "2100-01-01T00:00:00.000Z");
        assert_eq!(
            timestamp(UNIX_EPOCH - Duration::from_secs(1)),
            "1970-01-01T00:00:00.000Z"
        );
    }
}
