export const appSettingsKey = "tetsuyomi.appSettings";

export const DARK_THEMES = [
  { id: "midnight", name: "Violet", bg: "#141122" },
  { id: "sapphire", name: "Sapphire Dusk", bg: "#12171d" },
  { id: "tako", name: "Tako", bg: "#1e1d26" },
  { id: "yin", name: "Yin & Yang", bg: "#161616" },
  { id: "teal", name: "Teal & Mint", bg: "#0f171c" },
  { id: "strawberry", name: "Strawberry Dusk", bg: "#1c1118" },
];

export const LIGHT_THEMES = [
  { id: "pure-white", name: "Pure White", bg: "#ffffff" },
  { id: "spring-blossom", name: "Spring Blossom", bg: "#fdf7fb" },
  { id: "strawberry-light", name: "Strawberry Daiquiri", bg: "#fff8f7" },
  { id: "green-apple", name: "Green Apple", bg: "#f6fbf7" },
];

const LIGHT_THEME_IDS = new Set(LIGHT_THEMES.map(t => t.id));
const ALL_THEME_CLASSES = [
  ...DARK_THEMES.map(t => `theme-${t.id}`),
  ...LIGHT_THEMES.map(t => `theme-${t.id}`),
  "theme-blue",
];
const THEME_BG_MAP = Object.fromEntries([
  ...DARK_THEMES.map(t => [t.id, t.bg]),
  ...LIGHT_THEMES.map(t => [t.id, t.bg]),
  ["blue", "#101624"],
]);

export const DEFAULT_APP_SETTINGS = {
  // General
  startTab: "library",
  lastMainTab: "library",
  backToStart: true,
  dateStyle: "relative",
  recentsLongTap: "resume",
  browseLongTap: "extensions",
  confirmDeleteDownload: false,
  confirmRemoveLibrary: false,

  // Appearance
  themeMode: "dark",
  darkTheme: "midnight",
  lightTheme: "pure-white",
  theme: "midnight",
  followSystemTheme: false,
  amoledBlack: false,
  expandedToolbar: false,
  compactDensity: false,
  hideBottomNavOnScroll: false,
  navLabels: true,

  // Library
  sortIgnoreArticles: false,
  searchSuggestions: true,
  defaultCategory: "default",
  libraryColumns: "auto",
  showUnreadBadge: true,
  showDownloadedBadge: true,
  showCoverResume: true,
  defaultChapterSort: "newest",
  skipReadOnResume: true,

  // Reader
  pagePreload: 4,
  animatePageTurn: true,
  readerOrientation: "free",
  readerBg: "black",
  keepScreenOn: true,
  showPageNumber: true,
  hideReaderControlsOnOpen: false,
  skipReadChapters: false,
  alwaysShowChapterTransition: true,
  tapZones: "default",
  tapEdgeTurn: true,
  invertTapping: "none",
  stripSidePadding: 0,
  doubleTapZoom: true,
  hideControlsOnScroll: true,
  volumeKeys: false,
  invertVolumeKeys: false,

  // Downloads
  wifiOnlyDownload: false,
  downloadToasts: true,
  hideNotificationContent: false,
  removeAfterReadMode: "disabled",
  autoDeleteAfterRead: false,
  removeWhenMarkedRead: false,
  downloadAhead: 0,

  // Browse
  showInLibraryBadge: true,
  hideInLibraryBrowse: false,
  showNewChapterTag: true,
  defaultBrowseTab: "sources",
  showNsfwSources: true,
  hideNsfwContent: false,

  // Tracking
  autoMarkReadAtLastPage: true,
  saveReadingHistory: true,

  // Data and storage
  autoClearCacheOnStartup: false,

  // Security
  incognitoMode: false,
  secureScreen: "never",
  showHiddenInMenu: true,
  hideHiddenFromRecents: true,
  hiddenPinHash: "",

  // Advanced
  verboseErrors: false,
};

export function loadAppSettings() {
  try {
    const raw = localStorage.getItem(appSettingsKey);
    const parsed = raw ? JSON.parse(raw) : {};
    const merged = { ...DEFAULT_APP_SETTINGS, ...parsed };
    // Migrate legacy theme / autoDeleteAfterRead / tapEdgeTurn fields cleanly.
    if (parsed.theme && !parsed.darkTheme && !LIGHT_THEME_IDS.has(parsed.theme)) {
      merged.darkTheme = parsed.theme === "blue" ? "sapphire" : parsed.theme;
    }
    if (parsed.autoDeleteAfterRead === true && !parsed.removeAfterReadMode) {
      merged.removeAfterReadMode = "last";
    }
    if (parsed.tapEdgeTurn === false && !parsed.tapZones) {
      merged.tapZones = "disabled";
    }
    if (parsed.dateStyle === "short") {
      merged.dateStyle = "system";
    }
    return merged;
  } catch {
    return { ...DEFAULT_APP_SETTINGS };
  }
}

export function saveAppSettings(next) {
  try {
    localStorage.setItem(appSettingsKey, JSON.stringify(next));
    return true;
  } catch {
    return false;
  }
}

export function resolveActiveTheme(settings) {
  const prefersLight = typeof window !== "undefined" &&
    window.matchMedia &&
    window.matchMedia("(prefers-color-scheme: light)").matches;
  const useLight = settings.followSystemTheme ? prefersLight : settings.themeMode === "light";
  const themeId = useLight
    ? (LIGHT_THEME_IDS.has(settings.lightTheme) ? settings.lightTheme : "pure-white")
    : (DARK_THEMES.some(t => t.id === settings.darkTheme) ? settings.darkTheme : "midnight");
  return { themeId, isLight: useLight };
}

