use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use tauri::{Emitter, Manager, State};

use crate::backfill;
use crate::backup;
use crate::characters;
use crate::dashboard::{self, ActivityPoint, DashboardStats, EraPoint, GameTrend, LengthBucket, LengthComparePoint, LibraryTag, LibraryTrait, PlaytimeRank, RecentPlay, ShowcaseItem, TagCloudView};
use crate::db;
use crate::error::{AppError, Result};
use crate::games;
use crate::installations;
use crate::inspect;
use crate::inspect::{PathInspect, ScanCandidate};
use crate::metadata;
use crate::query::{self, QuerySpec};
use crate::sessions;
use crate::settings::{self, AppConfig, ConfigPatch};
use crate::sync;
use crate::tasks::{EventLog, LoggedEvent, Task, Tasks};
use crate::thumbs;
use crate::types::{
    CharacterHit, Game, GameCharacter, GameListItem, GameMetadata, GamePatch, GamePlayLog,
    Installation, InstallationInput, InstallationPatch, MetadataPatch, NewGame, NewInstallation,
    PlaySession, StatePatch, TaskEvent, UserGameState,
};
use crate::vndb::{self, RateLimiter, VnSearchHit, VnSync};
use tauri_plugin_log::log;

type Shared<'a> = State<'a, Arc<Mutex<Connection>>>;

fn lock<'a>(shared: &'a Shared<'_>) -> Result<MutexGuard<'a, Connection>> {
    db::lock(shared.inner())
}

fn trace<T>(cmd: &str, result: Result<T>) -> Result<T> {
    if let Err(e) = &result {
        if e.is_fault() {
            log::warn!(target: "command", "{cmd} 失败：[{}] {e}", e.kind());
        } else {
            log::debug!(target: "command", "{cmd} 返回：[{}] {e}", e.kind());
        }
    }
    result
}

fn traced<T>(cmd: &str, run: impl FnOnce() -> Result<T>) -> Result<T> {
    trace(cmd, run())
}

#[tauri::command]
pub fn list_games(shared: Shared<'_>) -> Result<Vec<GameListItem>> {
    games::list_games(&*lock(&shared)?)
}

#[tauri::command]
pub fn query_games(shared: Shared<'_>, spec: QuerySpec) -> Result<Vec<GameListItem>> {
    query::query_games(&*lock(&shared)?, spec)
}

#[tauri::command]
pub fn query_characters(shared: Shared<'_>, spec: QuerySpec) -> Result<Vec<CharacterHit>> {
    query::query_characters(&*lock(&shared)?, spec)
}

#[tauri::command]
pub fn dashboard_stats(shared: Shared<'_>) -> Result<DashboardStats> {
    let config = settings::current();
    let week_start = crate::now() - 7 * 24 * 3600;
    dashboard::stats(&*lock(&shared)?, config.time_metric, week_start)
}

#[tauri::command]
pub fn dashboard_recent(shared: Shared<'_>) -> Result<Vec<RecentPlay>> {
    dashboard::recent(&*lock(&shared)?, 6)
}

#[tauri::command]
pub fn showcase_items(shared: Shared<'_>) -> Result<Vec<ShowcaseItem>> {
    dashboard::showcase_items(&*lock(&shared)?, dashboard::SHOWCASE_LIMIT)
}

#[tauri::command]
pub fn dashboard_tag_cloud(shared: Shared<'_>) -> Result<TagCloudView> {
    let config = settings::current();
    dashboard::tag_cloud(
        &*lock(&shared)?,
        40,
        config.hide_r18_tags,
        config.spoiler_level,
        &config.excluded_tags,
    )
}

#[tauri::command]
pub fn library_tags(shared: Shared<'_>, include_excluded: Option<bool>) -> Result<Vec<LibraryTag>> {
    let config = settings::current();
    let excluded: &[String] = if include_excluded.unwrap_or(false) {
        &[]
    } else {
        &config.excluded_tags
    };
    dashboard::library_tags(
        &*lock(&shared)?,
        config.hide_r18_tags,
        config.spoiler_level,
        excluded,
    )
}

