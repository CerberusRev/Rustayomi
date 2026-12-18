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
const startReading = byId("start-reading");
const libraryQuery = byId("library-query");
const downloadStatus = byId("download-status");
const downloads = new Map();
const transfers = new Map();
const downloadButtons = new Map();
const listedChapters = new Set();
const coverCache = new Map();
const pendingCovers = new WeakMap();
const coverObserver = new IntersectionObserver(entries => {
  for (const { target, isIntersecting } of entries) {
    if (!isIntersecting) continue;
    coverObserver.unobserve(target);
    const manga = pendingCovers.get(target);
    pendingCovers.delete(target);
    if (manga) showCoverImage(target, manga);
  }
}, { rootMargin: "240px" });

let view = savedLibrary().length ? { kind: "library" } : { kind: "search", query: "" };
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
  saveManga.dataset.saved = String(saved);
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

function coverBlob(manga) {
  const cached = coverCache.get(manga.cover);
  if (cached) {
    coverCache.delete(manga.cover);
    coverCache.set(manga.cover, cached);
    return cached;
  }

  const request = invoke("cover_image", { mangaId: manga.id, cover: manga.cover })
    .then(bytes => new Blob([bytes]))
    .catch(error => {
      if (coverCache.get(manga.cover) === request) coverCache.delete(manga.cover);
      throw error;
    });
  coverCache.set(manga.cover, request);
  if (coverCache.size > 32) coverCache.delete(coverCache.keys().next().value);
  return request;
}

async function showCoverImage(cover, manga) {
  if (!cover.isConnected) return;
  let url;
  try {
    const blob = await coverBlob(manga);
    if (!cover.isConnected) return;
    url = URL.createObjectURL(blob);
    const artwork = new Image();
    artwork.alt = "";
    artwork.src = url;
    await artwork.decode();
    if (cover.isConnected) cover.append(artwork);
  } catch {
    // Leave the title's initial visible if its artwork is unavailable.
  } finally {
    if (url) URL.revokeObjectURL(url);
  }
}

function makeCover(manga, eager = false) {
  const cover = document.createElement("span");
  const title = manga.title.trim();
  cover.className = `cover cover-tone-${(title.codePointAt(0) || 0) % 4}`;
  cover.setAttribute("aria-hidden", "true");
  const initial = document.createElement("span");
  initial.className = "cover-initial";
  initial.textContent = Array.from(title)[0] || "R";
  cover.append(initial);
  if (manga.cover) {
    if (eager) queueMicrotask(() => showCoverImage(cover, manga));
    else {
      pendingCovers.set(cover, manga);
      coverObserver.observe(cover);
    }
  }
  return cover;
}

function showResume(last) {
  const copy = document.createElement("span");
  const label = document.createElement("small");
  label.textContent = "Continue reading";
  const title = document.createElement("strong");
  title.textContent = last.manga.title;
  const detail = document.createElement("span");
  detail.textContent = last.chapter.label;
  copy.append(label, title, detail);
  resume.replaceChildren(makeCover(last.manga, true), copy);
  resume.onclick = () => {
    history.pushState({ kind: "chapters", manga: last.manga }, "");
    navigate({ kind: "reader", ...last });
  };
}

function showManga(manga) {
  const statuses = { ongoing: "Ongoing", completed: "Completed", hiatus: "On hiatus", cancelled: "Cancelled" };
  byId("manga-cover").replaceChildren(makeCover(manga, true));
  byId("manga-title").textContent = manga.title;
  byId("manga-meta").textContent = ["MangaDex", statuses[manga.status]].filter(Boolean).join(" · ");
  byId("synopsis").hidden = !manga.description;
  byId("synopsis").open = false;
  byId("manga-description").textContent = manga.description || "";
  updateLibraryButton(manga);
}

function clearResults() {
  for (const cover of results.querySelectorAll(".cover")) coverObserver.unobserve(cover);
  results.replaceChildren();
}

