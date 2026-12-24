"use strict";
/* ---------- Вкладка «Место»: просмотр и удаление выбранного в Корзину ---------- */

const KIND = {
  video: ["Видео", "#5b8def"], game: ["Данные игр", "#8f6fe8"], project: ["Проекты и 3D", "#e0719e"], archive: ["Архивы", "#d9923b"],
  disk: ["Образы дисков", "#b8733d"], app: ["Программы", "#4a9d8f"], image: ["Картинки", "#5fa85a"], audio: ["Музыка и звук", "#3fa3c4"],
  doc: ["Документы", "#a59a45"], other: ["Прочее", "#7c828c"],
};
const ICON_DIR = '<svg class="i" viewBox="0 0 24 24"><path d="M3 6h6l2 2h10v11H3z"/></svg>';
const ICON_FILE = '<svg class="i" viewBox="0 0 24 24"><path d="M6 3h8l4 4v14H6zM14 3v4h4"/></svg>';
const ICON_CARET = '<svg class="i" viewBox="0 0 24 24"><path d="M9 6l6 6-6 6"/></svg>';
const ICON_OPEN = '<svg class="i" viewBox="0 0 24 24"><path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"/></svg>';
const ICON_COPY = '<svg class="i" viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M4 16V4h12"/></svg>';

const sp = { drives: [], sum: null, busy: false, view: "tree", dirs: new Map(), open: new Set(), sel: 0, zoom: 0, tiles: [], paths: new Map(), pick: { files: new Map(), dups: new Map() } };
const spDate = (s) => (s ? new Date(s * 1000).toLocaleDateString(LOC) : "");
const kindName = (k) => `<span class="kd" style="background:${KIND[k][1]}"></span><span>${t(KIND[k][0])}</span>`;
const spFail = (e) => toast(t(String(e)));

async function loadSpace() {
  if (!sp.drives.length) sp.drives = await invoke("space_drives");
  renderDrives();
  if (!sp.sum || sp.busy) return;
  // Пока были на других вкладках, могли поменять защиту.
  if (sp.dups) await refreshLocks();
  setView(sp.view);
}

function renderDrives() {
  $("#spDrives").innerHTML = sp.drives.map((d) => {
    const used = d.total - d.free;
    return `<button class="drive ${sp.sum && sp.sum.root === d.root ? "on" : ""}" data-root="${esc(d.root)}" ${sp.busy ? "disabled" : ""}>
      <b>${esc(d.root.slice(0, 2))}</b>
      <span class="dr-text"><span class="dr-name">${esc(d.label || L("Диск", "Drive"))}</span><small>${L("свободно", "free:")} ${fmtS(d.free)} ${L("из", "of")} ${fmtS(d.total)}</small>
      <span class="bar"><i style="width:${(used / d.total) * 100}%"></i></span></span></button>`;
  }).join("");
  $("#spDrives").querySelectorAll("button").forEach((b) => (b.onclick = () => scanDrive(b.dataset.root)));
}

function spBusy(on, title) {
  sp.busy = on;
  $("#spWait").classList.toggle("hidden", !on);
  $("#spBody").classList.toggle("hidden", on || !sp.sum);
  $("#spEmpty").classList.toggle("hidden", on || !!sp.sum);
  if (on) {
    $("#spWaitTitle").textContent = title;
    $("#spWaitSub").textContent = "";
    $("#spWaitPath").textContent = "";
    $("#spWaitBar").style.width = "0";
    $("#spStop").disabled = false;
  }
  renderDrives();
}

/** Долгая операция с прогрессом и кнопкой «Остановить». */
async function spRun(title, cmd, args) {
  spBusy(true, title);
  const un = await listen("space-progress", ({ payload: p }) => {
    $("#spWaitSub").textContent = `${filesWord(p.files)} · ${fmtS(p.bytes)}`;
    $("#spWaitPath").textContent = p.current;
    if (p.total) $("#spWaitBar").style.width = Math.min(100, (p.bytes / p.total) * 100) + "%";
  });
  try {
    return await invoke(cmd, args);
  } catch (e) {
    spFail(e);
    return null;
  } finally {
    if (un) un();
    spBusy(false);
  }
}
$("#spStop").onclick = () => { $("#spStop").disabled = true; invoke("space_cancel"); };