#[tauri::command]
pub fn library_traits(shared: Shared<'_>) -> Result<Vec<LibraryTrait>> {
    dashboard::library_traits(&*lock(&shared)?)
}

#[tauri::command]
pub fn dashboard_playtime_top(shared: Shared<'_>) -> Result<Vec<PlaytimeRank>> {
    dashboard::playtime_top(&*lock(&shared)?, 6)
}

#[tauri::command]
pub fn dashboard_release_eras(shared: Shared<'_>, status: Option<String>) -> Result<Vec<EraPoint>> {
    dashboard::release_eras(&*lock(&shared)?, status.as_deref())
}

#[tauri::command]
pub fn dashboard_activity(shared: Shared<'_>, granularity: Option<String>) -> Result<Vec<ActivityPoint>> {
    let config = settings::current();
    let granularity = granularity
        .as_deref()
        .and_then(dashboard::Granularity::parse)
        .unwrap_or(dashboard::Granularity::Month);
    dashboard::activity(
        &*lock(&shared)?,
        crate::now(),
        dashboard::ACTIVITY_BUCKETS,
        granularity,
        config.time_metric,
    )
}

#[tauri::command]
pub fn dashboard_game_trend(shared: Shared<'_>) -> Result<GameTrend> {
    let config = settings::current();
    dashboard::game_trend(
        &*lock(&shared)?,
        crate::now(),
        dashboard::ACTIVITY_BUCKETS,
        dashboard::TREND_GAMES,
        config.time_metric,
    )
}

#[tauri::command]
pub fn dashboard_length_compare(shared: Shared<'_>) -> Result<Vec<LengthComparePoint>> {
    dashboard::length_compare(&*lock(&shared)?)
}

#[tauri::command]
pub fn dashboard_length_buckets(shared: Shared<'_>) -> Result<Vec<LengthBucket>> {
    dashboard::length_buckets(&*lock(&shared)?)
}

#[tauri::command]
pub fn get_game(shared: Shared<'_>, id: String) -> Result<Game> {
    games::get_game(&*lock(&shared)?, &id)
}

#[tauri::command]
pub fn create_game(shared: Shared<'_>, input: NewGame) -> Result<Game> {
    traced("create_game", || {
        games::create_game(&*lock(&shared)?, &input)
    })
}

#[tauri::command]
pub fn update_game(shared: Shared<'_>, id: String, patch: GamePatch) -> Result<Game> {
    traced("update_game", || {
        games::update_game(&*lock(&shared)?, &id, &patch)
    })
}

pub fn delete_game_with_files(
    conn: &Connection,
    id: &str,
    remove_files: bool,
    data_dir: &Path,
) -> Result<()> {
    if remove_files {
        let dir = data_dir.join("images").join(id);
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir)?;
        }
    }
    games::delete_game(conn, id)
}

#[tauri::command]
pub fn delete_game(
    shared: Shared<'_>,
    app: tauri::AppHandle,
    id: String,
    remove_files: bool,
) -> Result<()> {
    let dir = data_dir_or_err(&app)?;
    traced("delete_game", || {
        delete_game_with_files(&*lock(&shared)?, &id, remove_files, &dir)
    })
}

#[tauri::command]
pub fn get_game_state(shared: Shared<'_>, id: String) -> Result<UserGameState> {
    games::get_game_state(&*lock(&shared)?, &id)
}

#[tauri::command]
pub fn update_game_state(
    shared: Shared<'_>,
    id: String,
    patch: StatePatch,
) -> Result<UserGameState> {
    traced("update_game_state", || {
        games::update_game_state(&*lock(&shared)?, &id, &patch)
    })
}

#[tauri::command]
pub fn list_installations(
    shared: Shared<'_>,
    game_id: Option<String>,
) -> Result<Vec<Installation>> {
    installations::list_installations(&*lock(&shared)?, game_id.as_deref())
}

#[tauri::command]
pub fn get_installation(shared: Shared<'_>, id: String) -> Result<Installation> {
    installations::get_installation(&*lock(&shared)?, &id)
}

