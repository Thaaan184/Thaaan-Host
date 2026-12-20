import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import type {
  HostStatusPayload,
  PluginDescriptor,
  PluginSlotConfig,
} from "./types";

const STRIP_CHANNELS = ["CH 1-2", "CH 3-4", "CH 5-6"];

let scannedPlugins: PluginDescriptor[] = [];
let openBrowserStrip: number | null = null;
let browserQuery = "";
let lastRackSignature = "";
let lastVmConnected = false;
let toastTimer: number | null = null;

// Smoothed stereo peak meters for 60 fps canvas draw
const meterIn: number[] = [0, 0, 0];
const meterOut: number[] = [0, 0, 0];
const peakHoldIn: number[] = [0, 0, 0];
const peakHoldOut: number[] = [0, 0, 0];
const meterCanvasesIn: (HTMLCanvasElement | null)[] = [null, null, null];
const meterCanvasesOut: (HTMLCanvasElement | null)[] = [null, null, null];
const meterDbIn: (HTMLElement | null)[] = [null, null, null];
const meterDbOut: (HTMLElement | null)[] = [null, null, null];

let latestStatus: HostStatusPayload | null = null;

const elAsioBadge = document.getElementById("asio-badge") as HTMLButtonElement;
const elAsioText = document.getElementById("asio-text") as HTMLElement;
const elAsioMetrics = document.getElementById("asio-metrics") as HTMLElement;
const elVmBadge = document.getElementById("vm-badge") as HTMLElement;
const elVmText = document.getElementById("vm-text") as HTMLElement;
const elBtnAutostart = document.getElementById("btn-autostart") as HTMLButtonElement;
const elBtnScan = document.getElementById("btn-scan") as HTMLButtonElement;
const elBtnBypassAll = document.getElementById("btn-bypass-all") as HTMLButtonElement;
const elToast = document.getElementById("toast-bar") as HTMLElement;
const elStripsGrid = document.getElementById("strips-grid") as HTMLElement;
const elDirInput = document.getElementById("custom-dir-input") as HTMLInputElement;
const elBtnAddDir = document.getElementById("btn-add-dir") as HTMLButtonElement;
const elDirsList = document.getElementById("custom-dirs-list") as HTMLElement;
const elPluginCount = document.getElementById("plugin-count") as HTMLElement;

function showToast(msg: string, kind: "info" | "ok" | "error" = "info", durationMs = 4000) {
  if (toastTimer !== null) {
    window.clearTimeout(toastTimer);
    toastTimer = null;
  }
  elToast.hidden = false;
  elToast.textContent = msg;
  elToast.className = "toast-bar";
  if (kind === "error") {
    elToast.classList.add("is-error");
    elToast.setAttribute("role", "alert");
  } else {
    elToast.setAttribute("role", "status");
    if (kind === "ok") elToast.classList.add("is-ok");
  }
  if (durationMs > 0) {
    toastTimer = window.setTimeout(() => {
      elToast.hidden = true;
    }, durationMs);
  }
}

function linToDb(lin: number): number {
  if (lin <= 0.0001) return -60;
  return Math.max(-60, Math.min(6, 20 * Math.log10(lin)));
}

function dbToNorm(db: number): number {
  return Math.max(0, Math.min(1, (db + 60) / 60));
}

function fmtDb(lin: number): string {
  if (lin <= 0.001) return "-inf";
  const db = linToDb(lin);
  return `${db > 0 ? "+" : ""}${db.toFixed(1)}`;
}

