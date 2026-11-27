'use strict';
/* =====================================================================
   Режиссёр промо-ролика Proryv Clean (по образцу ролика Proryv):
   камера, курсор, титры, сценарий и звук из sfx.js.
   ?rec=1 — записать ролик (вкладка снимает сама себя), без него — просто проиграть.
   ===================================================================== */
const $ = (s) => document.querySelector(s);
const W = 1920, H = 1080, AW = 1060, AH = 700;
const win = $('#win'), frame = $('#app'), cur = $('#cursor');
frame.src = '/index.html';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const clamp = (v, a, b) => Math.min(Math.max(v, a), b);

/* Волны на фоне — как в установщике */
(function () {
  let d = '';
  for (let i = 0; i < 30; i++) {
    const o = i * 6;
    d += `<path d="M-20 ${230 + o * 0.4} C 120 ${140 + o}, 250 ${330 - o * 0.6}, 560 ${110 + o * 1.1}" stroke-opacity="${(0.025 + i * 0.004).toFixed(3)}"/>`;
  }
  $('#waves').innerHTML = d;
})();

/* ---------- Таймкоды для звука ---------- */
const CUES = [];
let T0 = performance.now();
const now = () => (performance.now() - T0) / 1000;
function cue(id, what, sound) { CUES.push({ t: +now().toFixed(3), id, what, sound }); SFX.play(id); }

/* ---------- Приложение внутри рамки ---------- */
const doc = () => frame.contentDocument;
const q = (s) => doc().querySelector(s);
const app = () => frame.contentWindow;

/* ---------- Камера ---------- */
let cam = { s: 1.3, tx: 0, ty: 0 };
function setCam(s, tx, ty, ms = 1100) {
  cam = { s, tx, ty };
  win.style.transitionDuration = `${ms}ms, 800ms`;
  win.style.transform = `translate(${tx}px, ${ty}px) scale(${s})`;
  if (anchor) placeCursor(toStage(anchor.x, anchor.y), ms);
}
function overview(ms) { const s = 1.3; setCam(s, (W - AW * s) / 2, (H - AH * s) / 2, ms); }
function rectOf(el) { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; }
function focus(el, s = 1.8, ms) {
  const r = rectOf(el), cx = r.x + r.w / 2, cy = r.y + r.h / 2;
  let tx = W / 2 - s * cx, ty = H / 2 - s * cy;
  tx = AW * s > W ? clamp(tx, W - AW * s, 0) : (W - AW * s) / 2;
  ty = AH * s > H ? clamp(ty, H - AH * s, 0) : (H - AH * s) / 2;
  setCam(s, tx, ty, ms);
}
const toStage = (x, y) => ({ x: cam.tx + cam.s * x, y: cam.ty + cam.s * y });

/* ---------- Курсор ---------- */
let cpos = { x: W / 2, y: H / 2 + 120 }, anchor = null;
function placeCursor(p, ms) {
  cur.style.transitionDuration = ms + 'ms';
  cur.style.transform = `translate(${p.x - 6}px, ${p.y - 3}px)`;
  cpos = p;
}
async function moveTo(el, ox = 0.5, oy = 0.5) {
  const r = rectOf(el);
  anchor = { x: r.x + r.w * ox, y: r.y + r.h * oy };
  const p = toStage(anchor.x, anchor.y);
  const ms = clamp(Math.hypot(p.x - cpos.x, p.y - cpos.y) * 0.75, 380, 950);
  placeCursor(p, ms);
  await sleep(ms + 60);
}
async function click(el, what, opts = {}) {
  await moveTo(el, opts.ox, opts.oy);
  const rp = document.createElement('div');
  rp.className = 'ripple'; rp.style.left = cpos.x + 'px'; rp.style.top = cpos.y + 'px';
  document.body.appendChild(rp); setTimeout(() => rp.remove(), 700);
  cue(opts.id || 'click', what, opts.sound || 'Клик мыши (мягкий, UI)');
  el.click();
  await sleep(opts.after ?? 350);
}
async function typeText(input, text, what) {
  input.focus();
  input.value = '';
  cue('typing_start', `${what}: начало набора «${text}»`, 'Клавиатура: серия нажатий');
  for (const ch of text) {
    input.value += ch;
    SFX.key();
    await sleep(110 + Math.random() * 40);
  }
}

