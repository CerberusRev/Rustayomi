const repositoriesKey = "tetsuyomi.extensionRepositories";
const pageSize = 24;

const langDisplay = typeof Intl !== "undefined" && Intl.DisplayNames
  ? new Intl.DisplayNames(["en"], { type: "language" })
  : null;

export function languageLabel(code) {
  if (!code) return "Other";
  const normalized = String(code).toLowerCase();
  if (normalized === "all") return "Multi-language";
  if (normalized === "other") return "Other";
  try {
    const label = langDisplay?.of(normalized);
    if (label && label.toLowerCase() !== normalized) return label;
  } catch {
    // Fall back to uppercase code for non-standard extension codes.
  }
  return normalized.toUpperCase();
}

function storedList(key) {
  try {
    const list = JSON.parse(localStorage.getItem(key));
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

function svgIcon(pathMarkup) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = pathMarkup;
  return svg;
}

function avatar(name) {
  const badge = document.createElement("span");
  const clean = (name || "?").trim();
  const tone = (clean.codePointAt(0) || 0) % 4;
  badge.className = tone ? `source-avatar tone-${tone}` : "source-avatar";
  badge.setAttribute("aria-hidden", "true");
  badge.textContent = Array.from(clean)[0]?.toUpperCase() || "E";
  return badge;
}

function copyBlock(title, detail) {
  const block = document.createElement("span");
  block.className = "list-row-copy";
  const name = document.createElement("strong");
  name.textContent = title;
  block.append(name);
  if (detail) {
    const meta = document.createElement("small");
    meta.textContent = detail;
    block.append(meta);
  }
  return block;
}

function pillButton(label, className, callback) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = className;
  button.textContent = label;
  button.onclick = callback;
  return button;
}