function drawMeter(canvas: HTMLCanvasElement | null, level: number, hold: number) {
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const dpr = window.devicePixelRatio || 1;
  const cssW = canvas.clientWidth || 160;
  const cssH = canvas.clientHeight || 12;
  const targetW = Math.round(cssW * dpr);
  const targetH = Math.round(cssH * dpr);
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }

  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);

  // Track background
  ctx.fillStyle = "#17191d";
  ctx.fillRect(0, 0, cssW, cssH);

  const norm = dbToNorm(linToDb(level));
  const fillW = norm * cssW;
  const greenEnd = dbToNorm(-6) * cssW;
  const amberEnd = dbToNorm(-0.5) * cssW;

  if (fillW > 0) {
    const gW = Math.min(fillW, greenEnd);
    ctx.fillStyle = "#2fb36d";
    ctx.fillRect(0, 2, gW, cssH - 4);

    if (fillW > greenEnd) {
      const aW = Math.min(fillW - greenEnd, amberEnd - greenEnd);
      ctx.fillStyle = "#e59538";
      ctx.fillRect(greenEnd, 2, aW, cssH - 4);
    }
    if (fillW > amberEnd) {
      ctx.fillStyle = "#e5484d";
      ctx.fillRect(amberEnd, 2, fillW - amberEnd, cssH - 4);
    }
  }

  // Subtle tick marks (-24, -12, -6 dB)
  ctx.fillStyle = "#2c3037";
  for (const tickDb of [-24, -12, -6]) {
    const tx = Math.round(dbToNorm(tickDb) * cssW);
    ctx.fillRect(tx, 0, 1, cssH);
  }

  // Peak hold marker
  const holdNorm = dbToNorm(linToDb(hold));
  if (holdNorm > 0.02) {
    const hx = Math.min(cssW - 2, Math.round(holdNorm * cssW));
    ctx.fillStyle = hold >= 0.96 ? "#e5484d" : "#eaecef";
    ctx.fillRect(hx, 1, 2, cssH - 2);
  }
}

function renderMetersLoop() {
  for (let i = 0; i < 3; i++) {
    meterIn[i] *= 0.86;
    meterOut[i] *= 0.86;
    peakHoldIn[i] *= 0.985;
    peakHoldOut[i] *= 0.985;

    drawMeter(meterCanvasesIn[i], meterIn[i], peakHoldIn[i]);
    drawMeter(meterCanvasesOut[i], meterOut[i], peakHoldOut[i]);

    const inEl = meterDbIn[i];
    const outEl = meterDbOut[i];
    if (inEl) inEl.textContent = fmtDb(peakHoldIn[i]);
    if (outEl) outEl.textContent = fmtDb(peakHoldOut[i]);
  }
  window.requestAnimationFrame(renderMetersLoop);
}

function makeRackSignature(status: HostStatusPayload): string {
  const s = status.rack.strips.map((st) => ({
    i: st.index,
    p: st.plugins.map((p) => `${p.id}:${p.bypassed ? 1 : 0}`),
  }));
  const v = status.vm.strips.map((vs) => ({
    l: vs.label,
    ins: vs.insert_on,
    mo: vs.mono,
    mu: vs.mute,
    a1: vs.a1,
    b1: vs.b1,
  }));
  return JSON.stringify({
    s,
    v,
    vmc: status.vm.connected,
    dirs: status.rack.custom_scan_dirs,
    bs: openBrowserStrip,
    bq: browserQuery,
    pc: scannedPlugins.length,
  });
}

function renderDirChips(dirs: string[]) {
  elDirsList.replaceChildren();
  for (const dir of dirs) {
    const chip = document.createElement("span");
    chip.className = "dir-chip mono";
    const txt = document.createElement("span");
    txt.textContent = dir;
    const btn = document.createElement("button");
    btn.type = "button";
    btn.setAttribute("aria-label", `Hapus folder ${dir}`);
    btn.textContent = "x";
    btn.addEventListener("click", async () => {
      try {
        await invoke<string[]>("remove_custom_scan_dir", { dir });
        await runScan();
      } catch (err) {
        showToast(String(err), "error");
      }
    });
    chip.append(txt, btn);
    elDirsList.append(chip);
  }
}

