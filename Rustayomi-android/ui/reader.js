const byId = id => document.getElementById(id);
const progressKey = "rustayomi.progress";
const libraryKey = "rustayomi.library";
const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);

const heading = byId("heading");
const status = byId("status");
const results = byId("results");
const more = byId("more");
const retry = byId("retry");
const back = byId("back");
const resume = byId("resume");
const title = byId("title");
const reader = byId("reader");
const image = byId("page-image");
const previous = byId("previous");
const next = byId("next");
const tabs = byId("home-tabs");
const saveManga = byId("save-manga");
const downloadStatus = byId("download-status");
const downloads = new Map();
const transfers = new Map();
const downloadButtons = new Map();
const listedChapters = new Set();

let view = { kind: "search", query: "" };
let browseQuery = "";
let downloadQueue = Promise.resolve();
let downloadsReady;
let downloadsError;
let requestId = 0;
let pageCount = 0;
let currentPage = 0;
let imageUrl;
let loading = false;

function savedProgress() {
  try {
    return JSON.parse(localStorage.getItem(progressKey)) || { chapters: {} };
  } catch {
    return { chapters: {} };
  }
}

function storeProgress(manga, chapter, page) {
  const state = savedProgress();
  state.last = { manga, chapter };
  state.chapters[chapter.id] = page;
  if (page + 1 === pageCount) {
    state.finished ||= {};
    state.finished[chapter.id] = true;
  }
  try {
    localStorage.setItem(progressKey, JSON.stringify(state));
  } catch {
    status.textContent = "This device could not save your reading progress.";
  }
}

function savedLibrary() {
  try {
    const library = JSON.parse(localStorage.getItem(libraryKey));
    return Array.isArray(library) ? library : [];
  } catch {
    return [];
  }
}

function updateLibraryButton(manga) {
  const library = savedLibrary();
  const saved = library.some(entry => entry.id === manga.id);
  saveManga.textContent = saved ? "Remove from library" : "Add to library";
  saveManga.onclick = () => {
    const updated = saved ? library.filter(entry => entry.id !== manga.id) : [...library, manga];
    try {
      localStorage.setItem(libraryKey, JSON.stringify(updated));
      updateLibraryButton(manga);
    } catch {
      setDownloadStatus("This device could not update your library.");
    }
  };
}

function setStatus(message = "", action) {
  status.textContent = message;
  retry.hidden = !action;
  retry.onclick = action || null;
}

function releaseImage() {
  image.removeAttribute("src");
  if (imageUrl) URL.revokeObjectURL(imageUrl);
  imageUrl = undefined;
}

function clearScreen() {
  requestId++;
  loading = false;
  releaseImage();
  results.replaceChildren();
  downloadButtons.clear();
  listedChapters.clear();
  more.hidden = true;
  setStatus();
  window.scrollTo(0, 0);
}

function show(state) {
  clearScreen();
  view = state;
  const searching = state.kind === "search";
  const reading = state.kind === "reader";
  const chapters = state.kind === "chapters";
  const home = !reading && !chapters;
  byId("search").hidden = !searching;
  back.hidden = home;
  tabs.hidden = !home;
  for (const tab of tabs.children) {
    if (tab.dataset.view === state.kind) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  }
  reader.hidden = !reading;
  saveManga.hidden = !chapters;
  resume.hidden = true;

  if (searching || state.kind === "library") {
    const last = savedProgress().last;
    resume.hidden = !last;
    if (last) {
      resume.textContent = `Continue ${last.manga.title} · ${last.chapter.label}`;
      resume.onclick = () => {
        history.pushState({ kind: "chapters", manga: last.manga }, "");
        navigate({ kind: "reader", ...last });
      };
    }
  }

  if (searching) {
    heading.textContent = "Rustayomi";
    title.value = state.query;
    if (state.query) list(0);
  } else if (state.kind === "library") {
    heading.textContent = "Library";
    const library = savedLibrary().sort((a, b) => a.title.localeCompare(b.title));
    results.append(...library.map(entry => makeResult(entry, state)));
    if (!library.length) setStatus("Open a manga in Browse to add it to your library.");
  } else if (state.kind === "downloads") {
    heading.textContent = "Downloads";
    showDownloads();
  } else if (reading) {
    heading.textContent = state.chapter.label;
    pageCount = 0;
    currentPage = 0;
    updateControls();
    openChapter();
  } else {
    heading.textContent = state.manga.title;
    updateLibraryButton(state.manga);
    list(0);
  }
}