async function scanDrive(root) {
  if (sp.busy) return;
  // Старое дерево в программе уже освобождается — номера из него больше не годятся.
  sp.sum = null;
  sp.dirs.clear(); sp.open.clear(); sp.paths.clear();
  sp.sel = sp.zoom = 0; sp.dups = null;
  sp.pick.files.clear(); sp.pick.dups.clear();
  const sum = await spRun(L("Смотрим диск ", "Scanning drive ") + root.slice(0, 2), "space_scan", { root });
  if (!sum) return;
  sp.sum = sum;
  spBusy(false);
  try {
    await openDir(0);
  } catch (e) { spFail(e); }
  setView(sp.view);
}

function renderSpace() {
  const s = sp.sum;
  $("#spTotal").textContent = `${fmtS(s.bytes)} · ${filesWord(s.files)}`
    + (s.denied ? L(` · нет доступа к папкам: ${s.denied}`, ` · no access to folders: ${s.denied}`) : "");
  $("#spKinds").innerHTML = s.kinds.map((k) => `<button class="kind" data-kind="${k.kind}">
    ${kindName(k.kind)}<em>${fmtS(k.bytes)}</em></button>`).join("");
  $("#spKinds").querySelectorAll("button").forEach((b) => (b.onclick = () => { $("#spKind").value = b.dataset.kind; setView("files"); }));
  if (sp.view === "tree") { renderTree(); drawMap(); }
}

function setView(v) {
  sp.view = v;
  document.querySelectorAll("#spTabs button").forEach((b) => b.classList.toggle("on", b.dataset.v === v));
  for (const x of ["tree", "files", "dups"]) $("#spv-" + x).classList.toggle("hidden", x !== v);
  if (!sp.sum) return;
  renderSpace();
  if (v === "files") loadFiles();
  if (v === "dups") renderDups();
}
$("#spTabs").onclick = (e) => e.target.dataset.v && setView(e.target.dataset.v);

/* ---------- Дерево ---------- */
async function openDir(id) {
  if (!sp.dirs.has(id)) {
    const d = await invoke("space_dir", { id });
    sp.dirs.set(id, d);
    sp.paths.set(id, d.path);
    const base = d.path.replace(/\\$/, "");
    d.items.forEach((i) => sp.paths.set(i.id, base + "\\" + i.name));
  }
  sp.open.add(id);
}

const spActions = (id, dir) => `<span class="acts">
  <button data-act="reveal" data-id="${id}" title="${t("Показать в Проводнике")}">${ICON_OPEN}</button>
  <button data-act="copy" data-id="${id}" title="${t("Копировать путь")}">${ICON_COPY}</button>
  ${dir ? `<button data-act="protect" data-id="${id}" title="${t("Защитить папку от очистки")}">${ICON.shield}</button>` : ""}</span>`;

