import { setupExtensions } from "./extensions.js";
import {
  applyAppSettings,
  DEFAULT_APP_SETTINGS,
  loadAppSettings,
  saveAppSettings,
  setupSettings,
} from "./settings.js";

const byId = id => document.getElementById(id);
const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
const progressKey = "tetsuyomi.progress";
const libraryKey = "tetsuyomi.library";
const prefsKey = "tetsuyomi.uiPrefs";
const metaKey = "tetsuyomi.mangaMeta";
const readerPrefsKey = "tetsuyomi.readerPrefs";
const categoriesKey = "tetsuyomi.categories";
const mangaCategoriesKey = "tetsuyomi.mangaCategories";
const hiddenLibraryKey = "tetsuyomi.hiddenLibraryIds";

const READER_MODE_LABELS = {
  "long-strip": "Long strip",
  "long-strip-gaps": "Long strip (gaps)",
  rtl: "Right to left",
  ltr: "Left to right",
};

const statusNames = {
  1: "Ongoing",
  2: "Completed",
  3: "Licensed",
  4: "Publishing finished",
  5: "Cancelled",
  6: "On hiatus",
};

const statusEl = byId("status");
const statusActions = byId("status-actions");
const retryBtn = byId("retry");
const openWebViewBtn = byId("open-webview");
const webviewTopBtn = byId("webview-btn");
const results = byId("results");
const previous = byId("previous");
const next = byId("next");
const image = byId("page-image");
const tabs = byId("home-tabs");
const sourceQuery = byId("source-query");
const moreManga = byId("more-manga");
const libraryQuery = byId("library-query");
const libraryQueryClear = byId("library-query-clear");
const overflowBtn = byId("overflow-btn");
const overflowMenu = byId("overflow-menu");
const backdrop = byId("sheet-backdrop");

const transferButtons = new Map();
const queueRows = new Map();
const transfers = new Map();
const coverCache = new Map();
const MAX_COVER_CACHE = 150;
const MAX_CONCURRENT_COVERS = 4;
const coverWaitQueue = [];
let activeCoverLoads = 0;
let toastTimer = null;
const pendingCovers = new WeakMap();
const coverObserver = new IntersectionObserver(entries => {
  for (const { target, isIntersecting } of entries) {
    if (!isIntersecting) continue;
    coverObserver.unobserve(target);
    const manga = pendingCovers.get(target);
    pendingCovers.delete(target);
    if (manga) loadCover(target, manga);
  }
}, { rootMargin: "180px" });

let appSettings = loadAppSettings();
applyAppSettings(appSettings);
const initialTab = appSettings.startTab === "last"
  ? (appSettings.lastMainTab || "library")
  : (appSettings.startTab || "library");
let view = { kind: initialTab };
let activeLibraryCategory = "all";
let lastWindowScrollY = 0;
let lastStripScrollY = 0;
const pagedPrefetchCache = new Map();
let categoriesSheetManga = null;
let mangaActionTarget = null;
let pinSheetMode = "unlock";
let sourceFiltersKey = null;
let sourceDefaultFilters = [];
let sourceFilterDraft = [];
let sourceFiltersActive = false;
let sourceBrowseMode = "popular";
let sourceSupportsLatest = false;

const NSFW_TAGS = new Set([
  "hentai",
  "pornographic",
  "erotica",
  "adult",
  "smut",
  "nsfw",
  "18+",
  "doujinshi",
  "explicit",
]);

function isNsfwTitle(manga) {
  const tags = (manga?.genre || "").split(",").map(s => s.trim().toLocaleLowerCase()).filter(Boolean);
  return tags.some(tag => NSFW_TAGS.has(tag));
}
let requestId = 0;
let pageCount = 0;
let currentPage = 0;
let imageUrl;
let downloads = [];
let chapters = [];
let readerMangaChapters = [];
let readerMangaChaptersId = null;
let currentManga;
let chapterSortAsc = false;
let recentsFilter = "all";
let activeSheetId = null;
let selectionMode = false;
const selectedChapterIds = new Set();
let actionSheetChapter = null;
let readerSheetScope = "series";
let stripObserver = null;
let stripBlobUrls = [];
let stripPageQueue = [];
let activeStripLoads = 0;
let stripScrollRaf = 0;
let lastTapTime = 0;
let tapToggleTimer = null;
let touchStartX = 0;
let touchStartY = 0;

function readStorage(key, fallback) {
  try {
    const raw = localStorage.getItem(key);
    return raw ? JSON.parse(raw) : fallback;
  } catch {
    return fallback;
  }
}

function writeStorage(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
    return true;
  } catch {
    return false;
  }
}

function savedLibrary() {
  const library = readStorage(libraryKey, []);
  return Array.isArray(library) ? library : [];
}

function savedProgress() {
  const data = readStorage(progressKey, null);
  return {
    last: data?.last || null,
    chapters: data?.chapters || {},
    finished: data?.finished || {},
    history: Array.isArray(data?.history) ? data.history : [],
  };
}

function savedMeta() {
  const data = readStorage(metaKey, null);
  return data && typeof data === "object" ? data : {};
}

function savedCategories() {
  const list = readStorage(categoriesKey, []);
  return Array.isArray(list) ? list.filter(c => c && c.id && c.name) : [];
}

function saveCategories(list) {
  writeStorage(categoriesKey, list);
}

function savedMangaCategories() {
  const map = readStorage(mangaCategoriesKey, null);
  return map && typeof map === "object" ? map : {};
}

function savedHiddenIds() {
  const list = readStorage(hiddenLibraryKey, []);
  return new Set(Array.isArray(list) ? list : []);
}

function saveHiddenIds(set) {
  writeStorage(hiddenLibraryKey, Array.from(set));
}

function isHiddenManga(mangaId) {
  return Boolean(mangaId && savedHiddenIds().has(mangaId));
}

function setMangaHidden(manga, makeHidden) {
  if (!manga?.id) return;
  const library = savedLibrary();
  if (makeHidden && !library.some(entry => entry.id === manga.id)) {
    writeStorage(libraryKey, [...library, manga]);
  }
  const hidden = savedHiddenIds();
  if (makeHidden) hidden.add(manga.id);
  else hidden.delete(manga.id);
  saveHiddenIds(hidden);
  showToast(makeHidden ? `Moved "${manga.title}" to Hidden library` : `Moved "${manga.title}" to Main library`);
  if (view.kind === "library") renderLibrary(false);
  else if (view.kind === "hidden-library") renderLibrary(true);
  else if (view.kind === "chapters" && currentManga?.id === manga.id) showManga(currentManga);
  settingsApi.refresh();
}

function removeMangaFromLibrary(manga) {
  if (!manga?.id) return false;
  if (appSettings.confirmRemoveLibrary && !window.confirm(`Remove "${manga.title}" from your library?`)) {
    return false;
  }
  const updated = savedLibrary().filter(entry => entry.id !== manga.id);
  if (!writeStorage(libraryKey, updated)) {
    setStatus("Could not update your library.");
    return false;
  }
  const hidden = savedHiddenIds();
  if (hidden.delete(manga.id)) saveHiddenIds(hidden);
  setMangaCategoryIds(manga.id, []);
  return true;
}

async function hashPin(pin) {
  const clean = String(pin || "").trim();
  if (window.crypto?.subtle) {
    const buf = await window.crypto.subtle.digest("SHA-256", new TextEncoder().encode(`tetsuyomi-pin:${clean}`));
    return Array.from(new Uint8Array(buf)).map(b => b.toString(16).padStart(2, "0")).join("");
  }
  // Fallback deterministic hash if SubtleCrypto is unavailable.
  let h = 2166136261;
  for (let i = 0; i < clean.length; i++) {
    h ^= clean.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return `fnv:${(h >>> 0).toString(16)}`;
}

function openHiddenLibrary() {
  if (appSettings.hiddenPinHash) {
    pinSheetMode = "unlock";
    byId("pin-sheet-title").textContent = "Unlock Hidden library";
    byId("pin-sheet-subtitle").textContent = "Enter your PIN to view hidden titles";
    byId("pin-input").value = "";
    byId("pin-error").hidden = true;
    byId("pin-clear-btn").hidden = true;
    byId("pin-submit-btn").textContent = "Unlock";
    openSheet("pin-sheet");
    setTimeout(() => byId("pin-input").focus(), 100);
    return;
  }
  navigate({ kind: "hidden-library" });
}

function openHiddenPinSetup() {
  pinSheetMode = "setup";
  const hasPin = Boolean(appSettings.hiddenPinHash);
  byId("pin-sheet-title").textContent = hasPin ? "Change Hidden library PIN" : "Set Hidden library PIN";
  byId("pin-sheet-subtitle").textContent = "Enter a 4–8 digit numeric PIN";
  byId("pin-input").value = "";
  byId("pin-error").hidden = true;
  byId("pin-clear-btn").hidden = !hasPin;
  byId("pin-submit-btn").textContent = "Save PIN";
  openSheet("pin-sheet");
  setTimeout(() => byId("pin-input").focus(), 100);
}

function openMangaActionSheet(manga) {
  mangaActionTarget = manga;
  const hidden = isHiddenManga(manga.id);
  byId("manga-action-title").textContent = manga.title;
  byId("manga-action-subtitle").textContent = hidden ? "In Hidden library" : "In Main library";
  byId("manga-act-hidden-label").textContent = hidden ? "Move to Main library" : "Move to Hidden library";
  byId("manga-act-categories").hidden = savedCategories().length === 0;
  openSheet("manga-action-sheet");
}

function getMangaCategoryIds(mangaId) {
  const map = savedMangaCategories();
  return Array.isArray(map[mangaId]) ? map[mangaId] : [];
}

function setMangaCategoryIds(mangaId, ids) {
  const map = savedMangaCategories();
  const clean = Array.from(new Set(ids.filter(Boolean)));
  if (clean.length) map[mangaId] = clean;
  else delete map[mangaId];
  writeStorage(mangaCategoriesKey, map);
}

function syncNativeHostSettings() {
  const inReader = view?.kind === "reader";
  const inHiddenContext = view?.kind === "hidden-library"
    || (inReader && isHiddenManga(view?.manga?.id))
    || (view?.kind === "chapters" && isHiddenManga(view?.manga?.id));
  const keepScreenOn = inReader && Boolean(appSettings.keepScreenOn);
  const secureScreen = appSettings.secureScreen === "always"
    || (appSettings.secureScreen === "incognito" && (Boolean(appSettings.incognitoMode) || inHiddenContext));
  const orientation = inReader ? (appSettings.readerOrientation || "free") : "free";
  invoke("host_utility", { action: "set_window_flags", payload: { keepScreenOn, secureScreen } }).catch(() => {});
  invoke("host_utility", { action: "set_orientation", payload: { mode: orientation } }).catch(() => {});
  invoke("host_utility", {
    action: "set_notification_privacy",
    payload: { hideContent: Boolean(appSettings.hideNotificationContent) },
  }).catch(() => {});
}

function updateMangaMeta(mangaId, patch) {
  const meta = savedMeta();
  meta[mangaId] = { ...(meta[mangaId] || {}), ...patch, updatedAt: Date.now() };
  writeStorage(metaKey, meta);
}

function loadPrefs() {
  const saved = readStorage(prefsKey, null);
  return {
    sort: saved?.sort || "title",
    asc: saved?.asc ?? true,
    display: saved?.display || "comfortable",
    filters: {
      downloaded: Boolean(saved?.filters?.downloaded),
      unread: Boolean(saved?.filters?.unread),
      started: Boolean(saved?.filters?.started),
    },
  };
}

let prefs = loadPrefs();

function savePrefs() {
  writeStorage(prefsKey, prefs);
}

function loadReaderPrefs() {
  const saved = readStorage(readerPrefsKey, null);
  return {
    defaults: {
      mode: saved?.defaults?.mode || "long-strip",
      scale: saved?.defaults?.scale || "fit-screen",
      zoom: Number(saved?.defaults?.zoom) || 100,
    },
    perManga: saved?.perManga && typeof saved.perManga === "object" ? saved.perManga : {},
  };
}

let readerPrefs = loadReaderPrefs();

function saveReaderPrefs() {
  writeStorage(readerPrefsKey, readerPrefs);
}

function activeReaderConfig(mangaId = view?.manga?.id) {
  const override = mangaId ? readerPrefs.perManga[mangaId] : null;
  return {
    mode: override?.mode || readerPrefs.defaults.mode || "long-strip",
    scale: override?.scale || readerPrefs.defaults.scale || "fit-screen",
    zoom: Number(override?.zoom || readerPrefs.defaults.zoom || 100),
  };
}

function isLongStripMode(mode) {
  return mode === "long-strip" || mode === "long-strip-gaps";
}

function syncLibraryEntry(manga) {
  const library = savedLibrary();
  const idx = library.findIndex(entry => entry.id === manga.id);
  if (idx < 0) return;
  const merged = { ...library[idx], ...manga };
  library[idx] = merged;
  writeStorage(libraryKey, library);
}

function storeProgress(manga, chapter, page) {
  if (appSettings.incognitoMode) return;
  const state = savedProgress();
  state.last = { manga, chapter };
  state.chapters[chapter.id] = page;
  const completed = pageCount > 0 && page + 1 === pageCount;
  if (completed && appSettings.autoMarkReadAtLastPage !== false) {
    state.finished[chapter.id] = true;
  }
  if (appSettings.saveReadingHistory !== false) {
    const entry = {
      manga,
      chapter,
      page,
      pageCount,
      readAt: Date.now(),
    };
    state.history = [
      entry,
      ...state.history.filter(item => item.manga?.id !== manga.id),
    ].slice(0, 80);
  }
  if (!writeStorage(progressKey, state)) {
    setStatus("Could not save your reading progress.");
  }
  if (completed) {
    const mode = appSettings.removeAfterReadMode || (appSettings.autoDeleteAfterRead ? "last" : "disabled");
    if (mode !== "disabled") {
      const offset = mode === "third" ? 2 : mode === "second" ? 1 : 0;
      let targetChapterId = offset === 0 ? chapter.id : null;
      if (offset > 0 && readerMangaChaptersId === manga.id && readerMangaChapters.length) {
        const ordered = readingOrderChapters(readerMangaChapters.map(ch => ({ manga, chapter: ch })));
        const idx = ordered.findIndex(item => item.chapter.id === chapter.id);
        if (idx - offset >= 0) targetChapterId = ordered[idx - offset].chapter.id;
      }
      if (targetChapterId && isDownloaded(targetChapterId)) {
        deleteDownload(targetChapterId, true);
      }
    }
  }
}

function svgEl(markup) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = markup;
  return svg;
}

const ICONS = {
  book: '<path d="M2 5.5A2.5 2.5 0 0 1 4.5 3H11v16H4.5A2.5 2.5 0 0 0 2 21.5v-16Zm20 0A2.5 2.5 0 0 0 19.5 3H13v16h6.5a2.5 2.5 0 0 1 2.5 2.5v-16Z" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/>',
  heartOutline: '<path d="M12 20.5s-7.5-4.7-9.2-9.2C1.6 8.2 3.7 5 6.9 5c1.9 0 3.5 1 4.4 2.4h1.4C13.6 6 15.2 5 17.1 5c3.2 0 5.3 3.2 4.1 6.3-1.7 4.5-9.2 9.2-9.2 9.2Z" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/>',
  heartFilled: '<path d="M12 21s-7.8-4.9-9.5-9.5C1.2 8.2 3.5 4.8 7 4.8c2 0 3.7 1.1 4.6 2.5h.8c.9-1.4 2.6-2.5 4.6-2.5 3.5 0 5.8 3.4 4.5 6.7C19.8 16.1 12 21 12 21Z" fill="currentColor"/>',
  play: '<path d="M7 5.5v13l11-6.5-11-6.5Z" fill="currentColor"/>',
  download: '<path d="M12 4v11m0 0-4-4m4 4 4-4M5 19h14" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>',
  checkCircle: '<circle cx="12" cy="12" r="9" fill="currentColor" opacity="0.2"/><path d="m8.5 12.2 2.3 2.3 4.8-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  trash: '<path d="M4 6h16M9 6V4h6v2m-8 0 1 14h8l1-14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
};