export function applyAppSettings(settings) {
  const body = document.body;
  for (const cls of [
    ...ALL_THEME_CLASSES,
    "light-mode",
    "amoled-black",
    "expanded-toolbar",
    "compact-density",
    "nav-compact",
    "grid-cols-2",
    "grid-cols-3",
    "grid-cols-4",
    "grid-cols-5",
  ]) {
    body.classList.remove(cls);
  }
  const { themeId, isLight } = resolveActiveTheme(settings);
  if (isLight) body.classList.add("light-mode");
  body.classList.add(`theme-${themeId}`);
  if (!isLight && settings.amoledBlack) body.classList.add("amoled-black");
  if (settings.expandedToolbar) body.classList.add("expanded-toolbar");
  if (settings.compactDensity) body.classList.add("compact-density");
  if (!settings.navLabels) body.classList.add("nav-compact");
  if (!settings.hideBottomNavOnScroll) body.classList.remove("nav-scroll-hidden");
  if (settings.libraryColumns && settings.libraryColumns !== "auto") {
    body.classList.add(`grid-cols-${settings.libraryColumns}`);
  }
  const metaTheme = document.querySelector('meta[name="theme-color"]');
  if (metaTheme) {
    metaTheme.setAttribute(
      "content",
      !isLight && settings.amoledBlack ? "#000000" : (THEME_BG_MAP[themeId] || "#141122")
    );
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

const CATEGORY_ICONS = {
  general: '<path d="M4 7h9m4 0h3M4 12h3m4 0h9M4 17h11m4 0h1" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/><circle cx="15" cy="7" r="2" fill="none" stroke="currentColor" stroke-width="1.9"/><circle cx="9" cy="12" r="2" fill="none" stroke="currentColor" stroke-width="1.9"/><circle cx="17" cy="17" r="2" fill="none" stroke="currentColor" stroke-width="1.9"/>',
  appearance: '<path d="M12 3a9 9 0 1 0 0 18h1.2a2.2 2.2 0 0 0 1.6-3.7 1.8 1.8 0 0 1 1.3-3h2.1A2.8 2.8 0 0 0 21 11.5 8.8 8.8 0 0 0 12 3Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><circle cx="7.8" cy="10.5" r="1.1" fill="currentColor"/><circle cx="10.8" cy="7.5" r="1.1" fill="currentColor"/><circle cx="15" cy="8.2" r="1.1" fill="currentColor"/>',
  library: '<path d="M4 6a2 2 0 0 1 2-2h12a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H6a2 2 0 0 1-2-2V6Zm4-2v7l2.5-1.5L13 11V4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
  reader: '<path d="M2 5.5A2.5 2.5 0 0 1 4.5 3H11v16H4.5A2.5 2.5 0 0 0 2 21.5v-16Zm20 0A2.5 2.5 0 0 0 19.5 3H13v16h6.5a2.5 2.5 0 0 1 2.5 2.5v-16Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>',
  downloads: '<path d="M12 4v11m0 0-4.2-4.2M12 15l4.2-4.2M5 19h14" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>',
  browse: '<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="m15.6 8.4-2.1 5.3-5.3 2.1 2.1-5.3 5.3-2.1Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>',
  tracking: '<path d="M20 12a8 8 0 0 0-13.7-5.6L4 8.7M4 4v4.7h4.7M4 12a8 8 0 0 0 13.7 5.6L20 15.3M20 20v-4.7h-4.7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
  storage: '<rect x="4" y="4" width="16" height="4.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.8"/><rect x="4" y="9.8" width="16" height="4.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.8"/><rect x="4" y="15.5" width="16" height="4.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.8"/>',
  security: '<path d="M12 3 5 6v6c0 4.6 3 8.2 7 9.5 4-1.3 7-4.9 7-9.5V6l-7-3Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><path d="M12 3v18.5" fill="none" stroke="currentColor" stroke-width="1.5" opacity="0.55"/>',
  advanced: '<path d="m8.5 8-4.5 4 4.5 4m7-8 4.5 4-4.5 4" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>',
  about: '<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M12 10.8v5.2m0-8.2h.01" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
};

export const SETTINGS_CATEGORIES = [
  { id: "general", title: "General" },
  { id: "appearance", title: "Appearance" },
  { id: "library", title: "Library" },
  { id: "reader", title: "Reader" },
  { id: "downloads", title: "Downloads" },
  { id: "browse", title: "Browse" },
  { id: "tracking", title: "Tracking" },
  { id: "storage", title: "Data and storage" },
  { id: "security", title: "Security" },
  { id: "advanced", title: "Advanced" },
  { id: "about", title: "About" },
];

function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function setupSettings(ctx) {
  const byId = id => document.getElementById(id);
  const heroTitleEl = byId("settings-hero-title");
  const searchWrap = byId("settings-search-wrap");
  const searchInput = byId("settings-query");
  const searchClear = byId("settings-query-clear");
  const listEl = byId("settings-list");
  const backupFileInput = byId("backup-file-input");

  const pickerTitle = byId("pref-picker-title");
  const pickerSubtitle = byId("pref-picker-subtitle");
  const pickerBody = byId("pref-picker-body");

  let deviceInfo = {
    userAgent: "",
    defaultUserAgent: "",
    cacheBytes: 0,
    downloadBytes: 0,
    backupExists: false,
    backupUpdatedAt: 0,
    androidSdk: null,
    androidRelease: "",
    deviceModel: "",
  };

  async function refreshDeviceInfo() {
    try {
      const info = await ctx.invoke("host_utility", { action: "device_info" });
      if (info && typeof info === "object") deviceInfo = { ...deviceInfo, ...info };
    } catch {
      // Ignore outside native host.
    }
  }

  function updateSetting(key, value, extras = null) {
    const next = { ...ctx.getAppSettings(), [key]: value, ...(extras || {}) };
    ctx.setAppSettings(next);
  }

  function openChoicePicker(item) {
    pickerTitle.textContent = item.title;
    if (item.description || item.subtitle) {
      pickerSubtitle.textContent = item.description || item.subtitle;
      pickerSubtitle.hidden = false;
    } else {
      pickerSubtitle.hidden = true;
    }
    pickerBody.replaceChildren();
    const list = document.createElement("div");
    list.className = "sheet-radio-list";
    for (const opt of item.options) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "sheet-option";
      btn.setAttribute("aria-checked", String(String(opt.value) === String(item.value)));
      const label = document.createElement("span");
      label.textContent = opt.label;
      btn.append(label);
      if (String(opt.value) === String(item.value)) {
        const check = document.createElement("span");
        check.className = "sort-dir-indicator";
        check.textContent = "✓";
        btn.append(check);
      }
      btn.onclick = () => {
        item.onChange(opt.value);
        ctx.closeSheets();
        render();
      };
      list.append(btn);
    }
    pickerBody.append(list);
    ctx.openSheet("pref-picker-sheet");
  }

  function openUserAgentEditor() {
    pickerTitle.textContent = "Default User-Agent string";
    pickerSubtitle.textContent = "Leave blank or tap Reset to use the Android WebView default";
    pickerSubtitle.hidden = false;
    pickerBody.replaceChildren();

    const wrap = document.createElement("div");
    wrap.className = "pref-input-wrap";
    const ta = document.createElement("textarea");
    ta.className = "pref-textarea";
    ta.value = deviceInfo.userAgent || navigator.userAgent;
    ta.placeholder = deviceInfo.defaultUserAgent || navigator.userAgent;

    const actions = document.createElement("div");
    actions.className = "pref-input-actions";
    const resetBtn = document.createElement("button");
    resetBtn.type = "button";
    resetBtn.className = "tonal-pill-btn";
    resetBtn.textContent = "Reset to default";
    resetBtn.onclick = async () => {
      try {
        const res = await ctx.invoke("host_utility", { action: "set_user_agent", payload: { userAgent: "" } });
        if (res?.userAgent) deviceInfo.userAgent = res.userAgent;
        ctx.showToast("Reset User-Agent to system default");
        ctx.closeSheets();
        render();
      } catch (err) {
        ctx.showToast(String(err), true);
      }
    };

    const saveBtn = document.createElement("button");
    saveBtn.type = "button";
    saveBtn.className = "primary-pill-btn";
    saveBtn.textContent = "Save";
    saveBtn.onclick = async () => {
      try {
        const res = await ctx.invoke("host_utility", {
          action: "set_user_agent",
          payload: { userAgent: ta.value.trim() },
        });
        if (res?.userAgent) deviceInfo.userAgent = res.userAgent;
        ctx.showToast("Updated User-Agent string");
        ctx.closeSheets();
        render();
      } catch (err) {
        ctx.showToast(String(err), true);
      }
    };

    actions.append(resetBtn, saveBtn);
    wrap.append(ta, actions);
    pickerBody.append(wrap);
    ctx.openSheet("pref-picker-sheet");
  }

  async function copyText(text, label) {
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
        ctx.showToast(`Copied ${label}`);
        return;
      }
    } catch {
      // Fallback below.
    }
    const ta = document.createElement("textarea");
    ta.value = text;
    document.body.append(ta);
    ta.select();
    try {
      document.execCommand("copy");
      ctx.showToast(`Copied ${label}`);
    } catch {
      ctx.showToast("Could not copy to clipboard", true);
    }
    ta.remove();
  }

  function buildDebugSummary() {
    const stats = ctx.getAppStats();
    const s = ctx.getAppSettings();
    return [
      "Tetsuyomi 0.1.0 (UI/Core)",
      `Device: ${deviceInfo.deviceModel || "Unknown"}`,
      `Android: ${deviceInfo.androidRelease || "?"} (API ${deviceInfo.androidSdk || "?"})`,
      `Library: ${stats.libraryCount} series · ${stats.categoriesCount} categories`,
      `Downloads: ${stats.downloadedChapters} chapters (${formatBytes(deviceInfo.downloadBytes)})`,
      `Cache: ${formatBytes(deviceInfo.cacheBytes)}`,
      `Repositories: ${stats.repositories}`,
      `Theme: ${s.followSystemTheme ? "System" : s.themeMode} (${s.themeMode === "light" ? s.lightTheme : s.darkTheme}${s.amoledBlack ? " + AMOLED" : ""})`,
      `User-Agent: ${deviceInfo.userAgent || navigator.userAgent}`,
    ].join("\n");
  }

  function buildAllItems() {
    const s = ctx.getAppSettings();
    const libPrefs = ctx.getLibraryPrefs();
    const rPrefs = ctx.getReaderPrefs();
    const stats = ctx.getAppStats();
    const categories = ctx.getCategories();

    const defaultCategoryOptions = [
      { value: "default", label: "Default" },
      { value: "ask", label: "Always ask" },
      ...categories.map(c => ({ value: c.id, label: c.name })),
    ];

    const backupSubtitle = deviceInfo.backupExists && deviceInfo.backupUpdatedAt
      ? `Last saved ${ctx.formatDate(deviceInfo.backupUpdatedAt)}`
      : "Restore from tetsuyomi-backup-latest.json on device";

    return [
      // ==================== GENERAL ====================
      {
        category: "general",
        group: "General",
        type: "choice",
        title: "Starting screen",
        description: "Tab shown when Tetsuyomi launches",
        value: s.startTab,
        options: [
          { value: "library", label: "Library" },
          { value: "recents", label: "Recents" },
          { value: "browse-hub", label: "Browse" },
          { value: "last", label: "Last used (Library or Recents)" },
        ],
        onChange: v => updateSetting("startTab", v),
      },
      {
        category: "general",
        group: "General",
        type: "toggle",
        title: "Back to start",
        subtitle: "Pressing back returns to your starting screen first",
        value: s.backToStart,
        onChange: v => updateSetting("backToStart", v),
      },
      {
        category: "general",
        group: "General",
        type: "action",
        title: "Manage notifications",
        subtitle: "Open Android notification settings for Tetsuyomi",
        onClick: async () => {
          try {
            await ctx.invoke("host_utility", { action: "open_notification_settings" });
          } catch {
            ctx.showToast("Notification settings are available on Android");
          }
        },
      },
      {
        category: "general",
        group: "Locale",
        type: "choice",
        title: "Date format",
        description: "How chapter dates and reading timestamps appear",
        value: s.dateStyle,
        options: [
          { value: "relative", label: "Relative (e.g. 2h ago)" },
          { value: "system", label: "System default" },
          { value: "mdy", label: "MM/DD/YY" },
          { value: "dmy", label: "DD/MM/YY" },
          { value: "iso", label: "YYYY-MM-DD" },
        ],
        onChange: v => updateSetting("dateStyle", v),
      },
      {
        category: "general",
        group: "Navigation",
        type: "choice",
        title: "Recents long-tap action",
        description: "Action when holding the Recents navigation icon",
        value: s.recentsLongTap,
        options: [
          { value: "resume", label: "Resume last read chapter" },
          { value: "downloads", label: "Open download queue" },
        ],
        onChange: v => updateSetting("recentsLongTap", v),
      },
      {
        category: "general",
        group: "Navigation",
        type: "choice",
        title: "Browse long-tap action",
        description: "Action when holding the Browse navigation icon",
        value: s.browseLongTap,
        options: [
          { value: "extensions", label: "Open Extensions tab" },
          { value: "repos", label: "Open Extension repositories" },
        ],
        onChange: v => updateSetting("browseLongTap", v),
      },
      {
        category: "general",
        group: "Confirmations",
        type: "toggle",
        title: "Confirm before deleting downloads",
        subtitle: "Ask before removing downloaded chapters",
        value: s.confirmDeleteDownload,
        onChange: v => updateSetting("confirmDeleteDownload", v),
      },
      {
        category: "general",
        group: "Confirmations",
        type: "toggle",
        title: "Confirm before removing from library",
        subtitle: "Ask before removing a saved title from your library",
        value: s.confirmRemoveLibrary,
        onChange: v => updateSetting("confirmRemoveLibrary", v),
      },

      // ==================== APPEARANCE ====================
      {
        category: "appearance",
        group: "App theme",
        type: "theme-carousel",
        mode: "light",
        title: "Light theme",
        themes: LIGHT_THEMES,
        selectedId: s.lightTheme,
        activeMode: s.followSystemTheme ? resolveActiveTheme(s).isLight : s.themeMode === "light",
        onSelect: id => updateSetting("lightTheme", id, { themeMode: "light", theme: id }),
      },
      {
        category: "appearance",
        group: "App theme",
        type: "theme-carousel",
        mode: "dark",
        title: "Dark theme",
        themes: DARK_THEMES,
        selectedId: s.darkTheme,
        activeMode: s.followSystemTheme ? !resolveActiveTheme(s).isLight : s.themeMode !== "light",
        onSelect: id => updateSetting("darkTheme", id, { themeMode: "dark", theme: id }),
      },
      {
        category: "appearance",
        group: "App theme",
        type: "toggle",
        title: "Follow system theme",
        subtitle: "Switch automatically between your selected light and dark themes",
        value: s.followSystemTheme,
        onChange: v => updateSetting("followSystemTheme", v),
      },
      {
        category: "appearance",
        group: "App theme",
        type: "toggle",
        title: "Pure black dark mode",
        subtitle: "True #000000 AMOLED background in dark themes",
        value: s.amoledBlack,
        onChange: v => updateSetting("amoledBlack", v),
      },
      {
        category: "appearance",
        group: "Display",
        type: "toggle",
        title: "Expanded toolbar",
        subtitle: "Show a larger Yokai-style title at the top of main screens",
        value: s.expandedToolbar,
        onChange: v => updateSetting("expandedToolbar", v),
      },
      {
        category: "appearance",
        group: "Display",
        type: "toggle",
        title: "Compact spacing",
        subtitle: "Tighter grid gaps and list row height to fit more on screen",
        value: s.compactDensity,
        onChange: v => updateSetting("compactDensity", v),
      },
      {
        category: "appearance",
        group: "Navigation",
        type: "toggle",
        title: "Hide bottom navigation on scroll",
        subtitle: "Slide the bottom bar away while scrolling down lists",
        value: s.hideBottomNavOnScroll,
        onChange: v => updateSetting("hideBottomNavOnScroll", v),
      },
      {
        category: "appearance",
        group: "Navigation",
        type: "toggle",
        title: "Show navigation labels",
        subtitle: "Display text labels under bottom navigation icons",
        value: s.navLabels,
        onChange: v => updateSetting("navLabels", v),
      },

      // ==================== LIBRARY ====================
      {
        category: "library",
        group: "General",
        type: "toggle",
        title: "Sort by ignoring articles",
        subtitle: "When sorting alphabetically, ignore leading articles (a, an, the)",
        value: s.sortIgnoreArticles,
        onChange: v => updateSetting("sortIgnoreArticles", v),
      },
      {
        category: "library",
        group: "General",
        type: "toggle",
        title: "Search suggestions",
        subtitle: "Show helpful search tips and quick genre filters in Library",
        value: s.searchSuggestions,
        onChange: v => updateSetting("searchSuggestions", v),
      },
      {
        category: "library",
        group: "General",
        type: "action",
        title: "Display options",
        subtitle: "Can also be found in Library filter & sort sheet",
        onClick: () => ctx.openSheet("library-sheet"),
      },
      {
        category: "library",
        group: "Categories",
        type: "action",
        title: categories.length ? "Edit categories" : "Add categories",
        subtitle: categories.length
          ? `${categories.length} custom categor${categories.length === 1 ? "y" : "ies"}`
          : "Group saved series into custom shelves",
        onClick: () => ctx.openCategoriesManager(),
      },
      {
        category: "library",
        group: "Categories",
        type: "choice",
        title: "Default category",
        description: "Category assigned when adding a series to your library",
        value: s.defaultCategory,
        options: defaultCategoryOptions,
        onChange: v => updateSetting("defaultCategory", v),
      },
      {
        category: "library",
        group: "Grid & Badges",
        type: "choice",
        title: "Display mode",
        description: "Default layout for your library",
        value: libPrefs.display,
        options: [
          { value: "comfortable", label: "Comfortable grid" },
          { value: "compact", label: "Compact grid" },
          { value: "list", label: "List" },
        ],
        onChange: v => ctx.setLibraryDisplay(v),
      },
      {
        category: "library",
        group: "Grid & Badges",
        type: "choice",
        title: "Grid columns",
        description: "Items per row in grid view",
        value: s.libraryColumns,
        options: [
          { value: "auto", label: "Default (3)" },
          { value: "2", label: "2 columns" },
          { value: "3", label: "3 columns" },
          { value: "4", label: "4 columns" },
          { value: "5", label: "5 columns" },
        ],
        onChange: v => updateSetting("libraryColumns", v),
      },
      {
        category: "library",
        group: "Grid & Badges",
        type: "toggle",
        title: "Unread badges",
        subtitle: "Show unread chapter count on covers",
        value: s.showUnreadBadge,
        onChange: v => updateSetting("showUnreadBadge", v),
      },
      {
        category: "library",
        group: "Grid & Badges",
        type: "toggle",
        title: "Download badges",
        subtitle: "Show downloaded chapter count on covers",
        value: s.showDownloadedBadge,
        onChange: v => updateSetting("showDownloadedBadge", v),
      },
      {
        category: "library",
        group: "Grid & Badges",
        type: "toggle",
        title: "Quick-resume book button",
        subtitle: "Show circular continue-reading button on covers",
        value: s.showCoverResume,
        onChange: v => updateSetting("showCoverResume", v),
      },
      {
        category: "library",
        group: "Behavior",
        type: "choice",
        title: "Default chapter order",
        description: "Initial chapter sorting on series detail pages",
        value: s.defaultChapterSort,
        options: [
          { value: "newest", label: "Newest first (source order)" },
          { value: "oldest", label: "Oldest first (ascending)" },
        ],
        onChange: v => updateSetting("defaultChapterSort", v),
      },
      {
        category: "library",
        group: "Behavior",
        type: "toggle",
        title: "Skip read chapters on quick-resume",
        subtitle: "Continue button jumps to the next unread chapter",
        value: s.skipReadOnResume,
        onChange: v => updateSetting("skipReadOnResume", v),
      },

      // ==================== READER ====================
      {
        category: "reader",
        group: "General",
        type: "choice",
        title: "Default reading mode",
        description: "Used unless overridden per series",
        value: rPrefs.defaults.mode,
        options: [
          { value: "long-strip", label: "Long strip (Webtoon)" },
          { value: "long-strip-gaps", label: "Long strip with gaps" },
          { value: "rtl", label: "Right to left (Manga)" },
          { value: "ltr", label: "Left to right (Paged)" },
        ],
        onChange: v => ctx.updateDefaultReaderPrefs({ mode: v }),
      },
      {
        category: "reader",
        group: "General",
        type: "choice",
        title: "Default zoom level",
        description: "Initial magnification when opening a chapter",
        value: String(rPrefs.defaults.zoom),
        options: [
          { value: "100", label: "100%" },
          { value: "125", label: "125%" },
          { value: "150", label: "150%" },
          { value: "175", label: "175%" },
          { value: "200", label: "200%" },
        ],
        onChange: v => ctx.updateDefaultReaderPrefs({ zoom: Number(v) }),
      },
      {
        category: "reader",
        group: "General",
        type: "choice",
        title: "Page preload amount",
        description: "Number of upcoming pages to preload while reading",
        value: String(s.pagePreload),
        options: [
          { value: "2", label: "2 pages" },
          { value: "4", label: "4 pages (Default)" },
          { value: "6", label: "6 pages" },
          { value: "8", label: "8 pages" },
        ],
        onChange: v => updateSetting("pagePreload", Number(v)),
      },
      {
        category: "reader",
        group: "General",
        type: "toggle",
        title: "Animate page transitions",
        subtitle: "Smooth fade transitions when turning pages in paged mode",
        value: s.animatePageTurn,
        onChange: v => updateSetting("animatePageTurn", v),
      },
      {
        category: "reader",
        group: "Display",
        type: "choice",
        title: "Default orientation",
        description: "Screen rotation lock while reading chapters",
        value: s.readerOrientation,
        options: [
          { value: "free", label: "Free (System)" },
          { value: "portrait", label: "Portrait" },
          { value: "landscape", label: "Landscape" },
        ],
        onChange: v => updateSetting("readerOrientation", v),
      },
      {
        category: "reader",
        group: "Display",
        type: "choice",
        title: "Background color",
        description: "Canvas color behind manga pages",
        value: s.readerBg,
        options: [
          { value: "black", label: "Black" },
          { value: "gray", label: "Dark gray" },
          { value: "white", label: "White" },
          { value: "theme", label: "App theme default" },
        ],
        onChange: v => updateSetting("readerBg", v),
      },
      {
        category: "reader",
        group: "Display",
        type: "toggle",
        title: "Keep screen on",
        subtitle: "Prevent the display from sleeping while reading",
        value: s.keepScreenOn,
        onChange: v => updateSetting("keepScreenOn", v),
      },
      {
        category: "reader",
        group: "Display",
        type: "toggle",
        title: "Show page number",
        subtitle: "Show a subtle floating page indicator when controls are hidden",
        value: s.showPageNumber,
        onChange: v => updateSetting("showPageNumber", v),
      },
      {
        category: "reader",
        group: "Display",
        type: "toggle",
        title: "Start with controls hidden",
        subtitle: "Open chapters directly in full-screen reading view",
        value: s.hideReaderControlsOnOpen,
        onChange: v => updateSetting("hideReaderControlsOnOpen", v),
      },
      {
        category: "reader",
        group: "Reading",
        type: "toggle",
        title: "Skip read chapters",
        subtitle: "Next Chapter skips over chapters already marked as read",
        value: s.skipReadChapters,
        onChange: v => updateSetting("skipReadChapters", v),
      },
      {
        category: "reader",
        group: "Reading",
        type: "toggle",
        title: "Always show chapter transition",
        subtitle: "Show the Next chapter prompt at the end of a chapter",
        value: s.alwaysShowChapterTransition,
        onChange: v => updateSetting("alwaysShowChapterTransition", v),
      },
      {
        category: "reader",
        group: "Paged",
        type: "choice",
        title: "Scale type",
        description: "How pages fit in Right to left / Left to right modes",
        value: rPrefs.defaults.scale,
        options: [
          { value: "fit-screen", label: "Fit screen" },
          { value: "fit-width", label: "Fit width" },
          { value: "fit-height", label: "Fit height" },
        ],
        onChange: v => ctx.updateDefaultReaderPrefs({ scale: v }),
      },
      {
        category: "reader",
        group: "Paged",
        type: "choice",
        title: "Tap zones",
        description: "Where screen taps turn pages in paged mode",
        value: s.tapZones,
        options: [
          { value: "default", label: "Default (Left / Right thirds)" },
          { value: "edge", label: "Outer edges only (20%)" },
          { value: "disabled", label: "Disabled (Controls only)" },
        ],
        onChange: v => updateSetting("tapZones", v, { tapEdgeTurn: v !== "disabled" }),
      },
      {
        category: "reader",
        group: "Paged",
        type: "choice",
        title: "Invert tapping",
        description: "Swap previous and next tap zones",
        value: s.invertTapping,
        options: [
          { value: "none", label: "None" },
          { value: "horizontal", label: "Horizontal" },
        ],
        onChange: v => updateSetting("invertTapping", v),
      },
      {
        category: "reader",
        group: "Long strip",
        type: "choice",
        title: "Side padding",
        description: "Horizontal margin on left and right edges in long strip mode",
        value: String(s.stripSidePadding),
        options: [
          { value: "0", label: "None (0%)" },
          { value: "5", label: "5%" },
          { value: "10", label: "10%" },
          { value: "15", label: "15%" },
          { value: "20", label: "20%" },
        ],
        onChange: v => updateSetting("stripSidePadding", Number(v)),
      },
      {
        category: "reader",
        group: "Long strip",
        type: "toggle",
        title: "Double-tap to zoom",
        subtitle: "Double-tap any page to toggle magnification",
        value: s.doubleTapZoom,
        onChange: v => updateSetting("doubleTapZoom", v),
      },
      {
        category: "reader",
        group: "Long strip",
        type: "toggle",
        title: "Hide controls while scrolling",
        subtitle: "Automatically dismiss reader bars when scrolling a strip",
        value: s.hideControlsOnScroll,
        onChange: v => updateSetting("hideControlsOnScroll", v),
      },
      {
        category: "reader",
        group: "Navigation",
        type: "toggle",
        title: "Volume / arrow keys navigation",
        subtitle: "Use hardware volume or keyboard arrow keys to turn pages",
        value: s.volumeKeys,
        onChange: v => updateSetting("volumeKeys", v),
      },
      {
        category: "reader",
        group: "Navigation",
        type: "toggle",
        title: "Invert volume keys",
        subtitle: "Swap next and previous page direction for volume keys",
        value: s.invertVolumeKeys,
        onChange: v => updateSetting("invertVolumeKeys", v),
      },
      {
        category: "reader",
        group: "Navigation",
        type: "action",
        title: "Reset per-series reader overrides",
        subtitle: `${Object.keys(rPrefs.perManga || {}).length} custom series override(s)`,
        onClick: () => {
          ctx.resetPerSeriesReaderPrefs();
          ctx.showToast("Reset per-series reader overrides");
          render();
        },
      },

      // ==================== DOWNLOADS ====================
      {
        category: "downloads",
        group: "General",
        type: "toggle",
        title: "Only download over Wi-Fi",
        subtitle: "Block new chapter downloads when using metered cellular data",
        value: s.wifiOnlyDownload,
        onChange: v => updateSetting("wifiOnlyDownload", v),
      },
      {
        category: "downloads",
        group: "General",
        type: "toggle",
        title: "Download status toasts",
        subtitle: "Show brief banners when chapter downloads finish or fail",
        value: s.downloadToasts,
        onChange: v => updateSetting("downloadToasts", v),
      },
      {
        category: "downloads",
        group: "Remove after read",
        type: "choice",
        title: "Remove after reading",
        description: "Automatically delete downloaded chapters as you finish reading",
        value: s.removeAfterReadMode,
        options: [
          { value: "disabled", label: "Disabled" },
          { value: "last", label: "Last read chapter" },
          { value: "second", label: "Second to last read chapter" },
          { value: "third", label: "Third to last read chapter" },
        ],
        onChange: v => updateSetting("removeAfterReadMode", v, { autoDeleteAfterRead: v !== "disabled" }),
      },
      {
        category: "downloads",
        group: "Remove after read",
        type: "toggle",
        title: "Remove when marked as read",
        subtitle: "Delete offline files when you manually mark a chapter as read",
        value: s.removeWhenMarkedRead,
        onChange: v => updateSetting("removeWhenMarkedRead", v),
      },
      {
        category: "downloads",
        group: "Download ahead",
        type: "choice",
        title: "Auto-download while reading",
        description: "Automatically queue upcoming unread chapters when you open one",
        value: String(s.downloadAhead),
        options: [
          { value: "0", label: "Disabled" },
          { value: "1", label: "Next chapter" },
          { value: "2", label: "Next 2 chapters" },
          { value: "3", label: "Next 3 chapters" },
          { value: "5", label: "Next 5 chapters" },
        ],
        onChange: v => updateSetting("downloadAhead", Number(v)),
      },
      {
        category: "downloads",
        group: "Queue & Storage",
        type: "action",
        title: "Open download queue",
        subtitle: `${stats.activeDownloads} active · ${stats.downloadedChapters} downloaded (${formatBytes(deviceInfo.downloadBytes)})`,
        onClick: () => ctx.navigate({ kind: "downloads" }),
      },
      {
        category: "downloads",
        group: "Queue & Storage",
        type: "action",
        danger: true,
        title: "Delete all downloaded chapters",
        subtitle: stats.downloadedChapters
          ? `Remove ${stats.downloadedChapters} offline chapter${stats.downloadedChapters === 1 ? "" : "s"}`
          : "No downloaded chapters stored",
        disabled: stats.downloadedChapters === 0,
        onClick: async () => {
          await ctx.deleteAllDownloads();
          await refreshDeviceInfo();
          render();
        },
      },

      // ==================== BROWSE ====================
      {
        category: "browse",
        group: "Display",
        type: "toggle",
        title: "Hide in-library items",
        subtitle: "Hide titles you already saved when browsing sources",
        value: s.hideInLibraryBrowse,
        onChange: v => updateSetting("hideInLibraryBrowse", v),
      },
      {
        category: "browse",
        group: "Display",
        type: "toggle",
        title: "Highlight library titles when browsing",
        subtitle: 'Show "In library" badge on saved series in source listings',
        value: s.showInLibraryBadge,
        onChange: v => updateSetting("showInLibraryBadge", v),
      },
      {
        category: "browse",
        group: "Display",
        type: "toggle",
        title: "Show NEW chapter tag",
        subtitle: "Highlight newly discovered chapters since last refresh",
        value: s.showNewChapterTag,
        onChange: v => updateSetting("showNewChapterTag", v),
      },
      {
        category: "browse",
        group: "Extensions",
        type: "action",
        title: "Extension repositories",
        subtitle: `${stats.repositories} opt-in repositor${stats.repositories === 1 ? "y" : "ies"} configured`,
        onClick: () => ctx.openSheet("repos-sheet"),
      },
      {
        category: "browse",
        group: "Extensions",
        type: "action",
        title: "Manage installed extensions",
        subtitle: "Trust signers, enable or disable individual sources",
        onClick: () => ctx.navigate({ kind: "browse-hub", tab: "extensions" }),
      },
      {
        category: "browse",
        group: "Sources",
        type: "choice",
        title: "Default browse tab",
        description: "Sub-tab opened first when tapping Browse",
        value: s.defaultBrowseTab,
        options: [
          { value: "sources", label: "Sources" },
          { value: "extensions", label: "Extensions" },
        ],
        onChange: v => updateSetting("defaultBrowseTab", v),
      },
      {
        category: "browse",
        group: "NSFW sources",
        type: "toggle",
        title: "Show 18+ sources and extensions",
        subtitle: "Show NSFW extensions in Browse Sources, Installed, and Catalog",
        value: s.showNsfwSources,
        onChange: v => updateSetting("showNsfwSources", v),
      },
      {
        category: "browse",
        group: "NSFW sources",
        type: "toggle",
        title: "Hide 18+ titles in Browse & Library",
        subtitle: "Filter out titles tagged Hentai, Pornographic, Erotica, Adult, or Smut",
        value: s.hideNsfwContent,
        onChange: v => updateSetting("hideNsfwContent", v),
      },

      // ==================== TRACKING ====================
      {
        category: "tracking",
        group: "Behavior",
        type: "toggle",
        title: "Auto-mark chapter read at last page",
        subtitle: "Automatically mark a chapter read when you reach its final page",
        value: s.autoMarkReadAtLastPage,
        onChange: v => updateSetting("autoMarkReadAtLastPage", v),
      },
      {
        category: "tracking",
        group: "Behavior",
        type: "toggle",
        title: "Save reading history",
        subtitle: "Record opened chapters in Recents history",
        value: s.saveReadingHistory,
        onChange: v => updateSetting("saveReadingHistory", v),
      },
      {
        category: "tracking",
        group: "Services",
        type: "info",
        title: "External trackers",
        subtitle: "AniList, MyAnimeList, and MangaUpdates sync are planned for a future update.",
      },
      {
        category: "tracking",
        group: "Local progress",
        type: "info",
        title: "Library & reading stats",
        subtitle: `${stats.libraryCount} library titles · ${stats.readChaptersCount} read chapters · ${stats.historyCount} recents`,
      },
      {
        category: "tracking",
        group: "Local progress",
        type: "action",
        danger: true,
        title: "Clear reading history",
        subtitle: "Removes Recents history while keeping chapter read marks",
        disabled: stats.historyCount === 0,
        onClick: () => {
          ctx.clearHistory();
          ctx.showToast("Cleared reading history");
          render();
        },
      },

      // ==================== DATA AND STORAGE ====================
      {
        category: "storage",
        group: "Backup and restore",
        type: "action",
        title: "Create local backup",
        subtitle: "Save library, categories, progress, settings, and repos on device",
        onClick: async () => {
          await ctx.createBackup();
          await refreshDeviceInfo();
          render();
        },
      },
      {
        category: "storage",
        group: "Backup and restore",
        type: "action",
        title: "Restore latest local backup",
        subtitle: backupSubtitle,
        onClick: async () => {
          await ctx.restoreLocalBackup();
          render();
        },
      },
      {
        category: "storage",
        group: "Backup and restore",
        type: "action",
        title: "Export backup JSON file",
        subtitle: "Download a portable timestamped Tetsuyomi JSON backup",
        onClick: () => ctx.exportBackupFile(),
      },
      {
        category: "storage",
        group: "Backup and restore",
        type: "action",
        title: "Import backup JSON file",
        subtitle: "Pick a Tetsuyomi or Rustayomi JSON backup file from device storage",
        onClick: () => {
          backupFileInput.value = "";
          backupFileInput.click();
        },
      },
      {
        category: "storage",
        group: "Storage usage",
        type: "info",
        title: "Offline chapters",
        subtitle: `${stats.downloadedChapters} chapter${stats.downloadedChapters === 1 ? "" : "s"} · ${formatBytes(deviceInfo.downloadBytes)}`,
      },
      {
        category: "storage",
        group: "Storage usage",
        type: "action",
        title: "Clear cover & image cache",
        subtitle: `Used: ${formatBytes(deviceInfo.cacheBytes)}`,
        onClick: async () => {
          ctx.clearCoverCache();
          try {
            const res = await ctx.invoke("host_utility", { action: "clear_cache" });
            ctx.showToast(`Cleared ${formatBytes(res?.freedBytes || 0)} of cache`);
          } catch {
            ctx.showToast("Cleared in-memory cover cache");
          }
          await refreshDeviceInfo();
          render();
        },
      },
      {
        category: "storage",
        group: "Storage usage",
        type: "toggle",
        title: "Auto-clear cache on startup",
        subtitle: "Clear temporary HTTP and page image cache when Tetsuyomi starts",
        value: s.autoClearCacheOnStartup,
        onChange: v => updateSetting("autoClearCacheOnStartup", v),
      },

      // ==================== SECURITY ====================
      {
        category: "security",
        group: "Hidden library",
        type: "action",
        title: "Open Hidden library",
        subtitle: `${stats.hiddenLibraryCount || 0} hidden title${stats.hiddenLibraryCount === 1 ? "" : "s"} · Tip: long-press the Library tab to open quickly`,
        onClick: () => ctx.openHiddenLibrary(),
      },
      {
        category: "security",
        group: "Hidden library",
        type: "action",
        title: "Hidden library PIN",
        subtitle: s.hiddenPinHash
          ? "PIN lock enabled · Tap to change or remove"
          : "Not set · Tap to protect Hidden library with a 4–8 digit PIN",
        onClick: () => ctx.openHiddenPinSetup(),
      },
      {
        category: "security",
        group: "Hidden library",
        type: "toggle",
        title: "Show Hidden library in menu",
        subtitle: "Turn off to hide from Library ⋮ menu (still opens by holding Library tab)",
        value: s.showHiddenInMenu,
        onChange: v => updateSetting("showHiddenInMenu", v),
      },
      {
        category: "security",
        group: "Hidden library",
        type: "toggle",
        title: "Keep hidden titles out of Recents",
        subtitle: "Prevent Hidden library chapters from showing in Recents history & downloads",
        value: s.hideHiddenFromRecents,
        onChange: v => updateSetting("hideHiddenFromRecents", v),
      },
      {
        category: "security",
        group: "Privacy",
        type: "toggle",
        title: "Incognito mode",
        subtitle: "Pause saving reading history and page progress",
        value: s.incognitoMode,
        onChange: v => {
          updateSetting("incognitoMode", v);
          ctx.showToast(v ? "Incognito mode enabled" : "Incognito mode disabled");
        },
      },
      {
        category: "security",
        group: "Privacy",
        type: "toggle",
        title: "Hide notification content",
        subtitle: "Hide series and chapter names in background download notifications",
        value: s.hideNotificationContent,
        onChange: v => updateSetting("hideNotificationContent", v),
      },
      {
        category: "security",
        group: "Screen security",
        type: "choice",
        title: "Secure screen",
        description: "Hide app content in Android recents and block screenshots",
        value: s.secureScreen,
        options: [
          { value: "never", label: "Never" },
          { value: "incognito", label: "Incognito mode only" },
          { value: "always", label: "Always" },
        ],
        onChange: v => updateSetting("secureScreen", v),
      },
      {
        category: "security",
        group: "Extensions",
        type: "info",
        title: "Extension isolation & trust",
        subtitle: `${stats.trustedSignersCount || 0} trusted repository signer(s) · Extensions verify against pinned repository SHA-256 keys before loading.`,
      },
      {
        category: "security",
        group: "Extensions",
        type: "action",
        title: "Review installed extensions",
        subtitle: "Inspect verified signers or uninstall extensions",
        onClick: () => ctx.navigate({ kind: "browse-hub", tab: "extensions" }),
      },
      {
        category: "security",
        group: "Extensions",
        type: "action",
        danger: true,
        title: "Revoke all trusted extensions",
        subtitle: "Clear all trusted repository signers and per-extension approvals",
        onClick: async () => {
          await ctx.revokeAllTrust();
          render();
        },
      },

      // ==================== ADVANCED ====================
      {
        category: "advanced",
        group: "Network",
        type: "action",
        title: "Clear WebView cookies",
        subtitle: "Reset saved cookies for sources and WebView sessions",
        onClick: async () => {
          try {
            await ctx.invoke("host_utility", { action: "clear_cookies" });
            ctx.showToast("Cleared WebView cookies");
          } catch (error) {
            ctx.showToast(String(error), true);
          }
        },
      },
      {
        category: "advanced",
        group: "Network",
        type: "action",
        title: "Clear WebView data",
        subtitle: "Clear WebView local storage, form data, cache, and cookies",
        onClick: async () => {
          try {
            await ctx.invoke("host_utility", { action: "clear_webview_data" });
            ctx.showToast("Cleared WebView data");
          } catch (error) {
            ctx.showToast(String(error), true);
          }
        },
      },
      {
        category: "advanced",
        group: "Network",
        type: "action",
        title: "Default User-Agent string",
        subtitle: deviceInfo.userAgent || navigator.userAgent,
        onClick: () => openUserAgentEditor(),
      },
      {
        category: "advanced",
        group: "Data management",
        type: "action",
        title: "Clear HTTP & page cache",
        subtitle: `Disk cache: ${formatBytes(deviceInfo.cacheBytes)}`,
        onClick: async () => {
          ctx.clearCoverCache();
          try {
            const res = await ctx.invoke("host_utility", { action: "clear_cache" });
            ctx.showToast(`Cleared ${formatBytes(res?.freedBytes || 0)} of cache`);
          } catch (error) {
            ctx.showToast(String(error), true);
          }
          await refreshDeviceInfo();
          render();
        },
      },
      {
        category: "advanced",
        group: "Data management",
        type: "action",
        title: "Clear cached manga metadata",
        subtitle: "Removes cached cover URLs and synopses; refreshes automatically on open",
        onClick: () => {
          ctx.clearMangaMeta();
          ctx.showToast("Cleared cached metadata");
        },
      },
      {
        category: "advanced",
        group: "Data management",
        type: "action",
        danger: true,
        title: "Revoke all trusted extensions",
        subtitle: "Require re-approval before loading any installed extensions",
        onClick: async () => {
          await ctx.revokeAllTrust();
          render();
        },
      },
      {
        category: "advanced",
        group: "Data management",
        type: "action",
        danger: true,
        title: "Reset all app settings",
        subtitle: "Restores theme, library, reader, and download defaults (keeps library & downloads)",
        onClick: () => {
          ctx.resetAllSettings();
          ctx.showToast("Settings reset to defaults");
          render();
        },
      },
      {
        category: "advanced",
        group: "Background activity",
        type: "action",
        title: "Disable battery optimization",
        subtitle: "Prevent Android from interrupting background chapter downloads",
        onClick: async () => {
          try {
            await ctx.invoke("host_utility", { action: "open_battery_settings" });
          } catch {
            ctx.showToast("Battery settings are available on Android");
          }
        },
      },
      {
        category: "advanced",
        group: "Developer",
        type: "action",
        title: "Copy debug info",
        subtitle: "Copy version, Android API, storage stats, and User-Agent to clipboard",
        onClick: () => copyText(buildDebugSummary(), "debug info"),
      },
      {
        category: "advanced",
        group: "Developer",
        type: "toggle",
        title: "Verbose error details",
        subtitle: "Show detailed error descriptions in banners and download queue",
        value: s.verboseErrors,
        onChange: v => updateSetting("verboseErrors", v),
      },

      // ==================== ABOUT ====================
      {
        category: "about",
        group: "",
        type: "about-hero",
        title: "Tetsuyomi",
        subtitle: "Version 0.1.0 · Android ARM64 (UI/Core)",
      },
      {
        category: "about",
        group: "Build",
        type: "action",
        title: "Version",
        subtitle: "0.1.0 (UI/Core) · Tap to copy device & build info",
        onClick: () => copyText(buildDebugSummary(), "build info"),
      },
      {
        category: "about",
        group: "Build",
        type: "info",
        title: "Runtime & device",
        subtitle: deviceInfo.androidSdk
          ? `${deviceInfo.deviceModel || "Android"} · Android ${deviceInfo.androidRelease || ""} (API ${deviceInfo.androidSdk}) · Tauri + Rust + Kotlin`
          : "Tauri + Rust + Kotlin Extension Host",
      },
      {
        category: "about",
        group: "Licenses",
        type: "info",
        title: "Open-source notices",
        subtitle: "Tetsuyomi is licensed under Apache-2.0. Extension host compatibility interfaces follow upstream Tachiyomi / Mihon / Yokai Apache-2.0 APIs.",
      },
    ];
  }

  function renderThemeCarousel(item) {
    const li = document.createElement("li");
    li.className = "theme-carousel-block";
    const label = document.createElement("div");
    label.className = "theme-carousel-label";
    label.textContent = item.title;

    const track = document.createElement("div");
    track.className = "theme-carousel";
    track.setAttribute("role", "radiogroup");
    track.setAttribute("aria-label", item.title);

    for (const theme of item.themes) {
      const card = document.createElement("button");
      card.type = "button";
      card.className = "theme-card";
      card.setAttribute("role", "radio");
      const isSelected = item.selectedId === theme.id && item.activeMode;
      card.setAttribute("aria-checked", String(isSelected));
      card.onclick = () => {
        item.onSelect(theme.id);
        render();
      };

      const phone = document.createElement("div");
      phone.className = `theme-phone tp-${theme.id}`;
      const bar = document.createElement("div");
      bar.className = "theme-phone-bar";
      const hero = document.createElement("div");
      hero.className = "theme-phone-hero";
      const row1 = document.createElement("div");
      row1.className = "theme-phone-row";
      const p1 = document.createElement("div");
      p1.className = "theme-phone-pill";
      const acc = document.createElement("div");
      acc.className = "theme-phone-accent";
      row1.append(p1, acc);
      const row2 = document.createElement("div");
      row2.className = "theme-phone-row";
      const s1 = document.createElement("div");
      s1.className = "theme-phone-sub";
      const s2 = document.createElement("div");
      s2.className = "theme-phone-sub";
      row2.append(s1, s2);
      const nav = document.createElement("div");
      nav.className = "theme-phone-nav";
      for (let i = 0; i < 3; i++) {
        const dot = document.createElement("span");
        dot.className = i === 1 ? "theme-phone-dot active" : "theme-phone-dot";
        nav.append(dot);
      }
      const check = document.createElement("span");
      check.className = "theme-card-check";
      check.append(svgEl('<path d="M5 12.5 9.5 17 19 7.5" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>'));

      phone.append(bar, hero, row1, row2, nav, check);
      const name = document.createElement("span");
      name.className = "theme-card-name";
      name.textContent = theme.name;
      card.append(phone, name);
      track.append(card);
    }

    li.append(label, track);
    return li;
  }

  function renderPreferenceItem(item, categoryLabel = "") {
    if (item.type === "theme-carousel") {
      return renderThemeCarousel(item);
    }

    if (item.type === "about-hero") {
      const li = document.createElement("li");
      li.className = "about-hero-card";
      const img = document.createElement("img");
      img.src = "app-icon.png";
      img.alt = "Tetsuyomi icon";
      img.className = "about-app-icon";
      const copy = document.createElement("div");
      copy.className = "about-hero-copy";
      const title = document.createElement("strong");
      title.textContent = item.title;
      const sub = document.createElement("span");
      sub.textContent = item.subtitle;
      copy.append(title, sub);
      li.append(img, copy);
      return li;
    }

    const li = document.createElement("li");
    li.className = "pref-item";

    if (item.type === "toggle") {
      const row = document.createElement("div");
      row.className = "pref-row pref-action";
      const copy = document.createElement("div");
      copy.className = "pref-copy";
      const title = document.createElement("strong");
      title.textContent = item.title;
      const sub = document.createElement("small");
      sub.textContent = categoryLabel ? `${categoryLabel} · ${item.subtitle}` : item.subtitle;
      copy.append(title, sub);

      const sw = document.createElement("button");
      sw.type = "button";
      sw.className = "m3-switch";
      sw.setAttribute("role", "switch");
      sw.setAttribute("aria-checked", String(Boolean(item.value)));
      sw.setAttribute("aria-label", item.title);

      const toggle = () => {
        item.onChange(!item.value);
        render();
      };
      sw.onclick = e => {
        e.stopPropagation();
        toggle();
      };
      row.onclick = toggle;
      row.append(copy, sw);
      li.append(row);
      return li;
    }

    if (item.type === "choice") {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pref-row pref-action";
      const copy = document.createElement("div");
      copy.className = "pref-copy";
      const title = document.createElement("strong");
      title.textContent = item.title;
      const current = item.options.find(o => String(o.value) === String(item.value));
      const sub = document.createElement("small");
      const currentLabel = current ? current.label : String(item.value);
      sub.textContent = categoryLabel ? `${categoryLabel} · ${currentLabel}` : currentLabel;
      copy.append(title, sub);
      btn.append(copy);
      btn.onclick = () => openChoicePicker(item);
      li.append(btn);
      return li;
    }

    if (item.type === "action") {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = item.danger ? "pref-row pref-action pref-danger" : "pref-row pref-action";
      btn.disabled = Boolean(item.disabled);
      const copy = document.createElement("div");
      copy.className = "pref-copy";
      const title = document.createElement("strong");
      title.textContent = item.title;
      const sub = document.createElement("small");
      sub.textContent = categoryLabel ? `${categoryLabel} · ${item.subtitle}` : item.subtitle;
      copy.append(title, sub);
      btn.append(copy);
      btn.onclick = item.onClick;
      li.append(btn);
      return li;
    }

    // info
    const box = document.createElement("div");
    box.className = "pref-row pref-info";
    const copy = document.createElement("div");
    copy.className = "pref-copy";
    const title = document.createElement("strong");
    title.textContent = item.title;
    const sub = document.createElement("small");
    sub.textContent = categoryLabel ? `${categoryLabel} · ${item.subtitle}` : item.subtitle;
    copy.append(title, sub);
    box.append(copy);
    li.append(box);
    return li;
  }

  let activeCategory = null;

  function render() {
    listEl.replaceChildren();
    const isRoot = !activeCategory;
    searchWrap.hidden = !isRoot;
    heroTitleEl.hidden = isRoot;
    if (!isRoot) {
      heroTitleEl.textContent = SETTINGS_CATEGORIES.find(c => c.id === activeCategory)?.title || "Settings";
    }
    const query = isRoot ? searchInput.value.trim().toLocaleLowerCase() : "";
    searchClear.hidden = !searchInput.value;

    if (isRoot && !query) {
      for (const cat of SETTINGS_CATEGORIES) {
        const li = document.createElement("li");
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "settings-cat-row";
        const iconWrap = document.createElement("span");
        iconWrap.className = "settings-cat-icon";
        iconWrap.append(svgEl(CATEGORY_ICONS[cat.id]));
        const label = document.createElement("span");
        label.className = "settings-cat-title";
        label.textContent = cat.title;
        btn.append(iconWrap, label);
        btn.onclick = () => ctx.navigate({ kind: "settings", category: cat.id });
        li.append(btn);
        listEl.append(li);
      }
      return;
    }

    const allItems = buildAllItems();
    if (isRoot && query) {
      const catNames = Object.fromEntries(SETTINGS_CATEGORIES.map(c => [c.id, c.title]));
      const matches = allItems.filter(item => {
        if (item.type === "about-hero") return false;
        const catTitle = catNames[item.category] || "";
        const optText = (item.options || []).map(o => o.label).join(" ");
        const themeText = (item.themes || []).map(t => t.name).join(" ");
        return `${catTitle} ${item.group || ""} ${item.title || ""} ${item.subtitle || ""} ${item.description || ""} ${optText} ${themeText}`
          .toLocaleLowerCase()
          .includes(query);
      });
      if (!matches.length) {
        const empty = document.createElement("li");
        empty.className = "status-banner";
        empty.textContent = "No matching settings.";
        listEl.append(empty);
        return;
      }
      for (const item of matches) {
        listEl.append(renderPreferenceItem(item, catNames[item.category]));
      }
      return;
    }

    const items = allItems.filter(item => item.category === activeCategory);
    let lastGroup = null;
    let renderedGroups = 0;
    for (const item of items) {
      if (item.group && item.group !== lastGroup) {
        const header = document.createElement("li");
        header.className = renderedGroups === 0 ? "pref-group-header first-group" : "pref-group-header";
        header.textContent = item.group;
        listEl.append(header);
        lastGroup = item.group;
        renderedGroups++;
      }
      listEl.append(renderPreferenceItem(item));
    }
  }

  searchInput.addEventListener("input", render);
  searchClear.onclick = () => {
    searchInput.value = "";
    render();
    searchInput.focus();
  };

  backupFileInput.addEventListener("change", async () => {
    const file = backupFileInput.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      ctx.applyBackupJson(text);
      render();
    } catch (error) {
      ctx.showToast(String(error), true);
    }
  });

  // React to system light/dark changes live when Follow system theme is on.
  if (window.matchMedia) {
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const onSchemeChange = () => {
      const s = ctx.getAppSettings();
      if (s.followSystemTheme) {
        applyAppSettings(s);
        if (activeCategory === "appearance") render();
      }
    };
    mq.addEventListener?.("change", onSchemeChange);
  }

  return {
    open(category = null) {
      activeCategory = category;
      if (!category) searchInput.value = "";
      render();
      if (category === "downloads" || category === "storage" || category === "advanced" || category === "about") {
        refreshDeviceInfo().then(() => {
          if (activeCategory === category) render();
        });
      }
    },
    refresh() {
      if (activeCategory !== null) render();
    },
    categoryTitle(category) {
      return SETTINGS_CATEGORIES.find(c => c.id === category)?.title || "Settings";
    },
  };
}
