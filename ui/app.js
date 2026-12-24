"use strict";

const T = window.__TAURI__;
const invoke = T ? T.core.invoke : mockInvoke;
const MOCK_L = {};
const listen = T ? T.event.listen : async (name, f) => { (MOCK_L[name] ||= []).push(f); return () => (MOCK_L[name] = MOCK_L[name].filter((x) => x !== f)); };
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const ICON = {
  check: '<svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>',
  shield: '<svg class="i" viewBox="0 0 24 24"><path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/></svg>',
};

function fmt(b) {
  const u = L(["Б", "КБ", "МБ", "ГБ", "ТБ"], ["B", "KB", "MB", "GB", "TB"]);
  let i = 0;
  while (b >= 1024 && i < u.length - 1) { b /= 1024; i++; }
  return [b.toLocaleString(LOC, { maximumFractionDigits: b < 10 && i > 0 ? 1 : 0 }), u[i]];
}
const fmtS = (b) => fmt(b).join(" ");
const plural = (n, a, b, c) => { const m = n % 100, k = n % 10; return m > 10 && m < 20 ? c : k === 1 ? a : k > 1 && k < 5 ? b : c; };
const word = (n, a, b, c, en) => L(plural(n, a, b, c), en + (n === 1 ? "" : "s"));
const filesWord = (n) => `${n.toLocaleString(LOC)} ${word(n, "файл", "файла", "файлов", "file")}`;

function toast(text) {
  const t = $("#toast");
  t.textContent = text;
  t.classList.remove("hidden");
  clearTimeout(toast.t);
  toast.t = setTimeout(() => t.classList.add("hidden"), 2600);
}

/** `cancel: ""` — окно с одной кнопкой; `list` — готовые строки под текстом. */
function ask(title, text, ok = "Да", danger = false, cancel = "Отмена", list = "") {
  return new Promise((resolve) => {
    $("#mTitle").textContent = title;
    $("#mText").textContent = text;
    $("#mOk").textContent = ok;
    $("#mCancel").textContent = cancel;
    $("#mCancel").classList.toggle("hidden", !cancel);
    $("#mList").innerHTML = list;
    $("#mList").classList.toggle("hidden", !list);
    $("#mList").scrollTop = 0;
    $("#mOk").className = "btn " + (danger ? "danger" : "primary");
    $("#modal").classList.remove("hidden");
    const done = (v) => { $("#modal").classList.add("hidden"); resolve(v); };
    $("#mOk").onclick = () => done(true);
    $("#mCancel").onclick = () => done(false);
  });
}

/* ---------- Окно и навигация ---------- */
if (T) {
  const w = T.window.getCurrentWindow();
  $("#btnMin").onclick = () => w.minimize();
  $("#btnClose").onclick = () => w.close();
  T.app.getVersion().then((v) => ($("#ver").textContent = $("#aboutVer").textContent = "v" + v));
}

document.querySelectorAll(".sidebar a").forEach((a) => (a.onclick = () => show(a.dataset.page)));
function show(page) {
  document.querySelectorAll(".sidebar a").forEach((a) => a.classList.toggle("active", a.dataset.page === page));
  document.querySelectorAll(".page").forEach((p) => p.classList.toggle("active", p.id === "page-" + page));
  if (page === "quarantine") loadQuarantine();
  if (page === "history") loadHistory();
  if (page === "space") loadSpace();
  if (page === "protect") renderProtect();
  if (page === "tweaks") loadTweaks();
  if (page === "startup") loadStartup();
}

/* ---------- Волны и подсказки (как в установщике Proryv) ---------- */
(function waves() {
  let d = "";
  for (let i = 0; i < 28; i++) {
    const o = i * 5.5;
    d += `<path d="M-20 ${200 + o * 0.4} C 110 ${120 + o}, 230 ${300 - o * 0.6}, 540 ${90 + o * 1.1}" stroke-opacity="${(0.05 + i * 0.006).toFixed(3)}"/>`;
  }
  document.querySelectorAll(".waves").forEach((w) => (w.innerHTML = d));
})();

const TIPS = [
  "Файлы .blend, .psd, .fbx и другие проекты не удаляются никогда — даже из Temp.",
  "Удалённое сначала попадает в карантин: всё можно вернуть, пока не выйдет срок.",
  "Свежие файлы не трогаем — ими может пользоваться открытая программа.",
  "Никакой «чистки реестра»: она не ускоряет Windows, а только ломает программы.",
  "Бесплатно навсегда: без рекламы, телеметрии и платных версий. Открытый код.",
];
let tipIdx = 0;
$("#dots").innerHTML = TIPS.map(() => "<span></span>").join("");
function showTip() {
  const p = $("#tip");
  p.style.opacity = 0;
  setTimeout(() => {
    p.textContent = TIPS[tipIdx];
    p.style.opacity = 1;
    document.querySelectorAll("#dots span").forEach((s, i) => s.classList.toggle("on", i === tipIdx));
    tipIdx = (tipIdx + 1) % TIPS.length;
  }, 250);
}
showTip();
setInterval(showTip, 6000);

/* ---------- Очистка ---------- */
let cats = [];
let results = {};
const STOPPED = "Остановлено";
let state = "idle"; // idle | scanning | ready | cleaning | done
const sel = new Set();

function setBar(p) { $("#bar").style.width = p + "%"; }
function setBig(num, unit, label) {
  $("#bigNum").textContent = num;
  $("#bigUnit").textContent = unit;
  if (label) $("#stateLabel").textContent = label;
}
function selectedIds() { return [...sel].filter((id) => results[id] && results[id].bytes > 0); }
function selectedBytes() { return selectedIds().reduce((s, id) => s + results[id].bytes, 0); }
function selectedFiles() { return selectedIds().reduce((s, id) => s + results[id].files, 0); }