/* ---------- Титры ---------- */
async function caption(title, sub) {
  const c = $('#caption');
  if (c.classList.contains('on')) { c.classList.remove('on'); await sleep(450); }
  $('#cap-t').textContent = title; $('#cap-s').textContent = sub;
  c.classList.add('on');
  cue('caption_in', `Титр: «${title}»`, 'Мягкий свуш появления текста');
}
async function captionOff() { $('#caption').classList.remove('on'); cue('caption_out', 'Титр уходит', 'Тихий обратный свуш'); await sleep(400); }

/* ---------- Запись вкладки ---------- */
let rec = null, chunks = [], mime = '';
async function startRecording() {
  const screen = await navigator.mediaDevices.getDisplayMedia({
    video: { frameRate: 60, width: W, height: H }, audio: false, preferCurrentTab: true,
  });
  const stream = new MediaStream([...screen.getVideoTracks(), ...SFX.stream.getAudioTracks()]);
  mime = ['video/mp4;codecs=avc1.640028,mp4a.40.2', 'video/mp4', 'video/webm;codecs=vp9,opus'].find((m) => MediaRecorder.isTypeSupported(m));
  // ?vbr=2400 — битрейт видео в кбит/с (например, лёгкая версия для Discord).
  const vbr = Number(new URLSearchParams(location.search).get('vbr')) || 12_000;
  rec = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: vbr * 1000, audioBitsPerSecond: vbr < 12_000 ? 128_000 : 192_000 });
  rec.ondataavailable = (e) => e.data.size && chunks.push(e.data);
  const started = new Promise((r) => (rec.onstart = r));
  rec.start(1000);
  await started;
}
async function stopRecording() {
  const done = new Promise((r) => (rec.onstop = r));
  rec.stop();
  await done;
  rec.stream.getTracks().forEach((t) => t.stop());
  const blob = new Blob(chunks, { type: mime });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = 'proryv-clean-promo' + (new URLSearchParams(location.search).get('vbr') ? '-discord' : '') + (mime.startsWith('video/mp4') ? '.mp4' : '.webm');
  document.body.appendChild(a); a.click();
}