#[tauri::command]
pub fn create_installation(shared: Shared<'_>, input: NewInstallation) -> Result<Installation> {
    traced("create_installation", || {
        installations::create_installation(&*lock(&shared)?, &input)
    })
}

#[tauri::command]
pub fn update_installation(
    shared: Shared<'_>,
    id: String,
    patch: InstallationPatch,
) -> Result<Installation> {
    traced("update_installation", || {
        installations::update_installation(&*lock(&shared)?, &id, &patch)
    })
}

#[tauri::command]
pub fn delete_installation(shared: Shared<'_>, id: String) -> Result<()> {
    traced("delete_installation", || {
        installations::delete_installation(&*lock(&shared)?, &id)
    })
}

#[tauri::command]
pub fn save_installations(
    shared: Shared<'_>,
    game_id: String,
    entries: Vec<InstallationInput>,
) -> Result<Vec<Installation>> {
    traced("save_installations", || {
        installations::save_installations(&*lock(&shared)?, &game_id, &entries)
    })
}

#[tauri::command]
pub fn write_text_file(path: String, contents: String) -> Result<()> {
    write_text_file_impl(&path, &contents)
}

pub fn write_text_file_impl(path: &str, contents: &str) -> Result<()> {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(AppError::Io)?;
        }
    }
    std::fs::write(path, contents).map_err(AppError::Io)?;
    Ok(())
}

#[tauri::command]
pub fn launch_game(shared: Shared<'_>, id: String, app: tauri::AppHandle) -> Result<PlaySession> {
    traced("launch_game", || {
        sessions::launch(shared.inner().clone(), &id, Some(app))
    })
}

#[tauri::command]
pub fn list_active_sessions(shared: Shared<'_>) -> Result<Vec<PlaySession>> {
    sessions::list_active(&*lock(&shared)?)
}

#[tauri::command]
pub fn game_play_log(shared: Shared<'_>, id: String) -> Result<GamePlayLog> {
    let config = settings::current();
    sessions::play_log(&*lock(&shared)?, &id, config.time_metric)
}

#[tauri::command]
pub fn capture_screenshot(game_name: String) -> Result<String> {
    traced("capture_screenshot", || {
        let config = settings::current();
        let root = config
            .screenshot_dir
            .as_deref()
            .map(Path::new)
            .ok_or_else(|| AppError::BadRequest("还没设置截图目录".into()))?;
        let rect = crate::capture_dock::capture_rect()
            .or_else(|| crate::capture_dock::game_hwnd().and_then(crate::screenshots::client_rect))
            .ok_or_else(|| AppError::BadRequest("游戏窗口还没准备好，稍后再试".into()))?;
        let path = crate::screenshots::capture(root, &game_name, rect)?;
        Ok(path.to_string_lossy().into_owned())
    })
}

#[tauri::command]
pub fn open_screenshot_dir(game_name: String) -> Result<()> {
    traced("open_screenshot_dir", || {
        let config = settings::current();
        let root = config
            .screenshot_dir
            .as_deref()
            .map(Path::new)
            .ok_or_else(|| AppError::BadRequest("还没设置截图目录".into()))?;
        crate::screenshots::open_dir(root, &game_name)
    })
}

#[tauri::command]
pub fn get_game_metadata(shared: Shared<'_>, id: String) -> Result<Option<GameMetadata>> {
    metadata::get(&*lock(&shared)?, &id)
}

#[tauri::command]
pub fn update_game_metadata(
    shared: Shared<'_>,
    app: tauri::AppHandle,
    id: String,
    patch: MetadataPatch,
) -> Result<GameMetadata> {
    let dir = data_dir_or_err(&app)?;
    traced("update_game_metadata", || {
        metadata::upsert(&*lock(&shared)?, &id, &patch, Some(&dir))
    })
}

#[tauri::command]
pub fn save_game_characters(
    app: tauri::AppHandle,
    shared: Shared<'_>,
    id: String,
    characters: Vec<GameCharacter>,
) -> Result<Vec<GameCharacter>> {
    let dir = data_dir_or_err(&app)?;
    traced("save_game_characters", || {
        characters::replace_all_with_images(&*lock(&shared)?, &id, &characters, &dir)
    })
}