function treeRows(id, depth) {
  const d = sp.dirs.get(id);
  const pad = 8 + depth * 18;
  return d.items.map((i) => {
    const pct = d.bytes ? (i.bytes / d.bytes) * 100 : 0;
    const open = i.dir && sp.open.has(i.id);
    return `<div class="tr ${sp.sel === i.id ? "sel" : ""}" data-id="${i.id}" ${i.dir ? "data-dir" : ""}>
      <span class="c-name" style="padding-left:${pad}px"><i class="caret ${open ? "open" : ""}">${i.dir && !i.denied ? ICON_CARET : ""}</i>
        <i class="ft" ${i.dir ? "" : `style="color:${KIND[i.kind][1]}"`}>${i.dir ? ICON_DIR : ICON_FILE}</i><span class="nm">${esc(i.name)}</span>
        ${i.denied ? `<span class="badge caution">${t("нет доступа")}</span>` : ""}${spActions(i.id, i.dir)}</span>
      <span class="c-pct"><span class="bar"><i style="width:${pct}%"></i></span>${pct.toFixed(pct < 10 ? 1 : 0)}%</span>
      <span class="c-size">${fmtS(i.bytes)}</span>
      <span class="c-num">${i.dir ? i.files.toLocaleString(LOC) : ""}</span>
      <span class="c-date">${spDate(i.mtime)}</span></div>` + (open ? treeRows(i.id, depth + 1) : "");
  }).join("") + (d.rest ? `<div class="tr rest"><span class="c-name" style="padding-left:${pad + 18}px">${L("и ещё мелких", "and smaller items")}: ${d.rest.toLocaleString(LOC)}</span><span class="c-pct"></span><span class="c-size">${fmtS(d.rest_bytes)}</span></div>` : "");
}
function renderTree() {
  $("#spTree").innerHTML = treeRows(0, 0) || `<div class="empty">${t("Пусто")}</div>`;
}

async function spAct(act, id) {
  const path = sp.paths.get(id);
  if (act === "reveal") return invoke("space_reveal", { id }).catch(spFail);
  if (act === "copy") return navigator.clipboard.writeText(path).then(() => toast(t("Путь скопирован")), spFail);
  if (!settings.folders.includes(path)) { settings.folders.push(path); saveSoon(0); }
  toast(t("Папка защищена от очистки"));
}
$("#page-space").addEventListener("click", (e) => {
  const b = e.target.closest("[data-act]");
  if (!b) return;
  e.stopPropagation();
  spAct(b.dataset.act, Number(b.dataset.id));
}, true);

$("#spTree").onclick = async (e) => {
  const tr = e.target.closest("[data-id]");
  if (!tr) return;
  const id = Number(tr.dataset.id);
  sp.sel = id;
  if ("dir" in tr.dataset) {
    if (sp.open.has(id)) sp.open.delete(id);
    else {
      try { await openDir(id); } catch (err) { return spFail(err); }
      sp.zoom = id;
    }
  }
  renderTree();
  drawMap();
};

/** Раскрыть путь до файла и показать его в дереве. */
async function spShow(id) {
  let d = sp.dirs.get(id);
  // У файла своей папки нет: space_dir даёт по нему цепочку родителей.
  if (!d) d = await invoke("space_dir", { id });
  for (const [c] of d.crumbs.slice(0, -1)) await openDir(c);
  sp.sel = id;
  renderTree();
  const row = $(`#spTree [data-id="${id}"]`);
  if (row) row.scrollIntoView({ block: "center" });
}

