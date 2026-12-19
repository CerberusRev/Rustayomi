// Tauri IPC layer - typed invoke stubs
// These correspond to #[tauri::command] handlers in the Rust backend
//
// In Tauri 2, `invoke` is injected into the page by the runtime at
// `window.__TAURI__.invoke`. We polyfill the old @tauri/api import so
// the existing screens keep working without a bundler.
const invoke = window.__TAURI__?.invoke
  ? (...args) => window.__TAURI__.invoke(...args)
  : async () => {
      throw new Error('Tauri API not available (running outside Tauri)');
    };

// Debug: Check Tauri availability
console.log('[DEBUG JS] window.__TAURI__:', window.__TAURI__);
console.log('[DEBUG JS] window.__TAURI__?.invoke:', window.__TAURI__?.invoke);

// Backend API types
/** @type {import('./types.js').Manga} */
const MangaType = {};

/** @type {import('./types.js').ApiResponse} */
const ApiResponseType = {};

// Initialize the app — transition from loading screen to home screen
document.addEventListener('DOMContentLoaded', async () => {
  try {
    const response = await invoke('list_mangas');
    console.log('Manga data loaded:', response);
    // TODO: Render manga list in UI
  } catch (error) {
    console.error('Failed to load manga data:', error);
  }

  // Loading phase complete: show the home screen content
  // (real home UI rendering is wired per-screen; this replaces the loader)
  const root = document.getElementById('root');
  if (root) {
    root.innerHTML = `
      <div style="display:flex;flex-direction:column;align-items:center;justify-content:center;height:100vh;text-align:center;color:#e0e0e0;">
        <img src="logo.png" alt="Tetsuyomi" style="width:120px;height:auto;margin-bottom:24px;">
        <h2 style="color:#03dac6;margin-bottom:8px;">Tetsuyomi</h2>
        <p style="color:#b0b0b0;">Library loaded — navigate using the app.</p>
      </div>
    `;
  }
});

// Home screen invoke calls
async function listMangas() {
  console.log('[DEBUG JS] Calling list_mangas...');
  try {
    const result = await invoke('list_mangas');
    console.log('[DEBUG JS] list_mangas result:', result);
    return result;
  } catch (e) {
    console.error('[DEBUG JS] list_mangas error:', e);
    throw e;
  }
}

async function getMangaDetails(id) {
  return invoke('get_manga_details', { id });
}

async function searchMangas(query) {
  return invoke('search_mangas', { query });
}

// Manga detail screen invoke calls
async function fetchChapters(mangaId) {
  return invoke('fetch_chapters', { mangaId });
}

async function getReadingStats(mangaId) {
  return invoke('get_reading_stats', { mangaId });
}

// Reader screen invoke calls
async function getChapterPages(chapterId) {
  return invoke('get_chapter_pages', { chapterId });
}

async function savePageProgress(mangaId, chapterId, page) {
  return invoke('save_page_progress', { mangaId, chapterId, page });
}

async function getReaderSettings() {
  return invoke('get_reader_settings');
}

async function saveReaderSettings(settings) {
  return invoke('save_reader_settings', { settings });
}

// Settings > Appearance invoke calls
async function getAppearanceSettings() {
  return invoke('get_appearance_settings');
}

async function saveAppearanceSettings(settings) {
  return invoke('save_appearance_settings', { settings });
}

// Settings > Browse invoke calls
async function getBrowseSettings() {
  return invoke('get_browse_settings');
}

async function saveBrowseSettings(settings) {
  return invoke('save_browse_settings', { settings });
}

async function scanExtensionsNow() {
  return invoke('scan_extensions_now');
}

// Settings > Data & Sync invoke calls
async function getSyncSettings() {
  return invoke('get_sync_settings');
}

async function saveSyncSettings(settings) {
  return invoke('save_sync_settings', { settings });
}

async function createBackup(includeManga) {
  return invoke('create_backup', { includeManga });
}

async function pickBackupFile() {
  return invoke('pick_backup_file');
}

async function restoreBackup(path) {
  return invoke('restore_backup', { path });
}

async function syncNow() {
  return invoke('sync_now');
}

// ===== Google Drive invoke calls =====

async function gdriveConnect() {
  return invoke('gdrive_connect');
}

async function gdriveUploadBackup(includeManga) {
  return invoke('gdrive_upload_backup', { includeManga });
}

async function gdriveListBackups() {
  return invoke('gdrive_list_backups');
}

async function gdriveStatus() {
  return invoke('gdrive_status');
}

async function gdriveDisconnect() {
  return invoke('gdrive_disconnect');
}

// Sources screen invoke calls
async function listSources() {
  return invoke('list_sources');
}

async function getSourceDetails(id) {
  return invoke('get_source_details', { id });
}

async function updateSource(id) {
  return invoke('update_source', { id });
}

// Browse source screen invoke calls
async function listSavedSearches(sourceId) {
  return invoke('list_saved_searches', { sourceId });
}

async function saveSearch(sourceId, name, query, filters = {}) {
  return invoke('save_search', { sourceId, name, query, filters });
}

async function deleteSavedSearch(id) {
  return invoke('delete_saved_search', { id });
}

// Search screen invoke calls
async function searchSourceMangasBySource(sourceId, query, filters = {}) {
  return invoke('search_source_mangas', { sourceId, query, filters });
}

// Extension details screen invoke calls
async function getExtensionDetails(id) {
  return invoke('get_extension_details', { id });
}

async function updateExtension(id) {
  return invoke('get_extension_details', { id });
}

async function uninstallExtension(id) {
  return invoke('uninstall_extension', { id });
}

// Expose for inline event handlers in HTML screens
window.listMangas = listMangas;
window.getMangaDetails = getMangaDetails;
window.searchMangas = searchMangas;
window.fetchChapters = fetchChapters;
window.getReadingStats = getReadingStats;
window.getChapterPages = getChapterPages;
window.savePageProgress = savePageProgress;
window.getReaderSettings = getReaderSettings;
window.saveReaderSettings = saveReaderSettings;
window.getAppearanceSettings = getAppearanceSettings;
window.saveAppearanceSettings = saveAppearanceSettings;
window.getBrowseSettings = getBrowseSettings;
window.saveBrowseSettings = saveBrowseSettings;
window.scanExtensionsNow = scanExtensionsNow;
window.getSyncSettings = getSyncSettings;
window.saveSyncSettings = saveSyncSettings;
window.createBackup = createBackup;
window.pickBackupFile = pickBackupFile;
window.restoreBackup = restoreBackup;
window.syncNow = syncNow;
window.gdriveConnect = gdriveConnect;
window.gdriveUploadBackup = gdriveUploadBackup;
window.gdriveListBackups = gdriveListBackups;
window.gdriveStatus = gdriveStatus;
window.gdriveDisconnect = gdriveDisconnect;
window.listSources = listSources;
window.getSourceDetails = getSourceDetails;
window.updateSource = updateSource;
window.listSavedSearches = listSavedSearches;
window.saveSearch = saveSearch;
window.deleteSavedSearch = deleteSavedSearch;
window.searchSourceMangasBySource = searchSourceMangasBySource;
window.getExtensionDetails = getExtensionDetails;
window.updateExtension = updateExtension;
window.uninstallExtension = uninstallExtension;
