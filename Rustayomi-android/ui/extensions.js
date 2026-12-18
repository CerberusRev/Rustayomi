const repositoriesKey = "rustayomi.extensionRepositories";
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

export function setupExtensions(invoke, browse) {
  const byId = id => document.getElementById(id);
  const form = byId("repo-form");
  const input = byId("repo-url");
  const status = byId("repo-status");
  const repositoriesList = byId("repositories");
  const catalogSection = byId("catalog");
  const extensions = byId("extensions");
  const query = byId("extension-query");
  const more = byId("more-extensions");
  const installedList = byId("installed-list");
  let repositories = storedList(repositoriesKey);
  let installed = [];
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
        ? "Choose an extension to install."
        : "This repository contains no APK extensions.";
      renderCatalog();
    } catch (error) {
      if (token === requestId) status.textContent = String(error);
    }
  }

  async function updateInstalled() {
    const result = await invoke("manage_extension", { action: "list", args: {} });
    installed = result.extensions;
    renderInstalled();
  }

  async function manage(control, command, args) {
    control.disabled = true;
    try {
      const result = await invoke("manage_extension", { action: command, args });
      status.textContent = result.error || (command === "install" && !result.trusted ? "Installed. Review the signer to use this extension." : "");
      await updateInstalled();
      if (command === "install" || command === "remove") renderCatalog();
      if (command === "install") byId("installed-extensions").scrollIntoView({ block: "nearest" });
    } catch (error) {
      status.textContent = String(error);
    } finally {
      control.disabled = false;
    }
  }

  function renderInstalled() {
    installedList.replaceChildren();
    byId("installed-extensions").hidden = !installed.length;
    for (const extension of installed) {
      const row = document.createElement("li");
      row.className = "extension-card";
      const packageName = extension.packageName;
      const description = extension.error || (extension.trusted ? "Trusted" : extension.signer ? "Trust required" : "");
      row.append(textBlock(extension.name, description));
      const controls = document.createElement("div");
      controls.className = "extension-source";
      if (!extension.trusted && extension.signer) {
        const fingerprint = document.createElement("small");
        fingerprint.className = "signer";
        fingerprint.textContent = `SHA-256 ${extension.signer}. Trusted code runs inside Rustayomi.`;
        row.append(fingerprint);
        const trust = action("Trust signer", () => manage(trust, "trust", { packageName, signer: extension.signer }));
        controls.append(trust);
      }
      const remove = action("Remove extension", () => manage(remove, "remove", { packageName }));
      controls.append(remove);
      row.append(controls);
      for (const source of extension.sources || []) {
        const line = document.createElement("div");
        line.className = "extension-source";
        const sourceId = source.id;
        const toggle = action(source.enabled ? "Disable" : "Enable", () =>
          manage(toggle, "enable", { packageName, sourceId, enabled: !source.enabled }));
        line.append(textBlock(source.name, source.language), toggle);
        if (source.enabled) line.append(action("Browse", () => browse({ packageName, sourceId, name: source.name })));
        row.append(line);
      }
      installedList.append(row);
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
    const previous = installed.find(item => item.packageName === extension.packageName);
    const install = action(previous ? "Install update" : "Install", () => manage(install, "install", {
      packageName: extension.packageName,
      address: extension.resources.apkUrl,
      signer: catalog.signingKey,
    }));
    install.disabled = previous?.version === extension.versionName;
    if (install.disabled) install.textContent = "Installed";
    detail.append(install);
    for (const source of extension.sources) {
      const line = document.createElement("div");
      line.className = "extension-source";
      line.append(textBlock(source.name, source.language));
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
  updateInstalled().catch(error => { status.textContent = String(error); });
  if (!repositories.length) status.textContent = "Add a repository URL to browse extensions.";
}
