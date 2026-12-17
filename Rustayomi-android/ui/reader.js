const byId = id => document.getElementById(id);
const progressKey = "rustayomi.progress";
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

let view = { kind: "search", query: "" };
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
  try {
    localStorage.setItem(progressKey, JSON.stringify(state));
  } catch {
    status.textContent = "This device could not save your reading progress.";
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

function clearScreen() {
  requestId++;
  loading = false;
  releaseImage();
  results.replaceChildren();
  more.hidden = true;
  setStatus();
  window.scrollTo(0, 0);
}

function show(state) {
  clearScreen();
  view = state;
  const searching = state.kind === "search";
  const reading = state.kind === "reader";
  byId("search").hidden = !searching;
  back.hidden = searching;
  reader.hidden = !reading;

  if (searching) {
    heading.textContent = "Rustayomi";
    title.value = state.query;
    const last = savedProgress().last;
    resume.hidden = !last;
    if (last) {
      resume.textContent = `Continue ${last.manga.title} · ${last.chapter.label}`;
      resume.onclick = () => {
        history.pushState({ kind: "chapters", manga: last.manga }, "");
        navigate({ kind: "reader", ...last });
      };
    }
    if (state.query) list(0);
  } else if (reading) {
    heading.textContent = state.chapter.label;
    pageCount = 0;
    currentPage = 0;
    updateControls();
    openChapter();
  } else {
    heading.textContent = state.manga.title;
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
  if (state.kind === "search") {
    button.textContent = entry.title;
    button.onclick = () => navigate({ kind: "chapters", manga: entry });
  } else {
    button.textContent = entry.title ? `${entry.label} · ${entry.title}` : entry.label;
    const page = savedProgress().chapters[entry.id];
    if (Number.isInteger(page)) {
      const progress = document.createElement("small");
      progress.textContent = `Resume at page ${page + 1}`;
      button.append(progress);
    }
    button.onclick = () => navigate({ kind: "reader", manga: state.manga, chapter: entry });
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
    const response = searching
      ? await invoke("search", { title: state.query, offset })
      : await invoke("chapters", { mangaId: state.manga.id, offset });
    if (token !== requestId) return;
    results.append(...response.entries.map(entry => makeResult(entry, state)));
    if (response.next !== null) {
      more.hidden = false;
      more.onclick = () => list(response.next);
    }
    const empty = searching ? "No matching manga found." : "No readable English chapters found.";
    setStatus(!results.children.length && response.next === null ? empty : "");
  } catch (error) {
    if (token === requestId) setStatus(message(error), () => list(offset));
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
  history.replaceState({ kind: "search", query }, "");
  show(history.state);
});
back.onclick = () => history.back();
previous.onclick = () => loadPage(currentPage - 1);
next.onclick = () => loadPage(currentPage + 1);
window.addEventListener("popstate", event => show(event.state || { kind: "search", query: "" }));

history.replaceState(view, "");
show(view);