function rowHtml(c) {
  const r = results[c.id];
  let size;
  if (!c.available) size = '<span class="ri-size muted">не найдено</span>';
  else if (r) size = r.bytes ? `<span class="ri-size">${fmtS(r.bytes)}</span>` : '<span class="ri-size muted">чисто</span>';
  else if (state === "scanning") size = '<span class="spin"></span>';
  else size = '<span class="ri-size muted">—</span>';
  const shield = r && r.protected
    ? `<small class="shield">${ICON.shield}<span data-raw>${L("Защищено", "Protected")}: ${filesWord(r.protected)} — ${r.protected_examples.map(esc).join(", ")}${r.protected > r.protected_examples.length ? "…" : ""}</span></small>`
    : "";
  const on = sel.has(c.id) && c.available;
  return `<label class="row-item ${c.available ? "" : "off"}">
    <input type="checkbox" data-id="${c.id}" ${on ? "checked" : ""} ${c.available ? "" : "disabled"}>
    <span class="check">${ICON.check}</span>
    <div class="ri-text"><div>${esc(c.name)}</div><small>${esc(c.desc)}</small>${shield}</div>
    ${size}
  </label>`;
}

function renderGroups() {
  const groups = [...new Set(cats.map((c) => c.group))];
  $("#groups").innerHTML = groups
    .map((g) => `<h2>${esc(g)}</h2><div class="list">${cats.filter((c) => c.group === g).map(rowHtml).join("")}</div>`)
    .join("");
  $("#groups").querySelectorAll("input").forEach((inp) => {
    inp.onchange = () => {
      inp.checked ? sel.add(inp.dataset.id) : sel.delete(inp.dataset.id);
      updateTotal();
    };
  });
}

function updateTotal() {
  if (state !== "ready") return;
  const b = selectedBytes();
  const [n, u] = fmt(b);
  setBig(n, u, "МОЖНО ОСВОБОДИТЬ");
  $("#btnMain").textContent = b ? "Очистить" : "Нечего чистить";
  $("#btnMain").disabled = !b;
}

/** Пока идёт работа, вместо остальных кнопок — «Остановить». */
function showStop(on) {
  $("#btnMain").classList.toggle("hidden", on);
  $("#btnStop").classList.toggle("hidden", !on);
  $("#btnStop").disabled = false;
}
$("#btnStop").onclick = () => { $("#btnStop").disabled = true; invoke("cancel"); };

async function doScan() {
  state = "scanning";
  results = {};
  renderGroups();
  setBar(0);
  setBig("0", "%", "СКАНИРОВАНИЕ");
  $("#barSub").textContent = "Смотрим, что можно убрать…";
  $("#btnMain").disabled = true;
  $("#btnRescan").classList.add("hidden");
  showStop(true);
  const un = await listen("scan-progress", ({ payload: e }) => {
    const p = Math.round((e.done / e.total) * 100);
    setBig(String(p), "%");
    setBar(p);
    $("#barSub").textContent = L(`Проверено ${e.done} из ${e.total}`, `Checked ${e.done} of ${e.total}`) + ` · ${filesWord(e.files)} · ${fmtS(e.bytes)}`;
  });
  let failed = false;
  try {
    const res = await invoke("scan");
    res.forEach((r) => (results[r.id] = r));
  } catch (err) {
    failed = true;
    if (err !== STOPPED) toast(L("Ошибка сканирования: ", "Scan error: ") + t(String(err)));
  } finally {
    if (un) un();
    showStop(false);
  }
  if (failed) {
    state = "idle";
    renderGroups();
    setBar(0);
    setBig("0", "ГБ", "ГОТОВО К ПРОВЕРКЕ");
    $("#barSub").textContent = "Проверка не закончена — ничего не удалено.";
    $("#btnMain").textContent = "Сканировать";
    $("#btnMain").disabled = false;
    return;
  }
  state = "ready";
  renderGroups();
  setBar(100);
  const all = Object.values(results);
  const prot = all.reduce((s, r) => s + r.protected, 0);
  const files = all.reduce((s, r) => s + r.files, 0);
  $("#barSub").textContent = L("Найдено ", "Found ") + filesWord(files) + (prot ? L(` · защищено ${prot}`, ` · ${prot} protected`) : "");
  $("#btnMain").disabled = false;
  $("#btnRescan").classList.remove("hidden");
  updateTotal();
}

async function doClean() {
  const ids = selectedIds();
  const q = settings.quarantine_days;
  const how = settings.quarantine
    ? L(`Кеши удалятся сразу, а временные файлы уйдут в карантин — их можно вернуть в течение ${q} ${plural(q, "дня", "дней", "дней")}.`, `Caches are deleted right away; temporary files go to quarantine — you can restore them within ${q} days.`)
    : L("Карантин выключен — файлы удалятся сразу.", "Quarantine is off — files are deleted right away.");
  const ok = await ask(
    L(`Очистить ${fmtS(selectedBytes())}?`, `Clean ${fmtS(selectedBytes())}?`),
    `${filesWord(selectedFiles())} ${L("в", "in")} ${ids.length} ${L(plural(ids.length, "категории", "категориях", "категориях"), ids.length === 1 ? "category" : "categories")}.\n${how}\n${L("Защищённые файлы останутся на месте.", "Protected files stay where they are.")}`,
    "Очистить"
  );
  if (!ok) return;

  state = "cleaning";
  $("#btnMain").disabled = true;
  $("#btnRescan").classList.add("hidden");
  setBig("0", "%", "ОЧИСТКА");
  setBar(0);
  showStop(true);
  const all = selectedFiles();
  const un = await listen("clean-progress", ({ payload: e }) => {
    // Сколько файлов убрать, знаем из сканирования; 100% — только когда закончили все категории.
    const p = e.done === e.total ? 100 : Math.min(99, Math.floor((e.files / Math.max(1, all)) * 100));
    setBig(String(p), "%");
    setBar(p);
    $("#barSub").textContent = L(`${e.files.toLocaleString(LOC)} из ${filesWord(all)}`, `${e.files.toLocaleString(LOC)} of ${filesWord(all)}`) + ` · ${fmtS(e.bytes)}`;
  });
  let rep;
  try {
    rep = await invoke("clean", { ids });
  } catch (err) {
    toast(L("Ошибка очистки: ", "Cleaning error: ") + t(String(err)));
    state = "ready";
    updateTotal();
    $("#btnRescan").classList.remove("hidden");
    return;
  } finally {
    if (un) un();
    showStop(false);
  }
  state = "done";
  if (!rep.stopped) setBar(100);
  const [n, u] = fmt(rep.freed);
  setBig(n, u, rep.stopped ? "ОСТАНОВЛЕНО · ОСВОБОЖДЕНО" : "ОСВОБОЖДЕНО");
  $("#barSub").textContent =
    filesWord(rep.files) + (rep.failed ? L(` · пропущено ${rep.failed} (заняты программами или нет прав)`, ` · skipped ${rep.failed} (in use or no access)`) : "");
  // Карантин лежит на том же диске: пока он не стёрт, место не освобождается — говорим об этом прямо.
  if (rep.quarantined) {
    $("#barSub").insertAdjacentHTML("beforeend",
      ` · <span data-raw>${L(`ещё ${fmtS(rep.quarantined)} в карантине`, `${fmtS(rep.quarantined)} more in quarantine`)}</span> <button class="btn ghost sm" id="btnFreeNow">Освободить сейчас</button>`);
    $("#btnFreeNow").onclick = freeQuarantine;
  }
  ids.forEach((id) => delete results[id]);
  renderGroups();
  $("#btnMain").textContent = "Сканировать снова";
  $("#btnMain").disabled = false;
}