/* ---------- Карта ---------- */
async function drawMap() {
  const c = $("#spMap"), w = c.clientWidth, h = c.clientHeight;
  if (!w || !h || !sp.sum) return;
  const z = sp.dirs.get(sp.zoom);
  $("#spCrumbs").innerHTML = z.crumbs.map(([id, n]) => `<button data-zoom="${id}">${esc(n)}</button>`).join("<i>›</i>");
  let tiles;
  try { tiles = await invoke("space_map", { id: sp.zoom, w, h }); } catch { return; }
  sp.tiles = tiles;
  const k = devicePixelRatio || 1;
  c.width = w * k; c.height = h * k;
  const g = c.getContext("2d");
  g.scale(k, k);
  g.font = "11px " + getComputedStyle(document.body).fontFamily;
  g.textBaseline = "top";
  for (const r of tiles) {
    const gap = Math.min(r.w, r.h) > 5 ? 1 : 0.25;
    g.fillStyle = KIND[r.kind][1];
    g.globalAlpha = r.dir ? 0.45 : 0.9;
    g.beginPath();
    g.roundRect(r.x, r.y, Math.max(0.5, r.w - gap), Math.max(0.5, r.h - gap), Math.min(4, r.w / 6, r.h / 6));
    g.fill();
    if (r.w > 64 && r.h > 34) {
      g.save();
      g.clip();
      g.globalAlpha = 1;
      g.fillStyle = "#fff";
      g.fillText(r.name, r.x + 6, r.y + 5);
      g.globalAlpha = 0.75;
      g.fillText(fmtS(r.bytes), r.x + 6, r.y + 18);
      g.restore();
    }
    if (r.id === sp.sel) {
      g.globalAlpha = 1;
      g.strokeStyle = "#fff";
      g.lineWidth = 2;
      g.strokeRect(r.x + 1, r.y + 1, r.w - 3, r.h - 3);
    }
  }
  g.globalAlpha = 1;
}
const tileAt = (e) => sp.tiles.find((r) => e.offsetX >= r.x && e.offsetX < r.x + r.w && e.offsetY >= r.y && e.offsetY < r.y + r.h);
$("#spMap").onmousemove = (e) => {
  const r = tileAt(e);
  $("#spMap").title = r ? `${r.name} — ${fmtS(r.bytes)}` : "";
};
$("#spMap").onclick = async (e) => {
  const r = tileAt(e);
  if (!r) return;
  try { await spShow(r.id); } catch (err) { return spFail(err); }
  drawMap();
};
$("#spCrumbs").onclick = (e) => {
  if (!e.target.dataset.zoom) return;
  sp.zoom = Number(e.target.dataset.zoom);
  drawMap();
};
let spResize;
addEventListener("resize", () => { clearTimeout(spResize); spResize = setTimeout(() => sp.view === "tree" && drawMap(), 150); });

/* ---------- Большие файлы ---------- */
const LOCKS = {
  protected: ["защищён", "Файл защищён настройками на вкладке «Защита»"],
  system: ["системный", "Системные файлы и папки программ не удаляем"],
  cloud: ["в облаке", "Файл в облаке: удалился бы и оттуда"],
};
function fileRows(rows, view) {
  rows.forEach((r) => sp.paths.set(r.item.id, r.path));
  return rows.map((r) => {
    const id = r.item.id, on = sp.pick[view].has(id), lock = LOCKS[r.lock];
    return `<label class="tr file ${on ? "picked" : ""}">${lock ? `<span class="nocheck" title="${t(lock[1])}">${ICON.shield}</span>`
      : `<input type="checkbox" data-pick="${id}" ${on ? "checked" : ""}><span class="check">${ICON.check}</span>`}
    <span class="c-name"><i class="ft" style="color:${KIND[r.item.kind][1]}">${ICON_FILE}</i>
    <span class="two"><span class="nm">${esc(r.item.name)}</span><small>${esc(r.path.slice(0, -r.item.name.length))}</small></span>
    ${lock ? `<span class="badge rec" title="${t(lock[1])}">${t(lock[0])}</span>` : ""}${spActions(id, false)}</span>
    <span class="c-size">${fmtS(r.item.bytes)}</span><span class="c-date">${spDate(r.item.mtime)}</span></label>`;
  }).join("");
}

