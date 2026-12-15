(() => {
  const STORAGE = {
    ips: "android_remote_ips",
    lastIp: "android_remote_last_ip",
    token: "remote_token",
    theme: "android_remote_theme",
    view: "android_remote_view",
  };

  const els = {
    token: document.getElementById("token"),
    addr: document.getElementById("addr"),
    savedIps: document.getElementById("savedIps"),
    savedIpList: document.getElementById("savedIpList"),
    pairBox: document.getElementById("pairBox"),
    pairAddr: document.getElementById("pairAddr"),
    pairPin: document.getElementById("pairPin"),
    pkgInput: document.getElementById("pkgInput"),
    textBox: document.getElementById("textBox"),
    dot: document.getElementById("dot"),
    connLabel: document.getElementById("connLabel"),
    connectLabel: document.getElementById("connectLabel"),
    feedback: document.getElementById("feedback"),
    sentCount: document.getElementById("sentCount"),
    log: document.getElementById("log"),
    themeBtn: document.getElementById("themeBtn"),
    themeIcon: document.getElementById("themeIcon"),
    themeLabel: document.getElementById("themeLabel"),
    tabRemote: document.getElementById("tabRemote"),
    tabLogs: document.getElementById("tabLogs"),
    viewRemote: document.getElementById("viewRemote"),
    viewLogs: document.getElementById("viewLogs"),
  };

  function getPreferredTheme() {
    const saved = localStorage.getItem(STORAGE.theme);
    if (saved === "light" || saved === "dark") return saved;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  }

  function applyTheme(theme) {
    const next = theme === "light" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", next);
    localStorage.setItem(STORAGE.theme, next);
    const useEl = els.themeIcon?.querySelector("use");
    if (useEl) useEl.setAttribute("href", next === "dark" ? "#i-sun" : "#i-moon");
    if (els.themeLabel) els.themeLabel.textContent = next === "dark" ? "Light" : "Dark";
  }

  function switchView(view) {
    const target = view === "logs" ? "logs" : "remote";
    localStorage.setItem(STORAGE.view, target);
    const isRemote = target === "remote";
    els.viewRemote.classList.toggle("active", isRemote);
    els.viewLogs.classList.toggle("active", !isRemote);
    els.tabRemote.classList.toggle("active", isRemote);
    els.tabLogs.classList.toggle("active", !isRemote);
  }

  function getSavedIps() {
    try {
      const raw = JSON.parse(localStorage.getItem(STORAGE.ips) || "[]");
      return Array.isArray(raw) ? raw : [];
    } catch {
      return [];
    }
  }

  function setSavedIps(list) {
    localStorage.setItem(STORAGE.ips, JSON.stringify(list.slice(0, 12)));
    renderSavedIps();
  }

  function saveIp(ip) {
    const clean = (ip || "").trim();
    if (!clean) return;
    localStorage.setItem(STORAGE.lastIp, clean);
    const updated = [clean, ...getSavedIps().filter((x) => x !== clean)];
    setSavedIps(updated);
  }

  function removeIp(ip) {
    setSavedIps(getSavedIps().filter((x) => x !== ip));
  }

  function useSavedIp(ip) {
    els.addr.value = ip;
    localStorage.setItem(STORAGE.lastIp, ip);
  }

  function renderSavedIps() {
    const ips = getSavedIps();

    els.savedIpList.innerHTML = "";
    ips.forEach((ip) => {
      const opt = document.createElement("option");
      opt.value = ip;
      els.savedIpList.appendChild(opt);
    });

    els.savedIps.innerHTML = "";
    ips.forEach((ip) => {
      const chip = document.createElement("span");
      chip.className = "chip";

      const label = document.createElement("span");
      label.className = "chip-label";
      label.textContent = ip;
      label.addEventListener("click", () => useSavedIp(ip));

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.title = "Remove";
      delBtn.textContent = "×";
      delBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        removeIp(ip);
      });

      chip.append(label, delBtn);
      els.savedIps.appendChild(chip);
    });
  }

  function headers() {
    const h = { "Content-Type": "application/json" };
    const tok = els.token ? els.token.value.trim() : "";
    if (tok) h["X-Remote-Token"] = tok;
    return h;
  }

  function renderState(st) {
    els.dot.style.background = st.connected ? "var(--ok)" : "var(--err)";
    els.connLabel.textContent = st.connected ? "Connected" : "Disconnected";
    els.connectLabel.textContent = st.connected ? "Reconnect" : "Connect";
    els.feedback.textContent = st.last_feedback || "";
    els.sentCount.textContent = `Sent: ${st.sent_count ?? 0}`;

    if (Array.isArray(st.logs)) {
      els.log.innerHTML = st.logs
        .map((l) => `<div class="log-${l.kind || "info"}">${l.ts}  ${l.text}</div>`)
        .join("");
      els.log.scrollTop = els.log.scrollHeight;
    }
  }

  async function api(path, body) {
    const res = await fetch(path, {
      method: body ? "POST" : "GET",
      headers: headers(),
      body: body ? JSON.stringify(body) : undefined,
    });
    const data = await res.json();
    if (!res.ok) {
      els.feedback.textContent = data.error || `HTTP ${res.status}`;
      return null;
    }
    renderState(data);
    return data;
  }

  function launchApp(pkg) {
    const clean = (pkg || "").trim();
    if (!clean) return;
    api("/api/cmd", {
      cmd: `monkey -p ${clean} -c android.intent.category.LAUNCHER 1`,
      label: `Open ${clean}`,
    });
  }

  function sendText() {
    const val = els.textBox.value;
    if (!val.trim()) return;
    api("/api/text", { text: val });
    els.textBox.value = "";
  }

  function bindEvents() {
    els.themeBtn.addEventListener("click", () => {
      const cur = document.documentElement.getAttribute("data-theme") || "dark";
      applyTheme(cur === "dark" ? "light" : "dark");
    });

    document.querySelectorAll("[data-view]").forEach((btn) => {
      btn.addEventListener("click", () => switchView(btn.dataset.view));
    });

    document.getElementById("pairToggleBtn").addEventListener("click", () => {
      els.pairBox.classList.toggle("hidden");
    });

    document.getElementById("saveIpBtn").addEventListener("click", () => {
      saveIp(els.addr.value);
    });

    document.getElementById("connectBtn").addEventListener("click", () => {
      const ip = els.addr.value.trim();
      if (!ip) return;
      saveIp(ip);
      api("/api/connect", { addr: ip });
    });

    document.getElementById("pairSubmitBtn").addEventListener("click", () => {
      api("/api/pair", {
        pair_addr: els.pairAddr.value.trim(),
        pin: els.pairPin.value.trim(),
      });
    });

    document.getElementById("launchPkgBtn").addEventListener("click", () => {
      launchApp(els.pkgInput.value);
    });

    els.pkgInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter") launchApp(els.pkgInput.value);
    });

    document.getElementById("sendTextBtn").addEventListener("click", sendText);
    els.textBox.addEventListener("keydown", (e) => {
      if (e.key === "Enter") sendText();
    });

    document.getElementById("syncBtn").addEventListener("click", () => api("/api/state"));

    els.token.addEventListener("change", () => {
      localStorage.setItem(STORAGE.token, els.token.value);
    });

    document.addEventListener("click", (e) => {
      const btn = e.target.closest("button");
      if (!btn) return;
      if (btn.dataset.key) {
        api("/api/key", {
          code: Number(btn.dataset.key),
          label: btn.dataset.label || `Key ${btn.dataset.key}`,
        });
      } else if (btn.dataset.cmd) {
        api("/api/cmd", {
          cmd: btn.dataset.cmd,
          label: btn.dataset.label || btn.dataset.cmd,
        });
      } else if (btn.dataset.pkg) {
        launchApp(btn.dataset.pkg);
      }
    });
  }

  function bindTouchpad() {
    const pad = document.getElementById("touchPad");
    const cursor = document.getElementById("touchCursor");
    const coordsEl = document.getElementById("padCoords");
    const clickBtn = document.getElementById("padClickBtn");
    const rightBtn = document.getElementById("padRightBtn");
    const centerBtn = document.getElementById("padCenterBtn");
    if (!pad || !cursor) return;

    const SCREEN_W = 1080;
    const SCREEN_H = 2400;
    const sensitivity = 2.2;

    let screenX = Math.round(SCREEN_W / 2);
    let screenY = Math.round(SCREEN_H / 2);
    let activeId = null;
    let lastClientX = 0;
    let lastClientY = 0;
    let startScreenX = screenX;
    let startScreenY = screenY;
    let totalMovedPx = 0;
    let lastSwipeSentAt = 0;

    function clamp(val, min, max) {
      return Math.max(min, Math.min(max, val));
    }

 

    function syncVisualCursor() {
      const rect = pad.getBoundingClientRect();
      const usableW = Math.max(1, rect.width - 16);
      const usableH = Math.max(1, rect.height - 16);
      const offsetX = ((screenX / SCREEN_W) - 0.5) * usableW;
      const offsetY = ((screenY / SCREEN_H) - 0.5) * usableH;
      cursor.style.transform = `translate(${offsetX.toFixed(1)}px, ${offsetY.toFixed(1)}px)`;
      if (coordsEl) coordsEl.textContent = `Screen: ${screenX}, ${screenY}`;
    }

    function sendTap(x, y) {
      api("/api/cmd", {
        cmd: `input tap ${x} ${y}`,
        label: `Tap (${x}, ${y})`,
      });
    }

    function sendSwipe(x1, y1, x2, y2, durationMs = 180) {
      api("/api/cmd", {
        cmd: `input swipe ${x1} ${y1} ${x2} ${y2} ${durationMs}`,
        label: `Swipe (${x1},${y1})→(${x2},${y2})`,
      });
    }

    pad.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      activeId = e.pointerId;
      pad.setPointerCapture(e.pointerId);
      lastClientX = e.clientX;
      lastClientY = e.clientY;
      startScreenX = screenX;
      startScreenY = screenY;
      totalMovedPx = 0;
    });

  pad.addEventListener("pointermove", (e) => {
      if (e.pointerId !== activeId) return;
      const dx = e.clientX - lastClientX;
      const dy = e.clientY - lastClientY;
      lastClientX = e.clientX;
      lastClientY = e.clientY;
      totalMovedPx += Math.hypot(dx, dy);

      screenX = clamp(Math.round(screenX + dx * sensitivity), 0, SCREEN_W);
      screenY = clamp(Math.round(screenY + dy * sensitivity), 0, SCREEN_H);
      syncVisualCursor();
    });

  function finishTouch(e) {
      if (e.pointerId !== activeId) return;
      activeId = null;

      if (totalMovedPx < 10) {
        sendTap(screenX, screenY);
      } else if (Math.hypot(screenX - startScreenX, screenY - startScreenY) > 30) {
        sendSwipe(startScreenX, startScreenY, screenX, screenY, 140);
      }
    }

    pad.addEventListener("pointerup", finishTouch);
    pad.addEventListener("pointercancel", finishTouch);

    if (clickBtn) {
      clickBtn.addEventListener("click", () => sendTap(screenX, screenY));
    }
    if (rightBtn) {
      rightBtn.addEventListener("click", () => sendSwipe(screenX, screenY, screenX, screenY, 600));
    }
    if (centerBtn) {
      centerBtn.addEventListener("click", () => {
        screenX = Math.round(SCREEN_W / 2);
        screenY = Math.round(SCREEN_H / 2);
        syncVisualCursor();
      });
    }

    syncVisualCursor();
  }

  function init() {
    applyTheme(getPreferredTheme());
    switchView(localStorage.getItem(STORAGE.view) || "remote");

    els.token.value = localStorage.getItem(STORAGE.token) || "";
    const lastIp = localStorage.getItem(STORAGE.lastIp);
    if (lastIp) els.addr.value = lastIp;

    if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js").catch(() => {});
}
    renderSavedIps();
    bindEvents();
    bindTouchpad();

    api("/api/state");
    setInterval(() => api("/api/state"), 2500);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();