export function setupExtensions(invoke, { browse, openSheet, closeSheets, onBadgeChange, getAppSettings }) {
  const byId = id => document.getElementById(id);
  const form = byId("repo-form");
  const input = byId("repo-url");
  const status = byId("repo-status");
  const sheetStatus = byId("repo-sheet-status");
  const repositoriesList = byId("repositories");
  const reposEmptyNote = byId("repos-empty-note");
  const catalogSection = byId("catalog");
  const extensionsEl = byId("extensions");
  const query = byId("extension-query");
  const more = byId("more-extensions");
  const installedList = byId("installed-list");
  const installedCount = byId("installed-count");
  const trustSection = byId("trust-required-section");
  const trustList = byId("trust-required-list");
  const langChipsEl = byId("extension-lang-chips");
  const extensionsEmpty = byId("extensions-empty");

  const enabledSourcesList = byId("enabled-sources-list");
  const enabledSourcesQuery = byId("enabled-sources-query");
  const enabledSourcesSearchWrap = byId("enabled-sources-search-wrap");
  const sourcesEmpty = byId("sources-empty");
  const sourcesEmptyTitle = byId("sources-empty-title");
  const sourcesEmptyCopy = byId("sources-empty-copy");
  const sourcesEmptyPrimary = byId("sources-empty-primary");
  const sourcesEmptySecondary = byId("sources-empty-secondary");

  const extSheetTitle = byId("extension-sheet-title");
  const extSheetMeta = byId("extension-sheet-meta");
  const extSheetTrust = byId("extension-sheet-trust");
  const extSheetSigner = byId("extension-sheet-signer");
  const extSheetTrustBtn = byId("extension-sheet-trust-btn");
  const extSheetError = byId("extension-sheet-error");
  const extSheetSourceCount = byId("extension-sheet-source-count");
  const extSheetRemove = byId("extension-sheet-remove");
  const extSheetSearchWrap = byId("extension-sheet-search-wrap");
  const extSheetQuery = byId("extension-sheet-query");
  const extSheetSources = byId("extension-sheet-sources");

  const browseTabs = Array.from(document.querySelectorAll("[data-browse-tab]"));
  const sourcesPanel = byId("browse-sources-panel");
  const extensionsPanel = byId("browse-extensions-panel");

  let repositories = storedList(repositoriesKey);
  let installed = [];
  let catalog;
  let requestId = 0;
  let limit = pageSize;
  let activeLang = "all-langs";
  let activeBrowseTab = "sources";
  let openExtensionPkg = null;

  function setStatus(message = "") {
    status.textContent = message;
    sheetStatus.textContent = message;
  }

  function store(key, data) {
    try {
      localStorage.setItem(key, JSON.stringify(data));
      return true;
    } catch {
      setStatus("Could not save this change on the device.");
      return false;
    }
  }

  function setBrowseTab(tab) {
    activeBrowseTab = tab;
    for (const button of browseTabs) {
      button.setAttribute("aria-selected", String(button.dataset.browseTab === tab));
    }
    sourcesPanel.hidden = tab !== "sources";
    extensionsPanel.hidden = tab !== "extensions";
    if (tab === "extensions" && !catalog && repositories.length) {
      load(repositories[0].url, false);
    }
  }

  function enabledSources() {
    const items = [];
    for (const ext of installed) {
      if (!ext.trusted) continue;
      for (const source of ext.sources || []) {
        if (source.enabled) {
          items.push({
            packageName: ext.packageName,
            extensionName: ext.name,
            sourceId: source.id,
            name: source.name,
            language: source.language,
          });
        }
      }
    }
    return items.sort((a, b) => a.name.localeCompare(b.name));
  }

  function computeBadgeCount() {
    const untrusted = installed.filter(ext => !ext.trusted && ext.signer).length;
    let updates = 0;
    if (catalog) {
      for (const item of catalog.extensions) {
        const prev = installed.find(ext => ext.packageName === item.packageName);
        if (prev && prev.version && prev.version !== item.versionName) updates++;
      }
    }
    return untrusted + updates;
  }

  function emitBadge() {
    onBadgeChange?.(computeBadgeCount());
  }

  function renderRepositories() {
    repositoriesList.replaceChildren();
    reposEmptyNote.hidden = repositories.length > 0;
    for (const repo of repositories) {
      const row = document.createElement("li");
      row.className = "list-row";
      const main = document.createElement("button");
      main.type = "button";
      main.className = "list-row-main";
      main.append(avatar(repo.name), copyBlock(repo.name, repo.url));
      main.onclick = () => {
        closeSheets();
        setBrowseTab("extensions");
        load(repo.url, false);
      };
      const removeBtn = document.createElement("button");
      removeBtn.type = "button";
      removeBtn.className = "icon-btn small-icon-btn";
      removeBtn.setAttribute("aria-label", `Remove ${repo.name}`);
      removeBtn.append(svgIcon('<path d="M3 6h18M8 6V4h8v2m-9 0 1 14h8l1-14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>'));
      removeBtn.onclick = () => removeRepo(repo);
      row.append(main, removeBtn);
      repositoriesList.append(row);
    }
  }

  function removeRepo(repo) {
    const updated = repositories.filter(item => item.url !== repo.url);
    if (!store(repositoriesKey, updated)) return;
    repositories = updated;
    requestId++;
    if (catalog?.url === repo.url) catalog = undefined;
    renderRepositories();
    renderCatalog();
    renderSources();
    emitBadge();
    setStatus(`Removed ${repo.name}.`);
  }

  async function load(address, add) {
    const token = ++requestId;
    setStatus("Loading extension catalog…");
    try {
      const loaded = await invoke("fetch_extension_catalog", { address });
      if (token !== requestId) return;
      if (add) {
        const updated = [...repositories.filter(repo => repo.url !== loaded.url), {
          url: loaded.url, name: loaded.name,
        }];
        if (!store(repositoriesKey, updated)) return;
        repositories = updated;
        input.value = "";
        renderRepositories();
      }
      catalog = loaded;
      query.value = "";
      activeLang = "all-langs";
      limit = pageSize;
      setStatus(loaded.extensions.length
        ? ""
        : "This repository contains no APK extensions.");
      renderLangChips();
      renderCatalog();
      renderSources();
      emitBadge();
      if (add) {
        closeSheets();
        setBrowseTab("extensions");
      }
    } catch (error) {
      if (token === requestId) setStatus(String(error));
    }
  }

  async function updateInstalled() {
    const result = await invoke("manage_extension", { action: "list", args: {} });
    installed = result.extensions || [];
    renderSources();
    renderLangChips();
    renderInstalled();
    renderCatalog();
    if (openExtensionPkg) renderExtensionSheet(openExtensionPkg);
    emitBadge();
  }

  async function manage(control, command, args) {
    if (control) control.disabled = true;
    try {
      const result = await invoke("manage_extension", { action: command, args });
      const msg = result.error || (command === "install" && !result.trusted
        ? "Installed. Review and trust the signer to enable sources."
        : "");
      setStatus(msg);
      await updateInstalled();
      if (command === "install" && !result.error) {
        openExtensionDetail(args.packageName);
      }
      if (command === "remove" && openExtensionPkg === args.packageName) {
        openExtensionPkg = null;
        closeSheets();
      }
    } catch (error) {
      setStatus(String(error));
    } finally {
      if (control) control.disabled = false;
    }
  }

  function renderSources() {
    const allEnabled = enabledSources();
    const filter = enabledSourcesQuery.value.trim().toLocaleLowerCase();
    const filtered = filter
      ? allEnabled.filter(s => `${s.name} ${s.extensionName} ${s.language} ${languageLabel(s.language)}`.toLocaleLowerCase().includes(filter))
      : allEnabled;

    enabledSourcesSearchWrap.hidden = allEnabled.length <= 5;
    enabledSourcesList.replaceChildren();

    if (!allEnabled.length) {
      sourcesEmpty.hidden = false;
      if (installed.length) {
        const untrustedCount = installed.filter(ext => !ext.trusted && ext.signer).length;
        sourcesEmptyTitle.textContent = untrustedCount ? "Trust installed extensions" : "No sources enabled";
        sourcesEmptyCopy.textContent = untrustedCount
          ? "Review and trust your installed extension signer, then toggle on the sources you want to browse."
          : "Enable at least one source from your installed extensions to start browsing.";
        sourcesEmptyPrimary.textContent = "Manage extensions";
        sourcesEmptyPrimary.onclick = () => setBrowseTab("extensions");
        sourcesEmptySecondary.hidden = true;
      } else if (repositories.length) {
        sourcesEmptyTitle.textContent = "No extensions installed";
        sourcesEmptyCopy.textContent = "Open Extensions to install a source from your added repository.";
        sourcesEmptyPrimary.textContent = "Open Extensions";
        sourcesEmptyPrimary.onclick = () => setBrowseTab("extensions");
        sourcesEmptySecondary.hidden = true;
      } else {
        sourcesEmptyTitle.textContent = "No sources yet";
        sourcesEmptyCopy.textContent = "Tetsuyomi starts empty. Add an extension repository to install and enable sources.";
        sourcesEmptyPrimary.textContent = "Add repository";
        sourcesEmptyPrimary.onclick = () => openSheet("repos-sheet");
        sourcesEmptySecondary.hidden = false;
        sourcesEmptySecondary.textContent = "Open Extensions";
        sourcesEmptySecondary.onclick = () => setBrowseTab("extensions");
      }
      return;
    }

    sourcesEmpty.hidden = true;
    const grouped = new Map();
    for (const source of filtered) {
      const lang = source.language || "other";
      if (!grouped.has(lang)) grouped.set(lang, []);
      grouped.get(lang).push(source);
    }

    const languages = Array.from(grouped.keys()).sort((a, b) => {
      if (a === "en") return -1;
      if (b === "en") return 1;
      if (a === "all") return -1;
      if (b === "all") return 1;
      return languageLabel(a).localeCompare(languageLabel(b));
    });

    if (!languages.length) {
      const note = document.createElement("p");
      note.className = "status-banner";
      note.textContent = "No enabled sources match your filter.";
      enabledSourcesList.append(note);
      return;
    }

    for (const lang of languages) {
      const group = document.createElement("section");
      const header = document.createElement("div");
      header.className = "section-header";
      const label = document.createElement("h2");
      label.className = "section-label";
      label.textContent = languageLabel(lang);
      header.append(label);
      group.append(header);

      const list = document.createElement("ul");
      list.className = "clean-list";
      for (const source of grouped.get(lang)) {
        const li = document.createElement("li");
        li.className = "list-row";
        const rowBtn = document.createElement("button");
        rowBtn.type = "button";
        rowBtn.className = "list-row-main";
        const subtitle = source.extensionName && source.extensionName !== source.name
          ? `${source.extensionName} · ${source.language}`
          : languageLabel(source.language);
        rowBtn.append(avatar(source.name), copyBlock(source.name, subtitle));
        const chevron = svgIcon('<path d="m9 6 6 6-6 6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>');
        chevron.classList.add("row-chevron");
        rowBtn.append(chevron);
        rowBtn.onclick = () => browse({
          packageName: source.packageName,
          sourceId: source.sourceId,
          name: source.name,
        });
        li.append(rowBtn);
        list.append(li);
      }
      group.append(list);
      enabledSourcesList.append(group);
    }
  }

  function collectLanguages() {
    const counts = new Map();
    const addLang = lang => {
      if (!lang) return;
      const key = String(lang).toLowerCase();
      counts.set(key, (counts.get(key) || 0) + 1);
    };
    for (const ext of installed) {
      for (const s of ext.sources || []) addLang(s.language);
    }
    for (const ext of catalog?.extensions || []) {
      for (const s of ext.sources || []) addLang(s.language);
    }
    return Array.from(counts.entries())
      .sort((a, b) => {
        if (a[0] === "en") return -1;
        if (b[0] === "en") return 1;
        if (a[0] === "all") return -1;
        if (b[0] === "all") return 1;
        return b[1] - a[1];
      })
      .slice(0, 12)
      .map(([code]) => code);
  }

  function renderLangChips() {
    const langs = collectLanguages();
    langChipsEl.replaceChildren();
    langChipsEl.hidden = langs.length <= 1;
    if (langChipsEl.hidden) return;
    const makeChip = (value, label) => {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "filter-chip";
      chip.textContent = label;
      chip.setAttribute("aria-pressed", String(activeLang === value));
      chip.onclick = () => {
        activeLang = value;
        limit = pageSize;
        renderLangChips();
        renderInstalled();
        renderCatalog();
      };
      return chip;
    };
    langChipsEl.append(makeChip("all-langs", "All"));
    for (const code of langs) {
      langChipsEl.append(makeChip(code, code === "all" ? "Multi" : languageLabel(code)));
    }
  }

  function matchesExtensionFilter(name, sources) {
    const filter = query.value.trim().toLocaleLowerCase();
    const langMatch = activeLang === "all-langs" || (sources || []).some(s => String(s.language).toLowerCase() === activeLang);
    if (!langMatch) return false;
    if (!filter) return true;
    if (name.toLocaleLowerCase().includes(filter)) return true;
    return (sources || []).some(s => `${s.name} ${s.language} ${languageLabel(s.language)}`.toLocaleLowerCase().includes(filter));
  }

  function renderInstalled() {
    trustList.replaceChildren();
    installedList.replaceChildren();

    const untrusted = installed.filter(ext => !ext.trusted && ext.signer);
    const trustedOrOther = installed.filter(ext => ext.trusted || !ext.signer);

    trustSection.hidden = !untrusted.length;
    for (const ext of untrusted) {
      const card = document.createElement("li");
      card.className = "trust-card";
      const top = document.createElement("div");
      top.className = "trust-card-top";
      top.append(copyBlock(ext.name, ext.version ? `v${ext.version} · Trust required` : "Trust required"));
      const code = document.createElement("code");
      code.className = "signer-code";
      code.textContent = `SHA-256 ${ext.signer}`;
      const actions = document.createElement("div");
      actions.className = "trust-card-actions";
      const trustBtn = pillButton("Trust signer", "primary-pill-btn", () =>
        manage(trustBtn, "trust", { packageName: ext.packageName, signer: ext.signer }));
      const removeBtn = pillButton("Uninstall", "danger-pill-btn", () =>
        manage(removeBtn, "remove", { packageName: ext.packageName }));
      actions.append(trustBtn, removeBtn);
      card.append(top, code, actions);
      trustList.append(card);
    }

    const visibleInstalled = trustedOrOther.filter(ext => matchesExtensionFilter(ext.name, ext.sources));
    byId("installed-extensions").hidden = !visibleInstalled.length;
    installedCount.textContent = `${visibleInstalled.length}`;

    for (const ext of visibleInstalled) {
      const row = document.createElement("li");
      row.className = "list-row";
      const sources = ext.sources || [];
      const enabledCount = sources.filter(s => s.enabled).length;
      let subtitle = ext.error || "";
      if (!subtitle) {
        const versionPart = ext.version ? `v${ext.version}` : "Trusted";
        const sourcePart = sources.length === 1
          ? (enabledCount ? "Enabled" : "Disabled")
          : `${enabledCount} of ${sources.length} enabled`;
        subtitle = `${versionPart} · ${sourcePart}`;
      }
      const main = document.createElement("button");
      main.type = "button";
      main.className = "list-row-main";
      main.append(avatar(ext.name), copyBlock(ext.name, subtitle));
      main.onclick = () => openExtensionDetail(ext.packageName);

      const configureBtn = pillButton(
        enabledCount ? `${enabledCount} on` : "Configure",
        "tonal-pill-btn",
        () => openExtensionDetail(ext.packageName),
      );
      row.append(main, configureBtn);
      installedList.append(row);
    }

    updateExtensionsEmptyState();
  }

  function openExtensionDetail(packageName) {
    openExtensionPkg = packageName;
    extSheetQuery.value = "";
    renderExtensionSheet(packageName);
    openSheet("extension-sheet");
  }

  function renderExtensionSheet(packageName) {
    const ext = installed.find(item => item.packageName === packageName);
    if (!ext) return;
    extSheetTitle.textContent = ext.name;
    extSheetMeta.textContent = [ext.version ? `v${ext.version}` : "", ext.trusted ? "Trusted" : "Trust required"].filter(Boolean).join(" · ");

    const needsTrust = !ext.trusted && Boolean(ext.signer);
    extSheetTrust.hidden = !needsTrust;
    if (needsTrust) {
      extSheetSigner.textContent = `SHA-256 ${ext.signer}`;
      extSheetTrustBtn.onclick = () => manage(extSheetTrustBtn, "trust", {
        packageName: ext.packageName,
        signer: ext.signer,
      });
    }

    extSheetError.hidden = !ext.error;
    extSheetError.textContent = ext.error || "";

    extSheetRemove.onclick = () => manage(extSheetRemove, "remove", { packageName: ext.packageName });

    const sources = ext.sources || [];
    const enabledCount = sources.filter(s => s.enabled).length;
    extSheetSourceCount.textContent = sources.length
      ? `${enabledCount} of ${sources.length} sources enabled`
      : needsTrust ? "Trust signer to inspect sources" : "No sources available";

    extSheetSearchWrap.hidden = sources.length <= 6;
    const filter = extSheetQuery.value.trim().toLocaleLowerCase();
    const visible = [...sources]
      .filter(s => !filter || `${s.name} ${s.language} ${languageLabel(s.language)}`.toLocaleLowerCase().includes(filter))
      .sort((a, b) => {
        if (a.enabled !== b.enabled) return a.enabled ? -1 : 1;
        if (a.language === "en" && b.language !== "en") return -1;
        if (b.language === "en" && a.language !== "en") return 1;
        return a.name.localeCompare(b.name) || languageLabel(a.language).localeCompare(languageLabel(b.language));
      });

    extSheetSources.replaceChildren();
    for (const source of visible) {
      const li = document.createElement("li");
      li.className = "list-row";
      const main = document.createElement("div");
      main.className = "list-row-main";
      main.append(copyBlock(source.name, `${languageLabel(source.language)} (${source.language})`));

      const controls = document.createElement("div");
      controls.className = "source-row-controls";
      if (source.enabled) {
        const browseBtn = pillButton("Browse", "tonal-pill-btn", () => {
          closeSheets();
          browse({ packageName: ext.packageName, sourceId: source.id, name: source.name });
        });
        controls.append(browseBtn);
      }

      const toggle = document.createElement("button");
      toggle.type = "button";
      toggle.className = "m3-switch";
      toggle.setAttribute("role", "switch");
      toggle.setAttribute("aria-checked", String(Boolean(source.enabled)));
      toggle.setAttribute("aria-label", `${source.enabled ? "Disable" : "Enable"} ${source.name} (${source.language})`);
      toggle.onclick = () => manage(toggle, "enable", {
        packageName: ext.packageName,
        sourceId: source.id,
        enabled: !source.enabled,
      });
      controls.append(toggle);
      li.append(main, controls);
      extSheetSources.append(li);
    }
  }

  function renderCatalog() {
    catalogSection.hidden = !catalog;
    extensionsEl.replaceChildren();
    if (!catalog) {
      updateExtensionsEmptyState();
      return;
    }
    byId("catalog-heading").textContent = `${catalog.name} catalog`;
    const showNsfw = getAppSettings ? getAppSettings().showNsfwSources !== false : true;
    const matches = catalog.extensions.filter(ext => {
      if (!showNsfw && (ext.nsfw === 1 || ext.nsfw === true)) return false;
      return matchesExtensionFilter(ext.name, ext.sources);
    });
    more.hidden = matches.length <= limit;
    for (const extension of matches.slice(0, limit)) {
      extensionsEl.append(catalogRow(extension));
    }
    updateExtensionsEmptyState();
  }

  function catalogRow(extension) {
    const row = document.createElement("li");
    row.className = "list-row";
    const langs = Array.from(new Set((extension.sources || []).map(s => s.language).filter(Boolean)));
    const langSummary = langs.length === 1
      ? languageLabel(langs[0])
      : langs.length > 1
        ? `${langs.length} languages`
        : "";
    const detail = [
      `v${extension.versionName}`,
      langSummary,
    ].filter(Boolean).join(" · ");

    const main = document.createElement("div");
    main.className = "list-row-main";
    main.append(avatar(extension.name), copyBlock(extension.name, detail));

    const previous = installed.find(item => item.packageName === extension.packageName);
    const isUpToDate = previous?.version === extension.versionName;
    const label = isUpToDate ? "Installed" : previous ? "Update" : "Install";
    const btnClass = isUpToDate ? "tonal-pill-btn" : previous ? "primary-pill-btn" : "tonal-pill-btn";
    const installBtn = pillButton(label, btnClass, () => manage(installBtn, "install", {
      packageName: extension.packageName,
      address: extension.resources.apkUrl,
      signer: catalog.signingKey,
    }));
    installBtn.disabled = isUpToDate;
    row.append(main, installBtn);
    return row;
  }

  function updateExtensionsEmptyState() {
    extensionsEmpty.hidden = Boolean(installed.length || catalog || repositories.length);
  }

  for (const tab of browseTabs) {
    tab.onclick = () => setBrowseTab(tab.dataset.browseTab);
  }
  form.onsubmit = event => {
    event.preventDefault();
    load(input.value.trim(), true);
  };
  query.oninput = () => {
    limit = pageSize;
    renderInstalled();
    renderCatalog();
  };
  enabledSourcesQuery.oninput = renderSources;
  extSheetQuery.oninput = () => {
    if (openExtensionPkg) renderExtensionSheet(openExtensionPkg);
  };
  more.onclick = () => {
    limit += pageSize;
    renderCatalog();
  };
  byId("catalog-repos-trigger").onclick = () => openSheet("repos-sheet");
  byId("extensions-empty-add").onclick = () => openSheet("repos-sheet");

  renderRepositories();
  updateInstalled().catch(error => { setStatus(String(error)); });

  return {
    openBrowse(preferredTab) {
      if (preferredTab) setBrowseTab(preferredTab);
      else {
        const pref = getAppSettings?.()?.defaultBrowseTab;
        if (pref === "extensions") setBrowseTab("extensions");
        else setBrowseTab(enabledSources().length ? "sources" : (repositories.length || installed.length ? "extensions" : "sources"));
      }
      renderCatalog();
    },
    refresh() {
      updateInstalled().catch(error => { setStatus(String(error)); });
      renderCatalog();
    },
    enabledCount() {
      return enabledSources().length;
    },
  };
}
