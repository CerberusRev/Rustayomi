import { setupExtensions } from "./extensions.js";

const byId = id => document.getElementById(id);
const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
const progressKey = "rustayomi.progress";
const libraryKey = "rustayomi.library";

const status = byId("status");
const retry = byId("retry");
const results = byId("results");
const resume = byId("resume");
const previous = byId("previous");
const next = byId("next");
const image = byId("page-image");
const tabs = byId("home-tabs");
const libraryQuery = byId("library-query");

let view = { kind: savedLibrary().length ? "library" : "sources" };
let requestId = 0;
let pageCount = 0;
let currentPage = 0;
let imageUrl;
let downloads = [];

function readStorage(key, fallback) {
  try {
    return JSON.parse(localStorage.getItem(key)) || fallback;
  } catch {
    return fallback;
  }
}

function savedLibrary() {
  const library = readStorage(libraryKey, []);
  return Array.isArray(library) ? library : [];
}

function savedProgress() {
  return readStorage(progressKey, { chapters: {} });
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
    setStatus("Could not save your reading progress.");
  }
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

function cover(manga) {
  const artwork = document.createElement("span");
  const title = manga.title.trim();
  artwork.className = `cover cover-tone-${(title.codePointAt(0) || 0) % 4}`;
  artwork.setAttribute("aria-hidden", "true");
  const initial = document.createElement("span");
  initial.className = "cover-initial";
  initial.textContent = Array.from(title)[0] || "R";
  artwork.append(initial);
  return artwork;
}

function copyBlock(title, subtitle) {
  const copy = document.createElement("span");
  const heading = document.createElement("strong");
  heading.textContent = title;
  copy.append(heading);
  if (subtitle) {
    const label = document.createElement("small");
    label.textContent = subtitle;
    copy.append(label);
  }
  return copy;
}

function button(text, callback, className) {
  const control = document.createElement("button");
  control.type = "button";
  control.className = className;
  control.textContent = text;
  control.onclick = callback;
  return control;
}

function libraryRow(manga) {
  const row = document.createElement("li");
  const card = button("", () => navigate({ kind: "chapters", manga }), "manga-card");
  const title = document.createElement("span");
  title.className = "card-title";
  title.textContent = manga.title;
  card.append(cover(manga), title);
  row.append(card);
  return row;
}

function renderLibrary() {
  const library = savedLibrary().sort((a, b) => a.title.localeCompare(b.title));
  const filter = libraryQuery.value.trim().toLocaleLowerCase();
  const matches = library.filter(manga => manga.title.toLocaleLowerCase().includes(filter));
  byId("library-filter").hidden = !library.length;
  results.replaceChildren(...matches.map(libraryRow));
  if (!library.length) setStatus("Your library is empty.");
  else setStatus(matches.length ? "" : "No titles match your search.");
}

function renderResume() {
  const last = savedProgress().last;
  resume.hidden = !last || !downloads.some(item => item.chapter.id === last.chapter.id);
  if (resume.hidden) return;
  resume.replaceChildren(cover(last.manga), copyBlock(last.manga.title, "Continue reading"));
  resume.onclick = () => navigate({ kind: "reader", ...last });
}

function showManga(manga) {
  byId("manga-cover").replaceChildren(cover(manga));
  byId("manga-title").textContent = manga.title;
  byId("synopsis").hidden = !manga.description;
  byId("synopsis").open = false;
  byId("manga-description").textContent = manga.description || "";
  const save = byId("save-manga");
  save.textContent = "Remove from library";
  save.onclick = () => {
    try {
      localStorage.setItem(libraryKey, JSON.stringify(savedLibrary().filter(entry => entry.id !== manga.id)));
      history.back();
    } catch {
      setStatus("Could not update your library.");
    }
  };
}

function downloadRow({ manga, chapter }, showMangaTitle) {
  const row = document.createElement("li");
  row.className = "chapter-row";
  const open = button("", () => navigate({ kind: "reader", manga, chapter }), "chapter-open");
  if (showMangaTitle) open.append(cover(manga));
  const saved = savedProgress();
  const page = saved.chapters[chapter.id];
  const progress = saved.finished?.[chapter.id] ? "Read" : Number.isInteger(page) && `Page ${page + 1}`;
  const info = [showMangaTitle && chapter.label, chapter.title, progress].filter(Boolean);
  open.append(copyBlock(showMangaTitle ? manga.title : chapter.label, info.join(" · ")));
  const remove = button("Delete", async () => {
    remove.disabled = true;
    try {
      await invoke("remove_download", { chapterId: chapter.id });
      downloads = downloads.filter(item => item.chapter.id !== chapter.id);
      if (row.isConnected) renderDownloads();
    } catch (error) {
      setStatus(String(error));
      remove.disabled = false;
    }
  }, "chapter-action");
  remove.setAttribute("aria-label", `Delete download: ${manga.title}, ${chapter.label}`);
  row.append(open, remove);
  return row;
}

