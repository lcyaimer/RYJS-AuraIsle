use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::secure_store::{protect, unprotect};
use crate::sub_island;

/// A reminder that came due while the app was closed still rings for this
/// long after its scheduled time. Past this window it is presented as a
/// "missed" notice with a single acknowledgement button instead.
const MISSED_AFTER_MS: i64 = 12 * 60 * 60 * 1000;
const ALERT_REPEAT_MS: i64 = 6_000;
const MAX_SNOOZE_MINUTES: u32 = 12 * 60;
const MAX_TITLE_CHARS: usize = 100;
const MAX_NOTE_CHARS: usize = 1_000;
/// Enough days to find the latest occurrence of a monthly reminder.
const RECURRING_LOOKBACK_DAYS: i64 = 62;

static ID_SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

fn system_time_ms() -> i64 {
    now_ms()
}

fn default_weekday() -> u32 {
    1
}

fn default_level() -> String {
    "normal".to_string()
}

fn default_snooze() -> u32 {
    5
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_level")]
    pub level: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub sound: bool,
    #[serde(default = "default_snooze")]
    pub snooze_minutes: u32,
    #[serde(default)]
    pub time_minutes: u32,
    #[serde(default = "default_weekday")]
    pub weekday: u32,
    #[serde(default)]
    pub day: u32,
    #[serde(default)]
    pub at_ms: Option<i64>,
    #[serde(default)]
    pub ends_at: Option<i64>,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub last_fired_at: Option<i64>,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub snooze_until: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActiveAlert {
    reminder_id: String,
    started_at: i64,
    occurrence_at: i64,
    #[serde(default)]
    snoozed: bool,
    /// The occurrence was more than 12 hours old when the app picked it up.
    #[serde(default)]
    missed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoreData {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    reminders: Vec<Reminder>,
    #[serde(default)]
    active_alert: Option<ActiveAlert>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderInput {
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_level")]
    pub level: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub sound: bool,
    #[serde(default = "default_snooze")]
    pub snooze_minutes: u32,
    #[serde(default)]
    pub time_minutes: u32,
    #[serde(default = "default_weekday")]
    pub weekday: u32,
    #[serde(default)]
    pub day: u32,
    #[serde(default)]
    pub at_ms: Option<i64>,
    #[serde(default)]
    pub ends_at: Option<i64>,
    #[serde(default)]
    pub duration_ms: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderView {
    #[serde(flatten)]
    pub reminder: Reminder,
    pub status: String,
    pub next_fire_at: Option<i64>,
    pub today_at: Option<i64>,
    pub week_at: Option<i64>,
    pub month_at: Option<i64>,
    pub remaining_ms: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSnapshot {
    pub items: Vec<ReminderView>,
    pub active_alert_id: Option<String>,
    pub alert_started_at: Option<i64>,
    pub alert_occurrence_at: Option<i64>,
    pub active_alert_missed: bool,
    pub server_now: i64,
    pub encrypted: bool,
    pub storage_path: String,
    pub storage_error: Option<String>,
}

pub struct ReminderState {
    data: Mutex<StoreData>,
    path: Option<PathBuf>,
    load_error: Mutex<Option<String>>,
    sound_enabled: AtomicBool,
}

impl ReminderState {
    pub fn load(app: &AppHandle) -> Self {
        let path = app
            .path()
            .app_data_dir()
            .ok()
            .map(|dir| dir.join("reminders.dat"));
        let mut load_error = None;
        let mut data = StoreData::default();
        if let Some(ref file) = path {
            let source = if file.exists() {
                Some(file.clone())
            } else {
                let tmp = file.with_extension("dat.tmp");
                if tmp.exists() {
                    Some(tmp)
                } else {
                    None
                }
            };
            if let Some(file) = source {
                match fs::read(&file)
                    .map_err(|error| format!("无法读取提醒数据：{error}"))
                    .and_then(|bytes| unprotect(&bytes))
                    .and_then(|bytes| {
                        serde_json::from_slice::<StoreData>(&bytes)
                            .map_err(|error| format!("提醒数据格式无效：{error}"))
                    }) {
                    Ok(mut loaded) => {
                        if loaded.active_alert.is_some() {
                            loaded.active_alert = loaded.active_alert.filter(|alert| {
                                loaded.reminders.iter().any(|reminder| {
                                    reminder.id == alert.reminder_id && !reminder.completed
                                })
                            });
                        }
                        data = loaded;
                    }
                    Err(error) => {
                        load_error = Some(error);
                    }
                }
            }
        }
        Self {
            data: Mutex::new(data),
            path,
            load_error: Mutex::new(load_error),
            sound_enabled: AtomicBool::new(true),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StoreData> {
        self.data
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_error(&self, error: Option<String>) {
        *self
            .load_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = error;
    }

    fn persist(&self, data: &StoreData) -> Result<(), String> {
        let Some(ref path) = self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|error| format!("无法创建提醒数据目录：{error}"))?;
        }
        let json =
            serde_json::to_vec(data).map_err(|error| format!("提醒数据序列化失败：{error}"))?;
        let bytes = protect(&json)?;
        let tmp = path.with_extension("dat.tmp");
        fs::write(&tmp, &bytes).map_err(|error| format!("无法写入提醒数据：{error}"))?;
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(&tmp, path).map_err(|error| format!("无法保存提醒数据：{error}"))
    }

    fn persist_locked(&self, data: &StoreData) {
        if let Err(error) = self.persist(data) {
            self.set_error(Some(error));
        } else {
            self.set_error(None);
        }
    }

    fn snapshot(&self) -> ReminderSnapshot {
        let data = self.lock();
        let now = system_time_ms();
        let active = data.active_alert.clone();
        let (active_id, started_at, occurrence_at) = active
            .as_ref()
            .map(|alert| {
                (
                    Some(alert.reminder_id.clone()),
                    Some(alert.started_at),
                    Some(alert.occurrence_at),
                )
            })
            .unwrap_or((None, None, None));
        let active_missed = active.as_ref().map(|alert| alert.missed).unwrap_or(false);
        let mut items: Vec<ReminderView> = data
            .reminders
            .iter()
            .map(|reminder| make_view(reminder, active.as_ref(), now))
            .collect();
        items.sort_by(|left, right| {
            status_rank(&left.status)
                .cmp(&status_rank(&right.status))
                .then_with(|| {
                    left.next_fire_at
                        .unwrap_or(i64::MAX)
                        .cmp(&right.next_fire_at.unwrap_or(i64::MAX))
                })
                .then_with(|| left.reminder.title.cmp(&right.reminder.title))
        });
        let encrypted = cfg!(windows);
        let storage_path = self
            .path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let error = self
            .load_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        ReminderSnapshot {
            items,
            active_alert_id: active_id,
            alert_started_at: started_at,
            alert_occurrence_at: occurrence_at,
            active_alert_missed: active_missed,
            server_now: now,
            encrypted,
            storage_path,
            storage_error: error,
        }
    }

    fn sound_enabled(&self) -> bool {
        self.sound_enabled.load(Ordering::SeqCst)
    }
}

fn status_rank(status: &str) -> u8 {
    match status {
        "ringing" => 0,
        "snoozed" => 1,
        "running" => 2,
        "idle" => 3,
        "completed" => 4,
        _ => 5,
    }
}

fn valid_kind(kind: &str) -> bool {
    matches!(
        kind,
        "countdown" | "daily" | "weekly" | "monthly" | "custom"
    )
}

fn valid_level(level: &str) -> bool {
    matches!(level, "normal" | "important" | "critical")
}

fn normalized_title(value: &str) -> String {
    value.trim().chars().take(MAX_TITLE_CHARS).collect()
}

fn normalized_note(value: &str) -> String {
    value.trim().chars().take(MAX_NOTE_CHARS).collect()
}

fn local_from_ms(ms: i64) -> DateTime<Local> {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Local::now)
}

fn date_at_minutes(date: NaiveDate, minutes: u32) -> Option<DateTime<Local>> {
    if minutes >= 24 * 60 {
        return None;
    }
    let naive = date.and_hms_opt(minutes / 60, minutes % 60, 0)?;
    Local
        .from_local_datetime(&naive)
        .single()
        .or_else(|| Local.from_local_datetime(&naive).earliest())
}

fn days_in_month(year: i32, month: u32) -> Option<u32> {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let first_next = NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
    Some(first_next.pred_opt()?.day())
}

fn occurs_on_date(reminder: &Reminder, date: NaiveDate) -> Option<DateTime<Local>> {
    match reminder.kind.as_str() {
        "daily" => date_at_minutes(date, reminder.time_minutes),
        "weekly" => {
            if date.weekday().number_from_monday() == reminder.weekday {
                date_at_minutes(date, reminder.time_minutes)
            } else {
                None
            }
        }
        "monthly" => {
            let total = days_in_month(date.year(), date.month())?;
            let matches = if reminder.day == 0 {
                date.day() == total
            } else {
                reminder.day <= total && date.day() == reminder.day
            };
            if matches {
                date_at_minutes(date, reminder.time_minutes)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn next_occurrence(reminder: &Reminder, after: DateTime<Local>) -> Option<DateTime<Local>> {
    if !reminder.enabled {
        return None;
    }
    match reminder.kind.as_str() {
        "countdown" => {
            if reminder.completed {
                None
            } else {
                reminder.ends_at.map(local_from_ms)
            }
        }
        "custom" => {
            if reminder.completed {
                None
            } else {
                reminder.at_ms.map(local_from_ms)
            }
        }
        _ => {
            let mut date = after.date_naive();
            for _ in 0..400 {
                if let Some(occurrence) = occurs_on_date(reminder, date) {
                    if occurrence > after {
                        return Some(occurrence);
                    }
                }
                date = date.succ_opt()?;
            }
            None
        }
    }
}

/// The most recent scheduled occurrence at or before `now`. This is what lets
/// the app catch up after starting later in the day: the occurrence may be
/// several hours old, and the caller decides whether it still rings or becomes
/// a missed notice.
fn latest_occurrence(reminder: &Reminder, now: DateTime<Local>) -> Option<DateTime<Local>> {
    if !reminder.enabled || reminder.completed {
        return None;
    }
    let now_ms = now.timestamp_millis();
    match reminder.kind.as_str() {
        "countdown" => reminder
            .ends_at
            .map(local_from_ms)
            .filter(|occurrence| occurrence.timestamp_millis() <= now_ms),
        "custom" => reminder
            .at_ms
            .map(local_from_ms)
            .filter(|occurrence| occurrence.timestamp_millis() <= now_ms),
        _ => {
            let mut date = now.date_naive();
            for _ in 0..=RECURRING_LOOKBACK_DAYS {
                if let Some(occurrence) = occurs_on_date(reminder, date) {
                    if occurrence.timestamp_millis() <= now_ms {
                        return Some(occurrence);
                    }
                }
                date = date.pred_opt()?;
            }
            None
        }
    }
}

fn first_occurrence_between(
    reminder: &Reminder,
    start: DateTime<Local>,
    end: DateTime<Local>,
) -> Option<i64> {
    match reminder.kind.as_str() {
        "countdown" => reminder
            .ends_at
            .filter(|value| *value >= start.timestamp_millis() && *value < end.timestamp_millis()),
        "custom" => reminder
            .at_ms
            .filter(|value| *value >= start.timestamp_millis() && *value < end.timestamp_millis()),
        _ => {
            if !reminder.enabled {
                return None;
            }
            let mut date = start.date_naive();
            while date < end.date_naive() {
                if let Some(occurrence) = occurs_on_date(reminder, date) {
                    let millis = occurrence.timestamp_millis();
                    if millis >= start.timestamp_millis() && millis < end.timestamp_millis() {
                        return Some(millis);
                    }
                }
                date = date.succ_opt()?;
            }
            None
        }
    }
}

fn today_occurrence(reminder: &Reminder, now: DateTime<Local>) -> Option<i64> {
    match reminder.kind.as_str() {
        "countdown" => reminder
            .ends_at
            .filter(|value| local_from_ms(*value).date_naive() == now.date_naive()),
        "custom" => reminder
            .at_ms
            .filter(|value| local_from_ms(*value).date_naive() == now.date_naive()),
        _ => {
            if !reminder.enabled {
                return None;
            }
            occurs_on_date(reminder, now.date_naive()).map(|date| date.timestamp_millis())
        }
    }
}

fn week_bounds(now: DateTime<Local>) -> (DateTime<Local>, DateTime<Local>) {
    let days_from_monday = now.weekday().num_days_from_monday() as i64;
    let monday = (now - chrono::Duration::days(days_from_monday))
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap_or_else(|| now.naive_local());
    let start = Local
        .from_local_datetime(&monday)
        .single()
        .or_else(|| Local.from_local_datetime(&monday).earliest())
        .unwrap_or(now);
    let end_naive = monday + chrono::Duration::days(7);
    let end = Local
        .from_local_datetime(&end_naive)
        .single()
        .or_else(|| Local.from_local_datetime(&end_naive).earliest())
        .unwrap_or(start + chrono::Duration::days(7));
    (start, end)
}

fn month_bounds(now: DateTime<Local>) -> (DateTime<Local>, DateTime<Local>) {
    let first = NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap_or_else(|| now.naive_local());
    let (next_year, next_month) = if now.month() == 12 {
        (now.year() + 1, 1)
    } else {
        (now.year(), now.month() + 1)
    };
    let next = NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap_or(first + chrono::Duration::days(31));
    let start = Local
        .from_local_datetime(&first)
        .single()
        .or_else(|| Local.from_local_datetime(&first).earliest())
        .unwrap_or(now);
    let end = Local
        .from_local_datetime(&next)
        .single()
        .or_else(|| Local.from_local_datetime(&next).earliest())
        .unwrap_or(start + chrono::Duration::days(31));
    (start, end)
}

fn make_view(reminder: &Reminder, active: Option<&ActiveAlert>, now: i64) -> ReminderView {
    let now_dt = local_from_ms(now);
    let ringing = active
        .map(|alert| alert.reminder_id == reminder.id)
        .unwrap_or(false);
    let snoozed = reminder
        .snooze_until
        .map(|until| until > now)
        .unwrap_or(false);
    let status = if ringing {
        "ringing"
    } else if snoozed {
        "snoozed"
    } else if reminder.completed {
        "completed"
    } else if !reminder.enabled {
        "off"
    } else if reminder.kind == "countdown"
        && reminder.ends_at.map(|ends| ends > now).unwrap_or(false)
    {
        "running"
    } else {
        "idle"
    };
    let next_fire_at = if snoozed {
        reminder.snooze_until
    } else if reminder.completed || !reminder.enabled {
        None
    } else {
        match reminder.kind.as_str() {
            "countdown" => reminder.ends_at,
            "custom" => reminder.at_ms,
            _ => next_occurrence(reminder, now_dt).map(|date| date.timestamp_millis()),
        }
    };
    let remaining_ms = if reminder.kind == "countdown" {
        reminder.ends_at.map(|ends| ends - now)
    } else if snoozed {
        reminder.snooze_until.map(|until| until - now)
    } else {
        None
    };
    let today_at = today_occurrence(reminder, now_dt);
    let (week_start, week_end) = week_bounds(now_dt);
    let week_at = first_occurrence_between(reminder, week_start, week_end);
    let (month_start, month_end) = month_bounds(now_dt);
    let month_at = first_occurrence_between(reminder, month_start, month_end);
    ReminderView {
        reminder: reminder.clone(),
        status: status.to_string(),
        next_fire_at,
        today_at,
        week_at,
        month_at,
        remaining_ms,
    }
}

fn next_id() -> String {
    let sequence = ID_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    format!("rem-{}-{sequence}", now_ms())
}

fn normalize_input(input: ReminderInput, now: i64) -> Result<ReminderInput, String> {
    let kind = input.kind.trim().to_lowercase();
    if !valid_kind(&kind) {
        return Err("未知的提醒类型".to_string());
    }
    let title = normalized_title(&input.title);
    if title.is_empty() {
        return Err("请填写提醒标题".to_string());
    }
    let level = if valid_level(&input.level) {
        input.level
    } else {
        "normal".to_string()
    };
    let snooze_minutes = input.snooze_minutes.clamp(1, MAX_SNOOZE_MINUTES);
    let mut normalized = ReminderInput {
        kind,
        title,
        note: normalized_note(&input.note),
        level,
        enabled: input.enabled,
        sound: input.sound,
        snooze_minutes,
        time_minutes: input.time_minutes.min(24 * 60 - 1),
        weekday: input.weekday.clamp(1, 7),
        day: input.day.min(31),
        at_ms: input.at_ms,
        ends_at: input.ends_at,
        duration_ms: input.duration_ms,
    };
    match normalized.kind.as_str() {
        "countdown" => {
            let ends_at = normalized
                .ends_at
                .or_else(|| {
                    normalized
                        .duration_ms
                        .map(|duration| now.saturating_add(duration.max(1_000)))
                })
                .ok_or_else(|| "请设置倒计时结束时间".to_string())?;
            if ends_at <= now + 500 {
                return Err("倒计时结束时间必须晚于现在".to_string());
            }
            normalized.ends_at = Some(ends_at);
            normalized.duration_ms = Some(
                normalized
                    .duration_ms
                    .map(|duration| duration.clamp(1_000, 30 * 24 * 60 * 60 * 1000))
                    .unwrap_or_else(|| ends_at - now),
            );
            normalized.at_ms = None;
        }
        "custom" => {
            let at_ms = normalized
                .at_ms
                .ok_or_else(|| "请设置提醒时间".to_string())?;
            if at_ms <= now + 500 {
                return Err("提醒时间必须晚于现在".to_string());
            }
            normalized.at_ms = Some(at_ms);
            normalized.ends_at = None;
            normalized.duration_ms = None;
        }
        _ => {
            normalized.at_ms = None;
            normalized.ends_at = None;
            normalized.duration_ms = None;
        }
    }
    Ok(normalized)
}

fn apply_input(reminder: &mut Reminder, input: ReminderInput, now: i64) {
    reminder.kind = input.kind;
    reminder.title = input.title;
    reminder.note = input.note;
    reminder.level = input.level;
    reminder.enabled = input.enabled;
    reminder.sound = input.sound;
    reminder.snooze_minutes = input.snooze_minutes;
    reminder.time_minutes = input.time_minutes;
    reminder.weekday = input.weekday;
    reminder.day = input.day;
    reminder.at_ms = input.at_ms;
    reminder.ends_at = input.ends_at;
    reminder.duration_ms = input.duration_ms;
    reminder.updated_at = now;
    // Editing a recurring reminder (for example only its title) must not make
    // the occurrence from earlier today look unhandled and fire immediately.
    // One-shot reminders are explicitly reset so they can be scheduled again.
    if matches!(reminder.kind.as_str(), "countdown" | "custom") {
        reminder.completed = false;
        reminder.last_fired_at = None;
    }
    reminder.snooze_until = None;
}

fn emit_changed(app: &AppHandle) {
    let _ = app.emit("aura://reminders-changed", ());
}

fn emit_alert(app: &AppHandle, reminder: &Reminder) {
    let _ = app.emit(
        "aura://reminder-alert",
        json!({
            "id": reminder.id,
            "title": reminder.title,
            "level": reminder.level,
        }),
    );
    emit_changed(app);
}

fn level_rank(level: &str) -> u8 {
    match level {
        "critical" => 2,
        "important" => 1,
        _ => 0,
    }
}

fn pick_due(data: &mut StoreData, now: i64) -> Option<(usize, i64, bool, bool)> {
    if data.active_alert.is_some() {
        return None;
    }
    let now_dt = local_from_ms(now);
    let mut best: Option<(usize, i64, bool, bool, u8)> = None;
    for (index, reminder) in data.reminders.iter().enumerate() {
        if !reminder.enabled || reminder.completed {
            continue;
        }
        let mut candidate: Option<(i64, bool)> = None;
        if let Some(until) = reminder.snooze_until {
            if until <= now {
                candidate = Some((until, true));
            }
        } else if let Some(occurrence) = latest_occurrence(reminder, now_dt) {
            let at = occurrence.timestamp_millis();
            // A reminder created at 14:00 with a 01:00 schedule has not
            // "missed" today's 01:00 slot — it did not exist yet.
            let before_creation = at < reminder.created_at;
            let already_handled = reminder
                .last_fired_at
                .map(|last| at <= last)
                .unwrap_or(false);
            if !before_creation && !already_handled {
                candidate = Some((at, false));
            }
        }
        if let Some((at, snoozed)) = candidate {
            let missed = now.saturating_sub(at) > MISSED_AFTER_MS;
            let rank = level_rank(&reminder.level);
            let better = best
                .as_ref()
                .map(|(_, best_at, _, _, best_rank)| {
                    rank > *best_rank || (rank == *best_rank && at < *best_at)
                })
                .unwrap_or(true);
            if better {
                best = Some((index, at, snoozed, missed, rank));
            }
        }
    }
    best.map(|(index, at, snoozed, missed, _)| (index, at, snoozed, missed))
}

fn tick(app: &AppHandle, state: &ReminderState) {
    let now = system_time_ms();
    let mut triggered: Option<Reminder> = None;
    {
        let mut data = state.lock();
        let active_check = data
            .active_alert
            .as_ref()
            .map(|alert| (alert.reminder_id.clone(), alert.occurrence_at, alert.missed));
        if let Some((reminder_id, occurrence_at, missed)) = active_check {
            let still_valid = data
                .reminders
                .iter()
                .any(|reminder| reminder.id == reminder_id && !reminder.completed);
            if !still_valid {
                data.active_alert = None;
                state.persist_locked(&data);
            } else if !missed && now.saturating_sub(occurrence_at) > MISSED_AFTER_MS {
                // The app was suspended or closed while an alarm was ringing.
                // Do not keep an ancient alarm in the "ringing" state; turn it
                // into the "already missed" acknowledgement instead.
                if let Some(alert) = data.active_alert.as_mut() {
                    alert.missed = true;
                }
                state.persist_locked(&data);
                emit_changed(app);
            }
        }
        if data.active_alert.is_none() {
            if let Some((index, occurrence_at, snoozed, missed)) = pick_due(&mut data, now) {
                let reminder = &mut data.reminders[index];
                reminder.last_fired_at = Some(now);
                reminder.snooze_until = None;
                let alert = ActiveAlert {
                    reminder_id: reminder.id.clone(),
                    started_at: now,
                    occurrence_at,
                    snoozed,
                    missed,
                };
                let summary = reminder.clone();
                data.active_alert = Some(alert);
                state.persist_locked(&data);
                triggered = Some(summary);
            }
        }
    }
    if let Some(reminder) = triggered {
        crate::reveal_main_window(app);
        emit_alert(app, &reminder);
    }

    let data = state.lock();
    let active = data.active_alert.clone();
    let alert_reminder = active.as_ref().and_then(|alert| {
        data.reminders
            .iter()
            .find(|reminder| reminder.id == alert.reminder_id)
            .cloned()
    });
    let countdown = data
        .reminders
        .iter()
        .filter(|reminder| {
            reminder.kind == "countdown"
                && reminder.enabled
                && !reminder.completed
                && reminder.snooze_until.is_none()
                && reminder.ends_at.map(|ends| ends > now).unwrap_or(false)
        })
        .min_by_key(|reminder| reminder.ends_at.unwrap_or(i64::MAX))
        .cloned();
    drop(data);

    let sub_state = app.state::<sub_island::SubIslandState>();
    if let (Some(alert), Some(reminder)) = (active.as_ref(), alert_reminder.as_ref()) {
        // An alarm is a "must see" surface: if the island was hidden to the
        // tray while it is ringing, bring it back. Only the alert's own
        // snooze / complete buttons dismiss it.
        crate::reveal_main_window(app);
        let key = format!(
            "{}:{}:{}",
            alert.reminder_id, alert.started_at, alert.missed
        );
        let mut last_alert_key = LAST_ALERT_KEY.lock().unwrap_or_else(|p| p.into_inner());
        let needs_present = *last_alert_key != key || !sub_state.is_visible();
        if needs_present {
            let payload = json!({
                "kind": if alert.missed { "missed" } else { "reminder" },
                "id": reminder.id,
                "title": reminder.title,
                "level": reminder.level,
                "missed": alert.missed,
                "snoozeMinutes": reminder.snooze_minutes,
                "occurrenceAt": alert.occurrence_at,
                "snoozed": alert.snoozed,
                "sticky": true,
            });
            if sub_island::present_sticky(app, payload, 276.0).is_ok() {
                *last_alert_key = key;
            }
        }
        drop(last_alert_key);

        let sound_key = format!("{}:{}", reminder.id, alert.started_at);
        let mut last_sound_key = LAST_SOUND_KEY.lock().unwrap_or_else(|p| p.into_inner());
        if *last_sound_key != sound_key {
            *last_sound_key = sound_key;
            *LAST_SOUND_AT.lock().unwrap_or_else(|p| p.into_inner()) = 0;
        }
        drop(last_sound_key);
        if reminder.sound
            && !alert.missed
            && state.sound_enabled()
            && now.saturating_sub(alert.started_at) < 30 * 60 * 1000
        {
            let mut last_sound = LAST_SOUND_AT.lock().unwrap_or_else(|p| p.into_inner());
            if *last_sound == 0 || now.saturating_sub(*last_sound) >= ALERT_REPEAT_MS {
                *last_sound = now;
                drop(last_sound);
                crate::reminder_sound::play(&reminder.level, &reminder.kind);
            }
        }
        LAST_COUNTDOWN_KEY
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    } else {
        let had_alert = {
            let mut key = LAST_ALERT_KEY.lock().unwrap_or_else(|p| p.into_inner());
            let had = !key.is_empty();
            key.clear();
            had
        };
        LAST_SOUND_KEY
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        if had_alert {
            sub_island::hide_persistent(app);
        }
        if let Some(reminder) = countdown {
            let key = format!("{}:{}", reminder.id, reminder.ends_at.unwrap_or_default());
            let mut last_key = LAST_COUNTDOWN_KEY.lock().unwrap_or_else(|p| p.into_inner());
            let needs_present =
                *last_key != key || (!sub_state.is_visible() && !sub_state.is_main_hovering());
            if needs_present {
                let payload = json!({
                    "kind": "countdown",
                    "id": reminder.id,
                    "title": reminder.title,
                    "level": reminder.level,
                    "endsAt": reminder.ends_at,
                    "totalMs": reminder
                        .duration_ms
                        .unwrap_or_else(|| reminder.ends_at.unwrap_or(now) - reminder.created_at),
                    "sticky": true,
                });
                if sub_island::present_sticky(app, payload, 214.0).is_ok() {
                    *last_key = key;
                }
            }
        } else {
            let had_countdown = {
                let mut key = LAST_COUNTDOWN_KEY.lock().unwrap_or_else(|p| p.into_inner());
                let had = !key.is_empty();
                key.clear();
                had
            };
            if had_countdown {
                sub_island::hide_persistent(app);
            }
        }
        *LAST_SOUND_AT.lock().unwrap_or_else(|p| p.into_inner()) = 0;
    }
}

static LAST_SOUND_AT: Mutex<i64> = Mutex::new(0);
static LAST_SOUND_KEY: Mutex<String> = Mutex::new(String::new());
static LAST_ALERT_KEY: Mutex<String> = Mutex::new(String::new());
static LAST_COUNTDOWN_KEY: Mutex<String> = Mutex::new(String::new());

pub fn start(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let state = app.state::<ReminderState>();
        tick(&app, state.inner());
    });
}

#[tauri::command]
pub fn list_reminders(state: tauri::State<'_, ReminderState>) -> ReminderSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn create_reminder(
    app: AppHandle,
    state: tauri::State<'_, ReminderState>,
    input: ReminderInput,
) -> Result<ReminderSnapshot, String> {
    let now = system_time_ms();
    let input = normalize_input(input, now)?;
    let reminder = Reminder {
        id: next_id(),
        kind: input.kind,
        title: input.title,
        note: input.note,
        level: input.level,
        enabled: input.enabled,
        sound: input.sound,
        snooze_minutes: input.snooze_minutes,
        time_minutes: input.time_minutes,
        weekday: input.weekday,
        day: input.day,
        at_ms: input.at_ms,
        ends_at: input.ends_at,
        duration_ms: input.duration_ms,
        created_at: now,
        updated_at: now,
        last_fired_at: None,
        completed: false,
        snooze_until: None,
    };
    {
        let mut data = state.lock();
        data.reminders.push(reminder);
        state.persist_locked(&data);
    }
    emit_changed(&app);
    Ok(state.snapshot())
}

#[tauri::command]
pub fn update_reminder(
    app: AppHandle,
    state: tauri::State<'_, ReminderState>,
    id: String,
    input: ReminderInput,
) -> Result<ReminderSnapshot, String> {
    let now = system_time_ms();
    let input = normalize_input(input, now)?;
    {
        let mut data = state.lock();
        let Some(reminder) = data.reminders.iter_mut().find(|reminder| reminder.id == id) else {
            return Err("提醒不存在".to_string());
        };
        apply_input(reminder, input, now);
        if data
            .active_alert
            .as_ref()
            .map(|alert| alert.reminder_id == id)
            .unwrap_or(false)
        {
            data.active_alert = None;
        }
        state.persist_locked(&data);
    }
    sub_island::hide_persistent(&app);
    emit_changed(&app);
    Ok(state.snapshot())
}

#[tauri::command]
pub fn delete_reminder(
    app: AppHandle,
    state: tauri::State<'_, ReminderState>,
    id: String,
) -> Result<ReminderSnapshot, String> {
    {
        let mut data = state.lock();
        let before = data.reminders.len();
        data.reminders.retain(|reminder| reminder.id != id);
        if data.reminders.len() == before {
            return Err("提醒不存在".to_string());
        }
        if data
            .active_alert
            .as_ref()
            .map(|alert| alert.reminder_id == id)
            .unwrap_or(false)
        {
            data.active_alert = None;
        }
        state.persist_locked(&data);
    }
    sub_island::hide_persistent(&app);
    emit_changed(&app);
    Ok(state.snapshot())
}

#[tauri::command]
pub fn set_reminder_enabled(
    app: AppHandle,
    state: tauri::State<'_, ReminderState>,
    id: String,
    enabled: bool,
) -> Result<ReminderSnapshot, String> {
    {
        let mut data = state.lock();
        let Some(reminder) = data.reminders.iter_mut().find(|reminder| reminder.id == id) else {
            return Err("提醒不存在".to_string());
        };
        reminder.enabled = enabled;
        reminder.updated_at = system_time_ms();
        if !enabled {
            reminder.snooze_until = None;
            if data
                .active_alert
                .as_ref()
                .map(|alert| alert.reminder_id == id)
                .unwrap_or(false)
            {
                data.active_alert = None;
            }
        }
        state.persist_locked(&data);
    }
    emit_changed(&app);
    Ok(state.snapshot())
}

#[tauri::command]
pub fn snooze_reminder(
    app: AppHandle,
    state: tauri::State<'_, ReminderState>,
    id: String,
) -> Result<ReminderSnapshot, String> {
    let now = system_time_ms();
    {
        let mut data = state.lock();
        let active_matches = data
            .active_alert
            .as_ref()
            .map(|alert| alert.reminder_id == id)
            .unwrap_or(false);
        if !active_matches {
            return Err("该提醒当前不在响铃".to_string());
        }
        let Some(reminder) = data.reminders.iter_mut().find(|reminder| reminder.id == id) else {
            return Err("提醒不存在".to_string());
        };
        let minutes = reminder.snooze_minutes.clamp(1, MAX_SNOOZE_MINUTES) as i64;
        reminder.snooze_until = Some(now + minutes * 60_000);
        reminder.updated_at = now;
        data.active_alert = None;
        state.persist_locked(&data);
    }
    sub_island::hide_persistent(&app);
    emit_changed(&app);
    Ok(state.snapshot())
}

#[tauri::command]
pub fn dismiss_reminder(
    app: AppHandle,
    state: tauri::State<'_, ReminderState>,
    id: String,
) -> Result<ReminderSnapshot, String> {
    let now = system_time_ms();
    {
        let mut data = state.lock();
        let active_matches = data
            .active_alert
            .as_ref()
            .map(|alert| alert.reminder_id == id)
            .unwrap_or(false);
        if !active_matches {
            return Err("该提醒当前不在响铃".to_string());
        }
        let Some(reminder) = data.reminders.iter_mut().find(|reminder| reminder.id == id) else {
            return Err("提醒不存在".to_string());
        };
        if matches!(reminder.kind.as_str(), "countdown" | "custom") {
            reminder.completed = true;
            reminder.enabled = false;
        }
        reminder.snooze_until = None;
        reminder.updated_at = now;
        data.active_alert = None;
        state.persist_locked(&data);
    }
    sub_island::hide_persistent(&app);
    emit_changed(&app);
    Ok(state.snapshot())
}

#[tauri::command]
pub fn set_reminder_audio_enabled(state: tauri::State<'_, ReminderState>, enabled: bool) -> bool {
    state.sound_enabled.store(enabled, Ordering::SeqCst);
    enabled
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeZone};

    fn sample(kind: &str) -> Reminder {
        Reminder {
            id: "test".to_string(),
            kind: kind.to_string(),
            title: "Test".to_string(),
            note: String::new(),
            level: "normal".to_string(),
            enabled: true,
            sound: true,
            snooze_minutes: 5,
            time_minutes: 9 * 60 + 30,
            weekday: 1,
            day: 0,
            at_ms: None,
            ends_at: None,
            duration_ms: None,
            created_at: 0,
            updated_at: 0,
            last_fired_at: None,
            completed: false,
            snooze_until: None,
        }
    }

    fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .unwrap()
    }

    #[test]
    fn daily_next_occurrence() {
        let reminder = sample("daily");
        let after = local(2026, 12, 3, 10, 0);
        let next = next_occurrence(&reminder, after).unwrap();
        assert_eq!(
            next.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()
        );
        assert_eq!(
            next.time(),
            chrono::NaiveTime::from_hms_opt(9, 30, 0).unwrap()
        );
    }

    #[test]
    fn weekly_next_occurrence() {
        let mut reminder = sample("weekly");
        reminder.weekday = 4; // Thursday
        let after = local(2026, 12, 3, 10, 0); // Thursday after 09:30
        let next = next_occurrence(&reminder, after).unwrap();
        assert_eq!(
            next.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()
        );
    }

    #[test]
    fn month_end_uses_real_last_day() {
        let mut reminder = sample("monthly");
        reminder.day = 0;
        let after = local(2027, 1, 31, 10, 0);
        let next = next_occurrence(&reminder, after).unwrap();
        assert_eq!(
            next.date_naive(),
            NaiveDate::from_ymd_opt(2027, 2, 28).unwrap()
        );
    }

    #[test]
    fn monthly_31_skips_short_month() {
        let mut reminder = sample("monthly");
        reminder.day = 31;
        let after = local(2027, 1, 31, 10, 0);
        let next = next_occurrence(&reminder, after).unwrap();
        assert_eq!(
            next.date_naive(),
            NaiveDate::from_ymd_opt(2027, 3, 31).unwrap()
        );
    }

    #[test]
    fn month_bounds_are_local() {
        let now = local(2026, 12, 3, 10, 0);
        let (start, end) = month_bounds(now);
        assert_eq!(start.day(), 1);
        assert_eq!(end.month(), 1);
        assert_eq!(start.month(), 12);
    }

    fn due_at(reminder: Reminder, now: DateTime<Local>) -> Option<(i64, bool)> {
        let mut data = StoreData::default();
        data.reminders.push(reminder);
        pick_due(&mut data, now.timestamp_millis()).map(|(_, at, _, missed)| (at, missed))
    }

    #[test]
    fn reminder_due_within_twelve_hours_rings() {
        let mut reminder = sample("daily");
        reminder.time_minutes = 60; // 01:00
        let now = local(2026, 12, 3, 2, 0);
        let (at, missed) = due_at(reminder, now).expect("one late reminder");
        assert_eq!(at, local(2026, 12, 3, 1, 0).timestamp_millis());
        assert!(!missed);
    }

    #[test]
    fn reminder_older_than_twelve_hours_is_missed() {
        let mut reminder = sample("daily");
        reminder.time_minutes = 60; // 01:00
        let now = local(2026, 12, 3, 14, 0);
        let (at, missed) = due_at(reminder, now).expect("missed reminder");
        assert_eq!(at, local(2026, 12, 3, 1, 0).timestamp_millis());
        assert!(missed);
    }

    #[test]
    fn handled_occurrence_does_not_fire_again() {
        let mut reminder = sample("daily");
        reminder.time_minutes = 60;
        reminder.last_fired_at = Some(local(2026, 12, 3, 2, 0).timestamp_millis());
        let now = local(2026, 12, 3, 3, 0);
        assert!(due_at(reminder, now).is_none());
    }

    #[test]
    fn one_shot_missed_reminder_uses_original_time() {
        let mut reminder = sample("custom");
        reminder.kind = "custom".to_string();
        reminder.at_ms = Some(local(2026, 12, 2, 9, 0).timestamp_millis());
        let now = local(2026, 12, 3, 9, 0);
        let (at, missed) = due_at(reminder, now).expect("missed custom reminder");
        assert_eq!(at, local(2026, 12, 2, 9, 0).timestamp_millis());
        assert!(missed);
    }
}