function navigate(state) {
  history.pushState(state, "");
  show(state);
}

function makeResult(entry, state) {
  const row = document.createElement("li");
  const button = document.createElement("button");
  button.type = "button";
  if (state.kind === "search" || state.kind === "library") {
    button.textContent = entry.title;
    button.onclick = () => navigate({ kind: "chapters", manga: entry });
  } else {
    row.className = "chapter-row";
    const labels = state.kind === "downloads" ? [state.manga.title, entry.label] : [entry.label];
    if (entry.title) labels.push(entry.title);
    button.textContent = labels.join(" · ");
    const saved = savedProgress();
    const page = saved.chapters[entry.id];
    const read = saved.finished?.[entry.id];
    if (read || Number.isInteger(page)) {
      const progress = document.createElement("small");
      progress.textContent = read ? "Read" : `Resume at page ${page + 1}`;
      button.append(progress);
    }
    button.onclick = () => navigate({ kind: "reader", manga: state.manga, chapter: entry });
    row.append(button);
    const download = document.createElement("button");
    download.type = "button";
    downloadButtons.set(entry.id, { button: download, manga: state.manga, chapter: entry });
    updateDownloadButton(entry.id);
    row.append(download);
    return row;
  }
  row.append(button);
  return row;
}

async function list(offset) {
  const token = ++requestId;
  const state = view;
  const searching = state.kind === "search";
  more.hidden = true;
  setStatus(searching ? "Searching MangaDex…" : "Loading chapters…");
  try {
    if (!searching) await downloadsReady;
    if (token !== requestId) return;
    const response = searching
      ? await invoke("search", { title: state.query, offset })
      : await invoke("chapters", { mangaId: state.manga.id, offset });
    if (token !== requestId) return;
    if (searching) results.append(...response.entries.map(entry => makeResult(entry, state)));
    else appendChapters(response.entries, state);
    if (response.next !== null) {
      more.hidden = false;
      more.onclick = () => list(response.next);
    }
    const empty = searching ? "No matching manga found." : "No readable English chapters found.";
    setStatus(!results.children.length && response.next === null ? empty : "");
  } catch (error) {
    if (token !== requestId) return;
    if (!searching && offset === 0) {
      const available = [...downloads.values()].filter(download => download.manga.id === state.manga.id);
      appendChapters(available.map(download => download.chapter), state);
      if (available.length) {
        setStatus("Could not load MangaDex. Showing downloaded chapters.", () => list(offset));
        return;
      }
    }
    setStatus(message(error), () => list(offset));
  }
}

function appendChapters(entries, state) {
  for (const entry of entries) {
    if (listedChapters.has(entry.id)) continue;
    listedChapters.add(entry.id);
    results.append(makeResult(entry, state));
  }
}

async function refreshDownloads() {
  try {
    const available = await invoke("list_downloads");
    downloads.clear();
    for (const download of available) downloads.set(download.chapter.id, download);
    downloadsError = undefined;
  } catch (error) {
    downloadsError = message(error);
  }
}

async function showDownloads() {
  const token = requestId;
  setStatus("Loading downloads…");
  await downloadsReady;
  if (token !== requestId) return;
  if (downloadsError) {
    setStatus(downloadsError, () => {
      downloadsReady = refreshDownloads();
      showDownloads();
    });
    return;
  }
  const available = [...downloads.values()].sort((a, b) =>
    a.manga.title.localeCompare(b.manga.title) ||
    a.chapter.label.localeCompare(b.chapter.label, undefined, { numeric: true }));
  results.replaceChildren();
  downloadButtons.clear();
  for (const { manga, chapter } of available) {
    results.append(makeResult(chapter, { kind: "downloads", manga }));
  }
  setStatus(available.length ? "" : "Downloaded chapters will appear here.");
}

function updateDownloadButton(id) {
  const control = downloadButtons.get(id);
  if (!control) return;
  const { button, manga, chapter } = control;
  const active = transfers.get(id);
  const downloaded = downloads.has(id);
  const label = downloaded ? "Delete download" : "Download";
  button.textContent = active || (downloaded ? "Delete" : "Download");
  button.setAttribute("aria-label", `${active || label}: ${manga.title}, ${chapter.label}`);
  button.disabled = Boolean(active);
  button.onclick = downloaded ? () => removeDownload(id) : () => queueDownload(manga, chapter);
}

function setDownloadStatus(text = "") {
  downloadStatus.textContent = text;
  downloadStatus.hidden = !text;
}

