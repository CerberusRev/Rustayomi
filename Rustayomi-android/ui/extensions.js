const repositoriesKey = "rustayomi.extensionRepositories";
const sourcesKey = "rustayomi.extensionSources";
const pageSize = 24;

function storedList(key) {
  try {
    const list = JSON.parse(localStorage.getItem(key));
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

function action(label, callback) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "chapter-action";
  button.textContent = label;
  button.onclick = callback;
  return button;
}

function textBlock(title, detail) {
  const block = document.createElement("div");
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

export function setupExtensions(invoke) {
  const byId = id => document.getElementById(id);
  const form = byId("repo-form");
  const input = byId("repo-url");
  const status = byId("repo-status");
  const repositoriesList = byId("repositories");
  const catalogSection = byId("catalog");
  const extensions = byId("extensions");
  const query = byId("extension-query");
  const more = byId("more-extensions");
  const sourceList = byId("source-list");
  let repositories = storedList(repositoriesKey);
  let sources = storedList(sourcesKey);
  let catalog;
  let requestId = 0;
  let limit = pageSize;

  function store(key, data) {
    try {
      localStorage.setItem(key, JSON.stringify(data));
      return true;
    } catch {
      status.textContent = "Could not save this change on the device.";
      return false;
    }
  }

  function renderRepositories() {
    repositoriesList.replaceChildren();
    for (const repo of repositories) {
      const row = document.createElement("li");
      row.className = "chapter-row";
      const open = action(repo.name, () => load(repo.url, false));
      open.className = "chapter-open";
      row.append(open, action("Remove", () => removeRepo(repo)));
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
    status.textContent = `Removed ${repo.name}.`;
  }

  async function load(address, add) {
    const token = ++requestId;
    status.textContent = "Loading extension catalog…";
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
      limit = pageSize;
      status.textContent = loaded.extensions.length
        ? "APK downloads open in Android’s browser. Saved sources are a shortlist for now."
        : "This repository contains no APK extensions.";
      renderCatalog();
    } catch (error) {
      if (token === requestId) status.textContent = String(error);
    }
  }

  function renderSaved() {
    byId("saved-sources").hidden = !sources.length;
    sourceList.replaceChildren();
    for (const source of sources) {
      const row = document.createElement("li");
      row.className = "chapter-row extension-row";
      row.append(textBlock(source.name, `${source.language} · ${source.extension}`), action("Remove", () => {
        const updated = sources.filter(item => item.key !== source.key);
        if (!store(sourcesKey, updated)) return;
        sources = updated;
        renderSaved();
        renderCatalog();
      }));
      sourceList.append(row);
    }
  }

  function renderCatalog() {
    catalogSection.hidden = !catalog;
    extensions.replaceChildren();
    if (!catalog) return;
    byId("catalog-heading").textContent = catalog.name;
    const filter = query.value.trim().toLocaleLowerCase();
    const matches = catalog.extensions.filter(extension =>
      extension.name.toLocaleLowerCase().includes(filter) || extension.sources.some(source =>
        `${source.name} ${source.language}`.toLocaleLowerCase().includes(filter)));
    more.hidden = matches.length <= limit;
    for (const extension of matches.slice(0, limit)) extensions.append(extensionRow(extension));
  }

  function extensionRow(extension) {
    const row = document.createElement("li");
    row.className = "extension-card";
    const detail = document.createElement("details");
    const summary = document.createElement("summary");
    summary.append(textBlock(extension.name, `${extension.versionName} · API ${extension.extensionLib}`));
    detail.append(summary);
    const download = action("Download APK", async () => {
      try {
        await invoke("open_extension_apk", { address: extension.resources.apkUrl });
      } catch (error) {
        status.textContent = String(error);
      }
    });
    detail.append(download);
    for (const source of extension.sources) {
      const key = `${extension.packageName}:${source.id}`;
      const saved = sources.some(item => item.key === key);
      const line = document.createElement("div");
      line.className = "extension-source";
      const add = action(saved ? "Saved" : "Save source", () => {
        const updated = [...sources, { ...source, key, extension: extension.name }];
        if (!store(sourcesKey, updated)) return;
        sources = updated;
        add.textContent = "Saved";
        add.disabled = true;
        renderSaved();
      });
      add.disabled = saved;
      line.append(textBlock(source.name, source.language), add);
      detail.append(line);
    }
    row.append(detail);
    return row;
  }

  form.onsubmit = event => {
    event.preventDefault();
    load(input.value.trim(), true);
  };
  query.oninput = () => {
    limit = pageSize;
    renderCatalog();
  };
  more.onclick = () => {
    limit += pageSize;
    renderCatalog();
  };
  renderRepositories();
  renderSaved();
  if (!repositories.length) status.textContent = "Add a repository URL to browse extensions.";
}
