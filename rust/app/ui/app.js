const invoke = window.__TAURI__.core.invoke;
const listen = window.__TAURI__.event.listen;
const queue = [];
const logEl = document.getElementById("log");
const startBtn = document.getElementById("start");
const cancelBtn = document.getElementById("cancel");

function toast(text) {
  const el = document.getElementById("toast");
  el.textContent = text;
  el.classList.remove("hidden");
  setTimeout(() => el.classList.add("hidden"), 3200);
}

function showPage(name) {
  document.querySelectorAll(".page").forEach((page) => page.classList.add("hidden"));
  document.getElementById("page-" + name).classList.remove("hidden");
  document.querySelectorAll("nav button").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.page === name);
  });
  localStorage.setItem("plcpak-page", name);
}

function applyTheme(theme) {
  if (theme === "system") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", theme);
  localStorage.setItem("plcpak-theme", theme);
}

function renderQueue() {
  const root = document.getElementById("queue");
  root.innerHTML = "";
  queue.forEach((entry, index) => {
    const card = document.createElement("div");
    card.className = "card";
    const hash = entry.items.filter((item) => item.kind === "hash").length;
    const named = entry.items.filter((item) => item.kind === "nameOnly").length;
    card.innerHTML = `<h2>${entry.path}</h2><div class="meta">扫描 ${entry.scanned} 个文件，哈希匹配 ${hash}，仅名字 ${named}${entry.incomplete ? "，扫描未完成" : ""}</div>`;
    entry.items.forEach((item) => {
      const row = document.createElement("label");
      row.className = "item";
      const checked = item.kind === "hash" ? "checked" : "";
      const tag = item.kind === "hash" ? "哈希匹配" : "仅名字匹配";
      const cls = item.kind === "hash" ? "hash" : "name";
      row.innerHTML = `<input type="checkbox" data-index="${index}" data-rel="${item.rel}" ${checked}/> <span class="tag ${cls}">${tag}</span> <span>${item.isDir ? "[文件夹] " : ""}${item.rel}</span>`;
      card.appendChild(row);
    });
    const remove = document.createElement("button");
    remove.textContent = "移除";
    remove.onclick = () => {
      queue.splice(index, 1);
      renderQueue();
    };
    card.appendChild(remove);
    root.appendChild(card);
  });
  startBtn.disabled = queue.length === 0;
}

async function addPath(path) {
  if (!path || queue.some((entry) => entry.path === path)) return;
  try {
    const report = await invoke("scan_path", { path });
    queue.push(report);
    renderQueue();
  } catch (err) {
    toast(String(err));
  }
}

async function pickFolder() {
  const paths = await invoke("pick_folders");
  for (const path of paths || []) await addPath(path);
}

function checkedRels(index) {
  return [...document.querySelectorAll(`input[data-index="${index}"]:checked`)].map((el) => el.dataset.rel);
}

async function startRun() {
  startBtn.disabled = true;
  cancelBtn.disabled = false;
  logEl.textContent = "";
  const selected = queue.map((entry, index) => ({ path: entry.path, rels: checkedRels(index) }));
  try {
    const result = await invoke("run_job", {
      request: {
        paths: queue.map((entry) => entry.path),
        selected,
        format: document.getElementById("format").value,
        preset: document.getElementById("preset").value,
        compress: true,
      },
    });
    const ok = (result.paths || []).filter((item) => item.compressOk);
    if (ok.length) {
      const output = ok[0].compressOutput;
      if (output) toast("完成：" + output);
    } else if (result.exitCode !== 0) {
      toast("处理结束，有失败或取消");
    }
  } catch (err) {
    toast(String(err));
  } finally {
    cancelBtn.disabled = true;
    startBtn.disabled = queue.length === 0;
  }
}

async function loadSettings() {
  const config = await invoke("load_settings");
  const form = document.getElementById("settingsForm");
  for (const [key, value] of Object.entries(config)) {
    const field = form.elements.namedItem(key);
    if (!field) continue;
    if (field.type === "checkbox") field.checked = Boolean(value);
    else field.value = value;
  }
  document.getElementById("preset").value = String(config.Preset || "Balanced").toLowerCase();
}

async function saveSettings(event) {
  event.preventDefault();
  const current = await invoke("load_settings");
  const form = event.target;
  const next = { ...current };
  for (const field of form.elements) {
    if (!field.name) continue;
    next[field.name] = field.type === "checkbox" ? field.checked : field.type === "number" ? Number(field.value) : field.value;
  }
  await invoke("save_settings", { config: next });
  document.getElementById("settingsStatus").textContent = "已保存";
}

async function boot() {
  document.querySelectorAll("nav button").forEach((btn) => {
    btn.onclick = () => showPage(btn.dataset.page);
  });
  document.getElementById("pick").onclick = pickFolder;
  document.getElementById("start").onclick = startRun;
  document.getElementById("cancel").onclick = () => invoke("cancel_job");
  document.getElementById("settingsForm").onsubmit = saveSettings;
  const theme = localStorage.getItem("plcpak-theme") || "system";
  document.getElementById("theme").value = theme;
  applyTheme(theme);
  document.getElementById("theme").onchange = (event) => applyTheme(event.target.value);
  showPage(localStorage.getItem("plcpak-page") || "quick");

  const drop = document.getElementById("drop");
  drop.ondragover = (event) => { event.preventDefault(); drop.classList.add("over"); };
  drop.ondragleave = () => drop.classList.remove("over");
  drop.ondrop = (event) => event.preventDefault();

  await listen("tauri://drag-drop", async (event) => {
    const paths = event.payload.paths || [];
    for (const path of paths) await addPath(path);
  });
  await listen("job-log", (event) => {
    logEl.textContent += event.payload + "\n";
    logEl.scrollTop = logEl.scrollHeight;
  });
  await listen("job-progress", (event) => {
    const p = event.payload;
    document.querySelector("#bar span").style.width = (p.percent || 0) + "%";
    const rate = p.bytesPerSec ? `  ${(p.bytesPerSec / 1048576).toFixed(1)} MB/s` : "";
    const eta = p.etaSecs != null ? `  剩余 ${p.etaSecs}s` : "";
    document.getElementById("progressText").textContent = `${p.percent || 0}%${rate}${eta}`;
  });

  const info = await invoke("app_info");
  document.getElementById("sideFoot").textContent = `v${info.version}\n${info.sevenZip ? "7z 已找到" : "未找到 7z"}`;
  await loadSettings();
}

boot().catch((err) => toast(String(err)));