#[tauri::command]
pub fn list_game_characters(shared: Shared<'_>, id: String) -> Result<Vec<GameCharacter>> {
    characters::list(&*lock(&shared)?, &id)
}

#[tauri::command]
pub fn list_staff(shared: Shared<'_>) -> Result<Vec<characters::StaffOption>> {
    characters::list_all_staff(&*lock(&shared)?)
}

#[tauri::command]
pub fn update_staff(
    shared: Shared<'_>,
    patch: characters::StaffUpdate,
) -> Result<characters::StaffOption> {
    traced("update_staff", || {
        characters::update_staff(&*lock(&shared)?, &patch)
    })
}

#[tauri::command]
pub fn merge_staff(
    shared: Shared<'_>,
    merge: characters::StaffMerge,
) -> Result<characters::StaffOption> {
    traced("merge_staff", || {
        characters::merge_staff(&*lock(&shared)?, &merge)
    })
}

#[tauri::command]
pub async fn search_vndb(
    rate: State<'_, Arc<RateLimiter>>,
    keyword: String,
) -> Result<Vec<VnSearchHit>> {
    let keyword = vndb::validate_keyword(&keyword)?;
    rate.acquire().await;
    vndb::search(vndb::http(), &keyword).await
}

pub const VNDB_SYNC: &str = "vndb-sync";
pub const SYNC_PROGRESS: &str = "vndb-sync-progress";
pub const VNDB_SYNC_PUSH: &str = "vndb-sync-push";

#[tauri::command]
pub async fn fetch_vn_metadata(
    app: tauri::AppHandle,
    rate: State<'_, Arc<RateLimiter>>,
    tasks: State<'_, Arc<Tasks>>,
    log: State<'_, Arc<Mutex<EventLog>>>,
    vndb_id: String,
) -> Result<VnSync> {
    let vndb_id = vndb::validate_vn_id(&vndb_id)?;
    rate.acquire().await;
    rate.acquire().await;
    let dir =
        crate::data_dir(&app).map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    let task = Task::new(
        VNDB_SYNC,
        app,
        log.inner().clone(),
        tasks.register(VNDB_SYNC),
        0,
    );
    let started = std::time::Instant::now();
    log::info!("VNDB 同步开始 {vndb_id}");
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
    let result = pair.map(|(sync, _)| sync);
    match &result {
        Ok(_) => log::info!("VNDB 同步完成 {vndb_id}：{} ms", started.elapsed().as_millis()),
        Err(AppError::Cancelled) => {
            log::info!("VNDB 同步取消 {vndb_id}：{} ms", started.elapsed().as_millis())
        }
        Err(e) => log::warn!("VNDB 同步失败 {vndb_id}：{e}"),
    }
    result
}

#[tauri::command]
pub fn cancel_task(tasks: State<'_, Arc<Tasks>>, task: String) -> bool {
    tasks.cancel(&task)
}

#[tauri::command]
pub fn events_since(events: State<'_, Arc<Mutex<EventLog>>>, after: u64) -> Vec<LoggedEvent> {
    match events.lock() {
        Ok(log) => log.since(after),
        Err(poison) => poison.into_inner().since(after),
    }
}

#[tauri::command]
pub async fn inspect_path(path: String) -> Result<PathInspect> {
    tauri::async_runtime::spawn_blocking(move || inspect::inspect(&path))
        .await
        .map_err(|e| AppError::Upstream(format!("识别任务失败：{e}")))?
}

#[tauri::command]
pub async fn dir_size(path: String) -> Result<i64> {
    tauri::async_runtime::spawn_blocking(move || installations::directory_size(&path))
        .await
        .map_err(|e| AppError::Upstream(format!("统计目录大小失败：{e}")))?
}

#[tauri::command]
pub async fn probe_steam_appid(path: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::steam::probe_app_id(std::path::Path::new(&path))
    })
    .await
    .unwrap_or(None)
}