function showLibrary() {
  const library = savedLibrary().sort((a, b) => a.title.localeCompare(b.title));
  const filter = libraryQuery.value.trim().toLocaleLowerCase();
  const matches = library.filter(manga => manga.title.toLocaleLowerCase().includes(filter));
  byId("library-filter").hidden = !library.length;
  clearResults();
  results.append(...matches.map(manga => makeResult(manga, view)));
  if (!library.length) setStatus("Add manga from Browse to build your library.");
  else setStatus(matches.length ? "" : "No titles match your search.");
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
  clearResults();
  downloadButtons.clear();
  listedChapters.clear();
  more.hidden = true;
  setStatus();
  window.scrollTo(0, 0);
}

function show(state) {
  clearScreen();
  view = state;
  document.body.dataset.view = state.kind;
  const searching = state.kind === "search";
  const reading = state.kind === "reader";
  const chapters = state.kind === "chapters";
  const home = !reading && !chapters;
  byId("search").hidden = !searching;
  byId("manga-details").hidden = !chapters;
  byId("library-filter").hidden = true;
  byId("brand").hidden = !home;
  byId("results-bar").hidden = !searching && !chapters;
  byId("reset-search").hidden = !searching || !state.query;
  heading.hidden = chapters;
  back.hidden = home;
  tabs.hidden = !home;
  for (const tab of tabs.children) {
    if (tab.dataset.view === state.kind) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  }
  reader.hidden = !reading;
  startReading.hidden = true;
  resume.hidden = true;
  results.className = `results ${searching || state.kind === "library" ? "cover-grid" : "chapter-list"}`;

  if (searching || state.kind === "library") {
    const last = savedProgress().last;
    resume.hidden = !last;
    if (last) showResume(last);
  }

  if (searching) {
    heading.textContent = "Browse";
    byId("results-heading").textContent = state.query ? "Search results" : "Popular on MangaDex";
    title.value = state.query;
    list(0);
  } else if (state.kind === "library") {
    heading.textContent = "Library";
    showLibrary();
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
    byId("results-heading").textContent = "Chapters";
    showManga(state.manga);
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
    button.className = "manga-card";
    const name = document.createElement("span");
    name.className = "card-title";
    name.textContent = entry.title;
    button.append(makeCover(entry), name);
    button.onclick = () => navigate({ kind: "chapters", manga: entry });
  } else {
    row.className = "chapter-row";
    button.className = "chapter-open";
    const offlineList = state.kind === "downloads";
    if (offlineList) button.append(makeCover(state.manga));
    const copy = document.createElement("span");
    const name = document.createElement("strong");
    name.textContent = offlineList ? state.manga.title : entry.label;
    copy.append(name);
    const saved = savedProgress();
    const page = saved.chapters[entry.id];
    const read = saved.finished?.[entry.id];
    const info = [offlineList && entry.label, entry.title, read ? "Read" : Number.isInteger(page) && `Page ${page + 1}`].filter(Boolean);
    if (info.length) {
      const progress = document.createElement("small");
      progress.textContent = info.join(" · ");
      copy.append(progress);
    }
    button.append(copy);
    button.onclick = () => navigate({ kind: "reader", manga: state.manga, chapter: entry });
    row.append(button);
    const download = document.createElement("button");
    download.type = "button";
    download.className = "chapter-action";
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
  setStatus(searching ? "Loading manga…" : "Loading chapters…");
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
    const empty = searching && !state.query ? "MangaDex returned no manga." :
      searching ? "No matching manga found." : "No readable English chapters found.";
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
  if (entries.length && startReading.hidden) {
    const last = savedProgress().last;
    const resumeChapter = last?.manga.id === state.manga.id && entries.find(entry => entry.id === last.chapter.id);
    const chapter = resumeChapter || entries[0];
    startReading.textContent = resumeChapter ? "Continue reading" : "Start reading";
    startReading.onclick = () => navigate({ kind: "reader", manga: state.manga, chapter });
    startReading.hidden = false;
  }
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
  clearResults();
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
  button.classList.toggle("downloaded", downloaded);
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
  const progress = byId("reader-progress");
  progress.hidden = !pageCount;
  progress.max = pageCount || 1;
  progress.value = pageCount ? currentPage + 1 : 0;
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

function browse(query) {
  browseQuery = query;
  history.replaceState({ kind: "search", query }, "");
  show(history.state);
}

byId("search-form").addEventListener("submit", event => {
  event.preventDefault();
  title.blur();
  browse(title.value.trim());
});
byId("reset-search").onclick = () => browse("");
libraryQuery.addEventListener("input", showLibrary);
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