function clearResults() {
  for (const c of results.querySelectorAll(".cover")) coverObserver.unobserve(c);
  results.replaceChildren();
  transferButtons.clear();
  queueRows.clear();
}

function showToast(message, isError = false) {
  const toast = byId("toast");
  if (!toast || !message) return;
  toast.textContent = message;
  toast.className = isError ? "toast toast-error" : "toast";
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { toast.hidden = true; }, isError ? 4500 : 2400);
}

function setStatus(message = "", action, webviewCtx = null) {
  statusEl.textContent = message;
  retryBtn.hidden = !action;
  retryBtn.onclick = action || null;
  openWebViewBtn.hidden = !webviewCtx;
  openWebViewBtn.onclick = webviewCtx
    ? () => launchWebView(webviewCtx.source, webviewCtx.url, action)
    : null;
  statusActions.hidden = retryBtn.hidden && openWebViewBtn.hidden;
}

async function launchWebView(source, url, onClosed) {
  if (!source) return;
  try {
    await invoke("open_source_webview", { source, url: url || null });
    if (onClosed) onClosed();
  } catch (error) {
    setStatus(String(error), onClosed || null);
  }
}

function releaseImage() {
  image.removeAttribute("src");
  if (imageUrl) URL.revokeObjectURL(imageUrl);
  imageUrl = undefined;
  clearPagedPrefetch();
  clearStripReader();
}

function clearStripReader() {
  if (stripObserver) {
    stripObserver.disconnect();
    stripObserver = null;
  }
  stripPageQueue = [];
  activeStripLoads = 0;
  for (const url of stripBlobUrls) URL.revokeObjectURL(url);
  stripBlobUrls = [];
  const strip = byId("reader-strip");
  if (strip) strip.replaceChildren();
  const footer = byId("strip-footer");
  if (footer) footer.hidden = true;
}

function cover(manga) {
  const artwork = document.createElement("span");
  const title = (manga?.title || "R").trim();
  const tone = (title.codePointAt(0) || 0) % 4;
  artwork.className = tone ? `cover cover-tone-${tone}` : "cover";
  artwork.setAttribute("aria-hidden", "true");
  const initial = document.createElement("span");
  initial.className = "cover-initial";
  initial.textContent = Array.from(title)[0]?.toUpperCase() || "R";
  artwork.append(initial);
  if (manga?.source && manga?.cover) {
    pendingCovers.set(artwork, manga);
    coverObserver.observe(artwork);
  }
  return artwork;
}

function coverCacheKey(manga) {
  return `${manga.source.packageName}\0${manga.source.sourceId}\0${manga.cover}`;
}

function cacheCoverUrl(key, url) {
  if (coverCache.has(key)) {
    const existing = coverCache.get(key);
    if (existing !== url) URL.revokeObjectURL(existing);
    coverCache.delete(key);
  }
  coverCache.set(key, url);
  while (coverCache.size > MAX_COVER_CACHE) {
    const oldestKey = coverCache.keys().next().value;
    const oldestUrl = coverCache.get(oldestKey);
    coverCache.delete(oldestKey);
    if (oldestUrl) URL.revokeObjectURL(oldestUrl);
  }
}

function attachCoverUrl(element, url) {
  if (!element.isConnected || element.querySelector("img")) return;
  const artwork = new Image();
  artwork.alt = "";
  artwork.src = url;
  artwork.decoding = "async";
  element.append(artwork);
}

function drainCoverQueue() {
  while (activeCoverLoads < MAX_CONCURRENT_COVERS && coverWaitQueue.length) {
    const task = coverWaitQueue.shift();
    if (!task.element.isConnected) continue;
    activeCoverLoads++;
    fetchCoverTask(task).finally(() => {
      activeCoverLoads--;
      drainCoverQueue();
    });
  }
}

async function fetchCoverTask({ element, manga, key }) {
  if (!element.isConnected) return;
  const cached = coverCache.get(key);
  if (cached) {
    attachCoverUrl(element, cached);
    return;
  }
  for (let attempt = 0; attempt < 2; attempt++) {
    if (!element.isConnected) return;
    try {
      const bytes = await invoke("source_cover", { source: manga.source, url: manga.cover });
      if (!element.isConnected) return;
      const url = URL.createObjectURL(new Blob([bytes]));
      const artwork = new Image();
      artwork.alt = "";
      artwork.src = url;
      try {
        await artwork.decode();
      } catch {
        // Animated/non-standard images may still render even if decode() rejects.
      }
      cacheCoverUrl(key, url);
      if (element.isConnected && !element.querySelector("img")) element.append(artwork);
      return;
    } catch {
      if (attempt === 0) await new Promise(resolve => setTimeout(resolve, 450));
    }
  }
}

function loadCover(element, manga) {
  if (!element.isConnected) return;
  const key = coverCacheKey(manga);
  const cached = coverCache.get(key);
  if (cached) {
    attachCoverUrl(element, cached);
    return;
  }
  coverWaitQueue.push({ element, manga, key });
  drainCoverQueue();
}