pub const SCAN: &str = "scan";

#[tauri::command]
pub async fn scan_dir(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Mutex<Connection>>>,
    tasks: State<'_, Arc<Tasks>>,
    log: State<'_, Arc<Mutex<EventLog>>>,
    path: String,
) -> Result<Vec<ScanCandidate>> {
    let task = Task::new(SCAN, app, log.inner().clone(), tasks.register(SCAN), 0);
    let conn = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        log::info!("目录扫描开始 {path}");
        let registered = {
            let guard = db::lock(&conn)?;
            installations::registered_dirs(&guard)?
        };
        let result = inspect::scan_root(&path, &registered, &task);
        match &result {
            Ok(found) => log::info!(
                "目录扫描完成 {path}：{} 个候选，{} ms",
                found.len(),
                started.elapsed().as_millis()
            ),
            Err(AppError::Cancelled) => {
                log::info!("目录扫描取消 {path}：{} ms", started.elapsed().as_millis())
            }
            Err(e) => log::warn!("目录扫描失败 {path}：{e}"),
        }
        result
    })
    .await
    .map_err(|e| AppError::Upstream(format!("扫描任务失败：{e}")))?
}

const FRONTEND_LOG_MAX_CHARS: usize = 2000;

#[tauri::command]
pub fn log_frontend(level: String, message: String) {
    let message = if message.chars().count() > FRONTEND_LOG_MAX_CHARS {
        let truncated: String = message.chars().take(FRONTEND_LOG_MAX_CHARS).collect();
        format!("{truncated}…")
    } else {
        message
    };
    match level.as_str() {
        "error" => log::error!(target: "webview", "{message}"),
        "warn" => log::warn!(target: "webview", "{message}"),
        "debug" => log::debug!(target: "webview", "{message}"),
        _ => log::info!(target: "webview", "{message}"),
    }
}

