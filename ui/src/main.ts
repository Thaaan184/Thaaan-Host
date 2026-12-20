import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import type {
  AutoIntegrateResult,
  HostStatusPayload,
  IntegrationCheckPayload,
  PluginDescriptor,
  PluginSlotConfig,
} from "./types";

const STRIP_CHANNELS = ["1-2", "3-4", "5-6"];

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
const elVmBadge = document.getElementById("vm-badge") as HTMLButtonElement;
const elVmText = document.getElementById("vm-text") as HTMLElement;
const elBtnAutostart = document.getElementById("btn-autostart") as HTMLButtonElement;
const elBtnSetup = document.getElementById("btn-setup") as HTMLButtonElement;
const elBtnScan = document.getElementById("btn-scan") as HTMLButtonElement;
const elBtnBypassAll = document.getElementById("btn-bypass-all") as HTMLButtonElement;
const elSetupDialog = document.getElementById("setup-dialog") as HTMLDialogElement;
const elBtnCloseSetup = document.getElementById("btn-close-setup") as HTMLButtonElement;
const elSetupChecks = document.getElementById("setup-checks") as HTMLElement;
const elSetupStrips = document.getElementById("setup-strips") as HTMLElement;
const elSetupResult = document.getElementById("setup-result") as HTMLElement;
const elBtnRunIntegrate = document.getElementById("btn-run-integrate") as HTMLButtonElement;
const elToast = document.getElementById("toast-bar") as HTMLElement;
const elStripsGrid = document.getElementById("strips-grid") as HTMLElement;
const elBtnFolders = document.getElementById("btn-folders") as HTMLButtonElement;
const elFoldersDrawer = document.getElementById("folders-drawer") as HTMLElement;
const elBtnCloseFolders = document.getElementById("btn-close-folders") as HTMLButtonElement;
const elDirInput = document.getElementById("custom-dir-input") as HTMLInputElement;
const elBtnAddDir = document.getElementById("btn-add-dir") as HTMLButtonElement;
const elDirsList = document.getElementById("custom-dirs-list") as HTMLElement;
const elPluginCount = document.getElementById("plugin-count") as HTMLElement;

function showToast(msg: string, kind: "info" | "ok" | "error" = "info", durationMs = 3200) {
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
  if (lin <= 0.001) return "--";
  const db = linToDb(lin);
  return `${db > 0 ? "+" : ""}${db.toFixed(1)}`;
}

