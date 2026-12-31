//! Glint gives the current local offset, not a time zone. Keep the chosen
//! morning in local time so an offset change can move the next wake-up.
use crate::words::Words;
use chrono::{DateTime, Datelike, NaiveDate};
use serde_json::{Value, json};

const DAY: i64 = 86_400_000;

#[derive(Copy, Clone)]
pub struct Clock {
    pub now: i64,
    offset: i64,
    today: NaiveDate,
    pub words: Words,
}

fn local_date(ms: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .date_naive()
}

impl Clock {
    pub fn new(now: i64, offset_seconds: i32, words: Words) -> Self {
        let offset = i64::from(offset_seconds) * 1000;
        Self {
            now,
            offset,
            today: local_date(now.saturating_add(offset)),
            words,
        }
    }

    pub fn utc(self, local: i64) -> i64 {
        local.saturating_sub(self.offset)
    }

    fn date(self, date: NaiveDate) -> String {
        let pattern = self
            .words
            .pick(["%b %-d", "%d.%m", "%d/%m", "%-m월 %-d일", "%-m/%-d"]);
        date.format(pattern).to_string()
    }

    pub fn age(self, at: i64) -> String {
        let age = self.now.saturating_sub(at).max(0);
        let w = self.words;
        if age < 3600000 {
            format!("{}{}", (age / 60000).max(1), w.minute())
        } else if age < DAY {
            format!("{}{}", age / 3600000, w.hour())
        } else if age < 7 * DAY {
            format!("{}{}", age / DAY, w.day())
        } else {
            self.date(local_date(at.saturating_add(self.offset)))
        }
    }

    pub fn wake_label(self, local: i64) -> String {
        let date = local_date(local);
        if self.today.succ_opt() == Some(date) {
            self.words.tomorrow().into()
        } else if date == self.today {
            self.words.today().into()
        } else {
            self.date(date)
        }
    }

    /// The mornings a decision can be set aside until, as the choices of a
    /// menu. The first one is tomorrow and has a key of its own.
    pub fn mornings(self) -> Vec<Value> {
        let days = 7 - i64::from(self.today.weekday().num_days_from_monday());
        let morning = self
            .now
            .saturating_add(self.offset)
            .div_euclid(DAY)
            .saturating_mul(DAY)
            .saturating_add(9 * 3600000);
        let w = self.words;
        let mut offered = Vec::new();
        let mut choices = Vec::new();
        for (label, after) in [(w.tomorrow(), 1), (w.monday(), days), (w.week(), 7)] {
            let local = morning.saturating_add(after * DAY);
            if offered.contains(&local) {
                continue;
            }
            offered.push(local);
            let caption = format!("{label} · {} 09:00", self.date(local_date(local)));
            let mut choice = json!({"id":local.to_string(),"label":caption});
            if after == 1 {
                choice["key"] = json!("r");
            }
            choices.push(choice);
        }
        choices
    }

    pub fn chosen_morning(self, option: &str) -> Option<i64> {
        let local = option.parse::<i64>().ok()?;
        let delta = self.utc(local).checked_sub(self.now)?;
        (delta > 0 && delta <= 8 * DAY && local.rem_euclid(DAY) == 9 * 3600000).then_some(local)
    }
}