#[tauri::command]
pub fn thumbnail(app: tauri::AppHandle, src: String) -> Result<String> {
    let dir =
        crate::data_dir(&app).map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
    let path = thumbs::cached(&src, &dir)?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn tag_dictionary() -> Result<crate::tagdict::TagDictionary> {
    Ok(crate::tagdict::dictionary())
}

#[tauri::command]
pub fn create_local_tag(shared: Shared<'_>, name: String) -> Result<String> {
    crate::tagstore::create_local_tag(&*lock(&shared)?, &name)
}

fn data_dir_or_err(app: &tauri::AppHandle) -> Result<PathBuf> {
    crate::data_dir(app).map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

#[tauri::command]
pub fn get_config(_app: tauri::AppHandle) -> Result<settings::ConfigView> {
    Ok(settings::view())
}

#[tauri::command]
pub fn update_config(app: tauri::AppHandle, patch: ConfigPatch) -> Result<AppConfig> {
    traced("update_config", || {
        let target = patch.hotkey_binding.as_ref().map(|v| v.as_deref());
        if let Some(binding) = target {
            crate::game_control::install(&app, binding)?;
        }
        settings::patch(&data_dir_or_err(&app)?, patch)
    })
}

#[tauri::command]
pub fn validate_hotkey(app: tauri::AppHandle, binding: String) -> Result<()> {
    crate::game_control::probe(&app, &binding)
}

#[tauri::command]
pub fn resolve_app_quit(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub async fn test_vndb_token(
    token: Option<String>,
    rate: State<'_, Arc<RateLimiter>>,
) -> Result<bool> {
    let resolved = match token.as_deref().map(str::trim) {
        Some(t) if !t.is_empty() => t.to_owned(),
        _ => settings::current()
            .vndb_token_obf
            .as_deref()
            .and_then(settings::deobfuscate_token)
            .ok_or_else(|| AppError::BadRequest("还没有可测试的 VNDB Token".into()))?,
    };
    rate.acquire().await;
    vndb::test_token(vndb::http(), &resolved).await
}

#[tauri::command]
pub async fn sync_vndb(
    app: tauri::AppHandle,
    log: State<'_, Arc<Mutex<EventLog>>>,
    shared: State<'_, Arc<Mutex<Connection>>>,
    rate: State<'_, Arc<RateLimiter>>,
) -> Result<sync::SyncPlan> {
    let result = sync::plan(shared.inner().clone(), rate.inner(), |phase, done, total| {
        let event = TaskEvent {
            phase: phase.to_owned(),
            ts: crate::tasks::now_ms(),
            done,
            total,
            ..Default::default()
        };
        let logged = match log.inner().lock() {
            Ok(mut log) => log.push(SYNC_PROGRESS, event),
            Err(_) => return,
        };
        let _ = app.emit(SYNC_PROGRESS, logged.event);
    })
    .await;
    trace("sync_vndb", result)
}

#[tauri::command]
pub async fn apply_sync_plan(
    app: tauri::AppHandle,
    log: State<'_, Arc<Mutex<EventLog>>>,
    shared: State<'_, Arc<Mutex<Connection>>>,
    tasks: State<'_, Arc<Tasks>>,
    rate: State<'_, Arc<RateLimiter>>,
    decision: sync::PlanDecision,
) -> Result<sync::ApplyReport> {
    let result: Result<sync::ApplyReport> = async {
        let pushes = decision.pushes.clone();
        let mut upload = None;
        if !pushes.is_empty() {
            let config = crate::settings::current();
            let token = config
                .vndb_token_obf
                .as_deref()
                .and_then(crate::settings::deobfuscate_token)
                .ok_or_else(|| AppError::BadRequest("还没有保存 VNDB 令牌".into()))?;
            let http = crate::vndb::http();
            if !crate::vndb::has_listwrite(http, &token).await? {
                return Err(AppError::BadRequest(
                    "Token 没有写入权限，无法上传到 VNDB".into(),
                ));
            }
            let labels = crate::vndb::fetch_label_map(http, &token).await?;
            upload = Some((token, labels));
        }
        let conn = shared.inner().clone();
        let apply_conn = conn.clone();
        let mut report = tauri::async_runtime::spawn_blocking(move || {
            let guard = crate::db::lock(&apply_conn)?;
            sync::apply(&guard, &decision)
        })
        .await
        .map_err(|e| AppError::Upstream(format!("同步应用失败：{e}")))??;

        let Some((token, labels)) = upload else {
            return Ok(report);
        };
        let cancel = tasks.register(VNDB_SYNC_PUSH);
        let http = crate::vndb::http();
        let push_result = sync::push(
            conn,
            &pushes,
            rate.inner(),
            &cancel,
            &sync::PushConfig::default(),
            sync::LiveUploader {
                http,
                token: token.as_str(),
                labels: &labels,
            },
            |phase, done, total| {
                let event = TaskEvent {
                    phase: phase.to_owned(),
                    ts: crate::tasks::now_ms(),
                    done,
                    total,
                    ..Default::default()
                };
                if let Ok(mut log) = log.inner().lock() {
                    let logged = log.push(SYNC_PROGRESS, event);
                    let _ = app.emit(SYNC_PROGRESS, logged.event);
                }
                if let (Some(d), Some(_)) = (done, total) {
                    report.pushed = d as usize;
                }
            },
        )
        .await;
        match push_result {
            Ok(_) => {}
            Err(AppError::Cancelled) => report.cancelled = true,
            Err(e) => {
                return Err(AppError::Upstream(format!(
                    "本地更改已应用，但写入 VNDB 时中断：{e}"
                )))
            }
        }
        Ok(report)
    }
    .await;
    trace("apply_sync_plan", result)
}

#[tauri::command]
pub async fn start_backfill(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Mutex<Connection>>>,
    rate: State<'_, Arc<RateLimiter>>,
    events: State<'_, Arc<Mutex<EventLog>>>,
    tasks: State<'_, Arc<Tasks>>,
    game_ids: Option<Vec<String>>,
) -> Result<backfill::BackfillReport> {
    traced("start_backfill", || {
        if backfill::busy() {
            return Err(AppError::Conflict("补全任务正在进行中".into()));
        }
        let items = {
            let guard = lock(&shared)?;
            match &game_ids {
                Some(ids) if !ids.is_empty() => backfill::items_by_ids(&guard, ids)?,
                _ => backfill::scan(&guard)?,
            }
        };
        let total = items.len();
        let run_id = backfill::reset(&items);
        tauri::async_runtime::spawn(backfill::run(
            shared.inner().clone(),
            rate.inner().clone(),
            app,
            events.inner().clone(),
            tasks.inner().clone(),
            run_id,
            items,
        ));
        Ok(backfill::BackfillReport {
            total,
            ..Default::default()
        })
    })
}

#[tauri::command]
pub async fn backfill_single(
    app: tauri::AppHandle,
    shared: State<'_, Arc<Mutex<Connection>>>,
    rate: State<'_, Arc<RateLimiter>>,
    events: State<'_, Arc<Mutex<EventLog>>>,
    tasks: State<'_, Arc<Tasks>>,
    game_id: String,
) -> Result<backfill::BackfillItemState> {
    backfill::fill_single(
        shared.inner().clone(),
        rate.inner().clone(),
        app,
        events.inner().clone(),
        tasks.inner().clone(),
        game_id,
    )
    .await
}

#[tauri::command]
pub fn backfill_status(
    shared: State<'_, Arc<Mutex<Connection>>>,
) -> Result<backfill::BackfillStatus> {
    let guard = lock(&shared)?;
    backfill::status_or_plan(&guard)
}

#[tauri::command]
pub fn backfill_item(game_id: String) -> Option<backfill::BackfillItemState> {
    backfill::item_state(&game_id)
}

#[tauri::command]
pub fn pause_backfill() -> backfill::BackfillStatus {
    backfill::set_paused(true)
}

#[tauri::command]
pub fn resume_backfill() -> backfill::BackfillStatus {
    backfill::set_paused(false)
}

#[tauri::command]
pub fn backfill_runs(
    shared: State<'_, Arc<Mutex<Connection>>>,
    limit: Option<usize>,
) -> Result<Vec<backfill::BackfillRunSummary>> {
    let guard = lock(&shared)?;
    backfill::runs(&guard, limit.unwrap_or(20))
}

#[tauri::command]
pub fn backfill_run(
    shared: State<'_, Arc<Mutex<Connection>>>,
    id: i64,
) -> Result<Option<backfill::BackfillRunDetail>> {
    let guard = lock(&shared)?;
    backfill::run_detail(&guard, id)
}

#[tauri::command]
pub fn allow_local_file(app: tauri::AppHandle, path: String) -> Result<()> {
    let path = PathBuf::from(path.trim());
    let meta = std::fs::metadata(&path).map_err(|_| AppError::BadRequest("文件不存在".into()))?;
    if !meta.is_file() {
        return Err(AppError::BadRequest("不是文件".into()));
    }
    app.asset_protocol_scope()
        .allow_file(&path)
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))
}

#[tauri::command]
pub fn path_exists(path: String) -> Result<bool> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    Ok(Path::new(trimmed).is_file())
}

#[tauri::command]
pub fn create_backup(shared: Shared<'_>, app: tauri::AppHandle) -> Result<backup::BackupMeta> {
    traced("create_backup", || {
        backup::create_backup(shared.inner(), &data_dir_or_err(&app)?)
    })
}

#[tauri::command]
pub fn list_backups(app: tauri::AppHandle) -> Result<Vec<backup::BackupMeta>> {
    backup::list_backups(&data_dir_or_err(&app)?)
}

#[tauri::command]
pub fn restore_backup(shared: Shared<'_>, app: tauri::AppHandle, id: String) -> Result<()> {
    traced("restore_backup", || {
        backup::restore_backup(shared.inner(), &data_dir_or_err(&app)?, &id)
    })
}

#[tauri::command]
pub fn delete_backup(app: tauri::AppHandle, id: String) -> Result<()> {
    traced("delete_backup", || {
        backup::delete_backup(&data_dir_or_err(&app)?, &id)
    })
}