function createSlotElement(stripIndex: number, slot: PluginSlotConfig, idx: number, total: number): HTMLElement {
  const card = document.createElement("article");
  card.className = `slot-card${slot.bypassed ? " is-bypassed" : ""}`;

  const top = document.createElement("div");
  top.className = "slot-top";

  const btnLed = document.createElement("button");
  btnLed.type = "button";
  btnLed.className = "btn-led";
  btnLed.setAttribute("aria-pressed", String(!slot.bypassed));
  btnLed.setAttribute("aria-label", `${slot.bypassed ? "Aktifkan" : "Bypass"} ${slot.name}`);
  const dot = document.createElement("span");
  dot.className = "led-dot";
  dot.setAttribute("aria-hidden", "true");
  btnLed.append(dot);
  btnLed.addEventListener("click", async () => {
    try {
      await invoke("toggle_plugin_bypass", {
        stripIndex,
        slotId: slot.id,
        bypassed: !slot.bypassed,
      });
      await pollStatus();
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  const nameWrap = document.createElement("div");
  nameWrap.className = "slot-name-wrap";
  const nameEl = document.createElement("div");
  nameEl.className = "slot-name";
  nameEl.textContent = slot.name;
  nameWrap.append(nameEl);

  const badge = document.createElement("span");
  badge.className = `format-badge mono${slot.format === "VST3" ? " is-vst3" : ""}`;
  badge.textContent = slot.format;

  top.append(btnLed, nameWrap, badge);

  const actions = document.createElement("div");
  actions.className = "slot-actions";

  const btnUi = document.createElement("button");
  btnUi.type = "button";
  btnUi.className = "btn btn-sm btn-ui";
  btnUi.textContent = "UI";
  btnUi.setAttribute("aria-label", `Buka UI ${slot.name}`);
  btnUi.addEventListener("click", async () => {
    try {
      await invoke("open_plugin_ui", { stripIndex, slotId: slot.id });
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  const btnUp = document.createElement("button");
  btnUp.type = "button";
  btnUp.className = "btn btn-sm";
  btnUp.textContent = "Up";
  btnUp.disabled = idx === 0;
  btnUp.setAttribute("aria-label", `Geser naik ${slot.name}`);
  btnUp.addEventListener("click", async () => {
    try {
      await invoke("move_plugin", { stripIndex, slotId: slot.id, delta: -1 });
      await pollStatus();
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  const btnDn = document.createElement("button");
  btnDn.type = "button";
  btnDn.className = "btn btn-sm";
  btnDn.textContent = "Dn";
  btnDn.disabled = idx === total - 1;
  btnDn.setAttribute("aria-label", `Geser turun ${slot.name}`);
  btnDn.addEventListener("click", async () => {
    try {
      await invoke("move_plugin", { stripIndex, slotId: slot.id, delta: 1 });
      await pollStatus();
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  const btnDel = document.createElement("button");
  btnDel.type = "button";
  btnDel.className = "btn btn-sm btn-danger";
  btnDel.textContent = "Del";
  btnDel.setAttribute("aria-label", `Hapus ${slot.name}`);
  btnDel.addEventListener("click", async () => {
    try {
      await invoke("remove_plugin", { stripIndex, slotId: slot.id });
      await pollStatus();
      showToast(`${slot.name} dihapus dari Strip ${stripIndex + 1}`, "info", 2200);
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  actions.append(btnUi, btnUp, btnDn, btnDel);
  card.append(top, actions);
  return card;
}

function renderStrips(status: HostStatusPayload) {
  elStripsGrid.replaceChildren();

  for (let i = 0; i < 3; i++) {
    const vmStrip = status.vm.strips[i];
    const rackStrip = status.rack.strips[i];

    const panel = document.createElement("section");
    panel.className = "strip-panel";
    panel.setAttribute("aria-labelledby", `strip-heading-${i}`);

    // Header
    const header = document.createElement("div");
    header.className = "strip-header";
    const titleWrap = document.createElement("div");
    titleWrap.className = "strip-title-wrap";
    const kicker = document.createElement("div");
    kicker.className = "strip-kicker mono";
    kicker.textContent = `STRIP ${i + 1} | ${STRIP_CHANNELS[i]}`;
    const heading = document.createElement("h2");
    heading.id = `strip-heading-${i}`;
    heading.className = "strip-title";
    heading.textContent = vmStrip ? vmStrip.label : `Strip ${i + 1}`;
    titleWrap.append(kicker, heading);

    const btnInsert = document.createElement("button");
    btnInsert.type = "button";
    btnInsert.className = "btn btn-insert mono";
    btnInsert.textContent = vmStrip?.insert_on ? "INSERT ON" : "INSERT OFF";
    btnInsert.setAttribute("aria-pressed", String(Boolean(vmStrip?.insert_on)));
    btnInsert.disabled = !status.vm.connected;
    btnInsert.addEventListener("click", async () => {
      try {
        await invoke("vm_toggle", {
          stripIndex: i,
          field: "insert",
          on: !vmStrip.insert_on,
        });
        await pollStatus();
      } catch (err) {
        showToast(String(err), "error");
      }
    });
    header.append(titleWrap, btnInsert);

    // Routing pills
    const pills = document.createElement("div");
    pills.className = "strip-pills";
    const defs: { key: string; label: string; on: boolean; cls?: string }[] = [
      { key: "mono", label: "MONO", on: Boolean(vmStrip?.mono) },
      { key: "a1", label: "A1", on: Boolean(vmStrip?.a1) },
      { key: "b1", label: "B1", on: Boolean(vmStrip?.b1) },
      { key: "mute", label: "MUTE", on: Boolean(vmStrip?.mute), cls: "pill-mute" },
    ];
    for (const d of defs) {
      const p = document.createElement("button");
      p.type = "button";
      p.className = `pill mono${d.cls ? " " + d.cls : ""}`;
      p.textContent = d.label;
      p.setAttribute("aria-pressed", String(d.on));
      p.disabled = !status.vm.connected;
      p.addEventListener("click", async () => {
        try {
          await invoke("vm_toggle", {
            stripIndex: i,
            field: d.key,
            on: !d.on,
          });
          await pollStatus();
        } catch (err) {
          showToast(String(err), "error");
        }
      });
      pills.append(p);
    }

    // Dual Canvas meters (IN / OUT)
    const meterBox = document.createElement("div");
    meterBox.className = "meter-box";

    const inRow = document.createElement("div");
    inRow.className = "meter-row";
    const inLbl = document.createElement("span");
    inLbl.className = "meter-lbl mono";
    inLbl.textContent = "IN";
    const inCvs = document.createElement("canvas");
    inCvs.className = "meter-canvas";
    inCvs.setAttribute("aria-hidden", "true");
    const inDb = document.createElement("span");
    inDb.className = "meter-db mono";
    inDb.textContent = "-inf";
    inRow.append(inLbl, inCvs, inDb);

    const outRow = document.createElement("div");
    outRow.className = "meter-row";
    const outLbl = document.createElement("span");
    outLbl.className = "meter-lbl mono";
    outLbl.textContent = "OUT";
    const outCvs = document.createElement("canvas");
    outCvs.className = "meter-canvas";
    outCvs.setAttribute("aria-hidden", "true");
    const outDb = document.createElement("span");
    outDb.className = "meter-db mono";
    outDb.textContent = "-inf";
    outRow.append(outLbl, outCvs, outDb);

    meterCanvasesIn[i] = inCvs;
    meterCanvasesOut[i] = outCvs;
    meterDbIn[i] = inDb;
    meterDbOut[i] = outDb;
    meterBox.append(inRow, outRow);

    // Slots
    const slotsList = document.createElement("div");
    slotsList.className = "slots-list";
    if (!rackStrip || rackStrip.plugins.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty-state";
      empty.textContent = "Belum ada plugin. Klik + Add Plugin untuk memasang efek pada jalur ini.";
      slotsList.append(empty);
    } else {
      rackStrip.plugins.forEach((slot, idx) => {
        slotsList.append(createSlotElement(i, slot, idx, rackStrip.plugins.length));
      });
    }

    // Inline + Add Plugin browser
    const addWrap = document.createElement("div");
    addWrap.className = "add-plugin-wrap";

    const btnAdd = document.createElement("button");
    btnAdd.type = "button";
    btnAdd.className = "btn";
    btnAdd.textContent = openBrowserStrip === i ? "Tutup Daftar Plugin" : "+ Add Plugin";
    btnAdd.setAttribute("aria-expanded", String(openBrowserStrip === i));
    btnAdd.addEventListener("click", () => {
      if (openBrowserStrip === i) {
        openBrowserStrip = null;
        browserQuery = "";
      } else {
        openBrowserStrip = i;
        browserQuery = "";
      }
      if (latestStatus) {
        lastRackSignature = makeRackSignature(latestStatus);
        renderStrips(latestStatus);
      }
      if (openBrowserStrip === i) {
        const searchEl = document.getElementById(`plugin-search-${i}`) as HTMLInputElement | null;
        searchEl?.focus();
      }
    });
    addWrap.append(btnAdd);

    if (openBrowserStrip === i) {
      const browser = document.createElement("div");
      browser.className = "browser-panel";

      const searchLabel = document.createElement("label");
      searchLabel.htmlFor = `plugin-search-${i}`;
      searchLabel.className = "sr-only";
      searchLabel.textContent = `Cari plugin untuk Strip ${i + 1}`;

      const search = document.createElement("input");
      search.id = `plugin-search-${i}`;
      search.type = "search";
      search.className = "text-input mono";
      search.placeholder = "Cari nama VST2 / VST3...";
      search.value = browserQuery;

      const list = document.createElement("div");
      list.className = "browser-list";

      const fillMatches = () => {
        list.replaceChildren();
        const q = browserQuery.trim().toLowerCase();
        const matches = scannedPlugins.filter(
          (p) => !q || p.name.toLowerCase().includes(q) || p.format.toLowerCase().includes(q)
        );
        if (matches.length === 0) {
          const none = document.createElement("div");
          none.className = "empty-state";
          none.textContent =
            scannedPlugins.length === 0
              ? "Klik Scan Plugins dulu di bagian atas."
              : "Tidak ada plugin yang cocok.";
          list.append(none);
          return;
        }
        for (const desc of matches) {
          const item = document.createElement("button");
          item.type = "button";
          item.className = "browser-item";
          const nm = document.createElement("span");
          nm.className = "browser-item-name";
          nm.textContent = desc.name;
          const bd = document.createElement("span");
          bd.className = `format-badge mono${desc.format === "VST3" ? " is-vst3" : ""}`;
          bd.textContent = desc.format;
          item.append(nm, bd);
          item.addEventListener("click", async () => {
            try {
              item.disabled = true;
              await invoke("add_plugin", { stripIndex: i, descriptor: desc });
              openBrowserStrip = null;
              browserQuery = "";
              await pollStatus();
              showToast(`${desc.name} ditambahkan ke Strip ${i + 1}`, "ok", 2400);
            } catch (err) {
              showToast(String(err), "error");
              item.disabled = false;
            }
          });
          list.append(item);
        }
      };

      search.addEventListener("input", () => {
        browserQuery = search.value;
        fillMatches();
      });

      fillMatches();
      browser.append(searchLabel, search, list);
      addWrap.append(browser);
    }

    panel.append(header, pills, meterBox, slotsList, addWrap);
    elStripsGrid.append(panel);
  }
}

async function pollStatus() {
  try {
    const status = await invoke<HostStatusPayload>("get_status");
    latestStatus = status;

    // Update peaks for 60 fps canvas loop
    for (let i = 0; i < 3; i++) {
      const ip = status.asio.in_peaks[i] ?? [0, 0];
      const op = status.asio.out_peaks[i] ?? [0, 0];
      const maxIn = Math.max(ip[0], ip[1]);
      const maxOut = Math.max(op[0], op[1]);
      if (maxIn > meterIn[i]) meterIn[i] = maxIn;
      if (maxOut > meterOut[i]) meterOut[i] = maxOut;
      if (maxIn > peakHoldIn[i]) peakHoldIn[i] = maxIn;
      if (maxOut > peakHoldOut[i]) peakHoldOut[i] = maxOut;
    }

    elAsioBadge.classList.toggle("is-ok", status.asio.connected);
    elAsioText.textContent = status.asio.connected ? "ASIO ON" : "ASIO OFF";
    elAsioBadge.title = status.asio.last_error
      ? status.asio.last_error
      : status.asio.connected
      ? `${status.asio.driver_name} (${status.asio.sample_format})`
      : "Klik untuk coba sambungkan ulang";

    if (status.asio.connected) {
      const khz = (status.asio.sample_rate / 1000).toFixed(status.asio.sample_rate % 1000 === 0 ? 0 : 1);
      elAsioMetrics.textContent = `${khz} kHz | ${status.asio.buffer_size} smp | ${status.asio.cpu_load_pct.toFixed(1)}% | ${status.asio.xrun_count} xrun`;
    } else {
      elAsioMetrics.textContent = status.asio.last_error ? "ASIO terputus" : "Menunggu ASIO...";
    }

    elVmBadge.classList.toggle("is-ok", status.vm.connected);
    elVmText.textContent = status.vm.connected ? `VM ${status.vm.vm_type.toUpperCase()}` : "VM OFF";
    elBtnBypassAll.setAttribute("aria-pressed", String(status.rack.bypass_all));
    elBtnBypassAll.textContent = status.rack.bypass_all ? "Bypassed" : "Bypass All";

    const sig = makeRackSignature(status);
    if (sig !== lastRackSignature || lastVmConnected !== status.vm.connected) {
      lastRackSignature = sig;
      lastVmConnected = status.vm.connected;
      renderStrips(status);
      renderDirChips(status.rack.custom_scan_dirs);
    }
  } catch (err) {
    showToast(`Gagal membaca status host: ${String(err)}`, "error");
  }
}

async function runScan() {
  elBtnScan.disabled = true;
  elBtnScan.textContent = "Scanning...";
  try {
    scannedPlugins = await invoke<PluginDescriptor[]>("scan_plugins");
    elPluginCount.textContent = `${scannedPlugins.length} plugin terdeteksi`;
    if (latestStatus) {
      lastRackSignature = makeRackSignature(latestStatus);
      renderStrips(latestStatus);
    }
    showToast(`${scannedPlugins.length} plugin VST2/VST3 ditemukan`, "ok", 2600);
  } catch (err) {
    showToast(`Scan plugin gagal: ${String(err)}`, "error");
  } finally {
    elBtnScan.disabled = false;
    elBtnScan.textContent = "Scan Plugins";
  }
}

async function syncAutostartUi() {
  try {
    const enabled = await invoke<boolean>("get_autostart");
    elBtnAutostart.setAttribute("aria-pressed", String(enabled));
  } catch {
    // Ignore read errors on startup
  }
}

elBtnAutostart.addEventListener("click", async () => {
  const next = elBtnAutostart.getAttribute("aria-pressed") !== "true";
  try {
    const actual = await invoke<boolean>("set_autostart", { enabled: next });
    elBtnAutostart.setAttribute("aria-pressed", String(actual));
    showToast(
      actual
        ? "Auto-start di system tray aktif saat Windows mulai"
        : "Auto-start di system tray dimatikan",
      "ok",
      2600
    );
  } catch (err) {
    showToast(`Gagal mengubah Auto-Tray: ${String(err)}`, "error");
  }
});

elBtnScan.addEventListener("click", () => {
  void runScan();
});

elAsioBadge.addEventListener("click", async () => {
  try {
    await invoke("reconnect_asio");
    showToast("Menyambungkan ulang ke Voicemeeter Insert ASIO...", "info", 2200);
  } catch (err) {
    showToast(String(err), "error");
  }
});

elBtnBypassAll.addEventListener("click", async () => {
  if (!latestStatus) return;
  try {
    await invoke("set_bypass_all", { bypass: !latestStatus.rack.bypass_all });
    await pollStatus();
  } catch (err) {
    showToast(String(err), "error");
  }
});

elBtnAddDir.addEventListener("click", async () => {
  const dir = elDirInput.value.trim();
  if (!dir) return;
  try {
    await invoke("add_custom_scan_dir", { dir });
    elDirInput.value = "";
    await runScan();
    await pollStatus();
  } catch (err) {
    showToast(String(err), "error");
  }
});

elDirInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    elBtnAddDir.click();
  }
});

// Boot sequence
window.addEventListener("DOMContentLoaded", () => {
  void syncAutostartUi();
  void pollStatus().then(() => {
    if (latestStatus && latestStatus.warnings.length > 0) {
      showToast(latestStatus.warnings.join(" | "), "error", 7000);
    }
    void runScan();
  });
  window.setInterval(() => {
    void syncAutostartUi();
  }, 5000);
  window.setInterval(() => {
    void pollStatus();
  }, 50);
  window.requestAnimationFrame(renderMetersLoop);
});