function queueDownload(manga, chapter) {
  const id = chapter.id;
  if (downloads.has(id) || transfers.has(id)) return;
  transfers.set(id, "Queued");
  updateDownloadButton(id);
  downloadQueue = downloadQueue.then(async () => {
    const label = `${manga.title} · ${chapter.label}`;
    transfers.set(id, "Downloading…");
    updateDownloadButton(id);
    setDownloadStatus(`Downloading ${label}…`);
    try {
      const progress = new window.__TAURI__.core.Channel();
      progress.onmessage = ([done, total]) => {
        if (!transfers.has(id)) return;
        transfers.set(id, `${done}/${total}`);
        updateDownloadButton(id);
        setDownloadStatus(`Downloading ${label}: ${done} of ${total} pages.`);
      };
      const download = await invoke("download_chapter", { manga, chapter, progress });
      downloads.set(id, download);
      setDownloadStatus(`Downloaded ${label}.`);
      if (view.kind === "downloads") showDownloads();
    } catch (error) {
      setDownloadStatus(`Could not download ${label}. ${message(error)}`);
    } finally {
      transfers.delete(id);
      updateDownloadButton(id);
    }
  });
}

async function removeDownload(id) {
  const download = downloads.get(id);
  if (!download || transfers.has(id)) return;
  transfers.set(id, "Deleting…");
  updateDownloadButton(id);
  try {
    await invoke("remove_download", { chapterId: id });
    downloads.delete(id);
    setDownloadStatus(`Deleted ${download.manga.title} · ${download.chapter.label} download.`);
    if (view.kind === "downloads") showDownloads();
  } catch (error) {
    setDownloadStatus(message(error));
  } finally {
    transfers.delete(id);
    updateDownloadButton(id);
  }
}

function message(error) {
  return typeof error === "string" ? error : error.message || "Something went wrong. Try again.";
}

async function openChapter(page) {
  const token = ++requestId;
  const { chapter } = view;
  loading = true;
  updateControls();
  setStatus("Opening chapter…");
  try {
    const count = await invoke("open_chapter", { chapterId: chapter.id });
    if (token !== requestId) return;
    pageCount = count;
    const saved = page ?? savedProgress().chapters[chapter.id];
    const target = Number.isInteger(saved) ? Math.max(0, Math.min(saved, count - 1)) : 0;
    loadPage(target);
  } catch (error) {
    if (token !== requestId) return;
    loading = false;
    updateControls();
    setStatus(message(error), () => openChapter(page));
  }
}

function updateControls() {
  previous.disabled = loading || currentPage <= 0;
  next.disabled = loading || currentPage + 1 >= pageCount;
  byId("page-number").textContent = pageCount ? `${currentPage + 1} / ${pageCount}` : "";
}

async function loadPage(page) {
  const token = ++requestId;
  const { manga, chapter } = view;
  loading = true;
  updateControls();
  setStatus("Loading page…");
  let url;
  try {
    const bytes = await invoke("page_image", { chapterId: chapter.id, page });
    if (token !== requestId) return;
    url = URL.createObjectURL(new Blob([bytes]));
    const decoded = new Image();
    decoded.src = url;
    await decoded.decode();
    if (token !== requestId) return;
    releaseImage();
    imageUrl = url;
    image.src = imageUrl;
    image.alt = `Page ${page + 1}`;
    currentPage = page;
    window.scrollTo(0, 0);
    setStatus();
    storeProgress(manga, chapter, page);
  } catch (error) {
    if (token === requestId) setStatus(message(error), () => openChapter(page));
  } finally {
    if (url && url !== imageUrl) URL.revokeObjectURL(url);
    if (token === requestId) {
      loading = false;
      updateControls();
    }
  }
}

byId("search-form").addEventListener("submit", event => {
  event.preventDefault();
  const query = title.value.trim();
  browseQuery = query;
  history.replaceState({ kind: "search", query }, "");
  show(history.state);
});
for (const tab of tabs.children) {
  tab.onclick = () => {
    const kind = tab.dataset.view;
    if (kind === view.kind) return;
    const state = kind === "search" ? { kind, query: browseQuery } : { kind };
    history.replaceState(state, "");
    show(state);
  };
}
back.onclick = () => history.back();
previous.onclick = () => loadPage(currentPage - 1);
next.onclick = () => loadPage(currentPage + 1);
window.addEventListener("popstate", event => show(event.state || { kind: "search", query: "" }));

downloadsReady = refreshDownloads();
history.replaceState(view, "");
show(view);