$("#btnMain").onclick = () => (state === "ready" ? doClean() : doScan());
$("#btnRescan").onclick = doScan;

/* ---------- Карантин ---------- */
async function freeQuarantine() {
  if (!(await ask("Стереть весь карантин?", "Место освободится сразу, но вернуть эти файлы будет нельзя.", "Стереть", true))) return;
  const freed = await invoke("quarantine_purge_all");
  toast(L(`Освобождено ${fmtS(freed)}`, `Freed ${fmtS(freed)}`));
  $("#btnFreeNow")?.remove();
  loadQuarantine();
}
$("#btnPurgeAll").onclick = freeQuarantine;

async function loadQuarantine() {
  const list = await invoke("quarantine_list");
  $("#btnPurgeAll").classList.toggle("hidden", !list.length);
  if (!list.length) {
    $("#qList").innerHTML = '<div class="empty">Карантин пуст</div>';
    return;
  }
  $("#qList").innerHTML = list
    .map((s) => `<div class="row-item">
      <div class="ri-text"><div>${new Date(s.id).toLocaleString(LOC, { dateStyle: "long", timeStyle: "short" })}</div>
      <small>${filesWord(s.files)} · ${fmtS(s.bytes)} · ${L("сотрётся", "erased on")} ${new Date(s.id + settings.quarantine_days * 864e5).toLocaleDateString(LOC)}</small></div>
      <button class="btn ghost sm" data-restore="${s.id}">Вернуть</button>
      <button class="btn danger sm" data-purge="${s.id}">Удалить навсегда</button>
    </div>`)
    .join("");
  $("#qList").querySelectorAll("[data-restore]").forEach((b) => (b.onclick = async () => {
    const [ok, failed] = await invoke("quarantine_restore", { id: Number(b.dataset.restore) });
    toast(L(`Возвращено: ${ok}`, `Restored: ${ok}`) + (failed ? L(` · не удалось: ${failed}`, ` · failed: ${failed}`) : ""));
    loadQuarantine();
  }));
  $("#qList").querySelectorAll("[data-purge]").forEach((b) => (b.onclick = async () => {
    if (!(await ask("Удалить навсегда?", "Эти файлы больше нельзя будет вернуть.", "Удалить", true))) return;
    await invoke("quarantine_purge", { id: Number(b.dataset.purge) });
    toast("Удалено");
    loadQuarantine();
  }));
}

/* ---------- История ---------- */
const HISTORY_KIND = { clean: L("Очистка", "Cleanup"), quarantine: "Карантин стёрт", bin: "Файлы с вкладки «Место» — в Корзину" };
async function loadHistory() {
  const h = await invoke("get_history");
  const [n, u] = fmt(h.total);
  $("#hiNum").textContent = n;
  $("#hiUnit").textContent = u;
  $("#hiSub").textContent = h.last_clean
    ? L("Последняя очистка: ", "Last cleanup: ") + new Date(h.last_clean).toLocaleDateString(LOC, { dateStyle: "long" })
    : L("Очисток ещё не было.", "No cleanups yet.");
  $("#hiList").innerHTML = h.entries.map((e) => {
    const rest = e.moved ? " · " + (e.kind === "bin" ? L(`${fmtS(e.moved)} в Корзине`, `${fmtS(e.moved)} in the Recycle Bin`) : L(`ещё ${fmtS(e.moved)} в карантине`, `${fmtS(e.moved)} more in quarantine`)) : "";
    return `<div class="row-item"><div class="ri-text"><div>${HISTORY_KIND[e.kind] || esc(e.kind)}</div>
      <small data-raw>${new Date(e.at).toLocaleString(LOC, { dateStyle: "long", timeStyle: "short" })} · ${filesWord(e.files)}${rest}</small></div>
      <span class="ri-size ${e.freed ? "" : "muted"}">${e.freed ? fmtS(e.freed) : "—"}</span></div>`;
  }).join("") || '<div class="empty">Здесь появятся ваши очистки</div>';
  if (h.count > h.entries.length) $("#hiList").insertAdjacentHTML("beforeend", `<div class="empty">${L(`Показаны последние ${h.entries.length} из ${h.count}`, `Showing the last ${h.entries.length} of ${h.count}`)}</div>`);
}

/* ---------- Настройки и внешний вид (как в Proryv) ---------- */
let settings = null;
const ACCENTS = ["#ffffff", "#7cc4e4", "#9fb4a3", "#a78bfa", "#f472b6", "#fb923c", "#facc15", "#4ade80", "#60a5fa"];
let lastBackdrop = null;

function contrastText(hex) {
  const n = parseInt(hex.slice(1), 16), r = n >> 16, g = (n >> 8) & 255, b = n & 255;
  return (r * 299 + g * 587 + b * 114) / 1000 > 140 ? "#111111" : "#ffffff";
}