function drawMeter(canvas: HTMLCanvasElement | null, level: number, hold: number) {
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const dpr = window.devicePixelRatio || 1;
  const cssW = canvas.clientWidth || 160;
  const cssH = canvas.clientHeight || 10;
  const targetW = Math.round(cssW * dpr);
  const targetH = Math.round(cssH * dpr);
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }

  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);

  ctx.fillStyle = "#101113";
  ctx.fillRect(0, 0, cssW, cssH);

  const norm = dbToNorm(linToDb(level));
  const fillW = norm * cssW;
  const greenEnd = dbToNorm(-6) * cssW;
  const amberEnd = dbToNorm(-0.5) * cssW;

  if (fillW > 0) {
    const gW = Math.min(fillW, greenEnd);
    ctx.fillStyle = "#2fb36d";
    ctx.fillRect(0, 1, gW, cssH - 2);

    if (fillW > greenEnd) {
      const aW = Math.min(fillW - greenEnd, amberEnd - greenEnd);
      ctx.fillStyle = "#e59538";
      ctx.fillRect(greenEnd, 1, aW, cssH - 2);
    }
    if (fillW > amberEnd) {
      ctx.fillStyle = "#e5484d";
      ctx.fillRect(amberEnd, 1, fillW - amberEnd, cssH - 2);
    }
  }

  ctx.fillStyle = "#2c3037";
  for (const tickDb of [-24, -12, -6]) {
    const tx = Math.round(dbToNorm(tickDb) * cssW);
    ctx.fillRect(tx, 0, 1, cssH);
  }

  const holdNorm = dbToNorm(linToDb(hold));
  if (holdNorm > 0.02) {
    const hx = Math.min(cssW - 2, Math.round(holdNorm * cssW));
    ctx.fillStyle = hold >= 0.96 ? "#e5484d" : "#eaecef";
    ctx.fillRect(hx, 0, 2, cssH);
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

function stripDisplayLabel(index: number, rawLabel?: string): string {
  const trimmed = rawLabel?.trim() ?? "";
  if (!trimmed || /^strip\s*\d+$/i.test(trimmed)) {
    return `Input ${index + 1}`;
  }
  return trimmed;
}

function renderDirList(dirs: string[]) {
  elBtnFolders.textContent = `Folders (${dirs.length})`;
  elDirsList.replaceChildren();

  if (dirs.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    empty.textContent = "Default VST paths only.";
    elDirsList.append(empty);
    return;
  }

  for (const dir of dirs) {
    const row = document.createElement("div");
    row.className = "dir-row mono";
    const txt = document.createElement("span");
    txt.textContent = dir;
    txt.title = dir;
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn-icon is-danger";
    btn.setAttribute("aria-label", `Remove folder ${dir}`);
    btn.textContent = "\u00d7";
    btn.addEventListener("click", async () => {
      try {
        await invoke<string[]>("remove_custom_scan_dir", { dir });
        await runScan();
        await pollStatus();
      } catch (err) {
        showToast(String(err), "error");
      }
    });
    row.append(txt, btn);
    elDirsList.append(row);
  }
}

function setFoldersDrawerOpen(open: boolean) {
  elFoldersDrawer.hidden = !open;
  elBtnFolders.setAttribute("aria-expanded", String(open));
  if (open) {
    elDirInput.focus();
  } else {
    elBtnFolders.focus();
  }
}

function createSlotElement(
  stripIndex: number,
  slot: PluginSlotConfig,
  idx: number,
  total: number
): HTMLElement {
  const card = document.createElement("article");
  card.className = `slot-card${slot.bypassed ? " is-bypassed" : ""}`;

  const top = document.createElement("div");
  top.className = "slot-top";

  const btnLed = document.createElement("button");
  btnLed.type = "button";
  btnLed.className = "btn-led";
  btnLed.setAttribute("aria-pressed", String(!slot.bypassed));
  btnLed.setAttribute("aria-label", `${slot.bypassed ? "Enable" : "Bypass"} ${slot.name}`);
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

  const nameEl = document.createElement("div");
  nameEl.className = "slot-name";
  nameEl.textContent = slot.name;
  nameEl.title = slot.name;

  const formatTag = document.createElement("span");
  formatTag.className = `format-tag mono${slot.format === "VST3" ? " is-vst3" : ""}`;
  formatTag.textContent = slot.format;

  top.append(btnLed, nameEl, formatTag);

  const actions = document.createElement("div");
  actions.className = "slot-actions";

  const btnUi = document.createElement("button");
  btnUi.type = "button";
  btnUi.className = "btn-ui";
  btnUi.textContent = "UI";
  btnUi.setAttribute("aria-label", `Open UI for ${slot.name}`);
  btnUi.addEventListener("click", async () => {
    try {
      await invoke("open_plugin_ui", { stripIndex, slotId: slot.id });
    } catch (err) {
      showToast(String(err), "error");
    }
  });
  actions.append(btnUi);

  if (total > 1) {
    const btnUp = document.createElement("button");
    btnUp.type = "button";
    btnUp.className = "btn-icon";
    btnUp.textContent = "\u2191";
    btnUp.disabled = idx === 0;
    btnUp.setAttribute("aria-label", `Move ${slot.name} up`);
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
    btnDn.className = "btn-icon";
    btnDn.textContent = "\u2193";
    btnDn.disabled = idx === total - 1;
    btnDn.setAttribute("aria-label", `Move ${slot.name} down`);
    btnDn.addEventListener("click", async () => {
      try {
        await invoke("move_plugin", { stripIndex, slotId: slot.id, delta: 1 });
        await pollStatus();
      } catch (err) {
        showToast(String(err), "error");
      }
    });
    actions.append(btnUp, btnDn);
  }

  const btnDel = document.createElement("button");
  btnDel.type = "button";
  btnDel.className = "btn-icon is-danger";
  btnDel.textContent = "\u00d7";
  btnDel.setAttribute("aria-label", `Remove ${slot.name}`);
  btnDel.addEventListener("click", async () => {
    try {
      await invoke("remove_plugin", { stripIndex, slotId: slot.id });
      await pollStatus();
      showToast(`Removed ${slot.name}`, "info", 2000);
    } catch (err) {
      showToast(String(err), "error");
    }
  });
  actions.append(btnDel);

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
    const ch = document.createElement("span");
    ch.className = "strip-ch mono";
    ch.textContent = STRIP_CHANNELS[i];
    const heading = document.createElement("h2");
    heading.id = `strip-heading-${i}`;
    heading.className = "strip-title";
    heading.textContent = stripDisplayLabel(i, vmStrip?.label);
    titleWrap.append(ch, heading);

    const btnInsert = document.createElement("button");
    btnInsert.type = "button";
    btnInsert.className = "btn-insert";
    btnInsert.setAttribute("aria-pressed", String(Boolean(vmStrip?.insert_on)));
    btnInsert.setAttribute(
      "aria-label",
      `Insert ${heading.textContent}`
    );
    btnInsert.disabled = !status.vm.connected;
    const led = document.createElement("span");
    led.className = "led";
    led.setAttribute("aria-hidden", "true");
    const insTxt = document.createElement("span");
    insTxt.textContent = "INSERT";
    btnInsert.append(led, insTxt);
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

    // Unified segmented routing bar
    const routeBar = document.createElement("div");
    routeBar.className = "route-bar";
    routeBar.setAttribute("role", "group");
    routeBar.setAttribute("aria-label", `${heading.textContent} routing`);
    const defs: { key: string; label: string; on: boolean; cls?: string }[] = [
      { key: "mono", label: "MONO", on: Boolean(vmStrip?.mono) },
      { key: "a1", label: "A1", on: Boolean(vmStrip?.a1) },
      { key: "b1", label: "B1", on: Boolean(vmStrip?.b1) },
      { key: "mute", label: "MUTE", on: Boolean(vmStrip?.mute), cls: "is-mute" },
    ];
    for (const d of defs) {
      const p = document.createElement("button");
      p.type = "button";
      p.className = `route-btn mono${d.cls ? " " + d.cls : ""}`;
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
      routeBar.append(p);
    }

    // Flush signal meters
    const meterStrip = document.createElement("div");
    meterStrip.className = "meter-strip";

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
    inDb.textContent = "--";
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
    outDb.textContent = "--";
    outRow.append(outLbl, outCvs, outDb);

    meterCanvasesIn[i] = inCvs;
    meterCanvasesOut[i] = outCvs;
    meterDbIn[i] = inDb;
    meterDbOut[i] = outDb;
    meterStrip.append(inRow, outRow);

    // Slots
    const slotsList = document.createElement("div");
    slotsList.className = "slots-list";
    if (!rackStrip || rackStrip.plugins.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty-state";
      empty.textContent = "No plugins. Add one below.";
      slotsList.append(empty);
    } else {
      rackStrip.plugins.forEach((slot, idx) => {
        slotsList.append(createSlotElement(i, slot, idx, rackStrip.plugins.length));
      });
    }

    // Inline + Plugin browser
    const addWrap = document.createElement("div");
    addWrap.className = "add-plugin-wrap";

    const btnAdd = document.createElement("button");
    btnAdd.id = `btn-add-plugin-${i}`;
    btnAdd.type = "button";
    btnAdd.className = "btn-add-plugin";
    btnAdd.textContent = openBrowserStrip === i ? "Close" : "+ Plugin";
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
      searchLabel.textContent = `Filter plugins for ${heading.textContent}`;

      const search = document.createElement("input");
      search.id = `plugin-search-${i}`;
      search.type = "search";
      search.className = "text-input mono";
      search.placeholder = "Filter plugins...";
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
          none.textContent = scannedPlugins.length === 0 ? "Run Scan first." : "No match.";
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
          bd.className = `format-tag mono${desc.format === "VST3" ? " is-vst3" : ""}`;
          bd.textContent = desc.format;
          item.append(nm, bd);
          item.addEventListener("click", async () => {
            try {
              item.disabled = true;
              await invoke("add_plugin", { stripIndex: i, descriptor: desc });
              openBrowserStrip = null;
              browserQuery = "";
              await pollStatus();
              showToast(`Added ${desc.name}`, "ok", 2200);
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

    panel.append(header, routeBar, meterStrip, slotsList, addWrap);
    elStripsGrid.append(panel);
  }
}

async function pollStatus() {
  try {
    const status = await invoke<HostStatusPayload>("get_status");
    latestStatus = status;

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
    elAsioBadge.classList.toggle("is-warn", !status.asio.connected && !status.vm.connected);
    elAsioBadge.title = status.asio.last_error
      ? status.asio.last_error
      : status.asio.connected
      ? `${status.asio.driver_name} (${status.asio.sample_format}) - click to reconnect`
      : "Reconnect ASIO";

    if (status.asio.connected) {
      const khz = (status.asio.sample_rate / 1000).toFixed(
        status.asio.sample_rate % 1000 === 0 ? 0 : 1
      );
      const base = `${khz}kHz \u00b7 ${status.asio.buffer_size} \u00b7 ${status.asio.cpu_load_pct.toFixed(1)}%`;
      elAsioText.replaceChildren(document.createTextNode(base));
      if (status.asio.xrun_count > 0) {
        const xr = document.createElement("span");
        xr.className = "tel-xrun";
        xr.textContent = ` \u00b7 ${status.asio.xrun_count} xrun`;
        elAsioText.append(xr);
      }
    } else if (!status.vm.connected) {
      elAsioText.textContent = "Waiting VM";
    } else {
      elAsioText.textContent = "ASIO Off";
    }

    elVmBadge.classList.toggle("is-ok", status.vm.connected);
    elVmText.textContent = status.vm.connected ? status.vm.vm_type : "VM Off";
    elVmBadge.title = status.vm.connected
      ? `Voicemeeter ${status.vm.vm_type} connected`
      : "Launch Voicemeeter";

    elBtnBypassAll.setAttribute("aria-pressed", String(status.rack.bypass_all));
    elBtnBypassAll.textContent = status.rack.bypass_all ? "Bypassed" : "Bypass";
    elBtnSetup.classList.toggle("needs-attention", !status.vm.connected || !status.asio.connected);

    const sig = makeRackSignature(status);
    if (sig !== lastRackSignature || lastVmConnected !== status.vm.connected) {
      lastRackSignature = sig;
      lastVmConnected = status.vm.connected;
      renderStrips(status);
      renderDirList(status.rack.custom_scan_dirs);
    }
  } catch (err) {
    showToast(`Status error: ${String(err)}`, "error");
  }
}

async function runScan() {
  elBtnScan.disabled = true;
  elBtnScan.textContent = "...";
  try {
    scannedPlugins = await invoke<PluginDescriptor[]>("scan_plugins");
    elPluginCount.textContent = `${scannedPlugins.length} plugins`;
    if (latestStatus) {
      lastRackSignature = makeRackSignature(latestStatus);
      renderStrips(latestStatus);
    }
  } catch (err) {
    showToast(`Scan failed: ${String(err)}`, "error");
  } finally {
    elBtnScan.disabled = false;
    elBtnScan.textContent = "Scan";
  }
}

async function syncAutostartUi() {
  try {
    const enabled = await invoke<boolean>("get_autostart");
    elBtnAutostart.setAttribute("aria-pressed", String(enabled));
  } catch {
    // Ignore transient startup read error
  }
}

elBtnAutostart.addEventListener("click", async () => {
  const next = elBtnAutostart.getAttribute("aria-pressed") !== "true";
  try {
    const actual = await invoke<boolean>("set_autostart", { enabled: next });
    elBtnAutostart.setAttribute("aria-pressed", String(actual));
    showToast(
      actual ? "Startup shortcut enabled (tray)" : "Startup shortcut removed",
      "ok",
      2400
    );
  } catch (err) {
    showToast(`Startup error: ${String(err)}`, "error");
  }
});

function setSetupResult(text: string, kind: "idle" | "ok" | "err" = "idle") {
  elSetupResult.textContent = text;
  elSetupResult.className = "setup-result mono";
  if (kind === "ok") elSetupResult.classList.add("is-ok");
  if (kind === "err") elSetupResult.classList.add("is-err");
}

function makeSetupCheckRow(
  title: string,
  detail: string,
  stateText: string,
  stateKind: "ok" | "warn" | "err",
  action?: { label: string; onClick: () => void }
): HTMLElement {
  const row = document.createElement("div");
  row.className = "setup-row";

  const info = document.createElement("div");
  info.className = "setup-row-info";
  const t = document.createElement("div");
  t.className = "setup-row-title";
  t.textContent = title;
  const d = document.createElement("div");
  d.className = "setup-row-detail mono";
  d.textContent = detail;
  d.title = detail;
  info.append(t, d);

  const actions = document.createElement("div");
  actions.className = "setup-row-actions";
  const st = document.createElement("span");
  st.className = `setup-state mono is-${stateKind}`;
  st.textContent = stateText;
  actions.append(st);

  if (action) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn btn-sm";
    b.textContent = action.label;
    b.addEventListener("click", action.onClick);
    actions.append(b);
  }

  row.append(info, actions);
  return row;
}

function renderSetupDialog(data: IntegrationCheckPayload, preserveSelection = false) {
  const prevChecks = new Map<number, boolean>();
  if (preserveSelection) {
    elSetupStrips
      .querySelectorAll<HTMLInputElement>("input[type='checkbox'][data-strip-idx]")
      .forEach((cb) => prevChecks.set(Number(cb.dataset.stripIdx), cb.checked));
  }

  elSetupChecks.replaceChildren();

  // Row 1: Voicemeeter installation & running status
  if (!data.vm_installed || !data.asio_driver_registered) {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Voicemeeter",
        "Install Voicemeeter Banana or Potato (Insert Virtual ASIO driver missing).",
        "MISSING",
        "err"
      )
    );
  } else if (!data.vm_running) {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Voicemeeter",
        "Installed, currently stopped.",
        "STOPPED",
        "warn",
        {
          label: "Launch",
          onClick: async () => {
            try {
              await invoke("launch_voicemeeter");
              setSetupResult("Starting Voicemeeter...", "idle");
              window.setTimeout(() => void refreshSetupCheck(true), 2000);
            } catch (err) {
              setSetupResult(String(err), "err");
            }
          },
        }
      )
    );
  } else if (!data.vm_insert_supported) {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Voicemeeter",
        "Standard has no Insert Virtual ASIO. Switch to Banana or Potato.",
        "STANDARD",
        "err"
      )
    );
  } else {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Voicemeeter",
        `Voicemeeter ${data.vm_type} active.`,
        data.vm_type.toUpperCase(),
        "ok"
      )
    );
  }

  // Row 2: Insert ASIO status / conflicting host
  if (data.asio_connected) {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Insert Virtual ASIO",
        "Connected and streaming audio.",
        "OK",
        "ok"
      )
    );
  } else if (data.conflicting_host) {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Insert Virtual ASIO",
        `Close ${data.conflicting_host} first (single-client ASIO lock).`,
        "BUSY",
        "err"
      )
    );
  } else {
    elSetupChecks.append(
      makeSetupCheckRow(
        "Insert Virtual ASIO",
        data.asio_error ?? "Not connected yet.",
        "OFF",
        "warn"
      )
    );
  }

  // Row 3: VST3 extensions directory
  const extDetail = data.has_thaaan_amp
    ? `${data.vst3_dir} (Thaaan Amp found)`
    : data.vst3_dir;
  elSetupChecks.append(
    makeSetupCheckRow(
      "VST3 Extensions",
      extDetail,
      data.has_thaaan_amp ? "AMP OK" : data.vst3_dir_exists ? "READY" : "NONE",
      data.has_thaaan_amp ? "ok" : "warn",
      {
        label: "Open Folder",
        onClick: async () => {
          try {
            await invoke("open_vst3_folder");
          } catch (err) {
            setSetupResult(String(err), "err");
          }
        },
      }
    )
  );

  // Strip Patch Insert checkboxes
  elSetupStrips.replaceChildren();
  for (const s of data.strips) {
    const lbl = document.createElement("label");
    lbl.className = "setup-strip-opt";

    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.dataset.stripIdx = String(s.index);
    cb.checked = preserveSelection && prevChecks.has(s.index)
      ? Boolean(prevChecks.get(s.index))
      : s.recommended;

    const ch = document.createElement("span");
    ch.className = "setup-strip-ch mono";
    ch.textContent = s.channels;

    const meta = document.createElement("span");
    meta.className = "setup-strip-meta";
    const nm = document.createElement("span");
    nm.className = "setup-strip-name";
    nm.textContent = stripDisplayLabel(s.index, s.label);
    const dv = document.createElement("span");
    dv.className = "setup-strip-dev mono";
    dv.textContent = s.device_name || (s.plugin_count > 0 ? `${s.plugin_count} plugin(s)` : "No input device");
    meta.append(nm, dv);

    const badge = document.createElement("span");
    badge.className = `setup-state mono is-${s.insert_on ? "ok" : "warn"}`;
    badge.textContent = s.insert_on ? "ON" : "OFF";

    lbl.append(cb, ch, meta, badge);
    elSetupStrips.append(lbl);
  }

  elBtnRunIntegrate.disabled =
    !data.vm_installed || !data.asio_driver_registered || !data.vm_insert_supported;
}

