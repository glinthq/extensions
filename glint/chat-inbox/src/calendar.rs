//! Glint gives the current local offset, not a time zone. Keep the chosen
//! morning in local time so an offset change can move the next wake-up.
use crate::words::Words;
use chrono::{DateTime, Datelike, Days, NaiveDate};
use serde_json::{Value, json};

const DAY: i64 = 86_400_000;

#[derive(Copy, Clone)]
pub struct Clock {
    pub now: i64,
    offset: i64,
    today: NaiveDate,
    pub words: Words,
}

#[derive(Clone)]
pub struct Deadline {
    pub date: NaiveDate,
    pub overdue: bool,
    pub label: String,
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

    pub fn date(self, date: NaiveDate) -> String {
        let pattern = self
            .words
            .pick(["%b %-d", "%d.%m", "%d/%m", "%-m월 %-d일", "%-m/%-d"]);
        date.format(pattern).to_string()
    }

    pub fn age(self, at: Option<i64>) -> String {
        let Some(at) = at else { return String::new() };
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

    pub fn mornings(self) -> Vec<(i64, Value)> {
        let days = 7 - i64::from(self.today.weekday().num_days_from_monday());
        let morning = self
            .now
            .saturating_add(self.offset)
            .div_euclid(DAY)
            .saturating_mul(DAY)
            .saturating_add(9 * 3600000);
        let w = self.words;
        let mut choices = Vec::new();
        for (label, after) in [(w.tomorrow(), 1), (w.monday(), days), (w.week(), 7)] {
            let local = morning.saturating_add(after * DAY);
            if !choices.iter().any(|(at, _)| *at == local) {
                let caption = format!("{} · {} 09:00", label, self.date(local_date(local)));
                choices.push((local, json!({"id":local.to_string(),"label":caption})));
            }
        }
        choices
    }

    pub fn chosen_morning(self, option: &str) -> Option<i64> {
        let local = option.parse::<i64>().ok()?;
        let delta = self.utc(local).checked_sub(self.now)?;
        (delta > 0 && delta <= 8 * DAY && local.rem_euclid(DAY) == 9 * 3600000).then_some(local)
    }

    pub fn deadline(self, text: &str, since: Option<i64>) -> Option<Deadline> {
        let fresh = since.is_some_and(|t| self.now.saturating_sub(t) <= 2 * DAY);
        let lower = text.to_lowercase().replace('’', "'");
        let tokens: Vec<_> = lower
            .split(|c: char| !c.is_alphanumeric() && !matches!(c, '/' | '-' | '\''))
            .filter(|s| !s.is_empty())
            .collect();
        for (i, token) in tokens.iter().enumerate() {
            if fresh && let Some((days, label)) = self.relative(&tokens[i..]) {
                return Some(Deadline {
                    date: self.today.checked_add_days(Days::new(days))?,
                    overdue: false,
                    label: label.into(),
                });
            }
            if !token.starts_with(|c: char| c.is_ascii_digit()) && month(token).is_none() {
                continue;
            }
            let Some((day, month, year)) = absolute(&tokens[i..]) else {
                continue;
            };
            let mut date = NaiveDate::from_ymd_opt(year.unwrap_or(self.today.year()), month, day);
            if year.is_none() && date.is_some_and(|d| (self.today - d).num_days() >= 180) {
                date = NaiveDate::from_ymd_opt(self.today.year() + 1, month, day);
            }
            let Some(date) = date else { continue };
            if date <= self.today && !cue(&tokens[..i]) {
                continue;
            }
            let overdue = date < self.today;
            let label = if overdue {
                format!("{} {}", self.words.overdue(), self.date(date))
            } else if date == self.today {
                self.words.today().into()
            } else {
                self.date(date)
            };
            return Some(Deadline {
                date,
                overdue,
                label,
            });
        }
        None
    }

    fn relative(self, tokens: &[&str]) -> Option<(u64, &'static str)> {
        let w = self.words;
        let token = *tokens.first()?;
        match token {
            "today" | "aujourd'hui" | "сегодня" => return Some((0, w.today())),
            "tonight" => return Some((0, w.tonight())),
            "ce" if tokens.get(1) == Some(&"soir") => return Some((0, w.tonight())),
            "tomorrow" | "demain" | "завтра" => return Some((1, w.tomorrow())),
            _ => {}
        }
        let weekdays = [
            ["Monday", "Понедельник", "Lundi", "월요일", "星期一"],
            ["Tuesday", "Вторник", "Mardi", "화요일", "星期二"],
            ["Wednesday", "Среда", "Mercredi", "수요일", "星期三"],
            ["Thursday", "Четверг", "Jeudi", "목요일", "星期四"],
            ["Friday", "Пятница", "Vendredi", "금요일", "星期五"],
            ["Saturday", "Суббота", "Samedi", "토요일", "星期六"],
            ["Sunday", "Воскресенье", "Dimanche", "일요일", "星期日"],
        ];
        let day: usize = match token {
            "monday" | "lundi" | "понедельник" => 0,
            "tuesday" | "mardi" | "вторник" => 1,
            "wednesday" | "mercredi" | "среда" | "среду" => 2,
            "thursday" | "jeudi" | "четверг" => 3,
            "friday" | "vendredi" | "пятница" | "пятницу" => 4,
            "saturday" | "samedi" | "суббота" | "субботу" => 5,
            "sunday" | "dimanche" | "воскресенье" => 6,
            _ => return None,
        };
        Some((
            (u64::try_from(day).ok()? + 7 - u64::from(self.today.weekday().num_days_from_monday()))
                % 7,
            w.pick(weekdays[day]),
        ))
    }
}

fn cue(before: &[&str]) -> bool {
    let before = match before {
        [rest @ .., "le" | "au" | "du" | "the" | "on"] => rest,
        _ => before,
    };
    matches!(
        before,
        [
            ..,
            "by" | "before"
                | "due"
                | "until"
                | "deadline"
                | "avant"
                | "d'ici"
                | "pour"
                | "échéance"
                | "echeance"
                | "l'échéance"
                | "до"
                | "к"
                | "дедлайн"
                | "срок"
        ] | [.., "no", "later", "than"]
            | [.., "au", "plus", "tard"]
            | [.., "не", "позднее"]
    )
}

fn month(word: &str) -> Option<u32> {
    Some(match word {
        "jan" | "january" | "janvier" | "января" => 1,
        "feb" | "february" | "février" | "fevrier" | "февраля" => 2,
        "mar" | "march" | "mars" | "марта" => 3,
        "apr" | "april" | "avril" | "апреля" => 4,
        "may" | "mai" | "мая" => 5,
        "jun" | "june" | "juin" | "июня" => 6,
        "jul" | "july" | "juillet" | "июля" => 7,
        "aug" | "august" | "août" | "aout" | "августа" => 8,
        "sep" | "sept" | "september" | "septembre" | "сентября" => 9,
        "oct" | "october" | "octobre" | "октября" => 10,
        "nov" | "november" | "novembre" | "ноября" => 11,
        "dec" | "december" | "décembre" | "decembre" | "декабря" => 12,
        _ => return None,
    })
}

fn ordinal(text: &str) -> Option<u32> {
    let day = ["st", "nd", "rd", "th", "er"]
        .iter()
        .find_map(|suffix| text.strip_suffix(suffix))
        .unwrap_or(text);
    (day.len() <= 2).then(|| day.parse().ok())?
}

fn absolute(tokens: &[&str]) -> Option<(u32, u32, Option<i32>)> {
    let first = *tokens.first()?;
    if first.contains('/') {
        let mut parts = first.split('/');
        let day = parts.next()?;
        let month = parts.next()?;
        let year = match parts.next() {
            None => None,
            Some(y) if y.len() == 2 => Some(2000 + y.parse::<i32>().ok()?),
            Some(y) if y.len() == 4 => Some(y.parse().ok()?),
            _ => return None,
        };
        if day.len() > 2 || month.len() > 2 || parts.next().is_some() {
            return None;
        }
        return Some((day.parse().ok()?, month.parse().ok()?, year));
    }
    if first.len() == 10
        && let Ok(date) = NaiveDate::parse_from_str(first, "%Y-%m-%d")
    {
        return Some((date.day(), date.month(), Some(date.year())));
    }
    let second = *tokens.get(1)?;
    let (day, m, tail) = if let Some(m) = month(first) {
        (ordinal(second)?, m, 2)
    } else if second == "of" {
        (ordinal(first)?, month(tokens.get(2)?)?, 3)
    } else {
        (ordinal(first)?, month(second)?, 2)
    };
    let year = tokens
        .get(tail)
        .filter(|s| s.len() == 4)
        .and_then(|s| s.parse().ok());
    Some((day, m, year))
}