function applyLook() {
  const s = settings;
  const body = document.body;
  // Белый акцент на светлой теме не виден — подменяем на почти чёрный.
  const acc = s.theme === "light" && s.accent.toLowerCase() === "#ffffff" ? "#1b1b1b" : s.accent;
  document.documentElement.style.setProperty("--accent", acc);
  document.documentElement.style.setProperty("--accent-fg", contrastText(acc));
  body.classList.toggle("no-anim", !s.animations);
  body.classList.remove("theme-light", "theme-black", "backdrop-mica", "backdrop-acrylic", "sim-backdrop");
  if (s.theme !== "dark") body.classList.add("theme-" + s.theme);
  if (s.backdrop !== "none") {
    body.classList.add("backdrop-" + s.backdrop);
    if (!T) body.classList.add("sim-backdrop");
  }
  if (T && s.backdrop !== lastBackdrop) invoke("set_backdrop", { backdrop: s.backdrop }).catch(() => {});
  lastBackdrop = s.backdrop;
  body.classList.toggle("has-bg", !!s.bg_image);
  body.style.setProperty("--bg-image", s.bg_image ? `url("${s.bg_image}")` : "none");
  body.style.setProperty("--bg-dim", String(s.bg_dim / 100));
  $("#bgDimRow").classList.toggle("hidden", !s.bg_image);
  $("#bgClear").classList.toggle("hidden", !s.bg_image);
  $("#bgDimVal").textContent = s.bg_dim + "%";
  document.querySelectorAll("#swatches button").forEach((b) => b.classList.toggle("sel", b.dataset.color === s.accent));
}

function syncControls() {
  document.querySelectorAll("[data-setting]").forEach((el) => {
    const v = settings[el.dataset.setting];
    if (el.type === "checkbox") el.checked = !!v;
    else el.value = v;
  });
  $("#remind").value = settings.remind_days;
  applyLook();
}

/** Язык применяется перезагрузкой окна — проще и без остатков старого текста. */
async function switchLang() {
  try { localStorage.setItem("lang", settings.language); } catch {}
  clearTimeout(saveTimer);
  await invoke("save_settings", { settings }).catch((e) => toast(String(e)));
  location.reload();
}

let saveTimer;
function saveSoon(delay = 400) {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => invoke("save_settings", { settings }).catch((e) => toast(L("Не удалось сохранить: ", "Could not save: ") + e)), delay);
}
function setSetting(key, value) {
  settings[key] = value;
  if (key === "language") return switchLang();
  syncControls();
  saveSoon();
}

document.addEventListener("change", (e) => {
  const el = e.target;
  if (!el.dataset || !el.dataset.setting) return;
  const v = el.type === "checkbox" ? el.checked : el.type === "range" || "num" in el.dataset ? Number(el.value) : el.value;
  setSetting(el.dataset.setting, v);
});
// Напоминание — это ещё и запись в автозагрузке, поэтому сначала она, потом настройка.
async function setRemind(days) {
  try {
    await invoke("remind_set", { days });
    setSetting("remind_days", days);
  } catch (e) {
    toast(t(String(e)));
    syncControls();
  }
}
$("#remind").onchange = (e) => setRemind(Number(e.target.value));
document.addEventListener("input", (e) => {
  if (e.target.type === "range" && e.target.dataset.setting) setSetting(e.target.dataset.setting, Number(e.target.value));
});

$("#swatches").innerHTML = ACCENTS.map((c) => `<button data-color="${c}" style="background:${c}" title="${c}"></button>`).join("");
$("#swatches").onclick = (e) => e.target.dataset.color && setSetting("accent", e.target.dataset.color);

$("#bgPick").onclick = () => $("#bgFile").click();
$("#bgClear").onclick = () => setSetting("bg_image", "");
$("#bgFile").onchange = (e) => {
  const f = e.target.files[0];
  if (!f) return;
  const url = URL.createObjectURL(f);
  const img = new Image();
  img.onload = () => {
    // Ужимаем до 1920 px, чтобы настройки не раздувались.
    const k = Math.min(1, 1920 / Math.max(img.width, img.height));
    const c = document.createElement("canvas");
    c.width = Math.round(img.width * k);
    c.height = Math.round(img.height * k);
    c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
    URL.revokeObjectURL(url);
    setSetting("bg_image", c.toDataURL("image/jpeg", 0.82));
  };
  img.onerror = () => toast("Не удалось открыть картинку");
  img.src = url;
  e.target.value = "";
};

$("#resetAll").onclick = async () => {
  if (!(await ask("Сбросить настройки?", "Тема, цвет, защищённые расширения и папки, параметры очистки вернутся к стандартным.", "Сбросить", true))) return;
  if (settings.remind_days) await setRemind(0);
  settings = { ...(await invoke("default_settings")), language: settings.language, check_updates: settings.check_updates };
  syncControls();
  renderProtect();
  saveSoon(0);
  toast("Настройки сброшены");
};

document.querySelectorAll("[data-discord]").forEach((b) => (b.onclick = () => (T ? invoke("open_link", { kind: "discord" }).catch((e) => toast(String(e))) : toast("Откроется Discord"))));