async function refreshSetupCheck(preserveSelection = false) {
  try {
    const data = await invoke<IntegrationCheckPayload>("check_integration");
    renderSetupDialog(data, preserveSelection);
  } catch (err) {
    setSetupResult(String(err), "err");
  }
}

async function openSetupDialog() {
  setSetupResult("Checking system...", "idle");
  if (!elSetupDialog.open) {
    elSetupDialog.showModal();
  }
  await refreshSetupCheck(false);
  if (elSetupResult.textContent === "Checking system...") {
    setSetupResult("Ready.", "idle");
  }
}

elBtnSetup.addEventListener("click", () => {
  void openSetupDialog();
});

elBtnCloseSetup.addEventListener("click", () => {
  elSetupDialog.close();
});

elSetupDialog.addEventListener("click", (e) => {
  if (e.target === elSetupDialog) {
    elSetupDialog.close();
  }
});

elSetupDialog.addEventListener("close", () => {
  elBtnSetup.focus();
});

elBtnRunIntegrate.addEventListener("click", async () => {
  const stripInserts: [boolean, boolean, boolean] = [false, false, false];
  elSetupStrips
    .querySelectorAll<HTMLInputElement>("input[type='checkbox'][data-strip-idx]")
    .forEach((cb) => {
      const idx = Number(cb.dataset.stripIdx);
      if (idx >= 0 && idx < 3) stripInserts[idx] = cb.checked;
    });

  elBtnRunIntegrate.disabled = true;
  elBtnRunIntegrate.textContent = "Integrating...";
  setSetupResult("Applying Patch Insert lines...", "idle");

  let checkedState = false;
  try {
    const res = await invoke<AutoIntegrateResult>("auto_integrate_voicemeeter", {
      stripInserts,
    });
    setSetupResult(res.message, res.asio_connected ? "ok" : "idle");
    showToast(res.message, res.asio_connected ? "ok" : "info", 3600);
    await refreshSetupCheck(true);
    checkedState = true;
    await pollStatus();
  } catch (err) {
    const msg = String(err);
    setSetupResult(msg, "err");
    showToast(msg, "error", 4800);
  } finally {
    elBtnRunIntegrate.textContent = "Auto-Integrate";
    if (!checkedState) {
      elBtnRunIntegrate.disabled = false;
    }
  }
});