/** Выбор живёт, только пока файл виден и не под замком. */
function syncPick(view, rows) {
  const pick = sp.pick[view], ok = new Map(rows.filter((r) => !r.lock).map((r) => [r.item.id, r]));
  for (const id of [...pick.keys()]) if (!ok.has(id)) pick.delete(id);
  sp.rows = { ...sp.rows, [view]: ok };
}
function renderPick(view) {
  const rows = [...sp.pick[view].values()], bar = $("#spBar-" + view);
  bar.classList.toggle("hidden", !rows.length);
  bar.querySelector("b").textContent = L("Выбрано: ", "Selected: ") + `${filesWord(rows.length)} · ${fmtS(rows.reduce((s, r) => s + r.item.bytes, 0))}`;
  bar.querySelector("small").textContent = "Файлы уйдут в Корзину Windows, оттуда их можно вернуть.";
}
for (const view of ["files", "dups"]) {
  const box = view === "files" ? "#spFiles" : "#spDups";
  $(box).addEventListener("change", (e) => {
    const id = Number(e.target.dataset.pick), pick = sp.pick[view];
    if (!e.target.checked) pick.delete(id);
    else {
      const g = view === "dups" && sp.dups.list.find((g) => g.files.some((f) => f.item.id === id));
      if (g && g.files.every((f) => f.item.id === id || pick.has(f.item.id))) {
        e.target.checked = false;
        return toast(t("Хотя бы одна копия должна остаться"));
      }
      pick.set(id, sp.rows[view].get(id));
    }
    e.target.closest(".tr").classList.toggle("picked", e.target.checked);
    renderPick(view);
  });
  const bar = $("#spBar-" + view);
  bar.querySelector("[data-unpick]").onclick = () => { sp.pick[view].clear(); view === "files" ? loadFiles() : renderDups(); };
  bar.querySelector("[data-remove]").onclick = () => removePicked(view);
}

async function removePicked(view) {
  const rows = [...sp.pick[view].values()], n = rows.length;
  const line = (path, note, cls = "") => `<div><span>${esc(path)}</span><em class="${cls}">${esc(note)}</em></div>`;
  const inApps = rows.filter((r) => /\\AppData\\/i.test(r.path)).length;
  const ok = await ask(
    L(`Отправить в Корзину ${filesWord(n)}?`, `Move ${filesWord(n)} to the Recycle Bin?`),
    L(`Всего ${fmtS(rows.reduce((s, r) => s + r.item.bytes, 0))}. Из Корзины файлы можно вернуть, а место освободится, когда вы её очистите.`, `${fmtS(rows.reduce((s, r) => s + r.item.bytes, 0))} in total. You can restore files from the Recycle Bin; space is freed once you empty it.`)
      + (view === "dups" ? L("\nВ каждой группе останется хотя бы одна копия.", "\nAt least one copy stays in every group.") : "")
      + (inApps ? L(`\nВнимание: ${filesWord(inApps)} из AppData — ими могут пользоваться программы.`, `\nNote: ${filesWord(inApps)} from AppData — programs may be using them.`) : ""),
    "В Корзину", true, "Отмена", rows.map((r) => line(r.path, fmtS(r.item.bytes))).join(""));
  if (!ok) return;
  const r = await spRun(L("Переносим в Корзину", "Moving to the Recycle Bin"), "space_remove", { ids: rows.map((r) => r.item.id), copies: view === "dups" });
  if (!r) return setView(view);
  await forgetFiles(r);
  setView(view);
  const done = r.files ? L(`В Корзине: ${filesWord(r.files)} · ${fmtS(r.bytes)}`, `In the Recycle Bin: ${filesWord(r.files)} · ${fmtS(r.bytes)}`) : "";
  if (!r.failed.length) return toast((r.stopped ? L("Остановлено. ", "Stopped. ") : "") + done);
  ask(L(`Осталось на месте: ${filesWord(r.failed.length)}`, `Left in place: ${filesWord(r.failed.length)}`),
    (done ? done + ".\n" : "") + t("Эти файлы не удалены:"), "Понятно", false, "", r.failed.map(([p, why]) => line(p, t(why), "why")).join(""));
}

/** Удалённого больше нет ни в дереве, ни в списках; номера остальных файлов прежние. */
async function forgetFiles(r) {
  const gone = new Set(r.gone);
  sp.sum = r.summary;
  for (const p of Object.values(sp.pick)) gone.forEach((id) => p.delete(id));
  if (gone.has(sp.sel)) sp.sel = 0;
  if (sp.dups) {
    for (const g of sp.dups.list) {
      const left = g.files.filter((f) => !gone.has(f.item.id));
      sp.dups.wasted -= g.bytes * (Math.max(1, g.files.length) - Math.max(1, left.length));
      if (g.files.length > 1 && left.length < 2) sp.dups.groups--;
      g.files = left;
    }
    sp.dups.list = sp.dups.list.filter((g) => g.files.length > 1);
  }
  const open = [...sp.open];
  sp.dirs.clear(); sp.open.clear();
  try { for (const id of open) await openDir(id); } catch (e) { spFail(e); }
  if (!sp.dirs.has(sp.zoom)) sp.zoom = 0;
}