/* ---------- Защита ---------- */
function saveProtect() {
  saveSoon(0);
  renderProtect();
}
let protectGroups = [];
function renderProtect() {
  const on = new Set(settings.extensions);
  const chip = (e) => on.has(e)
    ? `<span class="chip">.${esc(e)}<button data-off="${esc(e)}" title="Не защищать">×</button></span>`
    : `<button class="chip off" data-on="${esc(e)}" title="Снова защищать">.${esc(e)} <b>+</b></button>`;
  const known = new Set(protectGroups.flatMap(([, ex]) => ex));
  const custom = settings.extensions.filter((e) => !known.has(e));
  const groups = [...protectGroups];
  if (custom.length) groups.push(["Свои", custom]);
  $("#extChips").innerHTML = groups
    .map(([name, ex]) => `<div class="chip-group"><div class="cg-name">${esc(name)}</div><div class="chips">${ex.map(chip).join("")}</div></div>`)
    .join("");
  $("#extChips").querySelectorAll("[data-off]").forEach((b) => (b.onclick = () => {
    settings.extensions = settings.extensions.filter((e) => e !== b.dataset.off);
    saveProtect();
  }));
  $("#extChips").querySelectorAll("[data-on]").forEach((b) => (b.onclick = () => {
    settings.extensions.push(b.dataset.on);
    saveProtect();
  }));
  $("#folderList").innerHTML = settings.folders.length
    ? settings.folders.map((f, i) => `<div class="folder"><span data-raw>${esc(f)}</span><button class="btn link sm" data-i="${i}">Убрать</button></div>`).join("")
    : '<small>Пока нет. Добавьте папки с проектами, которые нельзя трогать ни при каких условиях.</small>';
  $("#folderList").querySelectorAll("button").forEach((b) => (b.onclick = () => {
    settings.folders.splice(Number(b.dataset.i), 1);
    saveProtect();
  }));
}
$("#extAdd").onclick = () => {
  const v = $("#extInput").value.trim().replace(/^\.+/, "").toLowerCase();
  if (!/^[a-z0-9_-]{1,16}$/.test(v)) return toast("Введите расширение, например: ma");
  if (!settings.extensions.includes(v)) settings.extensions.push(v);
  $("#extInput").value = "";
  saveProtect();
};
$("#extInput").onkeydown = (e) => { if (e.key === "Enter") $("#extAdd").click(); };
$("#extReset").onclick = async () => { settings.extensions = await invoke("default_extensions"); saveProtect(); };
$("#folderAdd").onclick = () => {
  const v = $("#folderInput").value.trim().replace(/\//g, "\\");
  if (!/^[a-zA-Z]:[\\/]/.test(v)) return toast("Укажите полный путь, например D:\\Проекты");
  if (!settings.folders.includes(v)) settings.folders.push(v);
  $("#folderInput").value = "";
  saveProtect();
};
$("#folderInput").onkeydown = (e) => { if (e.key === "Enter") $("#folderAdd").click(); };

/* ---------- Старт ---------- */

/* ---------- Твики ---------- */
let tweaks = [];
const twWant = new Map(); // id -> желаемое состояние, если отличается от текущего

const ICON_BOLT = '<svg class="i" viewBox="0 0 24 24"><path d="M13 3L5 13h6l-1 8 8-10h-6z"/></svg>';
const ICON_INFO = '<svg class="i" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.5"/></svg>';
const ICON_LOCK = '<svg class="i tw-admin" viewBox="0 0 24 24"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>';

async function loadTweaks() {
  tweaks = await invoke("tweaks_list");
  twWant.clear();
  renderTweaks();
}

function twState(t) { return twWant.has(t.id) ? twWant.get(t.id) : t.on; }

function renderTweaks() {
  const groups = [...new Set(tweaks.map((t) => t.group))];
  $("#twGroups").innerHTML = groups.map((g) => `<h2>${esc(g)}</h2><div class="list">${tweaks.filter((t) => t.group === g).map((t) => `
    <label class="row-item ${twWant.has(t.id) ? "changed" : ""}">
      <div class="ri-text">
        <div class="ri-title">${esc(t.name)}
          <span class="badge ${t.risk}">${t.risk === "safe" ? "безопасно" : "осторожно"}</span>
          ${t.recommended ? '<span class="badge rec">рекомендуем</span>' : ""}
          ${t.admin ? `<span title="Нужны права администратора">${ICON_LOCK}</span>` : ""}
        </div>
        <small>${esc(t.desc)}</small>
        <small class="impact ${t.perf ? "perf" : ""}">${t.perf ? ICON_BOLT : ICON_INFO}${esc(t.impact)}</small>
      </div>
      <span class="switch"><input type="checkbox" data-tw="${t.id}" ${twState(t) ? "checked" : ""}><i></i></span>
    </label>`).join("")}</div>`).join("");
  $("#twGroups").querySelectorAll("input[data-tw]").forEach((inp) => {
    inp.onchange = () => setTweak(inp.dataset.tw, inp.checked);
  });
  updateTweakSummary();
}

function setTweak(id, v) {
  const t = tweaks.find((x) => x.id === id);
  v === t.on ? twWant.delete(id) : twWant.set(id, v);
  renderTweaks();
}

function updateTweakSummary() {
  const on = tweaks.filter(twState).length;
  $("#twNum").textContent = on;
  $("#twUnit").textContent = L("из ", "of ") + tweaks.length;
  $("#twBar").style.width = (tweaks.length ? (on / tweaks.length) * 100 : 0) + "%";
  $("#twLabel").textContent = twWant.size ? "ЕСТЬ НЕПРИМЕНЁННЫЕ ИЗМЕНЕНИЯ" : on ? "ТВИКОВ ПРИМЕНЕНО" : "ТВИКИ WINDOWS";
  const perf = tweaks.filter((t) => t.perf), perfOn = perf.filter(twState).length;
  $("#twSub").textContent = L(
    `Влияют на скорость: ${perfOn} из ${perf.length} (отмечены ⚡). Остальные — про приватность и удобство. Место на диске освобождает вкладка «Очистка».`,
    `Affect speed: ${perfOn} of ${perf.length} (marked ⚡). The rest are about privacy and convenience. To free disk space, use the Clean tab.`);
  const n = twWant.size;
  $("#twApply").classList.toggle("hidden", !n);
  $("#twPending").textContent = `${n} ${word(n, "изменение", "изменения", "изменений", "change")}`;
  const admin = [...twWant.keys()].some((id) => tweaks.find((t) => t.id === id).admin);
  $("#twAdmin").textContent = admin ? "Windows попросит права администратора — один раз на всё." : "Права администратора не нужны.";
  $("#twRp").closest(".ab-rp").classList.toggle("hidden", !admin);
}

$("#twRec").onclick = () => { tweaks.forEach((t) => t.recommended && !t.on ? twWant.set(t.id, true) : null); renderTweaks(); };
$("#twReset").onclick = () => { twWant.clear(); tweaks.forEach((t) => t.on && twWant.set(t.id, false)); renderTweaks(); };
$("#twCancel").onclick = () => { twWant.clear(); renderTweaks(); };
$("#twGo").onclick = async () => {
  const on = [...twWant].filter(([, v]) => v).map(([id]) => id);
  const off = [...twWant].filter(([, v]) => !v).map(([id]) => id);
  $("#twGo").disabled = true;
  try {
    tweaks = await invoke("tweaks_apply", { on, off, restorePoint: $("#twRp").checked });
    twWant.clear();
    renderTweaks();
    toast("Готово. Часть изменений заработает после перезапуска проводника или ПК.");
  } catch (e) {
    toast(String(e));
    await loadTweaks();
  } finally {
    $("#twGo").disabled = false;
  }
};

/* ---------- Автозагрузка ---------- */
let startup = [];

async function loadStartup() {
  startup = await invoke("startup_list").catch((e) => (toast(String(e)), []));
  renderStartup();
}

function renderStartup() {
  const on = startup.filter((s) => s.state === "on").length;
  $("#suNum").textContent = on;
  $("#suUnit").textContent = L("из ", "of ") + startup.length;
  $("#suBar").style.width = (startup.length ? (on / startup.length) * 100 : 0) + "%";
  if (!startup.length) {
    $("#suList").innerHTML = `<div class="row-item"><div class="ri-text"><div>Пусто</div><small>У вашей учётной записи нет программ в автозагрузке.</small></div></div>`;
    return;
  }
  $("#suList").innerHTML = startup.map((s) => `
    <label class="row-item">
      <div class="ri-text">
        <div class="ri-title"><span data-raw>${esc(s.name)}</span>
          ${s.source === "folder" ? '<span class="badge rec">ярлык</span>' : ""}
          ${s.missing ? '<span class="badge caution">файл не найден</span>' : ""}
          ${s.state === "unknown" ? '<span class="badge caution">состояние не распознано</span>' : ""}
        </div>
        <small class="mono" data-raw title="${esc(s.command)}">${esc(s.command)}</small>
      </div>
      ${s.state === "unknown" ? "" : `<span class="switch"><input type="checkbox" data-su="${esc(s.id)}" ${s.state === "on" ? "checked" : ""}><i></i></span>`}
    </label>`).join("");
  $("#suList").querySelectorAll("input[data-su]").forEach((inp) => (inp.onchange = () => setStartup(inp.dataset.su, inp.checked)));
  if (startup.some((s) => s.state === "unknown")) $("#suList").insertAdjacentHTML("beforeend", `<div class="row-item"><div class="ri-text"><small>У записей с пометкой «состояние не распознано» Windows хранит отметку в незнакомом виде. Их мы только показываем — переключить можно в Диспетчере задач.</small></div></div>`);
}

async function setStartup(id, on) {
  try {
    startup = await invoke("startup_set", { id, on });
  } catch (e) {
    toast(String(e));
    startup = await invoke("startup_list").catch(() => startup);
  }
  renderStartup();
}

/* ---------- Обновления ---------- */
let update = null;
function showUpdate(text) {
  $("#upText").textContent = text;
  $("#upBtn").textContent = update ? "Обновить" : "Проверить";
  $("#navUpdate").classList.toggle("hidden", !update);
  if (update) $("#navUpdateText").textContent = L("Версия ", "Version ") + update.version;
}
async function checkUpdate(quiet) {
  if (!quiet) showUpdate("Проверяем…");
  try {
    update = await invoke("update_check");
    if (update || !quiet) showUpdate(update ? L(`Доступна версия ${update.version} (${fmtS(update.size)})`, `Version ${update.version} is available (${fmtS(update.size)})`) : "Установлена последняя версия");
  } catch (e) {
    if (!quiet) showUpdate(String(e));
  }
}
async function installUpdate() {
  if (state === "cleaning" || sp.busy) return toast(L("Дождитесь конца очистки", "Wait until cleaning is finished"));
  const ok = await ask(L(`Обновить до ${update.version}?`, `Update to ${update.version}?`), L("Программа скачает установщик с GitHub, проверит его и перезапустится. Настройки и карантин сохранятся.", "The app will download the installer from GitHub, verify it and restart. Settings and quarantine are kept."), "Обновить", false, "Позже");
  if (!ok) return;
  $("#upBtn").disabled = true;
  showUpdate("Скачиваем…");
  try {
    await invoke("update_install");
  } catch (e) {
    showUpdate(String(e));
    toast(String(e));
  } finally {
    $("#upBtn").disabled = false;
  }
}
$("#upBtn").onclick = () => (update ? installUpdate() : checkUpdate(false));
$("#navUpdate").onclick = () => { show("about"); installUpdate(); };

async function startUpdates() {
  if (settings.check_updates === "ask") {
    const yes = await ask("Проверять обновления?", "При запуске Proryv Clean будет спрашивать у GitHub номер последней версии. Больше ничего не отправляется. Ставится обновление только по вашему нажатию.", "Проверять", false, "Нет");
    setSetting("check_updates", yes ? "on" : "off");
  }
  if (settings.check_updates === "on") checkUpdate(true);
}

(async function init() {
  settings = await invoke("get_settings");
  if (settings.language !== savedLang) {
    try { localStorage.setItem("lang", settings.language); } catch {}
    if (resolveLang(settings.language) !== LANG && localStorage.getItem("lang") === settings.language) return location.reload();
  }
  protectGroups = await invoke("protect_groups");
  syncControls();
  cats = await invoke("get_categories");
  cats.forEach((c) => c.default_on && c.available && sel.add(c.id));
  renderGroups();
  if (!(await invoke("is_admin"))) toast(L("Запущено без прав администратора — системные папки Windows будут пропущены", "Running without administrator rights — Windows system folders will be skipped"));
  if (settings.scan_on_start) doScan();
  startUpdates();
})();

/* ---------- Заглушка для просмотра в обычном браузере ---------- */
function mockInvoke(cmd, args) {
  const C = [
    ["temp", "Временные файлы Windows", "Система", true, 3.1e9, 3, "Папки Temp. Файлы младше суток пропускаем — ими могут пользоваться открытые программы."],
    ["crash", "Краш-дампы и отчёты об ошибках", "Система", true, 6.4e8, 0, "Снимки памяти упавших программ и очередь отчётов Windows Error Reporting."],
    ["drivers", "Остатки установщиков драйверов", "Игры и драйверы", true, 1.2e9, 0, "Распакованные установщики NVIDIA и AMD в корне системного диска."],
    ["shaders", "Кеш шейдеров", "Игры и драйверы", false, 4.8e9, 0, "DirectX / NVIDIA / AMD / Intel. Первый запуск игр после очистки может подтормаживать."],
    ["steam", "Логи и веб-кеш Steam", "Игры и драйверы", true, 2.1e8, 0, "Логи клиента, дампы и кеш встроенного браузера. Игры и сохранения не трогаются."],
    ["roblox", "Логи Roblox", "Игры и драйверы", true, 9.6e7, 0, "Логи клиента и Studio. Места (.rbxl) и модели не трогаются."],
    ["discord", "Кеш Discord", "Браузеры и мессенджеры", true, 7.7e8, 0, "Кеш картинок и кода. Переписка и настройки не трогаются."],
    ["browsers", "Кеш браузеров", "Браузеры и мессенджеры", true, 1.9e9, 0, "Chrome, Edge, Яндекс, Brave, Opera, Firefox. Пароли, история и вкладки остаются."],
    ["launcher", "Старые установщики Proryv Launcher", "Система", true, 5.1e7, 0, "Установщики утилит Proryv, которые лаунчер уже скачал и запустил. Сами программы не трогаются, а свежие и открытые файлы пропускаем."],
    ["dev", "Кеши пакетных менеджеров", "Разработка", false, 2.6e9, 0, "npm, pip, Yarn, Gradle, Cargo. Пакеты скачаются заново при следующей сборке."],
  ];
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const emit = (n, payload) => (MOCK_L[n] || []).forEach((f) => f({ payload }));
  const steps = async (n, count, ms, files = 1000, bytes = 1e9) => {
    mockInvoke.stop = false;
    for (let i = 1; i <= count; i++) {
      await wait(ms);
      if (mockInvoke.stop) return i / count;
      emit(n, { done: i, total: count, files: Math.round((files * i) / count), bytes: (bytes * i) / count, current: "C:\\" });
    }
    return 1;
  };
  const DEF = { extensions: ["blend", "fbx", "psd", "kra", "rbxl", "aep"], folders: [], quarantine: true, quarantine_days: 7, scan_on_start: false, remind_days: 0, theme: "dark", accent: "#ffffff", backdrop: "none", bg_image: "", bg_dim: 60, animations: true, language: savedLang, check_updates: "off" };
  mockInvoke.s ||= structuredClone(DEF);
  if (cmd === "default_settings") return Promise.resolve(structuredClone(DEF));
  if (cmd === "protect_groups") return Promise.resolve([["Blender и 3D", ["blend", "fbx", "obj", "glb"]], ["Roblox", ["rbxl", "rbxlx", "rbxm", "rbxmx"]], ["Видео и монтаж", ["mp4", "mov", "aep"]], ["Музыка и звук", ["mp3", "wav"]]]);
  switch (cmd) {
    case "get_categories":
      return Promise.resolve(C.map(([id, name, group, on, , , desc]) => ({ id, name, group, default_on: on, available: true, desc })));
    case "scan":
      return steps("scan-progress", C.length, 190, 16800, 1.5e10).then((k) => (k < 1 ? Promise.reject(STOPPED) : C.map(([id, , , , bytes, p]) => ({ id, bytes, files: Math.round(bytes / 9e5), protected: p, protected_examples: p ? ["animation_v3.blend", "rig_final.blend1", "autosave.blend"] : [], recent: 0 }))));
    case "clean": {
      const bytes = args.ids.reduce((s, id) => s + C.find((c) => c[0] === id)[4], 0), files = Math.round(bytes / 9e5);
      return steps("clean-progress", 20, 120, files, bytes).then((k) => ({ freed: bytes * k, files: Math.round(files * k), failed: 0, quarantined: 2.1e9 * k, stopped: k < 1 }));
    }
    case "cancel": case "space_cancel": mockInvoke.stop = true; return Promise.resolve();
    case "remind_set": return Promise.resolve();
    case "get_history": { const at = (d) => Date.now() - d * 864e5;
      return Promise.resolve({ total: 3.94e10, last_clean: at(3), count: 4, entries: [
        { at: at(1), kind: "bin", freed: 0, moved: 6.2e9, files: 3 }, { at: at(3), kind: "clean", freed: 7.6e9, moved: 2.1e9, files: 8120 },
        { at: at(12), kind: "quarantine", freed: 3.1e9, moved: 0, files: 2210 }, { at: at(40), kind: "clean", freed: 2.87e10, moved: 0, files: 21043 }] }); }
    case "is_admin": return Promise.resolve(true);
    case "quarantine_purge_all": return Promise.resolve(2.1e9);
    case "get_settings": return Promise.resolve(structuredClone(mockInvoke.s));
    case "save_settings": mockInvoke.s = args.settings; return Promise.resolve();
    case "default_extensions": return Promise.resolve(["blend", "fbx", "psd"]);
    case "quarantine_restore": mockInvoke.restored = true; return Promise.resolve([8120, 0]);
    case "quarantine_list": if (mockInvoke.restored) return Promise.resolve([]); return Promise.resolve([{ id: Date.now() - 864e5, files: 7120, bytes: 6.9e9 }]);
    case "tweaks_list": return Promise.resolve(mockInvoke.tw ||= [
      ["telemetry", "Телеметрия Windows", "Приватность", "safe", true, true, "Минимальный уровень сбора данных и отключение служб DiagTrack и dmwappushservice."],
      ["adid", "Рекламный идентификатор", "Приватность", "safe", true, true, "Приложения не смогут показывать рекламу по вашему профилю."],
      ["wer", "Отчёты об ошибках", "Приватность", "caution", false, true, "Windows перестанет отправлять отчёты о сбоях в Microsoft."],
      ["copilot", "Copilot", "Реклама и ИИ", "safe", true, false, "Отключает встроенного ассистента и убирает его кнопку с панели задач."],
      ["widgets", "Виджеты и новости", "Реклама и ИИ", "safe", false, true, "Убирает панель новостей и погоды, которая висит в фоне."],
      ["ext", "Показывать расширения файлов", "Удобство и игры", "safe", true, false, "Видно, где «фото.jpg», а где «фото.jpg.exe»."],
    ].map(([id, name, group, risk, recommended, admin, desc], i) => ({ id, name, group, risk, recommended, admin, desc, on: i === 5, perf: i === 0 || i === 4, impact: i === 0 || i === 4 ? "Меньше процессов в фоне" : "Только приватность, на скорость не влияет" })));
    case "tweaks_apply": mockInvoke.tw.forEach((t) => { if (args.on.includes(t.id)) t.on = true; if (args.off.includes(t.id)) t.on = false; }); return Promise.resolve(structuredClone(mockInvoke.tw));
    case "startup_list": return Promise.resolve(structuredClone(mockInvoke.su ||= [
      { id: "run:Discord", name: "Discord", source: "run", command: '"C:\\Users\\Иван\\AppData\\Local\\Discord\\Update.exe" --processStart Discord.exe', state: "on", missing: false },
      { id: "run:Steam", name: "Steam", source: "run", command: '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', state: "on", missing: false },
      { id: "run:RiotClient", name: "RiotClient", source: "run", command: '"C:\\Riot Games\\Riot Client\\RiotClientServices.exe"', state: "off", missing: false },
      { id: "run:OldTool", name: "OldTool", source: "run", command: '"C:\\Старое\\tool.exe" /tray', state: "on", missing: true },
      { id: "run:Odd", name: "Odd", source: "run", command: "odd.exe", state: "unknown", missing: false },
      { id: "folder:Заметки.lnk", name: "Заметки", source: "folder", command: "C:\\Users\\Иван\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Заметки.lnk", state: "on", missing: false },
    ]));
    case "startup_set": { const it = mockInvoke.su.find((s) => s.id === args.id); if (it.state === "unknown") return Promise.reject("Windows хранит состояние этой записи в незнакомом виде — не трогаем"); it.state = args.on ? "on" : "off"; return Promise.resolve(structuredClone(mockInvoke.su)); }
    case "update_check": return Promise.resolve({ version: "0.7.0", notes: "", size: 6.6e6 });
    case "space_drives": return Promise.resolve([{ root: "C:\\", label: L("Система", "System"), total: 5e11, free: 9e10 }, { root: "D:\\", label: L("Игры", "Games"), total: 1e12, free: 3.1e11 }]);
    case "space_scan": return steps("space-progress", 3, 300).then(() => ({ root: args.root, bytes: 4.1e11, files: 812345, denied: 12, kinds: [["game", 1.6e11], ["video", 9e10], ["app", 6e10], ["archive", 4e10], ["project", 3e10], ["other", 2e10], ["image", 1e10]].map(([kind, bytes]) => ({ kind, bytes, files: 1000 })) }));
    case "space_dir": { const b = args.id ? 1.8e11 : 4.1e11, N = args.id ? ["Baldurs Saga", "Night Racer", "pack.zip"] : ["Игры", "Users", "Windows", "video_final.mp4", "Настройки"];
      return Promise.resolve({ id: args.id, path: args.id ? "C:\\Игры" : "C:\\", bytes: b, crumbs: args.id ? [[0, "C:\\"], [args.id, "Игры"]] : [[0, "C:\\"]], rest: args.id ? 0 : 41, rest_bytes: 8e8,
        items: N.map((name, i) => ({ id: args.id * 10 + i + 1, name, dir: !/\.\w+$/.test(name), denied: name === "Настройки", bytes: b * [0.44, 0.28, 0.15, 0.08, 0][i], files: 1000 >> i, mtime: 1.79e9, kind: /mp4$/.test(name) ? "video" : /zip$/.test(name) ? "archive" : "" })) }); }
    case "space_map": { const K = Object.keys(KIND), out = []; for (let i = 0; i < 60; i++) out.push({ id: i + 1, x: (i % 12) * args.w / 12, y: Math.floor(i / 12) * args.h / 5, w: args.w / 12, h: args.h / 5, name: "file" + i, bytes: 1e9, dir: false, kind: K[i % K.length] }); return Promise.resolve(out); }
    case "space_files": case "space_dups": case "space_locks": case "space_remove": {
      const EN_PATH = { "Иван": "Ivan", "Игры": "Games", "Проекты": "Projects", "Ролик": "Clip", "Записи": "Records", "архив": "archive", "Образы": "Images", "Видео": "Videos", "Монтаж": "Editing" };
      const row = (id, ru, bytes, kind, lock = "") => { const path = L(ru, ru.replace(/[А-яё]+/g, (w) => EN_PATH[w])); return { path, lock, item: { id, name: path.split("\\").pop(), kind, bytes, mtime: 1.7e9 + (id % 100) * 4e6 } }; };
      const F = (mockInvoke.files ||= [
        row(101, "C:\\Users\\Иван\\Downloads\\ubuntu-24.04-desktop.iso", 6.1e9, "disk"), row(102, "D:\\Игры\\old-mod-pack.zip", 4.4e9, "archive"),
        row(103, "D:\\Проекты\\Ролик\\scene_final.blend", 3.2e9, "project", "protected"), row(104, "C:\\Program Files\\Night Racer\\data01.pak", 2.9e9, "game", "system"),
        row(105, "C:\\Users\\Иван\\AppData\\Local\\Models\\cache.bin", 2.2e9, "other"), row(106, "D:\\Записи\\OneDrive\\архив.7z", 1.5e9, "archive", "cloud")]);
      const G = (mockInvoke.groups ||= [
        [row(201, "D:\\Образы\\win11.iso", 5.8e9, "disk"), row(202, "C:\\Users\\Иван\\Downloads\\win11.iso", 5.8e9, "disk"), row(203, "C:\\Users\\Иван\\Downloads\\win11 (1).iso", 5.8e9, "disk")],
        [row(204, "D:\\Видео\\clip.mp4", 9e8, "video", "protected"), row(205, "D:\\Монтаж\\clip.mp4.bak", 9e8, "other")]]);
      if (cmd === "space_files") return Promise.resolve({ total: F.length, bytes: F.reduce((s, f) => s + f.item.bytes, 0), rows: structuredClone(F) });
      if (cmd === "space_dups") return steps("space-progress", 3, 250).then((k) => (k < 1 ? Promise.reject(STOPPED) : { wasted: G.reduce((s, g) => s + g[0].item.bytes * (g.length - 1), 0), groups: G.length, skipped: 2, list: G.map((g) => ({ bytes: g[0].item.bytes, files: structuredClone(g) })) }));
      const all = [...F, ...G.flat()], find = (id) => all.find((r) => r.item.id === id);
      if (cmd === "space_locks") return Promise.resolve(args.ids.map((id) => find(id)?.lock ?? ""));
      return steps("space-progress", 4, 200, args.ids.length).then(() => {
        const failed = args.ids.filter((id) => id === 105 || id === 101 && args.ids.length > 2).map((id) => [find(id).path, id === 105 ? "Занят другой программой или нет прав" : "Не помещается в Корзину: очистите её или увеличьте размер в её свойствах"]);
        const gone = args.ids.filter((id) => !failed.some(([p]) => p === find(id).path)), bytes = gone.reduce((s, id) => s + find(id).item.bytes, 0);
        mockInvoke.files = F.filter((r) => !gone.includes(r.item.id));
        mockInvoke.groups = G.map((g) => g.filter((r) => !gone.includes(r.item.id))).filter((g) => g.length > 1);
        return { files: gone.length, bytes, stopped: false, gone, failed, summary: { root: "C:\\", bytes: 4e11, files: 812340, denied: 12, kinds: [{ kind: "game", bytes: 1.6e11, files: 1000 }] } };
      });
    }
    default: return Promise.resolve([0, 0]);
  }
}