elBtnScan.addEventListener("click", () => {
  void runScan();
});

elAsioBadge.addEventListener("click", async () => {
  try {
    await invoke("reconnect_asio");
    showToast("Reconnecting ASIO...", "info", 1800);
  } catch (err) {
    showToast(String(err), "error");
  }
});

elVmBadge.addEventListener("click", async () => {
  if (latestStatus?.vm.connected) return;
  try {
    await invoke("launch_voicemeeter");
    showToast("Starting Voicemeeter...", "info", 2400);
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

elBtnFolders.addEventListener("click", () => {
  setFoldersDrawerOpen(elFoldersDrawer.hidden);
});

elBtnCloseFolders.addEventListener("click", () => {
  setFoldersDrawerOpen(false);
});

elBtnAddDir.addEventListener("click", async () => {
  const dir = elDirInput.value.trim();
  if (!dir) return;
  try {
    await invoke("add_custom_scan_dir", { dir });
    elDirInput.value = "";
    await runScan();
    await pollStatus();
    showToast("Folder added", "ok", 1800);
  } catch (err) {
    showToast(String(err), "error");
  }
});

elDirInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    elBtnAddDir.click();
  }
});

document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (!elFoldersDrawer.hidden) {
    setFoldersDrawerOpen(false);
    return;
  }
  if (openBrowserStrip !== null) {
    const prev = openBrowserStrip;
    openBrowserStrip = null;
    browserQuery = "";
    if (latestStatus) {
      lastRackSignature = makeRackSignature(latestStatus);
      renderStrips(latestStatus);
    }
    const trigger = document.getElementById(`btn-add-plugin-${prev}`) as HTMLButtonElement | null;
    trigger?.focus();
  }
});

// Boot sequence
window.addEventListener("DOMContentLoaded", () => {
  void syncAutostartUi();
  void pollStatus().then(() => {
    if (latestStatus && latestStatus.warnings.length > 0) {
      showToast(latestStatus.warnings.join(" | "), "error", 6000);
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