async function refreshLocks() {
  const rows = sp.dups.list.flatMap((g) => g.files);
  try {
    const locks = await invoke("space_locks", { ids: rows.map((r) => r.item.id) });
    rows.forEach((r, i) => (r.lock = locks[i]));
  } catch (e) { spFail(e); }
}

let spReq = 0;
async function loadFiles() {
  const n = ++spReq;
  const filter = { query: $("#spQuery").value, min_bytes: Number($("#spMin").value), older_days: Number($("#spOld").value), kind: $("#spKind").value };
  let r;
  try { r = await invoke("space_files", { filter }); } catch (e) { return spFail(e); }
  if (n !== spReq) return; // пришёл ответ на старый запрос
  $("#spFilesSum").textContent = `${filesWord(r.total)} · ${fmtS(r.bytes)}`
    + (r.total > r.rows.length ? L(` · показаны ${r.rows.length} самых больших`, ` · showing the ${r.rows.length} largest`) : "");
  syncPick("files", r.rows);
  renderPick("files");
  $("#spFiles").innerHTML = fileRows(r.rows, "files") || `<div class="empty">${t("Ничего не нашлось")}</div>`;
}
$("#spKind").innerHTML = `<option value="">${t("Все типы")}</option>` + Object.entries(KIND).map(([k, v]) => `<option value="${k}">${t(v[0])}</option>`).join("");
for (const id of ["#spMin", "#spOld", "#spKind"]) $(id).onchange = loadFiles;
let spTyping;
$("#spQuery").oninput = () => { clearTimeout(spTyping); spTyping = setTimeout(loadFiles, 200); };

/* ---------- Дубликаты ---------- */
$("#spDupGo").onclick = async () => {
  const r = await spRun(L("Сравниваем файлы", "Comparing files"), "space_dups", { minBytes: Number($("#spDupMin").value) });
  if (r) { sp.dups = r; sp.pick.dups.clear(); }
  setView("dups");
};
/** Во всех группах оставить по одной копии: под замком, а если таких нет — самую старую. */
$("#spDupPick").onclick = () => {
  sp.pick.dups.clear();
  for (const g of sp.dups.list) {
    const free = g.files.filter((f) => !f.lock).sort((a, b) => a.item.mtime - b.item.mtime || a.path.length - b.path.length);
    if (free.length === g.files.length) free.shift();
    free.forEach((f) => sp.pick.dups.set(f.item.id, f));
  }
  renderDups();
};
function renderDups() {
  const d = sp.dups;
  syncPick("dups", d ? d.list.flatMap((g) => g.files) : []);
  renderPick("dups");
  $("#spDupPick").classList.toggle("hidden", !sp.rows.dups.size);
  $("#spDupSum").textContent = !d ? ""
    : (d.groups ? L(`Лишние копии занимают ${fmtS(d.wasted)} · групп: ${d.groups}`, `Extra copies take ${fmtS(d.wasted)} · groups: ${d.groups}`) : L("Одинаковых файлов не нашлось", "No identical files found"))
      + (d.skipped ? L(` · не прочитано: ${d.skipped}`, ` · unreadable: ${d.skipped}`) : "")
      + (d.groups > d.list.length ? L(` · показаны ${d.list.length}`, ` · showing ${d.list.length}`) : "");
  $("#spDups").innerHTML = !d ? "" : d.list.map((g) => `<div class="dup-head">${fmtS(g.bytes)} × ${g.files.length}<em>${L("лишнее", "extra")}: ${fmtS(g.bytes * (g.files.length - 1))}</em></div>${fileRows(g.files, "dups")}`).join("");
}
