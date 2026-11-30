use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Query, State as AxumState};
use axum::http::{header::CONTENT_TYPE, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::Stream;
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, Result};
use crate::tasks::{EventLog, LoggedEvent, Task, Tasks};
use crate::types::{GameCharacter, InstallationInput, TaskEvent};
use crate::vndb::RateLimiter;
use crate::{characters, commands, backfill, backup, dashboard, games, installations, metadata, query, sessions, settings, vndb};

pub const PORT: u16 = 4546;

const TAIL_TICK: Duration = Duration::from_millis(100);

const KEEP_ALIVE: Duration = Duration::from_secs(15);

struct Fail(StatusCode, String);

impl axum::response::IntoResponse for Fail {
    fn into_response(self) -> axum::response::Response {
        axum::response::IntoResponse::into_response((self.0, self.1))
    }
}

impl From<AppError> for Fail {
    fn from(e: AppError) -> Self {
        Fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

type Reply = std::result::Result<Json<Value>, Fail>;

#[derive(Clone)]
pub struct Dev {
    pub conn: Arc<Mutex<Connection>>,
    pub rate: Arc<RateLimiter>,
    pub app: tauri::AppHandle,
    pub events: Arc<Mutex<EventLog>>,
    pub tasks: Arc<Tasks>,
}

#[derive(Default, serde::Deserialize)]
pub struct Args {
    #[serde(default, deserialize_with = "id_arg")]
    pub id: Option<String>,
    #[serde(default)]
    pub remove_files: Option<bool>,
    #[serde(default)]
    pub input: Option<Value>,
    #[serde(default)]
    pub merge: Option<Value>,
    #[serde(default)]
    pub patch: Option<Value>,
    #[serde(default)]
    pub game_id: Option<String>,
    #[serde(default)]
    pub keyword: Option<String>,
    #[serde(default)]
    pub vndb_id: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub contents: Option<String>,
    #[serde(default)]
    pub characters: Option<Value>,
    #[serde(default)]
    pub entries: Option<Value>,
    #[serde(default)]
    pub task: Option<String>,
    #[serde(default)]
    pub granularity: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub statuses: Option<Value>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub ratings: Option<Value>,
    #[serde(default)]
    pub decision: Option<Value>,
    #[serde(default)]
    pub game_ids: Option<Vec<String>>,
    #[serde(default)]
    pub spec: Option<Value>,
    #[serde(default)]
    pub after: Option<u64>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub binding: Option<String>,
}

fn id_arg<'de, D>(d: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Text(String),
        Number(i64),
    }
    Ok(Option::<Raw>::deserialize(d)?.map(|raw| match raw {
        Raw::Text(text) => text,
        Raw::Number(number) => number.to_string(),
    }))
}

impl Args {
    fn need<'a>(&'a self, slot: Option<&'a String>, name: &str) -> Result<&'a str> {
        slot.map(|s| s.as_str())
            .ok_or_else(|| AppError::BadRequest(format!("缺少 {name}")))
    }

    pub fn id(&self) -> Result<&str> {
        self.need(self.id.as_ref(), "id")
    }

    pub fn keyword(&self) -> Result<&str> {
        self.need(self.keyword.as_ref(), "keyword")
    }

    pub fn vndb_id(&self) -> Result<&str> {
        self.need(self.vndb_id.as_ref(), "vndb_id")
    }

    pub fn parse<T: DeserializeOwned>(&self, slot: Option<&Value>, name: &str) -> Result<T> {
        let raw = slot.ok_or_else(|| AppError::BadRequest(format!("缺少 {name}")))?;
        serde_json::from_value(raw.clone()).map_err(AppError::from)
    }

    pub fn path(&self) -> Result<&str> {
        self.need(self.path.as_ref(), "path")
    }

    pub fn src(&self) -> Result<&str> {
        self.need(self.src.as_ref(), "src")
    }

    pub fn task(&self) -> Result<&str> {
        self.need(self.task.as_ref(), "task")
    }
}

fn finish<T: Serialize>(r: Result<T>) -> Reply {
    r.map(|v| Json(serde_json::to_value(v).unwrap_or(Value::Null)))
        .map_err(Fail::from)
}

