export const appSettingsKey = "tetsuyomi.appSettings";

export const DEFAULT_APP_SETTINGS = {
  startTab: "library",
  dateStyle: "relative",
  confirmDeleteDownload: false,
  theme: "midnight",
  amoledBlack: false,
  navLabels: true,
  libraryColumns: "auto",
  showUnreadBadge: true,
  showDownloadedBadge: true,
  showCoverResume: true,
  doubleTapZoom: true,
  tapEdgeTurn: true,
  hideReaderControlsOnOpen: false,
  autoDeleteAfterRead: false,
  downloadToasts: true,
  showInLibraryBadge: true,
  showNewChapterTag: true,
  incognitoMode: false,
};

export function loadAppSettings() {
  try {
    const raw = localStorage.getItem(appSettingsKey);
    return { ...DEFAULT_APP_SETTINGS, ...(raw ? JSON.parse(raw) : {}) };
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

const THEME_META = {
  midnight: "#141122",
  blue: "#101624",
  teal: "#0f171c",
  strawberry: "#1c1118",
};

export function applyAppSettings(settings) {
  const body = document.body;
  for (const cls of ["theme-midnight", "theme-blue", "theme-teal", "theme-strawberry", "amoled-black", "nav-compact", "grid-cols-2", "grid-cols-3", "grid-cols-4"]) {
    body.classList.remove(cls);
  }
  body.classList.add(`theme-${settings.theme || "midnight"}`);
  if (settings.amoledBlack) body.classList.add("amoled-black");
  if (!settings.navLabels) body.classList.add("nav-compact");
  if (settings.libraryColumns && settings.libraryColumns !== "auto") {
    body.classList.add(`grid-cols-${settings.libraryColumns}`);
  }
  const metaTheme = document.querySelector('meta[name="theme-color"]');
  if (metaTheme) {
    metaTheme.setAttribute("content", settings.amoledBlack ? "#000000" : (THEME_META[settings.theme] || "#141122"));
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
  const searchWrap = byId("settings-search-wrap");
  const searchInput = byId("settings-query");
  const searchClear = byId("settings-query-clear");
  const listEl = byId("settings-list");
  const backupFileInput = byId("backup-file-input");

  let deviceInfo = { userAgent: "", cacheBytes: 0, androidSdk: null };

  async function refreshDeviceInfo() {
    try {
      const info = await ctx.invoke("host_utility", { action: "device_info" });
      if (info && typeof info === "object") deviceInfo = info;
    } catch {
      // Ignore if running in browser preview without native host.
    }
  }

  function updateSetting(key, value) {
    const next = { ...ctx.getAppSettings(), [key]: value };
    ctx.setAppSettings(next);
  }

  function buildAllItems() {
    const s = ctx.getAppSettings();
    const libPrefs = ctx.getLibraryPrefs();
    const rPrefs = ctx.getReaderPrefs();
    const stats = ctx.getAppStats();

    return [
      // General
      {
        category: "general",
        type: "choice",
        title: "Default start screen",
        subtitle: "Tab shown when Tetsuyomi opens",
        value: s.startTab,
        options: [
          { value: "library", label: "Library" },
          { value: "recents", label: "Recents" },
          { value: "browse-hub", label: "Browse" },
        ],
        onChange: v => updateSetting("startTab", v),
      },
      {
        category: "general",
        type: "choice",
        title: "Date format",
        subtitle: "How timestamps appear in Recents",
        value: s.dateStyle,
        options: [
          { value: "relative", label: "Relative (e.g. 2h ago)" },
          { value: "short", label: "Short date" },
        ],
        onChange: v => updateSetting("dateStyle", v),
      },
      {
        category: "general",
        type: "toggle",
        title: "Confirm before deleting downloads",
        subtitle: "Ask before removing downloaded chapters",
        value: s.confirmDeleteDownload,
        onChange: v => updateSetting("confirmDeleteDownload", v),
      },

      // Appearance
      {
        category: "appearance",
        type: "choice",
        title: "Color theme",
        subtitle: "Accent and dark canvas palette",
        value: s.theme,
        options: [
          { value: "midnight", label: "Midnight Dusk (Yokai)" },
          { value: "blue", label: "Tachiyomi Blue" },
          { value: "teal", label: "Teal & Mint" },
          { value: "strawberry", label: "Strawberry Daiquiri" },
        ],
        onChange: v => updateSetting("theme", v),
      },
      {
        category: "appearance",
        type: "toggle",
        title: "Pure black dark mode",
        subtitle: "True #000000 AMOLED background",
        value: s.amoledBlack,
        onChange: v => updateSetting("amoledBlack", v),
      },
      {
        category: "appearance",
        type: "toggle",
        title: "Show navigation labels",
        subtitle: "Display text labels under bottom navigation icons",
        value: s.navLabels,
        onChange: v => updateSetting("navLabels", v),
      },

      // Library
      {
        category: "library",
        type: "choice",
        title: "Display mode",
        subtitle: "Default layout for your library",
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
        type: "choice",
        title: "Grid columns",
        subtitle: "Items per row in grid view",
        value: s.libraryColumns,
        options: [
          { value: "auto", label: "Default (3)" },
          { value: "2", label: "2 columns" },
          { value: "3", label: "3 columns" },
          { value: "4", label: "4 columns" },
        ],
        onChange: v => updateSetting("libraryColumns", v),
      },
      {
        category: "library",
        type: "toggle",
        title: "Unread badges",
        subtitle: "Show lavender unread chapter count on covers",
        value: s.showUnreadBadge,
        onChange: v => updateSetting("showUnreadBadge", v),
      },
      {
        category: "library",
        type: "toggle",
        title: "Download badges",
        subtitle: "Show downloaded chapter count on covers",
        value: s.showDownloadedBadge,
        onChange: v => updateSetting("showDownloadedBadge", v),
      },
      {
        category: "library",
        type: "toggle",
        title: "Quick-resume book button",
        subtitle: "Show circular continue-reading button on covers",
        value: s.showCoverResume,
        onChange: v => updateSetting("showCoverResume", v),
      },

      // Reader
      {
        category: "reader",
        type: "choice",
        title: "Default reading mode",
        subtitle: "Used unless overridden per series",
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
        type: "choice",
        title: "Default scale type",
        subtitle: "How pages fit in Right to left / Left to right modes",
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
        type: "choice",
        title: "Default zoom level",
        subtitle: "Initial magnification when opening a chapter",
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
        type: "toggle",
        title: "Double-tap to zoom",
        subtitle: "Double-tap any page to toggle magnification",
        value: s.doubleTapZoom,
        onChange: v => updateSetting("doubleTapZoom", v),
      },
      {
        category: "reader",
        type: "toggle",
        title: "Tap screen edges to turn pages",
        subtitle: "Turn pages by tapping left/right edges in paged modes",
        value: s.tapEdgeTurn,
        onChange: v => updateSetting("tapEdgeTurn", v),
      },
      {
        category: "reader",
        type: "toggle",
        title: "Start with controls hidden",
        subtitle: "Open chapters directly in full-screen reading view",
        value: s.hideReaderControlsOnOpen,
        onChange: v => updateSetting("hideReaderControlsOnOpen", v),
      },
      {
        category: "reader",
        type: "action",
        title: "Reset per-series reader overrides",
        subtitle: `${Object.keys(rPrefs.perManga || {}).length} custom series override(s)`,
        onClick: () => {
          ctx.resetPerSeriesReaderPrefs();
          ctx.showToast("Reset per-series reader overrides");
          render();
        },
      },

      // Downloads
      {
        category: "downloads",
        type: "toggle",
        title: "Auto-delete after reading",
        subtitle: "Remove a downloaded chapter after reaching its last page",
        value: s.autoDeleteAfterRead,
        onChange: v => updateSetting("autoDeleteAfterRead", v),
      },
      {
        category: "downloads",
        type: "toggle",
        title: "Download status toasts",
        subtitle: "Show brief banners when chapter downloads finish or fail",
        value: s.downloadToasts,
        onChange: v => updateSetting("downloadToasts", v),
      },
      {
        category: "downloads",
        type: "action",
        title: "Open download queue",
        subtitle: `${stats.activeDownloads} active · ${stats.downloadedChapters} downloaded`,
        onClick: () => ctx.navigate({ kind: "downloads" }),
      },
      {
        category: "downloads",
        type: "action",
        danger: true,
        title: "Delete all downloaded chapters",
        subtitle: stats.downloadedChapters
          ? `Remove ${stats.downloadedChapters} offline chapter${stats.downloadedChapters === 1 ? "" : "s"}`
          : "No downloaded chapters stored",
        disabled: stats.downloadedChapters === 0,
        onClick: async () => {
          await ctx.deleteAllDownloads();
          render();
        },
      },

      // Browse
      {
        category: "browse",
        type: "action",
        title: "Extension repositories",
        subtitle: `${stats.repositories} opt-in repositor${stats.repositories === 1 ? "y" : "ies"} configured`,
        onClick: () => ctx.openSheet("repos-sheet"),
      },
      {
        category: "browse",
        type: "action",
        title: "Manage installed extensions",
        subtitle: "Trust signers, enable or disable individual sources",
        onClick: () => ctx.navigate({ kind: "browse-hub", tab: "extensions" }),
      },
      {
        category: "browse",
        type: "toggle",
        title: "Highlight library titles when browsing",
        subtitle: 'Show "In library" badge on saved series in source listings',
        value: s.showInLibraryBadge,
        onChange: v => updateSetting("showInLibraryBadge", v),
      },
      {
        category: "browse",
        type: "toggle",
        title: "Show NEW chapter tag",
        subtitle: "Highlight newly discovered chapters since last refresh",
        value: s.showNewChapterTag,
        onChange: v => updateSetting("showNewChapterTag", v),
      },

      // Tracking
      {
        category: "tracking",
        type: "info",
        title: "External trackers",
        subtitle: "AniList, MyAnimeList, and MangaUpdates sync are planned for a future update.",
      },
      {
        category: "tracking",
        type: "info",
        title: "Local progress tracking",
        subtitle: `${stats.libraryCount} library titles · ${stats.historyCount} recently read entries`,
      },
      {
        category: "tracking",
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

      // Data and storage
      {
        category: "storage",
        type: "action",
        title: "Create backup",
        subtitle: "Save library, progress, settings, and repository URLs locally",
        onClick: async () => {
          await ctx.createBackup();
          render();
        },
      },
      {
        category: "storage",
        type: "action",
        title: "Restore latest local backup",
        subtitle: "Restore from tetsuyomi-backup-latest.json on device",
        onClick: async () => {
          await ctx.restoreLocalBackup();
          render();
        },
      },
      {
        category: "storage",
        type: "action",
        title: "Import backup JSON file",
        subtitle: "Pick a Tetsuyomi JSON backup file from device storage",
        onClick: () => {
          backupFileInput.value = "";
          backupFileInput.click();
        },
      },
      {
        category: "storage",
        type: "action",
        title: "Clear cover & image cache",
        subtitle: `Cached on disk: ${formatBytes(deviceInfo.cacheBytes)}`,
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
        type: "info",
        title: "Storage summary",
        subtitle: `${stats.libraryCount} library · ${stats.downloadedChapters} offline chapters · ${stats.repositories} repos`,
      },

      // Security
      {
        category: "security",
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
        type: "info",
        title: "Extension isolation & trust",
        subtitle: "Extensions are installed privately inside app storage, verified against the repository SHA-256 signer, and require explicit signer trust + per-source opt-in.",
      },
      {
        category: "security",
        type: "action",
        title: "Review installed extensions",
        subtitle: "Inspect signers or uninstall extensions",
        onClick: () => ctx.navigate({ kind: "browse-hub", tab: "extensions" }),
      },

      // Advanced
      {
        category: "advanced",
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
        type: "info",
        title: "Active User-Agent",
        subtitle: deviceInfo.userAgent || navigator.userAgent,
      },
      {
        category: "advanced",
        type: "action",
        danger: true,
        title: "Reset all app settings",
        subtitle: "Restores theme, library, and reader defaults (keeps library & downloads)",
        onClick: () => {
          ctx.resetAllSettings();
          ctx.showToast("Settings reset to defaults");
          render();
        },
      },

      // About
      {
        category: "about",
        type: "info",
        title: "Tetsuyomi",
        subtitle: "Version 0.1.0 · Android ARM64 preview (UI/Core)",
      },
      {
        category: "about",
        type: "info",
        title: "Runtime",
        subtitle: deviceInfo.androidSdk
          ? `Android API ${deviceInfo.androidSdk} · Tauri + Rust + Kotlin Extension Host`
          : "Tauri + Rust + Kotlin Extension Host",
      },
      {
        category: "about",
        type: "info",
        title: "Open-source notices",
        subtitle: "Extension host compatibility layer includes Apache-2.0 licensed interfaces.",
      },
    ];
  }

  function renderPreferenceItem(item, categoryLabel = "") {
    const li = document.createElement("li");
    li.className = "pref-item";

    if (item.type === "toggle") {
      const row = document.createElement("div");
      row.className = "pref-row";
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
      sw.onclick = () => {
        item.onChange(!item.value);
        render();
      };
      row.append(copy, sw);
      li.append(row);
      return li;
    }

    if (item.type === "choice") {
      const wrap = document.createElement("div");
      wrap.className = "pref-choice-block";
      const copy = document.createElement("div");
      copy.className = "pref-copy";
      const title = document.createElement("strong");
      title.textContent = item.title;
      const sub = document.createElement("small");
      sub.textContent = categoryLabel ? `${categoryLabel} · ${item.subtitle}` : item.subtitle;
      copy.append(title, sub);

      const chips = document.createElement("div");
      chips.className = "chip-row pref-chips";
      for (const opt of item.options) {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "filter-chip";
        chip.textContent = opt.label;
        chip.setAttribute("aria-selected", String(opt.value === item.value));
        chip.onclick = () => {
          item.onChange(opt.value);
          render();
        };
        chips.append(chip);
      }
      wrap.append(copy, chips);
      li.append(wrap);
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
        const catTitle = catNames[item.category] || "";
        const optText = (item.options || []).map(o => o.label).join(" ");
        return `${catTitle} ${item.title} ${item.subtitle} ${optText}`.toLocaleLowerCase().includes(query);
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
    for (const item of items) {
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

  return {
    open(category = null) {
      activeCategory = category;
      if (!category) searchInput.value = "";
      render();
      if (category === "storage" || category === "advanced" || category === "about") {
        refreshDeviceInfo().then(() => {
          if (activeCategory === category) render();
        });
      }
    },
    categoryTitle(category) {
      return SETTINGS_CATEGORIES.find(c => c.id === category)?.title || "Settings";
    },
  };
}
