//! The position in the media of a media player.
//!
//! A Remote shows the position of a media player that plays as `media_position` plus the time
//! since `media_position_updated_at`. The library keeps both as the driver reported them and
//! sends them together; it adds only a missing time to a new position.
//!
//! This is the one place of the engine that knows attributes of an entity type.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

const MEDIA_PLAYER: &str = "media_player";
const POSITION: &str = "media_position";
const UPDATED_AT: &str = "media_position_updated_at";
const STATE: &str = "state";

/// Adds the time `now` as `media_position_updated_at` to an update of a media player that
/// changes the position or the state and has a position without a time, so that a Remote
/// does not take the position for one of the time it has: a player that resumes at the
/// position where it paused counts from now, not from the pause. `update` is what the driver
/// reports, `kept` the attributes the entity has so far.
pub(crate) fn stamp(
    entity_type: &str,
    update: &mut Map<String, Value>,
    kept: &Map<String, Value>,
    now: SystemTime,
) {
    if entity_type != MEDIA_PLAYER || update.contains_key(UPDATED_AT) {
        return;
    }
    let Some(position) = update.get(POSITION).filter(|position| position.is_number()) else {
        return;
    };
    let state_changed = update
        .get(STATE)
        .is_some_and(|state| kept.get(STATE) != Some(state));
    if kept.get(POSITION) != Some(position) || state_changed {
        update.insert(UPDATED_AT.to_owned(), timestamp(now).into());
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

/// The time as UTC in ISO 8601 with milliseconds, such as `2026-12-11T10:00:00.000Z`. A time
/// before 1970 is given as 1970.
pub(crate) fn timestamp(time: SystemTime) -> String {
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

    #[test]
    fn a_new_position_without_its_time_gets_the_time_of_now() {
        // 2026-12-12T10:00:00.250Z.
        let now = UNIX_EPOCH + Duration::from_millis(1_797_069_600_250);
        let kept = map(json!({
            "state": "PAUSED", "media_position": 100,
            "media_position_updated_at": "2026-12-12T09:00:00.000Z"
        }));
        let stamped = |entity_type: &str, update: Value| {
            let mut update = map(update);
            stamp(entity_type, &mut update, &kept, now);
            Value::from(update)
        };
        assert_eq!(
            stamped(MEDIA_PLAYER, json!({ "media_position": 0 })),
            json!({ "media_position": 0, "media_position_updated_at": "2026-12-12T10:00:00.250Z" })
        );
        // Resumed where it paused: the same position, counted from now.
        assert_eq!(
            stamped(
                MEDIA_PLAYER,
                json!({ "state": "PLAYING", "media_position": 100 })
            ),
            json!({
                "state": "PLAYING", "media_position": 100,
                "media_position_updated_at": "2026-12-12T10:00:00.250Z"
            })
        );
        // A position with a time, the same position with the same state or with another
        // attribute, no number, no position, another type.
        for update in [
            json!({ "media_position": 0, "media_position_updated_at": "2026-12-12T09:59:00.000Z" }),
            json!({ "state": "PLAYING", "media_position": 100, "media_position_updated_at": "2026-12-12T09:59:00.000Z" }),
            json!({ "media_position": 100, "volume": 20 }),
            json!({ "state": "PAUSED", "media_position": 100 }),
            json!({ "media_position": null }),
            json!({ "state": "PLAYING" }),
        ] {
            assert_eq!(stamped(MEDIA_PLAYER, update.clone()), update);
        }
        let other = json!({ "media_position": 0 });
        assert_eq!(stamped("light", other.clone()), other);
        // The first position of an entity.
        let mut first = map(json!({ "media_position": 0 }));
        stamp(MEDIA_PLAYER, &mut first, &Map::new(), now);
        assert!(first.contains_key(UPDATED_AT));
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