function renderDownloads() {
  const byTitle = view.kind === "chapters";
  const available = (byTitle ? downloads.filter(item => item.manga.id === view.manga.id) : [...downloads])
    .sort((a, b) => a.manga.title.localeCompare(b.manga.title) ||
      a.chapter.label.localeCompare(b.chapter.label, undefined, { numeric: true }));
  results.replaceChildren(...available.map(item => downloadRow(item, !byTitle)));
  setStatus(available.length ? "" : "No chapters are downloaded.");
  const start = byId("start-reading");
  start.hidden = !byTitle || !available.length;
  if (!start.hidden) {
    const last = savedProgress().last;
    const saved = available.find(item => item.chapter.id === last?.chapter.id);
    const first = saved || available[0];
    start.textContent = saved ? "Continue reading" : "Start reading";
    start.onclick = () => navigate({ kind: "reader", manga: first.manga, chapter: first.chapter });
  }
}

async function loadDownloads() {
  const token = requestId;
  try {
    const available = await invoke("list_downloads");
    if (token !== requestId) return;
    downloads = available;
    if (view.kind === "library") renderResume();
    else renderDownloads();
  } catch (error) {
    if (token === requestId) setStatus(String(error), loadDownloads);
  }
}

function show(state) {
  requestId++;
  releaseImage();
  setStatus();
  results.replaceChildren();
  view = state;
  document.body.dataset.view = state.kind;
  const reading = state.kind === "reader";
  const chapters = state.kind === "chapters";
  const library = state.kind === "library";
  const home = !reading && !chapters;
  byId("sources").hidden = state.kind !== "sources";
  byId("brand").hidden = !home;
  byId("back").hidden = home;
  byId("heading").hidden = chapters;
  byId("heading").textContent = reading ? state.chapter.label : {
    sources: "Sources", library: "Library", downloads: "Downloads",
  }[state.kind] || "";
  byId("reader").hidden = !reading;
  byId("manga-details").hidden = !chapters;
  byId("results-bar").hidden = !chapters;
  byId("results-heading").textContent = chapters ? "Downloaded chapters" : "";
  byId("library-filter").hidden = !library;
  byId("start-reading").hidden = true;
  resume.hidden = true;
  results.className = `results ${library ? "cover-grid" : "chapter-list"}`;
  tabs.hidden = !home;
  for (const tab of tabs.children) {
    if (tab.dataset.view === state.kind) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  }
  window.scrollTo(0, 0);
  if (reading) {
    pageCount = 0;
    currentPage = 0;
    openChapter();
  }
  if (library) renderLibrary();
  if (chapters) showManga(state.manga);
  if (library || chapters || state.kind === "downloads") loadDownloads();
}

function navigate(state) {
  history.pushState(state, "");
  show(state);
}

function updateControls(loading) {
  previous.disabled = loading || currentPage <= 0;
  next.disabled = loading || currentPage + 1 >= pageCount;
  byId("page-number").textContent = pageCount ? `${currentPage + 1} / ${pageCount}` : "";
  const progress = byId("reader-progress");
  progress.hidden = !pageCount;
  progress.max = pageCount || 1;
  progress.value = pageCount ? currentPage + 1 : 0;
}

async function openChapter() {
  const token = ++requestId;
  const { chapter } = view;
  updateControls(true);
  setStatus("Opening chapter…");
  try {
    const count = await invoke("open_chapter", { chapterId: chapter.id });
    if (token !== requestId) return;
    pageCount = count;
    const saved = savedProgress().chapters[chapter.id];
    loadPage(Number.isInteger(saved) ? Math.max(0, Math.min(saved, count - 1)) : 0);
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
    if (token === requestId) setStatus(String(error), () => loadPage(page));
  } finally {
    if (url && url !== imageUrl) URL.revokeObjectURL(url);
    if (token === requestId) updateControls(false);
  }
}

setupExtensions(invoke);
libraryQuery.addEventListener("input", renderLibrary);
for (const tab of tabs.children) {
  tab.onclick = () => {
    const kind = tab.dataset.view;
    if (kind === view.kind) return;
    const state = { kind };
    history.replaceState(state, "");
    show(state);
  };
}
byId("back").onclick = () => history.back();
previous.onclick = () => loadPage(currentPage - 1);
next.onclick = () => loadPage(currentPage + 1);
window.addEventListener("popstate", event => show(event.state || { kind: "sources" }));

history.replaceState(view, "");
show(view);