function formatAbsoluteDate(timestamp) {
  const d = new Date(timestamp);
  if (Number.isNaN(d.getTime())) return "";
  const style = appSettings.dateStyle || "relative";
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const yyyy = d.getFullYear();
  const yy = String(yyyy).slice(-2);
  if (style === "mdy") return `${mm}/${dd}/${yy}`;
  if (style === "dmy") return `${dd}/${mm}/${yy}`;
  if (style === "iso") return `${yyyy}-${mm}-${dd}`;
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

function formatRelativeTime(timestamp) {
  if (!timestamp) return "";
  const style = appSettings.dateStyle || "relative";
  if (style !== "relative") {
    return formatAbsoluteDate(timestamp);
  }
  const deltaSec = Math.max(0, Math.floor((Date.now() - timestamp) / 1000));
  if (deltaSec < 60) return "Just now";
  const mins = Math.floor(deltaSec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days}d ago`;
  return new Date(timestamp).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

function formatChapterDate(ms) {
  if (!ms || ms <= 0) return "";
  try {
    return formatAbsoluteDate(ms);
  } catch {
    return "";
  }
}

function downloadsForManga(mangaId) {
  return downloads.filter(item => item.manga.id === mangaId);
}

function mangaStats(manga, progress, meta) {
  const mangaDownloads = downloadsForManga(manga.id);
  const downloadedCount = mangaDownloads.length;
  const info = meta[manga.id];
  const chapterIds = Array.isArray(info?.chapterIds) ? info.chapterIds : null;
  let unreadCount = null;
  if (chapterIds) {
    unreadCount = chapterIds.filter(id => !progress.finished[id]).length;
  } else if (Number.isInteger(info?.totalChapters)) {
    unreadCount = info.totalChapters;
  } else if (downloadedCount > 0) {
    unreadCount = mangaDownloads.filter(item => !progress.finished[item.chapter.id]).length;
  }
  const historyEntry = progress.history.find(item => item.manga?.id === manga.id);
  const started = Boolean(historyEntry) || (progress.last?.manga?.id === manga.id);
  return {
    downloadedCount,
    unreadCount,
    lastReadAt: historyEntry?.readAt || 0,
    started,
    historyEntry,
  };
}

function quickResumeManga(manga) {
  const progress = savedProgress();
  const skipRead = appSettings.skipReadOnResume !== false;
  const fromHistory = progress.history.find(item => item.manga?.id === manga.id);
  if (fromHistory?.chapter && (!skipRead || !progress.finished[fromHistory.chapter.id])) {
    navigate({ kind: "reader", manga: fromHistory.manga, chapter: fromHistory.chapter });
    return;
  }
  if (progress.last?.manga?.id === manga.id && (!skipRead || !progress.finished[progress.last.chapter.id])) {
    navigate({ kind: "reader", manga: progress.last.manga, chapter: progress.last.chapter });
    return;
  }
  const mangaDl = downloadsForManga(manga.id);
  if (mangaDl.length) {
    const unreadDl = mangaDl.find(item => !progress.finished[item.chapter.id]) || mangaDl[0];
    navigate({ kind: "reader", manga: unreadDl.manga, chapter: unreadDl.chapter });
    return;
  }
  navigate({ kind: "chapters", manga });
}

function mangaTile(manga, options = {}) {
  const { showResume = false, unreadCount = null, downloadedCount = 0, inLibraryBadge = false, allowLongPress = false } = options;
  const li = document.createElement("li");
  li.className = inLibraryBadge ? "manga-tile tile-in-library" : "manga-tile";
  let longPressed = false;
  let pressTimer = null;
  let pressStartX = 0;
  let pressStartY = 0;

  const openDetails = () => {
    if (longPressed) {
      longPressed = false;
      return;
    }
    navigate({ kind: "chapters", manga });
  };

  function bindLongPress(el) {
    if (!allowLongPress) return;
    const cancel = () => {
      if (pressTimer) {
        clearTimeout(pressTimer);
        pressTimer = null;
      }
    };
    el.addEventListener("pointerdown", e => {
      if (e.button && e.button !== 0) return;
      longPressed = false;
      pressStartX = e.clientX;
      pressStartY = e.clientY;
      cancel();
      pressTimer = setTimeout(() => {
        longPressed = true;
        pressTimer = null;
        openMangaActionSheet(manga);
      }, 480);
    });
    el.addEventListener("pointermove", e => {
      if (!pressTimer) return;
      if (Math.hypot(e.clientX - pressStartX, e.clientY - pressStartY) > 10) cancel();
    });
    el.addEventListener("pointerup", cancel);
    el.addEventListener("pointercancel", cancel);
    el.addEventListener("pointerleave", cancel);
    el.addEventListener("contextmenu", e => {
      e.preventDefault();
      cancel();
      openMangaActionSheet(manga);
    });
  }

  const coverSlot = document.createElement("div");
  coverSlot.className = "cover-slot";

  const coverBtn = document.createElement("button");
  coverBtn.type = "button";
  coverBtn.className = "tile-cover-btn";
  coverBtn.setAttribute("aria-label", manga.title);
  coverBtn.onclick = openDetails;
  bindLongPress(coverBtn);

  const frame = document.createElement("div");
  frame.className = "cover-frame";
  frame.append(cover(manga));

  const badges = document.createElement("div");
  badges.className = "badge-stack";
  if (inLibraryBadge) {
    const libTag = document.createElement("span");
    libTag.className = "cover-badge badge-in-lib";
    libTag.textContent = "In library";
    badges.append(libTag);
  } else {
    if (unreadCount !== null && unreadCount > 0) {
      const unread = document.createElement("span");
      unread.className = "cover-badge badge-unread";
      unread.textContent = String(unreadCount);
      badges.append(unread);
    }
    if (downloadedCount > 0) {
      const dl = document.createElement("span");
      dl.className = "cover-badge badge-dl";
      dl.textContent = String(downloadedCount);
      badges.append(dl);
    }
  }
  if (badges.children.length) frame.append(badges);
  coverBtn.append(frame);
  coverSlot.append(coverBtn);

  if (showResume) {
    const resumeBtn = document.createElement("button");
    resumeBtn.type = "button";
    resumeBtn.className = "cover-resume-btn";
    resumeBtn.setAttribute("aria-label", `Continue reading ${manga.title}`);
    resumeBtn.append(svgEl(ICONS.book));
    resumeBtn.onclick = event => {
      event.stopPropagation();
      quickResumeManga(manga);
    };
    coverSlot.append(resumeBtn);
  }

  const metaBtn = document.createElement("button");
  metaBtn.type = "button";
  metaBtn.className = "tile-meta";
  metaBtn.onclick = openDetails;
  bindLongPress(metaBtn);
  const title = document.createElement("span");
  title.className = "tile-title";
  title.textContent = manga.title;
  metaBtn.append(title);

  const authorText = manga.author || manga.artist || manga.sourceName || "";
  if (authorText) {
    const author = document.createElement("span");
    author.className = "tile-author";
    author.textContent = authorText;
    metaBtn.append(author);
  }

  li.append(coverSlot, metaBtn);
  return li;
}

function matchesLibraryQuery(manga, rawQuery) {
  const trimmed = rawQuery.trim().toLocaleLowerCase();
  if (!trimmed) return true;
  const haystack = [
    manga.title,
    manga.author,
    manga.artist,
    manga.genre,
    manga.sourceName,
  ].filter(Boolean).join(" ").toLocaleLowerCase();

  const terms = trimmed.split(",").map(part => part.trim()).filter(Boolean);
  for (const term of terms) {
    if (term.startsWith("-") && term.length > 1) {
      if (haystack.includes(term.slice(1))) return false;
    } else if (!haystack.includes(term)) {
      return false;
    }
  }
  return true;
}

function isDownArrow(sortKey, asc) {
  return sortKey === "title" ? Boolean(asc) : !asc;
}

function updateLibraryToolbar() {
  const sortLabels = {
    title: "Title",
    lastRead: "Last read",
    unread: "Unread",
    downloaded: "Downloaded",
  };
  byId("sort-label").textContent = sortLabels[prefs.sort] || "Title";
  byId("sort-arrow").classList.toggle("asc", !isDownArrow(prefs.sort, prefs.asc));

  const activeFiltersEl = byId("active-filters");
  activeFiltersEl.replaceChildren();
  const activeNames = [
    prefs.filters.downloaded && "Downloaded",
    prefs.filters.unread && "Unread",
    prefs.filters.started && "Started",
  ].filter(Boolean);
  activeFiltersEl.hidden = !activeNames.length;
  byId("filter-dot").hidden = !activeNames.length;
  for (const name of activeNames) {
    const pill = document.createElement("span");
    pill.className = "active-filter-pill";
    pill.textContent = name;
    activeFiltersEl.append(pill);
  }

  for (const chip of document.querySelectorAll("#sheet-filter-chips .filter-chip")) {
    chip.setAttribute("aria-pressed", String(Boolean(prefs.filters[chip.dataset.filter])));
  }
  for (const chip of document.querySelectorAll("#sheet-display-chips .filter-chip")) {
    chip.setAttribute("aria-selected", String(prefs.display === chip.dataset.display));
  }
  for (const option of document.querySelectorAll("#sheet-sort-list .sheet-option")) {
    const selected = prefs.sort === option.dataset.sort;
    option.setAttribute("aria-checked", String(selected));
    option.querySelector(".sort-dir-indicator").textContent = selected
      ? (isDownArrow(prefs.sort, prefs.asc) ? "↓" : "↑")
      : "";
  }
}

function sortTitleKey(title) {
  const raw = (title || "").trim();
  if (!appSettings.sortIgnoreArticles) return raw;
  return raw.replace(/^(a|an|the)\s+/i, "");
}

function pickLibrarySearchTip(library) {
  if (!library.length) return null;
  const genres = new Map();
  for (const m of library) {
    for (const g of (m.genre || "").split(",").map(s => s.trim()).filter(Boolean)) {
      genres.set(g, (genres.get(g) || 0) + 1);
    }
  }
  const topGenre = Array.from(genres.entries()).sort((a, b) => b[1] - a[1])[0]?.[0];
  if (topGenre) {
    return { label: `Tip: try searching "${topGenre}" or "-${topGenre}" to exclude`, query: topGenre };
  }
  const firstAuthor = library.find(m => m.author)?.author;
  if (firstAuthor) {
    return { label: `Tip: search by author "${firstAuthor}"`, query: firstAuthor };
  }
  return { label: 'Tip: use "-tag" in search to exclude titles', query: "" };
}

function renderLibraryCategoriesBar() {
  const bar = byId("library-categories");
  if (!bar) return;
  const cats = savedCategories();
  bar.replaceChildren();
  bar.hidden = !cats.length;
  if (!cats.length) {
    activeLibraryCategory = "all";
    return;
  }
  if (activeLibraryCategory !== "all" && activeLibraryCategory !== "default" && !cats.some(c => c.id === activeLibraryCategory)) {
    activeLibraryCategory = "all";
  }
  const tabsList = [
    { id: "all", name: "All" },
    { id: "default", name: "Default" },
    ...cats,
  ];
  for (const cat of tabsList) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "filter-chip";
    btn.textContent = cat.name;
    btn.setAttribute("aria-selected", String(activeLibraryCategory === cat.id));
    btn.onclick = () => {
      activeLibraryCategory = cat.id;
      renderLibrary();
    };
    bar.append(btn);
  }
}

function renderLibrary(hiddenOnly) {
  const showHidden = typeof hiddenOnly === "boolean" ? hiddenOnly : view.kind === "hidden-library";
  const hiddenSet = savedHiddenIds();
  const library = savedLibrary().filter(m => showHidden ? hiddenSet.has(m.id) : !hiddenSet.has(m.id));
  const progress = savedProgress();
  const meta = savedMeta();
  const q = libraryQuery.value;
  libraryQueryClear.hidden = !q;

  updateLibraryToolbar();
  renderLibraryCategoriesBar();
  const tipBtn = byId("library-search-tip");
  if (tipBtn) {
    const tip = !showHidden && appSettings.searchSuggestions && !q && library.length ? pickLibrarySearchTip(library) : null;
    tipBtn.hidden = !tip;
    if (tip) {
      tipBtn.replaceChildren(document.createTextNode(tip.label));
      tipBtn.onclick = () => {
        if (tip.query) {
          libraryQuery.value = tip.query;
          renderLibrary(showHidden);
        } else {
          libraryQuery.focus();
        }
      };
    }
  }
  byId("library-controls").hidden = !library.length;
  byId("library-empty").hidden = showHidden || library.length > 0;
  byId("hidden-library-empty").hidden = !showHidden || library.length > 0;

  if (prefs.display === "list") results.className = "results library-list";
  else if (prefs.display === "compact") results.className = "results cover-grid compact-grid";
  else results.className = "results cover-grid";

  clearResults();
  if (!library.length) {
    setStatus();
    return;
  }

  const enriched = library.map(manga => ({ manga, stats: mangaStats(manga, progress, meta) }));
  const filtered = enriched.filter(({ manga, stats }) => {
    if (!showHidden && appSettings.hideNsfwContent && isNsfwTitle(manga)) return false;
    if (activeLibraryCategory === "default" && getMangaCategoryIds(manga.id).length > 0) return false;
    if (activeLibraryCategory !== "all" && activeLibraryCategory !== "default" && !getMangaCategoryIds(manga.id).includes(activeLibraryCategory)) {
      return false;
    }
    if (!matchesLibraryQuery(manga, q)) return false;
    if (prefs.filters.downloaded && stats.downloadedCount === 0) return false;
    if (prefs.filters.unread && (stats.unreadCount === 0 || stats.unreadCount === null)) return false;
    if (prefs.filters.started && !stats.started) return false;
    return true;
  });

  const dir = prefs.asc ? 1 : -1;
  filtered.sort((a, b) => {
    const ta = sortTitleKey(a.manga.title);
    const tb = sortTitleKey(b.manga.title);
    if (prefs.sort === "lastRead") {
      return ((a.stats.lastReadAt - b.stats.lastReadAt) * dir) || ta.localeCompare(tb);
    }
    if (prefs.sort === "unread") {
      return (((a.stats.unreadCount || 0) - (b.stats.unreadCount || 0)) * dir) || ta.localeCompare(tb);
    }
    if (prefs.sort === "downloaded") {
      return ((a.stats.downloadedCount - b.stats.downloadedCount) * dir) || ta.localeCompare(tb);
    }
    return ta.localeCompare(tb) * dir;
  });

  for (const { manga, stats } of filtered) {
    results.append(mangaTile(manga, {
      showResume: appSettings.showCoverResume,
      unreadCount: appSettings.showUnreadBadge ? stats.unreadCount : null,
      downloadedCount: appSettings.showDownloadedBadge ? stats.downloadedCount : 0,
      allowLongPress: true,
    }));
  }

  setStatus(filtered.length ? "" : "No titles match your search or filters.");
}

function historyRow(entry) {
  const { manga, chapter, page, readAt } = entry;
  const row = document.createElement("li");
  row.className = "list-row";

  const main = document.createElement("button");
  main.type = "button";
  main.className = "list-row-main";
  const thumb = document.createElement("div");
  thumb.className = "row-thumb";
  thumb.append(cover(manga));
  const copy = document.createElement("span");
  copy.className = "list-row-copy";
  const title = document.createElement("strong");
  title.textContent = manga.title;
  const sub = document.createElement("small");
  const details = [
    chapter.label,
    Number.isInteger(page) ? `Page ${page + 1}` : "",
    formatRelativeTime(readAt),
  ].filter(Boolean);
  sub.textContent = details.join(" · ");
  copy.append(title, sub);
  main.append(thumb, copy);
  main.onclick = () => navigate({ kind: "chapters", manga });

  const playBtn = document.createElement("button");
  playBtn.type = "button";
  playBtn.className = "icon-btn small-icon-btn";
  playBtn.setAttribute("aria-label", `Resume ${manga.title}`);
  playBtn.append(svgEl(ICONS.book));
  playBtn.onclick = () => navigate({ kind: "reader", manga, chapter });

  row.append(main, playBtn);
  return row;
}

function renderRecents() {
  for (const chip of document.querySelectorAll("[data-recents-tab]")) {
    chip.setAttribute("aria-selected", String(chip.dataset.recentsTab === recentsFilter));
  }
  const hideHidden = appSettings.hideHiddenFromRecents !== false;
  const hiddenSet = hideHidden ? savedHiddenIds() : new Set();
  const progress = savedProgress();
  const rawHistory = progress.history.length
    ? progress.history
    : (progress.last ? [{ manga: progress.last.manga, chapter: progress.last.chapter, page: progress.chapters[progress.last.chapter.id] }] : []);
  const history = rawHistory.filter(item => !hiddenSet.has(item.manga?.id));
  const visibleDownloads = downloads.filter(item => !hiddenSet.has(item.manga?.id));

  clearResults();
  results.className = "results clean-list";

  const showHistory = recentsFilter === "all" || recentsFilter === "history";
  const showDownloads = recentsFilter === "all" || recentsFilter === "downloads";
  let count = 0;

  if (showDownloads) {
    count += appendActiveQueueSection();
  }

  if (showHistory && history.length) {
    if (recentsFilter === "all") {
      const heading = document.createElement("li");
      heading.className = "section-header";
      heading.innerHTML = '<h2 class="section-label">Recently read</h2>';
      results.append(heading);
    }
    for (const item of history) {
      results.append(historyRow(item));
      count++;
    }
  }

  if (showDownloads && visibleDownloads.length) {
    if (recentsFilter === "all" || activeDownloadEntries().length > 0) {
      const heading = document.createElement("li");
      heading.className = "section-header";
      heading.innerHTML = '<h2 class="section-label">Downloaded chapters</h2>';
      results.append(heading);
    }
    const sortedDl = [...visibleDownloads].sort((a, b) =>
      a.manga.title.localeCompare(b.manga.title) ||
      a.chapter.label.localeCompare(b.chapter.label, undefined, { numeric: true }),
    );
    for (const item of sortedDl) {
      results.append(chapterRow(item, true));
      count++;
    }
  }

  if (!count) {
    if (recentsFilter === "downloads") setStatus("No active or downloaded chapters yet.");
    else if (recentsFilter === "history") setStatus("No reading history yet.");
    else setStatus("Recently read chapters and offline downloads will appear here.");
  } else {
    setStatus();
  }
}

function showManga(manga) {
  byId("manga-cover").replaceChildren(cover(manga));
  byId("manga-title").textContent = manga.title;

  const authorEl = byId("manga-author");
  const authorLine = [manga.author, manga.artist && manga.artist !== manga.author ? manga.artist : ""]
    .filter(Boolean).join(" · ");
  authorEl.hidden = !authorLine;
  authorEl.textContent = authorLine;

  const metaEl = byId("manga-meta-line");
  const metaParts = [
    manga.status ? statusNames[manga.status] : "",
    manga.sourceName || "",
  ].filter(Boolean);
  metaEl.hidden = !metaParts.length;
  metaEl.textContent = metaParts.join(" · ");

  const synopsisWrap = byId("synopsis-wrap");
  const descEl = byId("manga-description");
  const toggleBtn = byId("synopsis-toggle");
  const desc = (manga.description || "").trim();
  synopsisWrap.hidden = !desc;
  descEl.textContent = desc;
  descEl.classList.add("collapsed");
  toggleBtn.hidden = desc.length < 150;
  toggleBtn.textContent = "More";
  toggleBtn.onclick = () => {
    const collapsed = descEl.classList.toggle("collapsed");
    toggleBtn.textContent = collapsed ? "More" : "Less";
  };

  const genresEl = byId("manga-genres");
  const genres = (manga.genre || "").split(",").map(g => g.trim()).filter(Boolean);
  genresEl.replaceChildren();
  genresEl.hidden = !genres.length;
  for (const genre of genres) {
    const chip = document.createElement("span");
    chip.className = "genre-chip";
    chip.textContent = genre;
    genresEl.append(chip);
  }

  const saveBtn = byId("save-manga");
  const library = savedLibrary();
  const inLibrary = library.some(entry => entry.id === manga.id);
  saveBtn.dataset.saved = String(inLibrary);
  saveBtn.replaceChildren(
    svgEl(inLibrary ? ICONS.heartFilled : ICONS.heartOutline),
    document.createTextNode(inLibrary ? "In library" : "Add to library"),
  );
  saveBtn.onclick = () => {
    const current = savedLibrary();
    const exists = current.some(entry => entry.id === manga.id);
    if (exists) {
      if (removeMangaFromLibrary(manga)) showManga(manga);
      return;
    }
    if (writeStorage(libraryKey, [...current, manga])) {
      const cats = savedCategories();
      const def = appSettings.defaultCategory;
      if (def === "ask" && cats.length) {
        openCategoriesManager(manga);
      } else if (def && def !== "default" && def !== "ask" && cats.some(c => c.id === def)) {
        setMangaCategoryIds(manga.id, [def]);
      }
      showManga(manga);
    } else {
      setStatus("Could not update your library.");
    }
  };

  const catRow = byId("manga-categories-row");
  const catBtn = byId("manga-category-btn");
  const hideBtn = byId("manga-hide-btn");
  if (catRow && catBtn && hideBtn) {
    const cats = savedCategories();
    catRow.hidden = !inLibrary;
    catBtn.hidden = !inLibrary || !cats.length;
    hideBtn.hidden = !inLibrary;
    if (!catBtn.hidden) {
      const assigned = getMangaCategoryIds(manga.id)
        .map(id => cats.find(c => c.id === id)?.name)
        .filter(Boolean);
      catBtn.textContent = assigned.length ? `Categories: ${assigned.join(", ")}` : "Set category";
      catBtn.onclick = () => openCategoriesManager(manga);
    }
    if (!hideBtn.hidden) {
      const hidden = isHiddenManga(manga.id);
      hideBtn.textContent = hidden ? "Move to Main library" : "Move to Hidden";
      hideBtn.onclick = () => setMangaHidden(manga, !hidden);
    }
  }
}

function renderCategoriesSheet() {
  const listEl = byId("categories-list");
  const emptyNote = byId("categories-empty-note");
  const titleEl = byId("categories-sheet-title");
  const subEl = byId("categories-sheet-subtitle");
  const cats = savedCategories();
  listEl.replaceChildren();
  emptyNote.hidden = cats.length > 0;

  if (categoriesSheetManga) {
    titleEl.textContent = "Set categories";
    subEl.textContent = categoriesSheetManga.title;
  } else {
    titleEl.textContent = "Categories";
    subEl.textContent = "Organize your library into custom shelves";
  }

  const assigned = categoriesSheetManga ? new Set(getMangaCategoryIds(categoriesSheetManga.id)) : null;

  for (const cat of cats) {
    const li = document.createElement("li");
    li.className = "list-row";
    if (categoriesSheetManga) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "sheet-option";
      btn.setAttribute("aria-checked", String(assigned.has(cat.id)));
      const name = document.createElement("span");
      name.textContent = cat.name;
      btn.append(name);
      if (assigned.has(cat.id)) {
        const check = document.createElement("span");
        check.className = "sort-dir-indicator";
        check.textContent = "✓";
        btn.append(check);
      }
      btn.onclick = () => {
        const next = new Set(getMangaCategoryIds(categoriesSheetManga.id));
        if (next.has(cat.id)) next.delete(cat.id);
        else next.add(cat.id);
        setMangaCategoryIds(categoriesSheetManga.id, Array.from(next));
        renderCategoriesSheet();
        if (currentManga?.id === categoriesSheetManga.id) showManga(currentManga);
      };
      li.replaceChildren(btn);
      li.className = "";
    } else {
      const copy = document.createElement("span");
      copy.className = "list-row-copy";
      const strong = document.createElement("strong");
      strong.textContent = cat.name;
      const count = savedLibrary().filter(m => getMangaCategoryIds(m.id).includes(cat.id)).length;
      const small = document.createElement("small");
      small.textContent = `${count} title${count === 1 ? "" : "s"}`;
      copy.append(strong, small);

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "icon-btn small-icon-btn";
      delBtn.setAttribute("aria-label", `Delete category ${cat.name}`);
      delBtn.append(svgEl(ICONS.trash));
      delBtn.onclick = () => {
        saveCategories(savedCategories().filter(c => c.id !== cat.id));
        const map = savedMangaCategories();
        for (const mId of Object.keys(map)) {
          map[mId] = (map[mId] || []).filter(id => id !== cat.id);
          if (!map[mId].length) delete map[mId];
        }
        writeStorage(mangaCategoriesKey, map);
        renderCategoriesSheet();
        settingsApi.refresh();
        if (view.kind === "library") renderLibrary();
      };
      li.append(copy, delBtn);
    }
    listEl.append(li);
  }
}

function openCategoriesManager(forManga = null) {
  categoriesSheetManga = forManga;
  byId("category-name-input").value = "";
  renderCategoriesSheet();
  openSheet("categories-sheet");
}

function isDownloaded(id) {
  return downloads.some(item => item.chapter.id === id);
}

function activeDownloadEntries() {
  return Array.from(transfers.values()).filter(item => item.state !== "deleting");
}

function updateDownloadBadge() {
  const badge = byId("recents-badge");
  if (!badge) return;
  const count = activeDownloadEntries().length;
  badge.hidden = !count;
  badge.textContent = count > 99 ? "99+" : String(count);
}

function transferBadgeText(item) {
  if (!item) return "";
  if (item.state === "queued") return "Queued";
  if (item.state === "deleting") return "…";
  if (item.state === "failed") return "Retry";
  if (item.total > 0) return `${item.done}/${item.total}`;
  return "…";
}

function updateQueueRow(id) {
  const refs = queueRows.get(id);
  const item = transfers.get(id);
  if (!refs || !item) return;
  const statusText = item.state === "queued"
    ? "Queued"
    : item.state === "failed"
      ? "Download failed"
      : item.total > 0
        ? `Downloading ${item.done} / ${item.total} pages`
        : "Starting download…";
  refs.subtitle.textContent = `${item.chapter.label} · ${statusText}`;
  refs.progress.hidden = item.state === "failed";
  if (item.total > 0) {
    refs.progress.max = item.total;
    refs.progress.value = item.done;
  } else {
    refs.progress.removeAttribute("value");
  }
  refs.error.hidden = !item.error;
  refs.error.textContent = item.error || "";
}

function queueRowElement(item) {
  const li = document.createElement("li");
  li.className = "queue-row";

  const top = document.createElement("div");
  top.className = "queue-row-top";

  const thumb = document.createElement("div");
  thumb.className = "row-thumb";
  thumb.append(cover(item.manga));

  const copy = document.createElement("span");
  copy.className = "list-row-copy";
  const title = document.createElement("strong");
  title.textContent = item.manga.title;
  const subtitle = document.createElement("small");
  copy.append(title, subtitle);

  const actions = document.createElement("div");
  actions.className = "queue-row-actions";
  if (item.state === "failed") {
    const retry = document.createElement("button");
    retry.type = "button";
    retry.className = "tonal-pill-btn";
    retry.textContent = "Retry";
    retry.onclick = () => {
      transfers.delete(item.chapter.id);
      queueDownload(item.manga, item.chapter);
    };
    const dismiss = document.createElement("button");
    dismiss.type = "button";
    dismiss.className = "icon-btn small-icon-btn";
    dismiss.setAttribute("aria-label", "Dismiss failed download");
    dismiss.append(svgEl(ICONS.trash));
    dismiss.onclick = () => {
      transfers.delete(item.chapter.id);
      updateTransfer(item.chapter.id);
      refreshDownloadViews();
    };
    actions.append(retry, dismiss);
  } else if (item.state === "queued" || item.state === "downloading") {
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "tonal-pill-btn";
    cancel.textContent = "Cancel";
    cancel.onclick = () => {
      item.cancelled = true;
      transfers.delete(item.chapter.id);
      invoke("cancel_download", { chapterId: item.chapter.id }).catch(() => {});
      updateTransfer(item.chapter.id);
      refreshDownloadViews();
    };
    actions.append(cancel);
  }

  top.append(thumb, copy, actions);

  const progress = document.createElement("progress");
  progress.className = "queue-progress";

  const error = document.createElement("p");
  error.className = "queue-error";

  li.append(top, progress, error);
  queueRows.set(item.chapter.id, { subtitle, progress, error });
  updateQueueRow(item.chapter.id);
  return li;
}

function appendActiveQueueSection() {
  const entries = activeDownloadEntries();
  if (!entries.length) return 0;
  const heading = document.createElement("li");
  heading.className = "section-header";
  heading.innerHTML = `<h2 class="section-label">Download queue (${entries.length})</h2>`;
  results.append(heading);
  for (const item of entries) {
    results.append(queueRowElement(item));
  }
  return entries.length;
}

function refreshDownloadViews() {
  updateDownloadBadge();
  if (view.kind === "downloads") renderDownloadsOnly();
  else if (view.kind === "recents") renderRecents();
  else if (view.kind === "library") renderLibrary(false);
  else if (view.kind === "hidden-library") renderLibrary(true);
}

function updateTransfer(id) {
  updateDownloadBadge();
  updateQueueRow(id);
  const entry = transferButtons.get(id);
  if (!entry) return;
  const { control, manga, chapter } = entry;
  const downloaded = isDownloaded(id);
  const active = transfers.get(id);
  const label = downloaded ? "Delete download" : "Download";
  control.className = "chapter-dl-btn";
  if (active && active.state !== "failed") {
    control.classList.add("active");
    control.textContent = transferBadgeText(active);
  } else if (active && active.state === "failed") {
    control.classList.add("active");
    control.textContent = "Retry";
  } else if (downloaded) {
    control.classList.add("downloaded");
    control.replaceChildren(svgEl(view.kind === "downloads" || view.kind === "recents" ? ICONS.trash : ICONS.checkCircle));
  } else {
    control.replaceChildren(svgEl(ICONS.download));
  }
  control.setAttribute("aria-label", `${(active && transferBadgeText(active)) || label}: ${manga.title}, ${chapter.label}`);
  control.disabled = Boolean(active && active.state !== "failed") || (!downloaded && !chapter.source);
  control.onclick = active?.state === "failed"
    ? () => { transfers.delete(id); queueDownload(manga, chapter); }
    : downloaded
      ? () => deleteDownload(chapter.id)
      : () => queueDownload(manga, chapter);
}

function queueDownload(manga, chapter) {
  const id = chapter.id;
  const existing = transfers.get(id);
  if ((existing && existing.state !== "failed") || isDownloaded(id)) return;
  const job = {
    manga,
    chapter,
    state: "queued",
    done: 0,
    total: 0,
    error: "",
    cancelled: false,
  };
  transfers.set(id, job);
  updateTransfer(id);
  if (view.kind === "downloads" || view.kind === "recents") refreshDownloadViews();

  // Dispatch immediately into Rust's native Tokio queue + Foreground Service so
  // multi-chapter downloads keep running even if Android backgrounds the WebView.
  (async () => {
    try {
      if (appSettings.wifiOnlyDownload) {
        try {
          const net = await invoke("host_utility", { action: "check_network" });
          if (net && net.wifi === false && net.metered === true) {
            transfers.delete(id);
            updateTransfer(id);
            refreshDownloadViews();
            showToast("Paused — Wi-Fi only downloads is enabled", true);
            return;
          }
        } catch {
          // Ignore network check outside Android host.
        }
      }
      const progress = new window.__TAURI__.core.Channel();
      progress.onmessage = ([done, total]) => {
        if (transfers.get(id) !== job) return;
        job.state = "downloading";
        job.done = done;
        job.total = total;
        updateTransfer(id);
      };
      const download = await invoke("download_chapter", { manga, chapter, progress });
      if (!isDownloaded(id)) downloads.push(download);
      if (transfers.get(id) === job) transfers.delete(id);
      updateTransfer(id);
      refreshDownloadViews();
      if (appSettings.downloadToasts) showToast(`Downloaded ${chapter.label}`);
    } catch (error) {
      if (job.cancelled || transfers.get(id) !== job) return;
      const msg = String(error);
      if (msg.toLowerCase().includes("cancelled")) {
        transfers.delete(id);
        updateTransfer(id);
        refreshDownloadViews();
        return;
      }
      job.state = "failed";
      job.error = msg;
      updateTransfer(id);
      refreshDownloadViews();
      if (appSettings.downloadToasts) showToast(`${chapter.label} failed: ${msg}`, true);
    }
  })();
}

async function deleteDownload(id, silent = false) {
  if (!silent && appSettings.confirmDeleteDownload && !window.confirm("Delete this downloaded chapter?")) {
    return;
  }
  const existing = downloads.find(item => item.chapter.id === id);
  transfers.set(id, {
    manga: existing?.manga,
    chapter: existing?.chapter || { id, label: "" },
    state: "deleting",
    done: 0,
    total: 0,
    error: "",
    cancelled: false,
  });
  updateTransfer(id);
  try {
    await invoke("remove_download", { chapterId: id });
    downloads = downloads.filter(item => item.chapter.id !== id);
    transfers.delete(id);
    if (view.kind === "chapters") renderChaptersList();
    else refreshDownloadViews();
  } catch (error) {
    transfers.delete(id);
    updateTransfer(id);
    showToast(String(error), true);
  }
}

function availableChaptersForCurrent() {
  if (!currentManga) return [];
  const available = chapters.map(chapter => ({ manga: currentManga, chapter }));
  const displayed = new Set(available.map(item => item.chapter.id));
  available.push(...downloads.filter(item => item.manga.id === currentManga.id && !displayed.has(item.chapter.id)));
  return available;
}

function readingOrderChapters(available) {
  if (available.length <= 1) return [...available];
  const firstNum = available[0]?.chapter?.chapterNumber;
  const lastNum = available[available.length - 1]?.chapter?.chapterNumber;
  if (Number.isFinite(firstNum) && Number.isFinite(lastNum) && firstNum < lastNum) {
    return [...available];
  }
  return [...available].reverse();
}

function newChapterIdSet(mangaId) {
  const info = savedMeta()[mangaId];
  return new Set(Array.isArray(info?.newChapterIds) ? info.newChapterIds : []);
}

function setChaptersRead(ids, isRead) {
  if (!ids.length) return;
  const state = savedProgress();
  for (const id of ids) {
    if (isRead) {
      state.finished[id] = true;
    } else {
      delete state.finished[id];
      delete state.chapters[id];
    }
  }
  writeStorage(progressKey, state);
  if (isRead && currentManga) {
    const meta = savedMeta();
    const entry = meta[currentManga.id];
    if (entry && Array.isArray(entry.newChapterIds)) {
      const idSet = new Set(ids);
      entry.newChapterIds = entry.newChapterIds.filter(id => !idSet.has(id));
      writeStorage(metaKey, meta);
    }
  }
  if (isRead && appSettings.removeWhenMarkedRead) {
    for (const id of ids) {
      if (isDownloaded(id)) deleteDownload(id, true);
    }
  }
  if (view.kind === "chapters") renderChaptersList();
  else if (view.kind === "library") renderLibrary(false);
  else if (view.kind === "hidden-library") renderLibrary(true);
  const label = ids.length === 1 ? "1 chapter" : `${ids.length} chapters`;
  showToast(`Marked ${label} as ${isRead ? "read" : "unread"}`);
}

function queueBulkDownloads(items) {
  const eligible = items.filter(({ chapter }) => {
    if (!chapter.source || isDownloaded(chapter.id)) return false;
    const active = transfers.get(chapter.id);
    return !active || active.state === "failed";
  });
  if (!eligible.length) {
    showToast("Selected chapters are already downloaded or queued");
    return;
  }
  for (const { manga, chapter } of eligible) {
    queueDownload(manga, chapter);
  }
  const label = eligible.length === 1 ? "1 chapter" : `${eligible.length} chapters`;
  showToast(`Queued ${label} for download`);
}

function enterSelectionMode(initialId = null) {
  selectionMode = true;
  selectedChapterIds.clear();
  if (initialId) selectedChapterIds.add(initialId);
  document.body.classList.add("selection-active");
  byId("selection-bar").hidden = false;
  updateSelectionBar();
  if (view.kind === "chapters") renderChaptersList();
}

function exitSelectionMode() {
  if (!selectionMode) return;
  selectionMode = false;
  selectedChapterIds.clear();
  document.body.classList.remove("selection-active");
  byId("selection-bar").hidden = true;
  if (view.kind === "chapters") renderChaptersList();
}

function updateSelectionBar() {
  const available = availableChaptersForCurrent();
  const count = selectedChapterIds.size;
  byId("selection-count").textContent = `${count} selected`;
  const allSelected = available.length > 0 && count === available.length;
  byId("selection-all").textContent = allSelected ? "Deselect all" : "Select all";
  byId("selection-mark-read").disabled = count === 0;
  byId("selection-mark-unread").disabled = count === 0;
  byId("selection-download").disabled = count === 0;
}

function computeDownloadOptionTargets() {
  const available = availableChaptersForCurrent();
  const ordered = readingOrderChapters(available);
  const saved = savedProgress();
  const newIds = currentManga ? newChapterIdSet(currentManga.id) : new Set();

  const downloadable = item => Boolean(item.chapter.source) && !isDownloaded(item.chapter.id);
  const unread = ordered.filter(item => !saved.finished[item.chapter.id] && downloadable(item));
  const newItems = ordered.filter(item => newIds.has(item.chapter.id) && downloadable(item));
  const allItems = ordered.filter(downloadable);
  const downloadedItems = available.filter(item => isDownloaded(item.chapter.id));

  return {
    "next-1": unread.slice(0, 1),
    "next-5": unread.slice(0, 5),
    "next-10": unread.slice(0, 10),
    new: newItems,
    unread,
    all: allItems,
    "delete-all": downloadedItems,
  };
}

function openDownloadSheet() {
  const targets = computeDownloadOptionTargets();
  byId("download-sheet-subtitle").textContent = currentManga?.title || "";
  for (const key of ["next-1", "next-5", "next-10", "new", "unread", "all"]) {
    const count = targets[key].length;
    byId(`dl-count-${key}`).textContent = count ? `${count}` : "None";
    const btn = document.querySelector(`[data-dl-option="${key}"]`);
    if (btn) btn.disabled = count === 0;
  }
  const delCount = targets["delete-all"].length;
  byId("dl-option-delete").hidden = delCount === 0;
  byId("dl-count-delete").textContent = delCount ? `${delCount}` : "";
  openSheet("download-sheet");
}

function openMarkSheet() {
  const available = availableChaptersForCurrent();
  const saved = savedProgress();
  const readCount = available.filter(item => saved.finished[item.chapter.id]).length;
  const unreadCount = available.length - readCount;
  byId("mark-count-unread").textContent = unreadCount ? `${unreadCount} unread` : "All read";
  byId("mark-count-read").textContent = readCount ? `${readCount} read` : "None read";
  document.querySelector('[data-mark-action="all-read"]').disabled = unreadCount === 0;
  document.querySelector('[data-mark-action="all-unread"]').disabled = readCount === 0;
  openSheet("mark-sheet");
}

function previousChaptersInReadingOrder(chapterId) {
  const ordered = readingOrderChapters(availableChaptersForCurrent());
  const idx = ordered.findIndex(item => item.chapter.id === chapterId);
  if (idx < 0) return [];
  return ordered.slice(0, idx + 1);
}

function openChapterActionSheet(manga, chapter) {
  actionSheetChapter = { manga, chapter };
  const saved = savedProgress();
  const isRead = Boolean(saved.finished[chapter.id]);
  const downloaded = isDownloaded(chapter.id);
  const prevList = previousChaptersInReadingOrder(chapter.id);

  byId("chapter-action-title").textContent = chapter.label;
  byId("chapter-action-subtitle").textContent = manga.title;
  byId("ch-act-toggle-read").querySelector("span").textContent = isRead ? "Mark as unread" : "Mark as read";
  byId("ch-act-prev-count").textContent = `${prevList.length} chapter${prevList.length === 1 ? "" : "s"}`;
  byId("ch-act-download").querySelector("span").textContent = downloaded ? "Delete download" : "Download chapter";
  byId("ch-act-download").disabled = !downloaded && !chapter.source;
  openSheet("chapter-action-sheet");
}

function chapterRow({ manga, chapter }, showMangaTitle) {
  const saved = savedProgress();
  const finished = Boolean(saved.finished[chapter.id]);
  const page = saved.chapters[chapter.id];
  const isChapterView = !showMangaTitle && view.kind === "chapters";
  const isSelected = isChapterView && selectionMode && selectedChapterIds.has(chapter.id);
  const isNew = isChapterView && appSettings.showNewChapterTag && !finished && newChapterIdSet(manga.id).has(chapter.id);

  const row = document.createElement("li");
  row.className = [
    "chapter-row",
    finished ? "is-read" : "",
    isSelected ? "is-selected" : "",
  ].filter(Boolean).join(" ");

  const open = document.createElement("button");
  open.type = "button";
  open.className = "chapter-open";

  let longPressTimer = null;
  let longPressed = false;
  if (isChapterView) {
    open.addEventListener("touchstart", () => {
      longPressed = false;
      longPressTimer = setTimeout(() => {
        longPressed = true;
        if (selectionMode) {
          if (selectedChapterIds.has(chapter.id)) selectedChapterIds.delete(chapter.id);
          else selectedChapterIds.add(chapter.id);
          updateSelectionBar();
          renderChaptersList();
        } else {
          openChapterActionSheet(manga, chapter);
        }
      }, 450);
    }, { passive: true });
    const clearLP = () => { if (longPressTimer) { clearTimeout(longPressTimer); longPressTimer = null; } };
    open.addEventListener("touchend", clearLP, { passive: true });
    open.addEventListener("touchmove", clearLP, { passive: true });
    open.addEventListener("touchcancel", clearLP, { passive: true });
    open.addEventListener("contextmenu", event => {
      event.preventDefault();
      openChapterActionSheet(manga, chapter);
    });
  }

  open.onclick = () => {
    if (longPressed) {
      longPressed = false;
      return;
    }
    if (isChapterView && selectionMode) {
      if (selectedChapterIds.has(chapter.id)) selectedChapterIds.delete(chapter.id);
      else selectedChapterIds.add(chapter.id);
      updateSelectionBar();
      renderChaptersList();
      return;
    }
    navigate({ kind: "reader", manga, chapter });
  };

  if (isChapterView && selectionMode) {
    const check = document.createElement("span");
    check.className = "chapter-check";
    check.setAttribute("aria-hidden", "true");
    if (isSelected) check.append(svgEl(ICONS.check));
    open.append(check);
  }

  if (showMangaTitle) {
    const thumb = document.createElement("div");
    thumb.className = "row-thumb";
    thumb.append(cover(manga));
    open.append(thumb);
  }

  const copy = document.createElement("span");
  copy.className = "list-row-copy";
  const heading = document.createElement("strong");
  heading.textContent = showMangaTitle ? manga.title : chapter.label;
  if (isNew) {
    const tag = document.createElement("span");
    tag.className = "chapter-new-tag";
    tag.textContent = "NEW";
    heading.append(tag);
  }
  copy.append(heading);

  const progressText = finished ? "Read" : (Number.isInteger(page) ? `Page ${page + 1}` : "");
  const info = [
    showMangaTitle ? chapter.label : "",
    formatChapterDate(chapter.dateUpload),
    chapter.scanlator,
    chapter.title,
    progressText,
  ].filter(Boolean);
  if (info.length) {
    const label = document.createElement("small");
    label.textContent = info.join(" · ");
    copy.append(label);
  }

  open.append(copy);
  const control = document.createElement("button");
  control.type = "button";
  transferButtons.set(chapter.id, { control, manga, chapter });
  updateTransfer(chapter.id);
  row.append(open, control);
  return row;
}

function renderChaptersList() {
  const available = availableChaptersForCurrent();
  const saved = savedProgress();
  const unreadCount = available.filter(item => !saved.finished[item.chapter.id]).length;

  const ordered = chapterSortAsc ? [...available].reverse() : available;
  byId("results-heading").textContent = available.length
    ? `${available.length} chapter${available.length === 1 ? "" : "s"}`
    : (view.manga.source ? "Chapters" : "Downloaded chapters");
  const submeta = byId("results-submeta");
  submeta.hidden = !available.length;
  submeta.textContent = unreadCount === available.length
    ? ""
    : (unreadCount === 0 ? "All read" : `${unreadCount} unread`);

  byId("chapter-download-btn").hidden = !available.length;
  byId("chapter-mark-btn").hidden = !available.length;
  byId("chapter-sort-btn").hidden = available.length <= 1;

  clearResults();
  results.className = "results chapter-list";
  results.append(...ordered.map(item => chapterRow(item, false)));
  setStatus(available.length ? "" : (currentManga.source ? "No chapters found." : "No chapters are downloaded."));

  const start = byId("start-reading");
  start.hidden = !available.length;
  if (!start.hidden) {
    const inOrder = readingOrderChapters(available);
    const lastForManga = saved.history.find(item => item.manga?.id === currentManga.id)
      || (saved.last?.manga?.id === currentManga.id ? saved.last : null);
    const matching = lastForManga && !saved.finished[lastForManga.chapter?.id]
      ? available.find(item => item.chapter.id === lastForManga.chapter.id)
      : null;
    const nextUnread = inOrder.find(item => !saved.finished[item.chapter.id]);
    const target = matching || nextUnread || inOrder[0];
    start.replaceChildren(
      svgEl(ICONS.play),
      document.createTextNode(matching || unreadCount < available.length ? "Resume" : "Start reading"),
    );
    start.onclick = () => navigate({ kind: "reader", manga: target.manga, chapter: target.chapter });
  }
}

function renderDownloadsOnly() {
  const hideHidden = appSettings.hideHiddenFromRecents !== false;
  const hiddenSet = hideHidden ? savedHiddenIds() : new Set();
  const sorted = downloads
    .filter(item => !hiddenSet.has(item.manga?.id))
    .sort((a, b) =>
      a.manga.title.localeCompare(b.manga.title) ||
      a.chapter.label.localeCompare(b.chapter.label, undefined, { numeric: true }),
    );
  clearResults();
  results.className = "results chapter-list";
  const queuedCount = appendActiveQueueSection();
  if (sorted.length) {
    if (queuedCount > 0) {
      const heading = document.createElement("li");
      heading.className = "section-header";
      heading.innerHTML = '<h2 class="section-label">Downloaded chapters</h2>';
      results.append(heading);
    }
    results.append(...sorted.map(item => chapterRow(item, true)));
  }
  setStatus(queuedCount || sorted.length ? "" : "No active or downloaded chapters.");
}

async function loadDownloads() {
  const token = requestId;
  try {
    const available = await invoke("list_downloads");
    if (token !== requestId) return;
    downloads = available;
    if (view.kind === "library") renderLibrary(false);
    else if (view.kind === "hidden-library") renderLibrary(true);
    else if (view.kind === "recents") renderRecents();
    else if (view.kind === "downloads") renderDownloadsOnly();
    else if (view.kind === "chapters") renderChaptersList();
  } catch (error) {
    if (token === requestId) setStatus(String(error), loadDownloads);
  }
}

async function loadChapters(manga) {
  const token = requestId;
  await loadDownloads();
  if (token !== requestId || !manga.source) return;
  setStatus("Loading chapters…");
  try {
    const listing = await invoke("source_chapters", { manga });
    if (token !== requestId) return;
    currentManga = { ...manga, ...listing.manga };
    chapters = listing.entries;
    readerMangaChapters = [...chapters];
    readerMangaChaptersId = currentManga.id;
    syncLibraryEntry(currentManga);
    const prevMeta = savedMeta()[currentManga.id];
    const freshIds = chapters.map(ch => ch.id);
    let newChapterIds = Array.isArray(prevMeta?.newChapterIds) ? prevMeta.newChapterIds : [];
    if (Array.isArray(prevMeta?.chapterIds) && prevMeta.chapterIds.length) {
      const prevSet = new Set(prevMeta.chapterIds);
      const discovered = freshIds.filter(id => !prevSet.has(id));
      const freshSet = new Set(freshIds);
      newChapterIds = Array.from(new Set([...newChapterIds.filter(id => freshSet.has(id)), ...discovered]));
    }
    updateMangaMeta(currentManga.id, {
      totalChapters: chapters.length,
      chapterIds: freshIds,
      newChapterIds,
    });
    showManga(currentManga);
    renderChaptersList();
  } catch (error) {
    if (token === requestId) {
      setStatus(String(error), () => loadChapters(manga), { source: manga.source, url: manga.url });
    }
  }
}

function cloneFilters(list) {
  return JSON.parse(JSON.stringify(Array.isArray(list) ? list : []));
}

function countModifiedFilters(current, defaults) {
  if (!Array.isArray(current)) return 0;
  let count = 0;
  for (let i = 0; i < current.length; i++) {
    const cur = current[i];
    const def = defaults?.[i];
    if (!cur) continue;
    if (cur.type === "group") {
      count += countModifiedFilters(cur.children, def?.children);
    } else if (cur.type === "tristate" || cur.type === "checkbox" || cur.type === "select" || cur.type === "text") {
      if (def && cur.state !== def.state) count++;
    } else if (cur.type === "sort") {
      if (def && JSON.stringify(cur.state) !== JSON.stringify(def.state)) count++;
    }
  }
  return count;
}

function updateSourceBrowseToolbar() {
  const isBrowse = view.kind === "browse";
  byId("source-mode-bar").hidden = !isBrowse;
  const hasFilters = sourceFilterDraft.length > 0;
  const activeCount = sourceFiltersActive ? countModifiedFilters(sourceFilterDraft, sourceDefaultFilters) : 0;
  byId("source-filter-btn").hidden = !isBrowse || !hasFilters;
  byId("source-filter-dot").hidden = activeCount === 0;

  const popBtn = byId("source-mode-popular");
  const latestBtn = byId("source-mode-latest");
  const filterChip = byId("source-mode-filters");
  const hasQueryOrFilters = Boolean(view.query) || activeCount > 0;
  popBtn.setAttribute("aria-selected", String(!hasQueryOrFilters && sourceBrowseMode === "popular"));
  latestBtn.hidden = !sourceSupportsLatest;
  latestBtn.setAttribute("aria-selected", String(!hasQueryOrFilters && sourceBrowseMode === "latest"));
  filterChip.hidden = !hasFilters;
  filterChip.setAttribute("aria-pressed", String(activeCount > 0));
  filterChip.textContent = activeCount > 0 ? `Filters (${activeCount})` : "Filters";

  if (isBrowse) {
    byId("compact-subtitle").textContent = view.query
      ? `Search: ${view.query}`
      : activeCount > 0
        ? `Filtered (${activeCount})`
        : sourceBrowseMode === "latest" ? "Latest" : "Popular";
  }
}

async function loadSourceFilters(source, forceRefresh = false) {
  if (!source) return;
  const key = `${source.packageName}\0${source.sourceId}`;
  if (!forceRefresh && sourceFiltersKey === key) {
    updateSourceBrowseToolbar();
    return;
  }
  sourceFiltersKey = key;
  sourceDefaultFilters = [];
  sourceFilterDraft = [];
  sourceFiltersActive = false;
  sourceSupportsLatest = Boolean(source.supportsLatest);
  updateSourceBrowseToolbar();
  try {
    const res = await invoke("source_filters", { source });
    if (sourceFiltersKey !== key) return;
    sourceDefaultFilters = Array.isArray(res?.filters) ? res.filters : [];
    sourceFilterDraft = cloneFilters(sourceDefaultFilters);
    sourceSupportsLatest = Boolean(res?.supportsLatest);
    updateSourceBrowseToolbar();
    if (activeSheetId === "source-filter-sheet") renderSourceFilterSheet();
  } catch {
    // Source may not expose filters; leave filter button hidden.
  }
}

function renderFilterNodes(container, nodes, defaults, nested = false) {
  for (let i = 0; i < nodes.length; i++) {
    const node = nodes[i];
    const def = defaults?.[i];
    if (!node) continue;
    if (node.type === "header") {
      if (!node.name) continue;
      const h = document.createElement("div");
      h.className = "src-filter-header";
      h.textContent = node.name;
      container.append(h);
    } else if (node.type === "separator") {
      const hr = document.createElement("hr");
      hr.className = "src-filter-sep";
      container.append(hr);
    } else if (node.type === "select") {
      const row = document.createElement("label");
      row.className = "src-filter-row";
      const lbl = document.createElement("span");
      lbl.className = "src-filter-label";
      lbl.textContent = node.name;
      const sel = document.createElement("select");
      sel.className = "src-filter-select";
      (node.values || []).forEach((val, idx) => {
        const opt = document.createElement("option");
        opt.value = String(idx);
        opt.textContent = val;
        opt.selected = Number(node.state) === idx;
        sel.append(opt);
      });
      sel.onchange = () => { node.state = Number(sel.value); };
      row.append(lbl, sel);
      container.append(row);
    } else if (node.type === "text") {
      const row = document.createElement("label");
      row.className = "src-filter-row";
      const lbl = document.createElement("span");
      lbl.className = "src-filter-label";
      lbl.textContent = node.name;
      const wrap = document.createElement("div");
      wrap.className = "pill-search compact-search";
      const inp = document.createElement("input");
      inp.type = "text";
      inp.value = node.state || "";
      inp.placeholder = node.name;
      inp.oninput = () => { node.state = inp.value; };
      wrap.append(inp);
      row.append(lbl, wrap);
      container.append(row);
    } else if (node.type === "checkbox") {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "filter-chip";
      chip.setAttribute("aria-pressed", String(Boolean(node.state)));
      chip.textContent = node.state ? `✓ ${node.name}` : node.name;
      chip.onclick = () => {
        node.state = !node.state;
        chip.setAttribute("aria-pressed", String(Boolean(node.state)));
        chip.textContent = node.state ? `✓ ${node.name}` : node.name;
      };
      container.append(chip);
    } else if (node.type === "tristate") {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "tristate-chip";
      const syncTri = () => {
        const st = Number(node.state) || 0;
        chip.dataset.state = String(st);
        chip.textContent = st === 1 ? `✓ ${node.name}` : st === 2 ? `✕ ${node.name}` : node.name;
      };
      syncTri();
      chip.onclick = () => {
        node.state = ((Number(node.state) || 0) + 1) % 3;
        syncTri();
      };
      container.append(chip);
    } else if (node.type === "sort") {
      const details = document.createElement("details");
      details.className = "src-filter-group";
      const summary = document.createElement("summary");
      const title = document.createElement("span");
      title.textContent = node.name;
      const meta = document.createElement("span");
      meta.className = "src-filter-group-meta";
      const syncSortMeta = () => {
        const st = node.state;
        meta.textContent = st && node.values?.[st.index]
          ? `${node.values[st.index]} ${st.ascending ? "↑" : "↓"}`
          : "";
      };
      syncSortMeta();
      summary.append(title, meta);
      const body = document.createElement("div");
      body.className = "src-filter-group-body stacked";
      const renderSortRows = () => {
        body.replaceChildren();
        (node.values || []).forEach((val, idx) => {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "sheet-option";
          const selected = node.state?.index === idx;
          btn.setAttribute("aria-checked", String(selected));
          const label = document.createElement("span");
          label.textContent = val;
          const ind = document.createElement("span");
          ind.className = "sort-dir-indicator";
          ind.textContent = selected ? (node.state.ascending ? "↑" : "↓") : "";
          btn.append(label, ind);
          btn.onclick = () => {
            if (node.state?.index === idx) {
              node.state = { index: idx, ascending: !node.state.ascending };
            } else {
              node.state = { index: idx, ascending: false };
            }
            syncSortMeta();
            renderSortRows();
          };
          body.append(btn);
        });
      };
      renderSortRows();
      details.append(summary, body);
      container.append(details);
    } else if (node.type === "group") {
      const details = document.createElement("details");
      details.className = "src-filter-group";
      const summary = document.createElement("summary");
      const title = document.createElement("span");
      title.textContent = node.name;
      const meta = document.createElement("span");
      meta.className = "src-filter-group-meta";
      const activeInGroup = countModifiedFilters(node.children, def?.children);
      meta.textContent = activeInGroup > 0 ? `${activeInGroup} active` : `${(node.children || []).length}`;
      summary.append(title, meta);
      const body = document.createElement("div");
      const allChips = (node.children || []).every(c => c.type === "checkbox" || c.type === "tristate");
      body.className = allChips ? "src-filter-group-body" : "src-filter-group-body stacked";
      renderFilterNodes(body, node.children || [], def?.children, true);
      details.append(summary, body);
      container.append(details);
    }
  }
}

function renderSourceFilterSheet() {
  byId("source-filter-title").textContent = `${view.source?.name || "Source"} filters`;
  byId("source-filter-subtitle").textContent = "Tap tags to cycle: Include (✓) → Exclude (✕) → Ignore";
  const body = byId("source-filter-body");
  body.replaceChildren();
  if (!sourceFilterDraft.length) {
    const hint = document.createElement("p");
    hint.className = "sheet-hint";
    hint.textContent = "This source does not provide custom filters.";
    body.append(hint);
    return;
  }
  const stack = document.createElement("div");
  stack.className = "src-filter-stack";
  renderFilterNodes(stack, sourceFilterDraft, sourceDefaultFilters, false);
  body.append(stack);
}

async function loadBrowse(page) {
  const token = ++requestId;
  const { source, query } = view;
  if (page === 1) clearResults();
  moreManga.hidden = true;
  updateSourceBrowseToolbar();
  const activeCount = sourceFiltersActive ? countModifiedFilters(sourceFilterDraft, sourceDefaultFilters) : 0;
  setStatus(query || activeCount > 0 ? "Searching…" : "Loading manga…");
  try {
    const listing = await invoke("browse_source", {
      source,
      query,
      page,
      mode: sourceBrowseMode,
      filters: activeCount > 0 ? sourceFilterDraft : null,
    });
    if (token !== requestId) return;
    if (typeof listing.supportsLatest === "boolean") {
      sourceSupportsLatest = listing.supportsLatest;
      updateSourceBrowseToolbar();
    }
    const savedIds = new Set(savedLibrary().map(item => item.id));
    for (const entry of listing.entries) {
      if (appSettings.hideNsfwContent && isNsfwTitle(entry)) continue;
      const inLib = savedIds.has(entry.id);
      if (appSettings.hideInLibraryBrowse && inLib) continue;
      results.append(mangaTile(entry, {
        showResume: false,
        inLibraryBadge: appSettings.showInLibraryBadge && inLib,
      }));
    }
    setStatus(results.children.length ? "" : "No manga found.");
    moreManga.hidden = !listing.next;
    moreManga.onclick = () => loadBrowse(listing.next);
  } catch (error) {
    if (token === requestId) {
      setStatus(String(error), () => loadBrowse(page), { source, url: null });
    }
  }
}

/* Sheets & Menus */
function closeMenu() {
  overflowMenu.hidden = true;
  overflowBtn.setAttribute("aria-expanded", "false");
}

function openSheet(sheetId) {
  closeMenu();
  if (activeSheetId && activeSheetId !== sheetId) {
    byId(activeSheetId).hidden = true;
  }
  activeSheetId = sheetId;
  backdrop.hidden = false;
  byId(sheetId).hidden = false;
}

function closeSheets() {
  if (activeSheetId) {
    byId(activeSheetId).hidden = true;
    activeSheetId = null;
  }
  backdrop.hidden = true;
}

function show(state) {
  requestId++;
  releaseImage();
  closeMenu();
  closeSheets();
  exitSelectionMode();
  setStatus();
  clearResults();
  document.body.classList.remove("reader-chrome-hidden");

  view = state;
  chapters = [];
  chapterSortAsc = appSettings.defaultChapterSort === "oldest";
  currentManga = state.manga;
  document.body.dataset.view = state.kind;
  document.body.classList.remove("nav-scroll-hidden");
  if (state.kind === "library" || state.kind === "recents") {
    if (appSettings.lastMainTab !== state.kind) {
      appSettings = { ...appSettings, lastMainTab: state.kind };
      saveAppSettings(appSettings);
    }
  }

  const isLibrary = state.kind === "library";
  const isHiddenLibrary = state.kind === "hidden-library";
  const isRecents = state.kind === "recents";
  const isBrowseHub = state.kind === "browse-hub";
  const isSourceBrowse = state.kind === "browse";
  const isChapters = state.kind === "chapters";
  const isDownloads = state.kind === "downloads";
  const isReader = state.kind === "reader";
  const isSettings = state.kind === "settings";
  const isSettingsRoot = isSettings && !state.category;
  const isHome = isLibrary || isRecents || isBrowseHub;

  byId("back").hidden = isHome;
  byId("large-title-wrap").hidden = !isHome && !isSettingsRoot;
  byId("compact-title-wrap").hidden = isHome || isChapters || isSettingsRoot;

  if (isHome) {
    byId("heading").textContent = {
      library: "Library",
      recents: "Recents",
      "browse-hub": "Browse",
    }[state.kind] || "Tetsuyomi";
  } else if (isHiddenLibrary) {
    byId("compact-title").textContent = "Hidden library";
    byId("compact-subtitle").textContent = "Private shelf";
  } else if (isSettingsRoot) {
    byId("heading").textContent = "Settings";
  } else if (isSettings) {
    byId("compact-title").textContent = "";
    byId("compact-subtitle").textContent = "";
  } else if (isReader) {
    byId("compact-title").textContent = state.chapter.label;
    byId("compact-subtitle").textContent = state.manga?.title || "";
  } else if (isSourceBrowse) {
    byId("compact-title").textContent = state.source?.name || "Source";
    byId("compact-subtitle").textContent = state.query ? `Search: ${state.query}` : "Popular";
  } else if (isDownloads) {
    byId("compact-title").textContent = "Downloads";
    byId("compact-subtitle").textContent = "Offline chapters";
  }

  byId("library-filter-btn").hidden = !isLibrary && !isHiddenLibrary;
  byId("source-filter-btn").hidden = !isSourceBrowse;
  byId("reader-settings-btn").hidden = !isReader;
  byId("settings-help-btn").hidden = !isSettingsRoot;
  const activeWebviewSource = isSourceBrowse
    ? { source: state.source, url: null, reload: () => loadBrowse(1) }
    : (isChapters && state.manga?.source ? { source: state.manga.source, url: state.manga.url, reload: () => loadChapters(state.manga) } : null);
  webviewTopBtn.hidden = !activeWebviewSource;
  webviewTopBtn.onclick = activeWebviewSource
    ? () => launchWebView(activeWebviewSource.source, activeWebviewSource.url, activeWebviewSource.reload)
    : null;
  byId("repos-btn").hidden = !isBrowseHub;
  byId("overflow-btn").hidden = isReader || isSettings;
  byId("menu-hidden-library").hidden = !isLibrary || appSettings.showHiddenInMenu === false;
  byId("menu-display-item").hidden = !isLibrary && !isHiddenLibrary;
  byId("menu-clear-history").hidden = !isRecents;

  byId("library-controls").hidden = !isLibrary && !isHiddenLibrary;
  byId("library-empty").hidden = true;
  byId("hidden-library-empty").hidden = true;
  byId("recents-controls").hidden = !isRecents;
  byId("browse-hub").hidden = !isBrowseHub;
  byId("settings-view").hidden = !isSettings;
  byId("source-search").hidden = !isSourceBrowse;
  byId("source-mode-bar").hidden = !isSourceBrowse;
  byId("manga-details").hidden = !isChapters;
  byId("results-bar").hidden = !isChapters;
  byId("results-submeta").hidden = true;
  byId("chapter-download-btn").hidden = true;
  byId("chapter-mark-btn").hidden = true;
  byId("chapter-sort-btn").hidden = true;
  byId("start-reading").hidden = true;
  byId("reader").hidden = !isReader;
  moreManga.hidden = true;

  results.hidden = isBrowseHub || isReader || isSettings;
  results.className = isSourceBrowse ? "results cover-grid" : "results clean-list";

  tabs.hidden = !isHome;
  for (const tab of tabs.children) {
    if (tab.dataset.view === state.kind) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  }

  window.scrollTo(0, 0);

  if (isLibrary) {
    libraryQuery.value = "";
    renderLibrary(false);
    loadDownloads();
  }
  if (isHiddenLibrary) {
    libraryQuery.value = "";
    renderLibrary(true);
    loadDownloads();
  }
  if (isRecents) {
    renderRecents();
    loadDownloads();
  }
  if (isBrowseHub) {
    extensionsApi.openBrowse(state.tab);
  }
  if (isSettings) {
    settingsApi.open(state.category || null);
  }
  if (isSourceBrowse) {
    const nextKey = `${state.source?.packageName}\0${state.source?.sourceId}`;
    if (sourceFiltersKey !== nextKey) {
      sourceBrowseMode = "popular";
    }
    sourceQuery.value = state.query || "";
    sourceQuery.placeholder = `Search ${state.source?.name || "source"}`;
    loadSourceFilters(state.source, false);
    loadBrowse(1);
  }
  if (isChapters) {
    showManga(state.manga);
    loadChapters(state.manga);
  }
  if (isDownloads) {
    renderDownloadsOnly();
    loadDownloads();
  }
  if (isReader) {
    if (appSettings.hideReaderControlsOnOpen) {
      document.body.classList.add("reader-chrome-hidden");
    }
    pageCount = 0;
    currentPage = 0;
    openChapter();
  }
  syncNativeHostSettings();
}

function navigate(state) {
  history.pushState(state, "");
  show(state);
}

function clearPagedPrefetch() {
  for (const url of pagedPrefetchCache.values()) URL.revokeObjectURL(url);
  pagedPrefetchCache.clear();
}

function applyReaderVisuals() {
  const readerEl = byId("reader");
  const cfg = activeReaderConfig();
  const stripMode = isLongStripMode(cfg.mode);
  const pad = Number(appSettings.stripSidePadding) || 0;
  const classes = [
    "reader",
    `mode-${cfg.mode}`,
    `scale-${cfg.scale}`,
    `zoom-${cfg.zoom}`,
  ];
  if (appSettings.animatePageTurn) classes.push("animate-pages");
  if (pad > 0) classes.push(`strip-pad-${pad}`);
  readerEl.className = classes.join(" ");

  for (const bg of ["reader-bg-black", "reader-bg-gray", "reader-bg-white", "reader-bg-theme"]) {
    document.body.classList.remove(bg);
  }
  document.body.classList.add(`reader-bg-${appSettings.readerBg || "black"}`);

  byId("reader-stage").hidden = stripMode;
  byId("reader-strip-wrap").hidden = !stripMode;
  const modePill = byId("reader-mode-pill");
  if (modePill) {
    modePill.textContent = cfg.zoom > 100
      ? `${READER_MODE_LABELS[cfg.mode] || "Reader"} · ${cfg.zoom}%`
      : (READER_MODE_LABELS[cfg.mode] || "Mode");
  }
  syncReaderSheetUI();
}

function syncReaderSheetUI() {
  const mangaId = view?.manga?.id;
  const target = readerSheetScope === "series" && mangaId
    ? activeReaderConfig(mangaId)
    : readerPrefs.defaults;
  const hasOverride = Boolean(mangaId && readerPrefs.perManga[mangaId]);
  const subtitle = byId("reader-sheet-subtitle");
  if (subtitle) {
    subtitle.textContent = readerSheetScope === "global"
      ? "Applies as default for all series"
      : (hasOverride ? `Custom settings for ${view.manga.title}` : `Using defaults · ${view.manga?.title || ""}`);
  }
  for (const chip of document.querySelectorAll("[data-reader-scope]")) {
    chip.setAttribute("aria-selected", String(chip.dataset.readerScope === readerSheetScope));
  }
  for (const chip of document.querySelectorAll("[data-reader-mode]")) {
    chip.setAttribute("aria-selected", String(chip.dataset.readerMode === target.mode));
  }
  for (const chip of document.querySelectorAll("[data-reader-scale]")) {
    chip.setAttribute("aria-selected", String(chip.dataset.readerScale === target.scale));
  }
  for (const chip of document.querySelectorAll("[data-reader-zoom]")) {
    chip.setAttribute("aria-selected", String(Number(chip.dataset.readerZoom) === Number(target.zoom)));
  }
  const scaleGroup = byId("reader-scale-group");
  if (scaleGroup) scaleGroup.hidden = isLongStripMode(target.mode);
}

function updateReaderSetting(patch) {
  const prevMode = activeReaderConfig().mode;
  const mangaId = view?.manga?.id;
  if (readerSheetScope === "series" && mangaId) {
    readerPrefs.perManga[mangaId] = {
      ...activeReaderConfig(mangaId),
      ...patch,
    };
  } else {
    readerPrefs.defaults = { ...readerPrefs.defaults, ...patch };
    if (mangaId && readerPrefs.perManga[mangaId]) {
      for (const key of Object.keys(patch)) {
        delete readerPrefs.perManga[mangaId][key];
      }
    }
  }
  saveReaderPrefs();
  const nextMode = activeReaderConfig().mode;
  applyReaderVisuals();
  if (view.kind === "reader" && pageCount > 0 && isLongStripMode(prevMode) !== isLongStripMode(nextMode)) {
    renderCurrentReaderMode(currentPage);
  }
}

function toggleDoubleTapZoom() {
  const cfg = activeReaderConfig();
  const nextZoom = cfg.zoom > 100 ? 100 : (isLongStripMode(cfg.mode) ? 150 : 175);
  const mangaId = view?.manga?.id;
  if (mangaId) {
    readerPrefs.perManga[mangaId] = { ...cfg, zoom: nextZoom };
  } else {
    readerPrefs.defaults.zoom = nextZoom;
  }
  saveReaderPrefs();
  applyReaderVisuals();
  showToast(`Zoom ${nextZoom}%`);
}

function findNextChapter() {
  const { manga, chapter } = view;
  if (!manga || !chapter || readerMangaChaptersId !== manga.id || !readerMangaChapters.length) return null;
  const ordered = readingOrderChapters(readerMangaChapters.map(ch => ({ manga, chapter: ch })));
  const idx = ordered.findIndex(item => item.chapter.id === chapter.id);
  if (idx < 0 || idx + 1 >= ordered.length) return null;
  const finished = savedProgress().finished;
  for (let i = idx + 1; i < ordered.length; i++) {
    const candidate = ordered[i].chapter;
    if (appSettings.skipReadChapters && finished[candidate.id]) continue;
    return candidate;
  }
  return null;
}

function updateControls(loading) {
  const cfg = activeReaderConfig();
  const stripMode = isLongStripMode(cfg.mode);
  previous.disabled = (!stripMode && loading) || currentPage <= 0;
  next.disabled = (!stripMode && loading) || currentPage + 1 >= pageCount;
  const label = pageCount ? `${currentPage + 1} / ${pageCount}` : "";
  byId("page-number").textContent = label;
  const pagePill = byId("reader-page-pill");
  if (pagePill) {
    pagePill.hidden = !appSettings.showPageNumber || !label;
    pagePill.textContent = label;
  }
  const slider = byId("reader-slider");
  slider.hidden = pageCount <= 1;
  slider.max = String(Math.max(1, pageCount));
  slider.value = String(pageCount ? currentPage + 1 : 1);
}

function goToPage(page) {
  if (pageCount <= 0) return;
  const target = Math.max(0, Math.min(page, pageCount - 1));
  const cfg = activeReaderConfig();
  if (isLongStripMode(cfg.mode)) {
    const slot = byId("reader-strip")?.children[target];
    if (slot) {
      slot.scrollIntoView({ behavior: "instant", block: "start" });
      currentPage = target;
      updateControls(false);
      storeProgress(view.manga, view.chapter, target);
    }
  } else {
    loadPage(target);
  }
}

function renderCurrentReaderMode(startPage) {
  const cfg = activeReaderConfig();
  applyReaderVisuals();
  releaseImage();
  if (isLongStripMode(cfg.mode)) {
    buildStripReader(startPage);
  } else {
    loadPage(startPage);
  }
}

function drainStripQueue(token) {
  while (activeStripLoads < 3 && stripPageQueue.length) {
    const task = stripPageQueue.shift();
    if (!task.slot.isConnected || task.slot.dataset.state === "loaded") continue;
    activeStripLoads++;
    loadStripPage(token, task.slot, task.page).finally(() => {
      activeStripLoads--;
      if (token === requestId) drainStripQueue(token);
    });
  }
}

async function loadStripPage(token, slot, page) {
  if (token !== requestId || !slot.isConnected) return;
  const { chapter } = view;
  slot.dataset.state = "loading";
  const placeholder = slot.querySelector(".strip-placeholder");
  if (placeholder) placeholder.textContent = `Loading page ${page + 1}…`;
  try {
    const bytes = await invoke("page_image", { chapter, page });
    if (token !== requestId || !slot.isConnected) return;
    const url = URL.createObjectURL(new Blob([bytes]));
    stripBlobUrls.push(url);
    const img = new Image();
    img.alt = `Page ${page + 1}`;
    img.src = url;
    try {
      await img.decode();
    } catch {
      // Allow browser to render even if decode() rejects for special formats.
    }
    if (token !== requestId || !slot.isConnected) return;
    slot.dataset.state = "loaded";
    slot.classList.add("loaded");
    slot.replaceChildren(img);
  } catch (error) {
    if (token !== requestId || !slot.isConnected) return;
    slot.dataset.state = "error";
    const box = document.createElement("div");
    box.className = "strip-placeholder";
    const text = document.createElement("span");
    text.textContent = `Page ${page + 1} failed: ${String(error)}`;
    const retry = document.createElement("button");
    retry.type = "button";
    retry.className = "tonal-pill-btn";
    retry.textContent = "Retry page";
    retry.onclick = event => {
      event.stopPropagation();
      loadStripPage(token, slot, page);
    };
    box.append(text, retry);
    slot.replaceChildren(box);
  }
}

function buildStripReader(startPage) {
  const token = requestId;
  const strip = byId("reader-strip");
  strip.replaceChildren();
  setStatus();

  const preloadMargin = `${Math.max(2, Number(appSettings.pagePreload) || 4) * 320}px 0px`;
  stripObserver = new IntersectionObserver(entries => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const slot = entry.target;
      const page = Number(slot.dataset.page);
      if (slot.dataset.state === "idle") {
        slot.dataset.state = "queued";
        stripPageQueue.push({ slot, page });
      }
    }
    drainStripQueue(token);
  }, { rootMargin: preloadMargin });

  for (let i = 0; i < pageCount; i++) {
    const slot = document.createElement("div");
    slot.className = "strip-page";
    slot.dataset.page = String(i);
    slot.dataset.state = "idle";
    const placeholder = document.createElement("div");
    placeholder.className = "strip-placeholder";
    placeholder.textContent = `Page ${i + 1}`;
    slot.append(placeholder);
    strip.append(slot);
    stripObserver.observe(slot);
  }

  const nextChap = findNextChapter();
  const footer = byId("strip-footer");
  const nextBtn = byId("strip-next-chapter");
  const showFooter = Boolean(nextChap && appSettings.alwaysShowChapterTransition !== false);
  footer.hidden = !showFooter;
  nextBtn.hidden = !showFooter;
  if (nextChap) {
    nextBtn.textContent = `Next: ${nextChap.label}`;
    nextBtn.onclick = event => {
      event.stopPropagation();
      const state = { kind: "reader", manga: view.manga, chapter: nextChap };
      history.replaceState(state, "");
      show(state);
    };
  }

  currentPage = startPage;
  updateControls(false);
  storeProgress(view.manga, view.chapter, startPage);
  if (startPage > 0 && strip.children[startPage]) {
    requestAnimationFrame(() => {
      strip.children[startPage]?.scrollIntoView({ behavior: "instant", block: "start" });
    });
  }
}

function trackStripScroll() {
  const y = window.scrollY || 0;
  // Hide bottom navigation on scroll when enabled on home tabs.
  if (appSettings.hideBottomNavOnScroll && (view.kind === "library" || view.kind === "recents" || view.kind === "browse-hub")) {
    const dy = y - lastWindowScrollY;
    if (dy > 18 && y > 64) document.body.classList.add("nav-scroll-hidden");
    else if (dy < -12 || y <= 32) document.body.classList.remove("nav-scroll-hidden");
  }
  lastWindowScrollY = y;

  if (view.kind !== "reader" || !isLongStripMode(activeReaderConfig().mode) || !pageCount) return;
  if (appSettings.hideControlsOnScroll && Math.abs(y - lastStripScrollY) > 65) {
    document.body.classList.add("reader-chrome-hidden");
    lastStripScrollY = y;
  }
  if (stripScrollRaf) return;
  stripScrollRaf = requestAnimationFrame(() => {
    stripScrollRaf = 0;
    const strip = byId("reader-strip");
    if (!strip || !strip.children.length) return;
    const targetY = window.innerHeight * 0.35;
    let best = currentPage;
    for (let i = 0; i < strip.children.length; i++) {
      const rect = strip.children[i].getBoundingClientRect();
      if (rect.bottom >= targetY) {
        best = i;
        break;
      }
      best = i;
    }
    if (best !== currentPage) {
      currentPage = best;
      updateControls(false);
      storeProgress(view.manga, view.chapter, best);
    }
  });
}

function triggerDownloadAhead(manga, chapter) {
  const ahead = Number(appSettings.downloadAhead) || 0;
  if (ahead <= 0 || !manga || readerMangaChaptersId !== manga.id || !readerMangaChapters.length) return;
  const ordered = readingOrderChapters(readerMangaChapters.map(ch => ({ manga, chapter: ch })));
  const idx = ordered.findIndex(item => item.chapter.id === chapter.id);
  if (idx < 0) return;
  const finished = savedProgress().finished;
  const upcoming = ordered
    .slice(idx + 1)
    .filter(item => !finished[item.chapter.id] && item.chapter.source && !isDownloaded(item.chapter.id) && !transfers.has(item.chapter.id))
    .slice(0, ahead);
  for (const item of upcoming) {
    queueDownload(item.manga, item.chapter);
  }
}

function prefetchPagedNeighbors(token, chapter, page) {
  const amount = Math.max(1, Math.min(8, Number(appSettings.pagePreload) || 4));
  for (let offset = 1; offset <= amount; offset++) {
    const target = page + offset;
    if (target >= pageCount) break;
    const cacheKey = `${chapter.id}:${target}`;
    if (pagedPrefetchCache.has(cacheKey)) continue;
    pagedPrefetchCache.set(cacheKey, null);
    invoke("page_image", { chapter, page: target }).then(bytes => {
      if (token !== requestId) return;
      const url = URL.createObjectURL(new Blob([bytes]));
      pagedPrefetchCache.set(cacheKey, url);
      while (pagedPrefetchCache.size > 12) {
        const oldestKey = pagedPrefetchCache.keys().next().value;
        const oldestUrl = pagedPrefetchCache.get(oldestKey);
        if (oldestUrl) URL.revokeObjectURL(oldestUrl);
        pagedPrefetchCache.delete(oldestKey);
      }
    }).catch(() => {
      pagedPrefetchCache.delete(cacheKey);
    });
  }
}

async function openChapter() {
  const token = ++requestId;
  const { manga, chapter } = view;
  lastStripScrollY = 0;
  applyReaderVisuals();
  updateControls(true);
  setStatus("Opening chapter…");
  try {
    const count = await invoke("open_chapter", { chapter });
    if (token !== requestId) return;
    pageCount = count;
    const saved = savedProgress().chapters[chapter.id];
    const startPage = Number.isInteger(saved) ? Math.max(0, Math.min(saved, count - 1)) : 0;
    renderCurrentReaderMode(startPage);
    triggerDownloadAhead(manga, chapter);
  } catch (error) {
    if (token !== requestId) return;
    updateControls(false);
    setStatus(String(error), openChapter);
  }
}

async function loadPage(page) {
  const token = ++requestId;
  const { manga, chapter } = view;
  updateControls(true);
  const cacheKey = `${chapter.id}:${page}`;
  const cachedUrl = pagedPrefetchCache.get(cacheKey);
  if (!cachedUrl) setStatus("Loading page…");
  let url;
  try {
    if (cachedUrl) {
      pagedPrefetchCache.delete(cacheKey);
      url = cachedUrl;
    } else {
      const bytes = await invoke("page_image", { chapter, page });
      if (token !== requestId) return;
      url = URL.createObjectURL(new Blob([bytes]));
    }
    const decoded = new Image();
    decoded.src = url;
    try {
      await decoded.decode();
    } catch {
      // Allow render even if decode rejects.
    }
    if (token !== requestId) return;
    if (imageUrl) URL.revokeObjectURL(imageUrl);
    imageUrl = url;
    image.src = imageUrl;
    image.alt = `Page ${page + 1}`;
    currentPage = page;
    byId("reader-stage").scrollTo(0, 0);
    setStatus();
    storeProgress(manga, chapter, page);
    prefetchPagedNeighbors(token, chapter, page);
  } catch (error) {
    if (token === requestId) setStatus(String(error), () => loadPage(page));
  } finally {
    if (url && url !== imageUrl) URL.revokeObjectURL(url);
    if (token === requestId) updateControls(false);
  }
}

const extensionsApi = setupExtensions(invoke, {
  browse: source => navigate({ kind: "browse", source, query: "" }),
  openSheet,
  closeSheets,
  showToast,
  getAppSettings: () => appSettings,
  onBadgeChange: count => {
    const navBadge = byId("browse-badge");
    const tabBadge = byId("extensions-tab-badge");
    const hidden = !count;
    navBadge.hidden = hidden;
    tabBadge.hidden = hidden;
    navBadge.textContent = count > 99 ? "99+" : String(count);
    tabBadge.textContent = navBadge.textContent;
  },
});

/* Event Wiring */
byId("source-search").onsubmit = event => {
  event.preventDefault();
  const state = { ...view, query: sourceQuery.value.trim() };
  history.replaceState(state, "");
  show(state);
};

byId("source-mode-popular").onclick = () => {
  sourceBrowseMode = "popular";
  sourceFiltersActive = false;
  sourceFilterDraft = cloneFilters(sourceDefaultFilters);
  const state = { ...view, query: "" };
  sourceQuery.value = "";
  history.replaceState(state, "");
  view = state;
  loadBrowse(1);
};

byId("source-mode-latest").onclick = () => {
  sourceBrowseMode = "latest";
  sourceFiltersActive = false;
  sourceFilterDraft = cloneFilters(sourceDefaultFilters);
  const state = { ...view, query: "" };
  sourceQuery.value = "";
  history.replaceState(state, "");
  view = state;
  loadBrowse(1);
};

const openSourceFilterSheet = () => {
  renderSourceFilterSheet();
  openSheet("source-filter-sheet");
};
byId("source-filter-btn").onclick = openSourceFilterSheet;
byId("source-mode-filters").onclick = openSourceFilterSheet;

byId("source-filter-reset").onclick = async () => {
  sourceFiltersActive = false;
  await loadSourceFilters(view.source, true);
  renderSourceFilterSheet();
  showToast("Filters reset");
};

byId("source-filter-apply").onclick = () => {
  sourceFiltersActive = countModifiedFilters(sourceFilterDraft, sourceDefaultFilters) > 0;
  closeSheets();
  loadBrowse(1);
};

libraryQuery.addEventListener("input", () => renderLibrary());
libraryQueryClear.onclick = () => {
  libraryQuery.value = "";
  renderLibrary();
  libraryQuery.focus();
};

byId("library-empty-browse").onclick = () => {
  const state = { kind: "browse-hub" };
  history.replaceState(state, "");
  show(state);
};

byId("library-filter-btn").onclick = () => openSheet("library-sheet");
byId("sort-trigger").onclick = () => openSheet("library-sheet");
byId("repos-btn").onclick = () => openSheet("repos-sheet");

for (const chip of document.querySelectorAll("#sheet-filter-chips .filter-chip")) {
  chip.onclick = () => {
    const key = chip.dataset.filter;
    prefs.filters[key] = !prefs.filters[key];
    savePrefs();
    renderLibrary();
  };
}
for (const chip of document.querySelectorAll("#sheet-display-chips .filter-chip")) {
  chip.onclick = () => {
    prefs.display = chip.dataset.display;
    savePrefs();
    renderLibrary();
  };
}
for (const option of document.querySelectorAll("#sheet-sort-list .sheet-option")) {
  option.onclick = () => {
    const key = option.dataset.sort;
    if (prefs.sort === key) prefs.asc = !prefs.asc;
    else {
      prefs.sort = key;
      prefs.asc = key === "title";
    }
    savePrefs();
    renderLibrary();
  };
}

for (const chip of document.querySelectorAll("[data-recents-tab]")) {
  chip.onclick = () => {
    recentsFilter = chip.dataset.recentsTab;
    renderRecents();
  };
}

byId("chapter-download-btn").onclick = openDownloadSheet;
byId("chapter-mark-btn").onclick = openMarkSheet;
byId("chapter-sort-btn").onclick = () => {
  chapterSortAsc = !chapterSortAsc;
  renderChaptersList();
};

for (const btn of document.querySelectorAll("[data-dl-option]")) {
  btn.onclick = async () => {
    const key = btn.dataset.dlOption;
    const targets = computeDownloadOptionTargets();
    closeSheets();
    if (key === "delete-all") {
      const items = targets["delete-all"];
      for (const { chapter } of items) {
        await deleteDownload(chapter.id);
      }
      if (items.length) showToast(`Deleted ${items.length} download${items.length === 1 ? "" : "s"}`);
      return;
    }
    queueBulkDownloads(targets[key] || []);
  };
}

for (const btn of document.querySelectorAll("[data-mark-action]")) {
  btn.onclick = () => {
    const action = btn.dataset.markAction;
    closeSheets();
    if (action === "select") {
      enterSelectionMode();
      return;
    }
    const available = availableChaptersForCurrent();
    const ids = available.map(item => item.chapter.id);
    if (action === "all-read") setChaptersRead(ids, true);
    else if (action === "all-unread") setChaptersRead(ids, false);
  };
}

byId("ch-act-toggle-read").onclick = () => {
  if (!actionSheetChapter) return;
  const { chapter } = actionSheetChapter;
  const isRead = Boolean(savedProgress().finished[chapter.id]);
  closeSheets();
  setChaptersRead([chapter.id], !isRead);
};
byId("ch-act-prev-read").onclick = () => {
  if (!actionSheetChapter) return;
  const ids = previousChaptersInReadingOrder(actionSheetChapter.chapter.id).map(item => item.chapter.id);
  closeSheets();
  setChaptersRead(ids, true);
};
byId("ch-act-prev-unread").onclick = () => {
  if (!actionSheetChapter) return;
  const ids = previousChaptersInReadingOrder(actionSheetChapter.chapter.id).map(item => item.chapter.id);
  closeSheets();
  setChaptersRead(ids, false);
};
byId("ch-act-download").onclick = () => {
  if (!actionSheetChapter) return;
  const { manga, chapter } = actionSheetChapter;
  closeSheets();
  if (isDownloaded(chapter.id)) deleteDownload(chapter.id);
  else queueDownload(manga, chapter);
};
byId("ch-act-select").onclick = () => {
  if (!actionSheetChapter) return;
  const id = actionSheetChapter.chapter.id;
  closeSheets();
  enterSelectionMode(id);
};

byId("selection-close").onclick = exitSelectionMode;
byId("selection-all").onclick = () => {
  const available = availableChaptersForCurrent();
  if (selectedChapterIds.size === available.length) {
    selectedChapterIds.clear();
  } else {
    for (const { chapter } of available) selectedChapterIds.add(chapter.id);
  }
  updateSelectionBar();
  renderChaptersList();
};
byId("selection-mark-read").onclick = () => {
  const ids = Array.from(selectedChapterIds);
  exitSelectionMode();
  setChaptersRead(ids, true);
};
byId("selection-mark-unread").onclick = () => {
  const ids = Array.from(selectedChapterIds);
  exitSelectionMode();
  setChaptersRead(ids, false);
};
byId("selection-download").onclick = () => {
  const chosen = new Set(selectedChapterIds);
  const items = readingOrderChapters(availableChaptersForCurrent()).filter(item => chosen.has(item.chapter.id));
  exitSelectionMode();
  queueBulkDownloads(items);
};

function buildBackupPayload() {
  return JSON.stringify({
    version: 1,
    exportedAt: new Date().toISOString(),
    library: savedLibrary(),
    hiddenLibraryIds: Array.from(savedHiddenIds()),
    categories: savedCategories(),
    mangaCategories: savedMangaCategories(),
    progress: savedProgress(),
    mangaMeta: savedMeta(),
    uiPrefs: prefs,
    readerPrefs,
    appSettings,
    repositories: readStorage("tetsuyomi.extensionRepositories", []),
  }, null, 2);
}

const settingsApi = setupSettings({
  invoke,
  navigate,
  openSheet,
  closeSheets,
  showToast,
  formatDate: ts => formatRelativeTime(ts),
  getCategories: savedCategories,
  openCategoriesManager: () => openCategoriesManager(null),
  openHiddenLibrary,
  openHiddenPinSetup,
  getAppSettings: () => appSettings,
  setAppSettings: next => {
    appSettings = { ...DEFAULT_APP_SETTINGS, ...next };
    saveAppSettings(appSettings);
    applyAppSettings(appSettings);
    syncNativeHostSettings();
    extensionsApi.refresh();
  },
  getLibraryPrefs: () => prefs,
  setLibraryDisplay: display => {
    prefs.display = display;
    savePrefs();
  },
  getReaderPrefs: () => readerPrefs,
  updateDefaultReaderPrefs: patch => {
    readerPrefs.defaults = { ...readerPrefs.defaults, ...patch };
    saveReaderPrefs();
  },
  resetPerSeriesReaderPrefs: () => {
    readerPrefs.perManga = {};
    saveReaderPrefs();
  },
  getAppStats: () => {
    const progress = savedProgress();
    const hiddenSet = savedHiddenIds();
    const allLib = savedLibrary();
    const hiddenCount = allLib.filter(m => hiddenSet.has(m.id)).length;
    return {
      libraryCount: allLib.length - hiddenCount,
      hiddenLibraryCount: hiddenCount,
      categoriesCount: savedCategories().length,
      downloadedChapters: downloads.length,
      activeDownloads: activeDownloadEntries().length,
      historyCount: progress.history.length,
      readChaptersCount: Object.keys(progress.finished || {}).length,
      repositories: readStorage("tetsuyomi.extensionRepositories", []).length,
      trustedSignersCount: extensionsApi.trustedSignerCount(),
    };
  },
  revokeAllTrust: async () => {
    try {
      const res = await invoke("host_utility", { action: "revoke_all_trust" });
      extensionsApi.refresh();
      showToast(`Revoked ${res?.revoked || 0} trusted extension/signer record(s)`);
    } catch (error) {
      showToast(String(error), true);
    }
  },
  clearHistory: () => {
    const state = savedProgress();
    state.history = [];
    state.last = null;
    writeStorage(progressKey, state);
  },
  clearCoverCache: () => {
    for (const url of coverCache.values()) URL.revokeObjectURL(url);
    coverCache.clear();
  },
  clearMangaMeta: () => {
    writeStorage(metaKey, {});
  },
  deleteAllDownloads: async () => {
    const items = [...downloads];
    for (const { chapter } of items) {
      await deleteDownload(chapter.id, true);
    }
    if (items.length) showToast(`Deleted ${items.length} download${items.length === 1 ? "" : "s"}`);
  },
  createBackup: async () => {
    const payload = buildBackupPayload();
    try {
      await invoke("save_backup", { payload });
      showToast("Saved local backup on device");
    } catch (error) {
      showToast(String(error), true);
    }
  },
  exportBackupFile: () => {
    const payload = buildBackupPayload();
    const stamp = new Date().toISOString().slice(0, 10).replace(/-/g, "");
    const blob = new Blob([payload], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `tetsuyomi-backup-${stamp}.json`;
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 4000);
    showToast("Exported backup JSON");
  },
  restoreLocalBackup: async () => {
    try {
      const text = await invoke("load_backup");
      applyBackupPayload(text);
    } catch (error) {
      showToast(String(error), true);
    }
  },
  applyBackupJson: text => applyBackupPayload(text),
  resetAllSettings: () => {
    appSettings = { ...DEFAULT_APP_SETTINGS };
    saveAppSettings(appSettings);
    applyAppSettings(appSettings);
    syncNativeHostSettings();
    prefs = { sort: "title", asc: true, display: "comfortable", filters: { downloaded: false, unread: false, started: false } };
    savePrefs();
    readerPrefs = { defaults: { mode: "long-strip", scale: "fit-screen", zoom: 100 }, perManga: {} };
    saveReaderPrefs();
  },
});

byId("category-add-form").onsubmit = event => {
  event.preventDefault();
  const input = byId("category-name-input");
  const name = input.value.trim();
  if (!name) return;
  const cats = savedCategories();
  if (cats.some(c => c.name.toLocaleLowerCase() === name.toLocaleLowerCase())) {
    showToast("That category already exists", true);
    return;
  }
  const newCat = { id: `cat-${Date.now().toString(36)}`, name };
  saveCategories([...cats, newCat]);
  if (categoriesSheetManga) {
    setMangaCategoryIds(categoriesSheetManga.id, [...getMangaCategoryIds(categoriesSheetManga.id), newCat.id]);
    if (currentManga?.id === categoriesSheetManga.id) showManga(currentManga);
  }
  input.value = "";
  renderCategoriesSheet();
  settingsApi.refresh();
  if (view.kind === "library") renderLibrary();
};

function applyBackupPayload(rawText) {
  const data = JSON.parse(rawText);
  if (!data || typeof data !== "object") throw new Error("Invalid backup file.");
  if (Array.isArray(data.library)) writeStorage(libraryKey, data.library);
  if (Array.isArray(data.hiddenLibraryIds)) writeStorage(hiddenLibraryKey, data.hiddenLibraryIds);
  if (Array.isArray(data.categories)) saveCategories(data.categories);
  if (data.mangaCategories && typeof data.mangaCategories === "object") writeStorage(mangaCategoriesKey, data.mangaCategories);
  if (data.progress && typeof data.progress === "object") writeStorage(progressKey, data.progress);
  if (data.mangaMeta && typeof data.mangaMeta === "object") writeStorage(metaKey, data.mangaMeta);
  if (Array.isArray(data.repositories)) writeStorage("tetsuyomi.extensionRepositories", data.repositories);
  if (data.uiPrefs && typeof data.uiPrefs === "object") {
    prefs = { ...prefs, ...data.uiPrefs };
    savePrefs();
  }
  if (data.readerPrefs && typeof data.readerPrefs === "object") {
    readerPrefs = {
      defaults: { ...readerPrefs.defaults, ...(data.readerPrefs.defaults || {}) },
      perManga: data.readerPrefs.perManga || {},
    };
    saveReaderPrefs();
  }
  if (data.appSettings && typeof data.appSettings === "object") {
    appSettings = { ...DEFAULT_APP_SETTINGS, ...data.appSettings };
    saveAppSettings(appSettings);
    applyAppSettings(appSettings);
    syncNativeHostSettings();
  }
  showToast("Backup restored successfully");
}

byId("settings-help-btn").onclick = () => navigate({ kind: "settings", category: "about" });

overflowBtn.onclick = event => {
  event.stopPropagation();
  const nextHidden = !overflowMenu.hidden;
  overflowMenu.hidden = nextHidden;
  overflowBtn.setAttribute("aria-expanded", String(!nextHidden));
};

byId("manga-act-open").onclick = () => {
  const target = mangaActionTarget;
  closeSheets();
  if (target) navigate({ kind: "chapters", manga: target });
};
byId("manga-act-resume").onclick = () => {
  const target = mangaActionTarget;
  closeSheets();
  if (target) quickResumeManga(target);
};
byId("manga-act-toggle-hidden").onclick = () => {
  const target = mangaActionTarget;
  closeSheets();
  if (target) setMangaHidden(target, !isHiddenManga(target.id));
};
byId("manga-act-categories").onclick = () => {
  const target = mangaActionTarget;
  closeSheets();
  if (target) openCategoriesManager(target);
};
byId("manga-act-remove").onclick = () => {
  const target = mangaActionTarget;
  closeSheets();
  if (target && removeMangaFromLibrary(target)) {
    showToast(`Removed "${target.title}" from library`);
    if (view.kind === "library") renderLibrary(false);
    else if (view.kind === "hidden-library") renderLibrary(true);
  }
};

byId("pin-clear-btn").onclick = () => {
  appSettings = { ...appSettings, hiddenPinHash: "" };
  saveAppSettings(appSettings);
  closeSheets();
  settingsApi.refresh();
  showToast("Removed Hidden library PIN");
};

byId("pin-form").onsubmit = async event => {
  event.preventDefault();
  const raw = byId("pin-input").value.trim();
  const errEl = byId("pin-error");
  if (!/^\d{4,8}$/.test(raw)) {
    errEl.textContent = "Enter a 4 to 8 digit numeric PIN.";
    errEl.hidden = false;
    return;
  }
  const hashed = await hashPin(raw);
  if (pinSheetMode === "setup") {
    appSettings = { ...appSettings, hiddenPinHash: hashed };
    saveAppSettings(appSettings);
    closeSheets();
    settingsApi.refresh();
    showToast("Saved Hidden library PIN");
    return;
  }
  if (hashed !== appSettings.hiddenPinHash) {
    errEl.textContent = "Incorrect PIN.";
    errEl.hidden = false;
    byId("pin-input").value = "";
    byId("pin-input").focus();
    return;
  }
  closeSheets();
  navigate({ kind: "hidden-library" });
};

overflowMenu.onclick = event => {
  const action = event.target.closest("[data-menu]")?.dataset.menu;
  if (!action) return;
  closeMenu();
  if (action === "hidden-library") openHiddenLibrary();
  else if (action === "settings") navigate({ kind: "settings", category: null });
  else if (action === "downloads") navigate({ kind: "downloads" });
  else if (action === "repos") openSheet("repos-sheet");
  else if (action === "display") openSheet("library-sheet");
  else if (action === "clear-history") {
    const state = savedProgress();
    state.history = [];
    state.last = null;
    writeStorage(progressKey, state);
    renderRecents();
  }
};

document.addEventListener("click", event => {
  if (!overflowMenu.hidden && !event.target.closest(".menu-anchor")) closeMenu();
});

backdrop.onclick = closeSheets;
for (const closeBtn of document.querySelectorAll("[data-close-sheet]")) {
  closeBtn.onclick = closeSheets;
}

document.addEventListener("keydown", event => {
  if (event.key === "Escape") {
    if (activeSheetId) closeSheets();
    else if (!overflowMenu.hidden) closeMenu();
  }
  if (view.kind === "reader") {
    const cfg = activeReaderConfig();
    if (event.key === "ArrowLeft") {
      const target = cfg.mode === "rtl" ? currentPage + 1 : currentPage - 1;
      if (target >= 0 && target < pageCount) goToPage(target);
    }
    if (event.key === "ArrowRight") {
      const target = cfg.mode === "rtl" ? currentPage - 1 : currentPage + 1;
      if (target >= 0 && target < pageCount) goToPage(target);
    }
    if (appSettings.volumeKeys && (
      event.key === "AudioVolumeDown" || event.key === "AudioVolumeUp" ||
      event.key === "PageDown" || event.key === "PageUp"
    )) {
      event.preventDefault();
      const isDown = event.key === "AudioVolumeDown" || event.key === "PageDown";
      const delta = (isDown ? 1 : -1) * (appSettings.invertVolumeKeys ? -1 : 1);
      const target = currentPage + delta;
      if (target >= 0 && target < pageCount) goToPage(target);
    }
  }
});

byId("reader-settings-btn").onclick = () => {
  readerSheetScope = "series";
  syncReaderSheetUI();
  openSheet("reader-sheet");
};
byId("reader-mode-pill").onclick = () => {
  readerSheetScope = "series";
  syncReaderSheetUI();
  openSheet("reader-sheet");
};

for (const chip of document.querySelectorAll("[data-reader-scope]")) {
  chip.onclick = () => {
    readerSheetScope = chip.dataset.readerScope;
    syncReaderSheetUI();
  };
}
for (const chip of document.querySelectorAll("[data-reader-mode]")) {
  chip.onclick = () => updateReaderSetting({ mode: chip.dataset.readerMode });
}
for (const chip of document.querySelectorAll("[data-reader-scale]")) {
  chip.onclick = () => updateReaderSetting({ scale: chip.dataset.readerScale });
}
for (const chip of document.querySelectorAll("[data-reader-zoom]")) {
  chip.onclick = () => updateReaderSetting({ zoom: Number(chip.dataset.readerZoom) });
}

byId("reader-slider").addEventListener("input", event => {
  const target = Number(event.target.value) - 1;
  if (Number.isInteger(target) && target >= 0 && target < pageCount) {
    byId("page-number").textContent = `${target + 1} / ${pageCount}`;
  }
});
byId("reader-slider").addEventListener("change", event => {
  const target = Number(event.target.value) - 1;
  if (Number.isInteger(target)) goToPage(target);
});

function handleReaderTap(event, allowEdgeTurn) {
  if (view.kind !== "reader") return;
  const now = Date.now();
  if (appSettings.doubleTapZoom && now - lastTapTime < 280) {
    lastTapTime = 0;
    clearTimeout(tapToggleTimer);
    toggleDoubleTapZoom();
    return;
  }
  lastTapTime = now;
  const rect = event.currentTarget.getBoundingClientRect();
  const ratio = (event.clientX - rect.left) / (rect.width || 1);
  const cfg = activeReaderConfig();

  clearTimeout(tapToggleTimer);
  tapToggleTimer = setTimeout(() => {
    const tapZones = appSettings.tapZones || (appSettings.tapEdgeTurn === false ? "disabled" : "default");
    if (allowEdgeTurn && tapZones !== "disabled" && cfg.zoom === 100) {
      const edge = tapZones === "edge" ? 0.20 : 0.28;
      const inv = appSettings.invertTapping === "horizontal" ? -1 : 1;
      if (ratio < edge) {
        const delta = (cfg.mode === "rtl" ? 1 : -1) * inv;
        const target = currentPage + delta;
        if (target >= 0 && target < pageCount) { goToPage(target); return; }
      } else if (ratio > 1 - edge) {
        const delta = (cfg.mode === "rtl" ? -1 : 1) * inv;
        const target = currentPage + delta;
        if (target >= 0 && target < pageCount) { goToPage(target); return; }
      }
    }
    document.body.classList.toggle("reader-chrome-hidden");
  }, appSettings.doubleTapZoom ? 220 : 0);
}

const readerStage = byId("reader-stage");
readerStage.onclick = event => handleReaderTap(event, true);
readerStage.addEventListener("touchstart", event => {
  if (event.touches.length !== 1) return;
  touchStartX = event.touches[0].clientX;
  touchStartY = event.touches[0].clientY;
}, { passive: true });
readerStage.addEventListener("touchend", event => {
  if (view.kind !== "reader" || event.changedTouches.length !== 1) return;
  const cfg = activeReaderConfig();
  if (cfg.zoom > 100 || isLongStripMode(cfg.mode)) return;
  const dx = event.changedTouches[0].clientX - touchStartX;
  const dy = event.changedTouches[0].clientY - touchStartY;
  if (Math.abs(dx) < 55 || Math.abs(dx) < Math.abs(dy) * 1.4) return;
  const delta = cfg.mode === "rtl" ? (dx > 0 ? 1 : -1) : (dx < 0 ? 1 : -1);
  const target = currentPage + delta;
  if (target >= 0 && target < pageCount) goToPage(target);
}, { passive: true });

byId("reader-strip-wrap").onclick = event => handleReaderTap(event, false);
window.addEventListener("scroll", trackStripScroll, { passive: true });

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible" && (
    view.kind === "downloads" || view.kind === "recents" || view.kind === "chapters" || view.kind === "library"
  )) {
    loadDownloads();
  }
});

for (const tab of tabs.children) {
  let pressTimer = null;
  let longPressed = false;
  const kind = tab.dataset.view;
  tab.addEventListener("pointerdown", () => {
    longPressed = false;
    if (kind !== "library" && kind !== "recents" && kind !== "browse-hub") return;
    pressTimer = setTimeout(() => {
      longPressed = true;
      if (kind === "library") {
        openHiddenLibrary();
      } else if (kind === "recents") {
        if (appSettings.recentsLongTap === "downloads") {
          navigate({ kind: "downloads" });
        } else {
          const progress = savedProgress();
          const lastEntry = progress.history[0] || progress.last;
          if (lastEntry?.manga && lastEntry?.chapter) {
            navigate({ kind: "reader", manga: lastEntry.manga, chapter: lastEntry.chapter });
          } else {
            showToast("No recent chapter to resume");
          }
        }
      } else if (kind === "browse-hub") {
        if (appSettings.browseLongTap === "repos") {
          openSheet("repos-sheet");
        } else {
          const state = { kind: "browse-hub", tab: "extensions" };
          history.replaceState(state, "");
          show(state);
        }
      }
    }, 520);
  });
  const clearPress = () => {
    if (pressTimer) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
  };
  tab.addEventListener("pointerup", clearPress);
  tab.addEventListener("pointercancel", clearPress);
  tab.addEventListener("pointerleave", clearPress);

  tab.onclick = () => {
    if (longPressed) {
      longPressed = false;
      return;
    }
    if (kind === view.kind) return;
    const state = { kind };
    if (appSettings.backToStart) {
      const startKind = appSettings.startTab === "last" ? (appSettings.lastMainTab || "library") : (appSettings.startTab || "library");
      if (view.kind === startKind && kind !== startKind) {
        navigate(state);
        return;
      }
    }
    history.replaceState(state, "");
    show(state);
  };
}

byId("back").onclick = () => history.back();
previous.onclick = () => goToPage(currentPage - 1);
next.onclick = () => goToPage(currentPage + 1);
window.addEventListener("popstate", event => show(event.state || { kind: "library" }));

if (appSettings.autoClearCacheOnStartup) {
  invoke("host_utility", { action: "clear_cache" }).catch(() => {});
}
history.replaceState(view, "");
show(view);
