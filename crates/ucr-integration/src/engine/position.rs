//! The position in the media of a media player.
//!
//! A Remote counts the position of a media player that plays on by itself, from the last
//! `media_position` it received. A position the library kept and sends later is therefore
//! counted on by the time that passed since the driver reported it.
//!
//! This is the one place of the engine that knows attributes of an entity type.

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
    /// For time spans.
    pub(crate) instant: Instant,
    /// For timestamps.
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

/// Whether a change of these attributes of an entity says where its media is now: the
/// position starts to count from here.
pub(crate) fn reported(entity_type: &str, changed: &Map<String, Value>) -> bool {
    entity_type == MEDIA_PLAYER
        && [STATE, POSITION, UPDATED_AT]
            .iter()
            .any(|name| changed.contains_key(*name))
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
    let has = |name: &str| changed.contains_key(name);
    if has(POSITION) == has(UPDATED_AT) {
        return;
    }
    if let (Some(position), Some(updated_at)) =
        (attributes.get(POSITION), attributes.get(UPDATED_AT))
    {
        changed.insert(POSITION.to_owned(), position.clone());
        changed.insert(UPDATED_AT.to_owned(), updated_at.clone());
    }
}

/// Counts the position in attributes that are about to be sent on to now, if the entity
/// plays. `reported` is when the position was right.
pub(crate) fn count_on(
    entity_type: &str,
    attributes: &mut Map<String, Value>,
    reported: Option<Instant>,
    now: Now,
) {
    if entity_type != MEDIA_PLAYER || attributes.get(STATE).and_then(Value::as_str) != Some(PLAYING)
    {
        return;
    }
    let (Some(position), Some(reported)) =
        (attributes.get(POSITION).and_then(Value::as_u64), reported)
    else {
        return;
    };
    let elapsed = now.instant.saturating_duration_since(reported).as_secs();
    if elapsed == 0 {
        return;
    }
    let mut position = position.saturating_add(elapsed);
    let duration = attributes.get(DURATION).and_then(Value::as_u64);
    if let Some(duration) = duration.filter(|duration| *duration > 0) {
        position = position.min(duration);
    }
    attributes.insert(POSITION.to_owned(), position.into());
    if attributes.contains_key(UPDATED_AT) {
        attributes.insert(UPDATED_AT.to_owned(), timestamp(now.wall).into());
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
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60,
        since_epoch.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn map(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    /// The attributes as they are sent `seconds` after they were reported.
    fn after(seconds: u64, attributes: Value) -> Value {
        let reported = Instant::now();
        let now = Now {
            instant: reported + Duration::from_secs(seconds),
            wall: UNIX_EPOCH + Duration::from_millis(1_797_069_600_250),
        };
        let mut attributes = map(attributes);
        count_on(MEDIA_PLAYER, &mut attributes, Some(reported), now);
        attributes.into()
    }

    #[test]
    fn a_position_is_counted_on_while_the_media_plays() {
        assert_eq!(
            after(60, json!({ "state": "PLAYING", "media_position": 100 })),
            json!({ "state": "PLAYING", "media_position": 160 })
        );
        // Up to the duration, if there is one.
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
        assert_eq!(after(0, playing.clone()), playing);
        let now = Now::read();
        let later = Now {
            instant: now.instant + Duration::from_secs(60),
            ..now
        };
        let mut attributes = map(playing.clone());
        count_on("light", &mut attributes, Some(now.instant), later);
        count_on(MEDIA_PLAYER, &mut attributes, None, later);
        // A report that is ahead of the time.
        count_on(MEDIA_PLAYER, &mut attributes, Some(later.instant), now);
        assert_eq!(Value::from(attributes), playing);
    }

    #[test]
    fn a_position_that_is_counted_on_has_the_time_of_the_send() {
        let sent = after(
            60,
            json!({
                "state": "PLAYING", "media_position": 100,
                "media_position_updated_at": "2026-12-11T09:59:00.000Z"
            }),
        );
        assert_eq!(sent["media_position"], 160);
        assert_eq!(
            sent["media_position_updated_at"],
            "2026-12-12T10:00:00.250Z"
        );
        // A position that is not counted on keeps its time.
        let paused = json!({
            "state": "PAUSED", "media_position": 100,
            "media_position_updated_at": "2026-12-11T09:59:00.000Z"
        });
        assert_eq!(after(60, paused.clone()), paused);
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
    fn a_change_of_the_state_or_the_position_is_a_report() {
        let changed = |value: Value| reported(MEDIA_PLAYER, &map(value));
        assert!(changed(json!({ "state": "PLAYING" })));
        assert!(changed(json!({ "media_position": 1 })));
        assert!(changed(json!({ "media_position_updated_at": "now" })));
        assert!(!changed(json!({ "volume": 1 })));
        assert!(!reported("light", &map(json!({ "state": "ON" }))));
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