/* ---------- Сценарий ---------- */
async function play() {
  setCam(1.12, (W - AW * 1.12) / 2, (H - AH * 1.12) / 2 + 140, 0);
  await sleep(300);

  await SFX.init();
  if (new URLSearchParams(location.search).get('rec') === '1') await startRecording();
  T0 = performance.now();

  // 1. Заставка
  $('#intro').classList.add('on');
  cue('intro', 'Логотип и название появляются', 'Удар + блестящий «шиммер»');
  await sleep(2800);
  $('#intro').classList.remove('on');
  cue('intro_out', 'Заставка уходит', 'Свуш на уход');
  await sleep(400);

  // 2. Окно влетает
  win.style.opacity = 1; overview(1200);
  cue('window_in', 'Окно программы выезжает снизу и встаёт по центру', 'Плотный свуш с «бэйсом» в конце');
  await sleep(1300);
  cur.style.opacity = 1; placeCursor({ x: W / 2 + 260, y: H - 140 }, 0);

  // 3. Сканирование
  await caption('Сначала только смотрим', 'Сканирование ничего не удаляет');
  focus(q('.hero'), 1.7); await sleep(1100);
  const num = q('#bigNum');
  const mo = new MutationObserver(() => cue('row', `Процент сканирования: ${num.textContent}`, 'Короткий «блип» проверки'));
  mo.observe(num, { childList: true, characterData: true, subtree: true });
  await click(q('#btnMain'), 'Нажатие «Сканировать»', { id: 'power_click', sound: 'Тяжёлый клик кнопки' });
  cue('power_on', 'Пошло сканирование, проценты растут', 'Восходящий «вжух» + мягкий гул');
  await sleep(2100);
  mo.disconnect();
  cue('success', 'Итог: «МОЖНО ОСВОБОДИТЬ» и размер', 'Успех: светлый аккорд / чайм');
  await sleep(1800);

  // 4. Защита .blend
  await caption('Ваши проекты не тронет', '.blend, .psd, .rbxl, видео и музыка защищены — даже в Temp');
  const shield = q('.shield');
  if (shield) { focus(shield, 2.1); cue('jump', 'Наезд на строку «Защищено: animation_v3.blend…»', 'Свуш + «дзынь» подсветки'); }
  await sleep(2800);

  // 5. Очистка
  await caption('Очистка в один клик', 'Всё удалённое сначала уходит в карантин');
  overview(900); await sleep(950);
  focus(q('.hero'), 1.6); await sleep(1000);
  await click(q('#btnMain'), 'Нажатие «Очистить»', { after: 500 });
  cue('toast', 'Окно подтверждения', 'Мягкий «поп»');
  focus(q('#modal .modal-box'), 1.8); await sleep(1300);
  await click(q('#mOk'), 'Подтверждение «Очистить»', { id: 'power_click', sound: 'Тяжёлый клик' });
  overview(900);
  cue('stats_tick', 'Идёт очистка по категориям', 'Тихие цифровые тики');
  await sleep(1400);
  cue('success', 'Итог: «УБРАНО В КАРАНТИН» и сколько освобождено', 'Успех: аккорд');
  focus(q('.hero'), 1.6); await sleep(2200);
  await captionOff();

  // 6. Карантин
  overview(900); await sleep(900);
  await click(q('.sidebar a[data-page="quarantine"]'), 'Переход в «Карантин»');
  await caption('Передумали? Вернём', 'Файлы возвращаются на место в один клик');
  focus(q('#qList'), 1.8); await sleep(1300);
  await click(q('[data-restore]'), 'Нажатие «Вернуть»', { after: 300 });
  cue('toast', 'Уведомление «Возвращено»', 'Мягкий «поп»');
  await sleep(2000);
  await captionOff();

  // 7. Свои форматы
  overview(900); await sleep(900);
  await click(q('.sidebar a[data-page="protect"]'), 'Переход в «Защита»');
  await caption('Защитите что угодно', 'Свои форматы и папки — в пару кликов');
  focus(q('#extChips').closest('.card'), 1.45); await sleep(1300);
  await click(q('#extInput'), 'Клик в поле расширения', { after: 150 });
  await typeText(q('#extInput'), 'spp', 'Поле расширения');
  await click(q('#extAdd'), 'Нажатие «Добавить»', { id: 'toggle_on', sound: 'Щелчок' });
  cue('jump', 'Появилась плашка .spp', 'Свуш + «дзынь»');
  await sleep(1800);
  await captionOff();

  // 8. Внешний вид
  overview(900); await sleep(900);
  await click(q('.sidebar a[data-page="settings"]'), 'Переход в «Настройки»');
  await caption('Под ваш стиль', 'Темы, акцентный цвет, картинка на фоне, Mica');
  focus(q('#swatches').closest('.row-item'), 1.8); await sleep(1100);
  for (const c of ['#a78bfa', '#f472b6', '#4ade80']) {
    await click(q(`#swatches [data-color="${c}"]`), `Акцентный цвет ${c}`, { id: 'toggle_on', sound: 'Щелчок', after: 650 });
  }
  overview(900); await sleep(700);
  const theme = q('select[data-setting="theme"]');
  await click(theme, 'Выбор темы', { after: 250 });
  theme.value = 'light'; theme.dispatchEvent(new Event('change', { bubbles: true }));
  cue('lang_switch', 'Интерфейс мгновенно становится светлым', 'Глитч + свуш');
  await sleep(1700);
  theme.value = 'dark'; theme.dispatchEvent(new Event('change', { bubbles: true }));
  cue('bar_redraw', 'Обратно тёмная тема', 'Короткий глитч');
  await sleep(1200);
  await captionOff();

  // 9. Финал
  cur.style.opacity = 0;
  setCam(1.0, (W - AW) / 2, (H - AH) / 2 + 60, 1000); win.style.opacity = 0;
  cue('window_out', 'Окно отъезжает и растворяется', 'Обратный свуш');
  await sleep(700);
  $('#outro').classList.add('on');
  cue('outro', 'Финальный экран: логотип, «Бесплатно навсегда · Открытый код», ссылки', 'Финальный удар + хвост');
  await sleep(4200);
  cue('end', 'Конец ролика', '—');

  if (rec) await stopRecording();
  window.PROMO_DONE = { cues: CUES, mime, length: now() };
}

frame.addEventListener('load', () => setTimeout(() => play().catch((e) => { window.PROMO_ERROR = String(e.stack || e); console.error(e); }), 600));
