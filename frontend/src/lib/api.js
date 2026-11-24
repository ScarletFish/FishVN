import { invoke } from '@tauri-apps/api/core';
import { DEV_HTTP, DEV_HTTP_BASE } from './env.js';
import { ensureBackend } from './dev-backend.js';
import { report } from './frontend-log.js';

function toSnake(args) {
  return Object.fromEntries(
    Object.entries(args ?? {}).map(([k, v]) => [
      k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`),
      v,
    ]),
  );
}

async function overHttp(command, args) {
  await ensureBackend();
  const res = await fetch(`${DEV_HTTP_BASE}/${command}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(toSnake(args)),
  });
  const text = await res.text();
  if (!res.ok) throw new Error(text);
  return JSON.parse(text);
}

async function call(command, args) {
  try {
    if (DEV_HTTP) return await overHttp(command, args);
    return await invoke(command, args);
  } catch (e) {
    report('warn', `IPC 失败 ${command}：${e}`);
    throw new Error(e);
  }
}

let gamesCache = null;

export const api = {
  listGames: async () => {
    if (gamesCache) return gamesCache;
    const data = await call('list_games');
    gamesCache = data;
    return data;
  },
  invalidateGames: () => {
    gamesCache = null;
  },
  queryGames: (spec) => call('query_games', { spec }),
  queryCharacters: (spec) => call('query_characters', { spec }),
  listStaff: () => call('list_staff'),
  updateStaff: (patch) => call('update_staff', { patch }),
  mergeStaff: (merge) => call('merge_staff', { merge }),
  dashboardStats: () => call('dashboard_stats'),
  dashboardRecent: () => call('dashboard_recent'),
  showcaseItems: () => call('showcase_items'),
  dashboardTagCloud: () => call('dashboard_tag_cloud'),
  libraryTags: (includeExcluded = false) => call('library_tags', { includeExcluded }),
  libraryTraits: () => call('library_traits'),
  dashboardActivity: (granularity = 'month') => call('dashboard_activity', { granularity }),
  dashboardGameTrend: () => call('dashboard_game_trend'),
  dashboardPlaytimeTop: () => call('dashboard_playtime_top'),
  dashboardReleaseEras: (status = null) => call('dashboard_release_eras', { status }),
  dashboardLengthCompare: () => call('dashboard_length_compare'),
  dashboardLengthBuckets: () => call('dashboard_length_buckets'),
  getGame: (id) => call('get_game', { id }),
  createGame: async (input) => {
    const result = await call('create_game', { input });
    gamesCache = null;
    return result;
  },
  updateGame: async (id, patch) => {
    const result = await call('update_game', { id, patch });
    gamesCache = null;
    return result;
  },
  deleteGame: async (id, removeFiles = false) => {
    const result = await call('delete_game', { id, removeFiles });
    gamesCache = null;
    return result;
  },
  getGameState: (id) => call('get_game_state', { id }),
  updateGameState: (id, patch) => call('update_game_state', { id, patch }),
  listInstallations: (gameId) => call('list_installations', gameId ? { gameId } : {}),
  getInstallation: (id) => call('get_installation', { id }),
  createInstallation: (input) => call('create_installation', { input }),
  updateInstallation: (id, patch) => call('update_installation', { id, patch }),
  deleteInstallation: (id) => call('delete_installation', { id }),
  saveInstallations: async (gameId, entries) => {
    const result = await call('save_installations', { gameId, entries });
    gamesCache = null;
    return result;
  },
  launchGame: (id) => call('launch_game', { id }),
  listActiveSessions: () => call('list_active_sessions'),
  gamePlayLog: (id) => call('game_play_log', { id }),
  captureScreenshot: (gameName) => call('capture_screenshot', { gameName }),
  openScreenshotDir: (gameName) => call('open_screenshot_dir', { gameName }),
  searchVndb: (keyword) => call('search_vndb', { keyword }),
  fetchVnMetadata: (vndbId) => call('fetch_vn_metadata', { vndbId }),
  cancelTask: (task) => call('cancel_task', { task }),
  inspectPath: (path) => call('inspect_path', { path }),
  scanDir: (path) => call('scan_dir', { path }),
  dirSize: (path) => call('dir_size', { path }),
  probeSteamAppid: (path) => call('probe_steam_appid', { path }),
  pathExists: (path) => call('path_exists', { path }),
  getGameMetadata: (id) => call('get_game_metadata', { id }),
  updateGameMetadata: (id, patch) => call('update_game_metadata', { id, patch }),
  getConfig: () => call('get_config'),
  updateConfig: (patch) => call('update_config', { patch }),
  validateHotkey: (binding) => call('validate_hotkey', { binding }),
  testVndbToken: (token) =>
    token ? call('test_vndb_token', { token }) : call('test_vndb_token'),
  syncVndb: () => call('sync_vndb'),
  applySyncPlan: (decision) => call('apply_sync_plan', { decision }),
  startBackfill: (gameIds) => call('start_backfill', { gameIds }),
  backfillSingle: (gameId) => call('backfill_single', { gameId }),
  backfillStatus: () => call('backfill_status'),
  backfillItem: (gameId) => call('backfill_item', { gameId }),
  eventsSince: (after) => call('events_since', { after }),
  pauseBackfill: () => call('pause_backfill'),
  resumeBackfill: () => call('resume_backfill'),
  backfillRuns: (limit) => call('backfill_runs', { limit }),
  backfillRun: (id) => call('backfill_run', { id }),
  tagDictionary: () => call('tag_dictionary'),
  createLocalTag: (name) => call('create_local_tag', { name }),
  listGameCharacters: (id) => call('list_game_characters', { id }),
  saveGameCharacters: (id, characters) => call('save_game_characters', { id, characters }),
  allowLocalFile: (path) => call('allow_local_file', { path }),
  thumbnail: (src) => call('thumbnail', { src }),
  createBackup: () => call('create_backup'),
  listBackups: () => call('list_backups'),
  restoreBackup: (id) => call('restore_backup', { id }),
  deleteBackup: (id) => call('delete_backup', { id }),
  writeTextFile: (path, contents) => call('write_text_file', { path, contents }),
};