fn run<T: Serialize>(dev: &Dev, f: impl FnOnce(&Connection) -> Result<T>) -> Reply {
    let guard = dev
        .conn
        .lock()
        .map_err(|_| Fail::from(AppError::Io(std::io::Error::other("数据库锁已毒化"))))?;
    finish(f(&guard))
}

macro_rules! handler {
    ($name:ident, |$conn:ident, $a:ident| $body:expr) => {
        async fn $name(AxumState(dev): AxumState<Dev>, Json($a): Json<Args>) -> Reply {
            run(&dev, |$conn| -> Result<_> { $body })
        }
    };
}

handler!(list_games, |c, _a| games::list_games(c));
handler!(query_games, |c, a| query::query_games(
    c,
    a.parse(a.spec.as_ref(), "spec")?
));
handler!(query_characters, |c, a| query::query_characters(
    c,
    a.parse(a.spec.as_ref(), "spec")?
));
handler!(dashboard_stats, |c, _a| {
    let config = settings::current();
    let week_start = crate::now() - 7 * 24 * 3600;
    dashboard::stats(c, config.time_metric, week_start)
});
handler!(dashboard_recent, |c, _a| {
    dashboard::recent(c, 6)
});
handler!(showcase_items, |c, _a| dashboard::showcase_items(c, dashboard::SHOWCASE_LIMIT));
handler!(dashboard_tag_cloud, |c, _a| {
    let config = settings::current();
    dashboard::tag_cloud(c, 40, config.hide_r18_tags, config.spoiler_level, &config.excluded_tags)
});
handler!(dashboard_game_trend, |c, _a| {
    let config = settings::current();
    dashboard::game_trend(
        c,
        crate::now(),
        dashboard::ACTIVITY_BUCKETS,
        dashboard::TREND_GAMES,
        config.time_metric,
    )
});
handler!(dashboard_length_compare, |c, _a| dashboard::length_compare(c));
handler!(dashboard_length_buckets, |c, _a| dashboard::length_buckets(c));
handler!(library_tags, |c, _a| {
    let config = settings::current();
    dashboard::library_tags(c, config.hide_r18_tags, config.spoiler_level, &config.excluded_tags)
});
handler!(library_traits, |c, _a| dashboard::library_traits(c));
handler!(create_local_tag, |c, a| {
    crate::tagstore::create_local_tag(c, &a.name.unwrap_or_default())
});
handler!(dashboard_activity, |c, a| {
    let config = settings::current();
    let granularity = a
        .granularity
        .as_deref()
        .and_then(dashboard::Granularity::parse)
        .unwrap_or(dashboard::Granularity::Month);
    dashboard::activity(
        c,
        crate::now(),
        dashboard::ACTIVITY_BUCKETS,
        granularity,
        config.time_metric,
    )
});
handler!(dashboard_playtime_top, |c, _a| dashboard::playtime_top(c, 6));
handler!(dashboard_release_eras, |c, a| dashboard::release_eras(
    c,
    a.status.as_deref()
));
handler!(get_game, |c, a| games::get_game(c, a.id()?));
handler!(create_game, |c, a| games::create_game(
    c,
    &a.parse(a.input.as_ref(), "input")?
));
handler!(update_game, |c, a| {
    games::update_game(c, a.id()?, &a.parse(a.patch.as_ref(), "patch")?)
});
async fn delete_game(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let id = a.id()?.to_owned();
    let dir = crate::data_dir(&dev.app)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    finish(commands::delete_game_with_files(
        &dev.conn.lock().unwrap(),
        &id,
        a.remove_files.unwrap_or(false),
        &dir,
    ))
}
handler!(get_game_state, |c, a| games::get_game_state(c, a.id()?));
handler!(update_game_state, |c, a| {
    games::update_game_state(c, a.id()?, &a.parse(a.patch.as_ref(), "patch")?)
});
handler!(list_installations, |c, a| {
    installations::list_installations(c, a.game_id.as_deref())
});
handler!(get_installation, |c, a| installations::get_installation(
    c,
    a.id()?
));
handler!(create_installation, |c, a| {
    installations::create_installation(c, &a.parse(a.input.as_ref(), "input")?)
});
handler!(update_installation, |c, a| {
    installations::update_installation(c, a.id()?, &a.parse(a.patch.as_ref(), "patch")?)
});
handler!(delete_installation, |c, a| {
    installations::delete_installation(c, a.id()?)
});
handler!(save_installations, |c, a| {
    let entries: Vec<InstallationInput> = a.parse(a.entries.as_ref(), "entries")?;
    installations::save_installations(c, a.need(a.game_id.as_ref(), "game_id")?, &entries)
});
handler!(get_game_metadata, |c, a| metadata::get(c, a.id()?));
handler!(write_text_file, |_c, a| {
    commands::write_text_file_impl(a.need(a.path.as_ref(), "path")?, a.need(a.contents.as_ref(), "contents")?)
});
async fn update_game_metadata(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let patch: crate::types::MetadataPatch = a.parse(a.patch.as_ref(), "patch")?;
    let dir = crate::data_dir(&dev.app)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    finish(metadata::upsert(&dev.conn.lock().unwrap(), a.id()?, &patch, Some(&dir)))
}
handler!(list_game_characters, |c, a| characters::list(c, a.id()?));
handler!(list_staff, |c, _a| characters::list_all_staff(c));
handler!(update_staff, |c, a| {
    let patch: characters::StaffUpdate = a.parse(a.patch.as_ref(), "patch")?;
    characters::update_staff(c, &patch)
});
handler!(merge_staff, |c, a| {
    let merge: characters::StaffMerge = a.parse(a.merge.as_ref(), "merge")?;
    characters::merge_staff(c, &merge)
});
async fn save_game_characters(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let list: Vec<GameCharacter> = a.parse(a.characters.as_ref(), "characters")?;
    let dir = crate::data_dir(&dev.app)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    finish(characters::replace_all_with_images(
        &dev.conn.lock().unwrap(),
        a.id()?,
        &list,
        &dir,
    ))
}
handler!(list_active_sessions, |c, _a| sessions::list_active(c));
handler!(game_play_log, |c, a| {
    let config = settings::current();
    sessions::play_log(c, a.id()?, config.time_metric)
});
async fn launch_game(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    finish(sessions::launch(dev.conn.clone(), a.id()?, Some(dev.app.clone())))
}
async fn open_path(AxumState(_dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    Err(Fail(
        StatusCode::BAD_REQUEST,
        "打开目录仅在桌面端可用".into(),
    ))
}

async fn search_vndb(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let keyword = match a.keyword().and_then(vndb::validate_keyword) {
        Ok(k) => k,
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    dev.rate.acquire().await;
    finish(vndb::search(vndb::http(), &keyword).await)
}

async fn fetch_vn_metadata(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let vndb_id = match a.vndb_id().and_then(vndb::validate_vn_id) {
        Ok(v) => v,
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    dev.rate.acquire().await;
    dev.rate.acquire().await;
    let dir = match crate::data_dir(&dev.app) {
        Ok(d) => d,
        Err(e) => return Err(Fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    };
    let task = Task::new(
        commands::VNDB_SYNC,
        dev.app.clone(),
        dev.events.clone(),
        dev.tasks.register(commands::VNDB_SYNC),
        0,
    );
    let mut pair = vndb::fetch_sync(vndb::http(), "", &vndb_id, &task).await;
    if let Ok((sync, jobs)) = &mut pair {
        if let Ok(results) = vndb::download_images(
            vndb::image_client(),
            jobs.clone(),
            vndb::IMAGE_CONCURRENCY,
            &dir,
            &task,
        )
        .await
        {
            vndb::fill_image_paths(sync, &results);
        }
    }
    finish(pair.map(|(sync, _)| sync))
}

async fn cancel_task(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let ok = a.task().map(|name| dev.tasks.cancel(name)).unwrap_or(false);
    finish(Ok(ok))
}

async fn inspect_path(AxumState(_dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let path = a.path().map(str::to_owned);
    let result = tokio::task::spawn_blocking(move || {
        path.and_then(|p| crate::inspect::inspect(&p))
    })
    .await
    .unwrap_or_else(|e| Err(AppError::Upstream(format!("识别任务失败：{e}"))));
    finish(result)
}

async fn scan_dir(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let path = match a.path() {
        Ok(p) => p.to_owned(),
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    let task = Task::new(
        commands::SCAN,
        dev.app.clone(),
        dev.events.clone(),
        dev.tasks.register(commands::SCAN),
        0,
    );
    let registered = {
        let guard = dev.conn.lock().unwrap_or_else(|poison| poison.into_inner());
        match installations::registered_dirs(&guard) {
            Ok(set) => set,
            Err(e) => return Err(Fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
        }
    };
    let result = tokio::task::spawn_blocking(move || {
        crate::inspect::scan_root(&path, &registered, &task)
    })
    .await
    .unwrap_or_else(|e| Err(AppError::Upstream(format!("扫描任务失败：{e}"))));
    finish(result)
}

#[derive(Deserialize)]
struct SinceQuery {
    since: Option<u64>,
}

async fn events(
    AxumState(dev): AxumState<Dev>,
    headers: HeaderMap,
    Query(q): Query<SinceQuery>,
) -> Response {
    let after = last_event_id(&headers).or(q.since).unwrap_or(0);
    events_response(&dev.events, after)
}

fn last_event_id(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(axum::http::header::HeaderName::from_static("last-event-id"))
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
}

pub fn events_response(log: &Arc<Mutex<EventLog>>, after: u64) -> Response {
    Sse::new(tail(log.clone(), after))
        .keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
        .into_response()
}

fn tail(
    log: Arc<Mutex<EventLog>>,
    after: u64,
) -> impl Stream<Item = std::result::Result<Event, axum::Error>> {
    futures_util::stream::unfold(
        (log, after, VecDeque::<LoggedEvent>::new()),
        |(log, mut after, mut pending)| async move {
            loop {
                if pending.is_empty() {
                    let fresh = log
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .since(after);
                    if let Some(last) = fresh.last() {
                        after = last.seq;
                    }
                    pending.extend(fresh);
                }
                if let Some(entry) = pending.pop_front() {
                    return Some((frame(&entry), (log, after, pending)));
                }
                tokio::time::sleep(TAIL_TICK).await;
            }
        },
    )
}

fn frame(entry: &LoggedEvent) -> std::result::Result<Event, axum::Error> {
    Event::default()
        .id(entry.seq.to_string())
        .event(&entry.name)
        .json_data(&entry.event)
}

async fn allow_local_file(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    finish(
        a.path()
            .and_then(|p| commands::allow_local_file(dev.app.clone(), p.to_owned())),
    )
}

async fn path_exists(AxumState(_dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    finish(a.path().and_then(|p| commands::path_exists(p.to_owned())))
}

async fn dir_size(AxumState(_dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let path = match a.path() {
        Ok(p) => p.to_owned(),
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    let result = tokio::task::spawn_blocking(move || installations::directory_size(&path))
        .await
        .unwrap_or_else(|e| Err(AppError::Upstream(format!("统计目录大小失败：{e}"))));
    finish(result)
}

async fn probe_steam_appid(AxumState(_dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let path = match a.path() {
        Ok(p) => p.to_owned(),
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    let result = tokio::task::spawn_blocking(move || {
        crate::steam::probe_app_id(std::path::Path::new(&path))
    })
    .await
    .unwrap_or(None);
    Ok(Json(serde_json::to_value(result).unwrap_or(serde_json::Value::Null)))
}

fn dev_data_dir(dev: &Dev) -> std::result::Result<PathBuf, Fail> {
    crate::data_dir(&dev.app).map_err(|e| Fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn create_backup(AxumState(dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    let dir = match dev_data_dir(&dev) {
        Ok(d) => d,
        Err(e) => return Err(e),
    };
    finish(backup::create_backup(&dev.conn, &dir))
}

async fn list_backups(AxumState(dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    let dir = match dev_data_dir(&dev) {
        Ok(d) => d,
        Err(e) => return Err(e),
    };
    finish(backup::list_backups(&dir))
}

async fn restore_backup(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let dir = match dev_data_dir(&dev) {
        Ok(d) => d,
        Err(e) => return Err(e),
    };
    let id = match a.id() {
        Ok(i) => i.to_owned(),
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    finish(backup::restore_backup(&dev.conn, &dir, &id))
}

async fn delete_backup(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let dir = match dev_data_dir(&dev) {
        Ok(d) => d,
        Err(e) => return Err(e),
    };
    let id = match a.id() {
        Ok(i) => i.to_owned(),
        Err(e) => return Err(Fail(StatusCode::BAD_REQUEST, e.to_string())),
    };
    finish(backup::delete_backup(&dir, &id))
}

async fn get_config(AxumState(_dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    finish(Ok(settings::view()))
}

async fn tag_dictionary(AxumState(_dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    finish(Ok(crate::tagdict::dictionary()))
}

async fn update_config(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let patch: settings::ConfigPatch = a.parse(a.patch.as_ref(), "patch")?;
    let dir = crate::data_dir(&dev.app)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    let hide = patch.hotkey_binding.as_ref().map(|v| v.as_deref());
    let shot = patch.screenshot_hotkey_binding.as_ref().map(|v| v.as_deref());
    if let Some(binding) = hide {
        crate::game_control::install(&dev.app, binding)?;
    }
    if let Some(binding) = shot {
        crate::capture_hotkey::install(&dev.app, binding)?;
    }
    finish(settings::patch(&dir, patch))
}

async fn validate_hotkey(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let binding = a.binding.as_deref().unwrap_or("");
    finish(crate::game_control::probe(&dev.app, binding).map(|_| ()))
}

async fn validate_screenshot_hotkey(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let binding = a.binding.as_deref().unwrap_or("");
    finish(crate::capture_hotkey::probe(&dev.app, binding).map(|_| ()))
}

handler!(apply_sync_plan, |c, a| {
    let decision: crate::sync::PlanDecision = a.parse(a.decision.as_ref(), "decision")?;
    crate::sync::apply(c, &decision)
});

async fn test_vndb_token(AxumState(_dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let token = match a.token.as_deref().map(str::trim) {
        Some(t) if !t.is_empty() => t.to_owned(),
        _ => settings::current()
            .vndb_token_obf
            .as_deref()
            .and_then(settings::deobfuscate_token)
            .ok_or_else(|| AppError::BadRequest("还没有可测试的 VNDB Token".into()))?,
    };
    finish(vndb::test_token(vndb::http(), &token).await)
}

async fn sync_vndb(AxumState(dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    let conn = dev.conn.clone();
    let rate = dev.rate.clone();
    let events = dev.events.clone();
    let report = move |phase: &str, done: Option<i64>, total: Option<i64>| {
        if let Ok(mut log) = events.lock() {
            log.push(
                commands::SYNC_PROGRESS,
                TaskEvent {
                    phase: phase.to_owned(),
                    ts: crate::tasks::now_ms(),
                    done,
                    total,
                    detail: None,
                    error: None,
                    run_id: 0,
                    game_id: None,
                    ..Default::default()
                },
            );
        }
    };
    finish(crate::sync::plan(conn, &rate, report).await)
}

async fn start_backfill(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    if backfill::busy() {
        return Err(Fail(StatusCode::CONFLICT, "补全任务正在进行中".into()));
    }
    let items = {
        let guard = dev
            .conn
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match &a.game_ids {
            Some(ids) if !ids.is_empty() => match backfill::items_by_ids(&guard, ids) {
                Ok(items) => items,
                Err(e) => return Err(Fail::from(e)),
            },
            _ => match backfill::scan(&guard) {
                Ok(items) => items,
                Err(e) => return Err(Fail::from(e)),
            },
        }
    };
    let total = items.len();
    let run_id = backfill::reset(&items);
    tokio::spawn(backfill::run(
        dev.conn.clone(),
        dev.rate.clone(),
        dev.app.clone(),
        dev.events.clone(),
        dev.tasks.clone(),
        run_id,
        items,
    ));
    finish(Ok(backfill::BackfillReport {
        total,
        ..Default::default()
    }))
}

async fn backfill_single(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let Some(game_id) = a.game_id else {
        return Err(Fail(StatusCode::BAD_REQUEST, "缺少 game_id".into()));
    };
    finish(
        backfill::fill_single(
            dev.conn.clone(),
            dev.rate.clone(),
            dev.app.clone(),
            dev.events.clone(),
            dev.tasks.clone(),
            game_id,
        )
        .await,
    )
}

async fn backfill_status(AxumState(dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    run(&dev, backfill::status_or_plan)
}

async fn backfill_item(AxumState(_dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let game_id = a.game_id.unwrap_or_default();
    finish(Ok(backfill::item_state(&game_id)))
}

async fn events_since(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let after = a.after.unwrap_or_default();
    let entries = match dev.events.lock() {
        Ok(log) => log.since(after),
        Err(poison) => poison.into_inner().since(after),
    };
    finish(Ok(entries))
}

async fn pause_backfill(AxumState(_dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    finish(Ok(backfill::set_paused(true)))
}

async fn resume_backfill(AxumState(_dev): AxumState<Dev>, Json(_a): Json<Args>) -> Reply {
    finish(Ok(backfill::set_paused(false)))
}

async fn backfill_runs(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let limit = a.limit.unwrap_or(20);
    run(&dev, |conn| backfill::runs(conn, limit))
}

async fn backfill_run(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    let raw = a.id.unwrap_or_default();
    let Ok(id) = raw.parse::<i64>() else {
        return Err(Fail(StatusCode::BAD_REQUEST, "缺少 id".into()));
    };
    run(&dev, |conn| backfill::run_detail(conn, id))
}

async fn thumbnail(AxumState(dev): AxumState<Dev>, Json(a): Json<Args>) -> Reply {
    finish(
        a.src()
            .and_then(|p| commands::thumbnail(dev.app.clone(), p.to_owned())),
    )
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
}

fn image_mime(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn try_file_response(path: &str) -> std::result::Result<Response, Fail> {
    let path = path.trim();
    let Some(mime) = image_mime(path) else {
        return Err(Fail(StatusCode::BAD_REQUEST, format!("不支持的图片格式：{path}")));
    };
    let bytes = std::fs::read(path)
        .map_err(|e| Fail(StatusCode::NOT_FOUND, format!("读文件失败：{e}")))?;
    let mut resp = Response::new(Body::from(bytes));
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(mime));
    Ok(resp)
}

pub fn file_response(path: &str) -> Response {
    match try_file_response(path) {
        Ok(resp) => resp,
        Err(e) => e.into_response(),
    }
}

async fn file(Query(q): Query<FileQuery>) -> Response {
    file_response(&q.path)
}

pub fn router(dev: Dev) -> Router {
    Router::new()
        .route("/list_games", post(list_games))
        .route("/query_games", post(query_games))
        .route("/query_characters", post(query_characters))
        .route("/dashboard_stats", post(dashboard_stats))
        .route("/dashboard_recent", post(dashboard_recent))
        .route("/showcase_items", post(showcase_items))
        .route("/dashboard_tag_cloud", post(dashboard_tag_cloud))
        .route("/library_tags", post(library_tags))
        .route("/create_local_tag", post(create_local_tag))
        .route("/library_traits", post(library_traits))
        .route("/dashboard_activity", post(dashboard_activity))
        .route("/dashboard_game_trend", post(dashboard_game_trend))
        .route("/dashboard_playtime_top", post(dashboard_playtime_top))
        .route("/dashboard_release_eras", post(dashboard_release_eras))
        .route("/dashboard_length_compare", post(dashboard_length_compare))
        .route("/dashboard_length_buckets", post(dashboard_length_buckets))
        .route("/get_game", post(get_game))
        .route("/write_text_file", post(write_text_file))
        .route("/create_game", post(create_game))
        .route("/update_game", post(update_game))
        .route("/delete_game", post(delete_game))
        .route("/get_game_state", post(get_game_state))
        .route("/update_game_state", post(update_game_state))
        .route("/list_installations", post(list_installations))
        .route("/get_installation", post(get_installation))
        .route("/create_installation", post(create_installation))
        .route("/update_installation", post(update_installation))
        .route("/delete_installation", post(delete_installation))
        .route("/save_installations", post(save_installations))
        .route("/launch_game", post(launch_game))
        .route("/list_active_sessions", post(list_active_sessions))
        .route("/game_play_log", post(game_play_log))
        .route("/open_path", post(open_path))
        .route("/get_game_metadata", post(get_game_metadata))
        .route("/update_game_metadata", post(update_game_metadata))
        .route("/list_game_characters", post(list_game_characters))
        .route("/list_staff", post(list_staff))
        .route("/update_staff", post(update_staff))
        .route("/merge_staff", post(merge_staff))
        .route("/save_game_characters", post(save_game_characters))
        .route("/search_vndb", post(search_vndb))
        .route("/fetch_vn_metadata", post(fetch_vn_metadata))
        .route("/cancel_task", post(cancel_task))
        .route("/events_since", post(events_since))
        .route("/inspect_path", post(inspect_path))
        .route("/scan_dir", post(scan_dir))
        .route("/dir_size", post(dir_size))
        .route("/probe_steam_appid", post(probe_steam_appid))
        .route("/allow_local_file", post(allow_local_file))
        .route("/path_exists", post(path_exists))
        .route("/create_backup", post(create_backup))
        .route("/list_backups", post(list_backups))
        .route("/restore_backup", post(restore_backup))
        .route("/delete_backup", post(delete_backup))
        .route("/thumbnail", post(thumbnail))
        .route("/file", get(file))
        .route("/get_config", post(get_config))
        .route("/tag_dictionary", post(tag_dictionary))
        .route("/update_config", post(update_config))
        .route("/validate_hotkey", post(validate_hotkey))
        .route("/validate_screenshot_hotkey", post(validate_screenshot_hotkey))
        .route("/test_vndb_token", post(test_vndb_token))
        .route("/sync_vndb", post(sync_vndb))
        .route("/apply_sync_plan", post(apply_sync_plan))
        .route("/start_backfill", post(start_backfill))
        .route("/backfill_single", post(backfill_single))
        .route("/backfill_status", post(backfill_status))
        .route("/backfill_item", post(backfill_item))
        .route("/pause_backfill", post(pause_backfill))
        .route("/resume_backfill", post(resume_backfill))
        .route("/backfill_runs", post(backfill_runs))
        .route("/backfill_run", post(backfill_run))
        .route("/events", get(events))
        .with_state(dev)
}

pub const COMMANDS: &[&str] = &[
    "list_games",
    "query_games",
    "query_characters",
    "dashboard_stats",
    "dashboard_recent",
    "showcase_items",
    "dashboard_tag_cloud",
    "library_tags",
    "library_traits",
    "create_local_tag",
    "dashboard_activity",
    "dashboard_game_trend",
    "dashboard_playtime_top",
    "dashboard_release_eras",
    "dashboard_length_compare",
    "dashboard_length_buckets",
    "get_game",
    "create_game",
    "update_game",
    "delete_game",
    "get_game_state",
    "update_game_state",
    "list_installations",
    "get_installation",
    "create_installation",
    "update_installation",
    "delete_installation",
    "save_installations",
    "launch_game",
    "list_active_sessions",
    "game_play_log",
    "open_path",
    "get_game_metadata",
    "update_game_metadata",
    "list_game_characters",
    "list_staff",
    "update_staff",
    "merge_staff",
    "save_game_characters",
    "search_vndb",
    "fetch_vn_metadata",
    "cancel_task",
    "events_since",
    "inspect_path",
    "scan_dir",
    "dir_size",
    "probe_steam_appid",
    "allow_local_file",
    "write_text_file",
    "path_exists",
    "create_backup",
    "list_backups",
    "restore_backup",
    "delete_backup",
    "thumbnail",
    "get_config",
    "update_config",
    "validate_hotkey",
    "validate_screenshot_hotkey",
    "tag_dictionary",
    "test_vndb_token",
    "sync_vndb",
    "apply_sync_plan",
    "start_backfill",
    "backfill_single",
    "backfill_status",
    "backfill_item",
    "pause_backfill",
    "resume_backfill",
    "backfill_runs",
    "backfill_run",
];
