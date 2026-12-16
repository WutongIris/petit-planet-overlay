(() => {
  "use strict";

  const DEFAULT_WIKI_BASE = "https://petit-planet-wiki.wuiris.com";

  const KIND_LABELS = {
    item: "道具 / 素材",
    creature: "生物图鉴",
    recipe: "研发配方",
    cook: "烹饪食谱",
    crop: "农作物",
    flower: "花卉",
    npc: "居民",
    quest: "任务",
    furniture: "家具",
  };

  function getWikiBase() {
    const raw = window.__WIKI_ASSET_BASE__ || DEFAULT_WIKI_BASE;
    return String(raw).replace(/\/+$/, "");
  }

  function imgUrl(iconPath) {
    if (!iconPath) return "";
    if (/^https?:\/\//i.test(iconPath)) return iconPath;
    const clean = String(iconPath).replace(/^\/+/, "");
    return `${getWikiBase()}/images/${clean}`;
  }

  function kindLabel(kind) {
    return KIND_LABELS[kind] || kind || "条目";
  }

  function escapeHtml(text) {
    return String(text ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  async function invokeTauri(cmd, args) {
    const internals = window.__TAURI_INTERNALS__;
    if (internals && typeof internals.invoke === "function") {
      return internals.invoke(cmd, args || {});
    }
    return null;
  }

  // ---- Navigation State ----
  const state = {
    currentRoute: "/",
    history: ["/"],
    lookup: {
      matched: false,
      name: "",
      id: null,
      kind: "",
      route: null,
      ocr_text: "",
      elapsed_ms: 0,
      candidates: [],
      error: null,
      cooking_context: null,
      free_explore_context: null,
      gift_context: null,
    },
    freeExploreExpanded: true,
    freeSlotFilter: null,
    freeCookwareFilter: "全部",
    hotkeyStatus: {
      modifiers: [],
      key: "F4",
      vk: 0x73,
      label: "F4",
      registered: true,
      fallback_polling: false,
      error: null,
    },
    preferencesOpen: false,
    recordingHotkey: false,
    draftModifiers: [],
    draftKey: "F4",
    draftVk: 0x73,
    dataSync: null,
    appUpdate: null,
    envReport: null,
    envRepairingId: null,
    windowPrefs: {
      locked: false,
      bounds: null,
    },
  };

  // ---- DOM Refs ----
  const elOverlayShell = document.getElementById("overlay-shell");
  const elHeaderBar = document.querySelector(".header-bar");
  const elFrame = document.getElementById("wiki-frame");
  const elFrameStatus = document.getElementById("frame-status");
  const elFrameStatusText = document.getElementById("frame-status-text");
  const elBtnFrameRetry = document.getElementById("btn-frame-retry");

  const elBtnBack = document.getElementById("btn-back");
  const elBtnRescan = document.getElementById("btn-rescan");
  const elSearchForm = document.getElementById("search-form");
  const elSearchInput = document.getElementById("search-input");
  const elSearchDropdown = document.getElementById("search-dropdown");
  const elEnvWarnBadge = document.getElementById("env-warn-badge");
  const elAppUpdateBadge = document.getElementById("app-update-badge");
  const elSyncBadge = document.getElementById("sync-badge");
  const elElapsedBadge = document.getElementById("elapsed-badge");
  const elBtnWinLock = document.getElementById("btn-win-lock");
  const elBtnPrefs = document.getElementById("btn-prefs");
  const elBtnHide = document.getElementById("btn-hide");

  const elCandidatesBar = document.getElementById("candidates-bar");
  const elCookingBanner = document.getElementById("cooking-banner");
  const elFreeExploreDrawer = document.getElementById("free-explore-drawer");
  const elGiftBanner = document.getElementById("gift-banner");

  // Modal DOM
  const elPrefsModal = document.getElementById("prefs-modal");
  const elBtnPrefsClose = document.getElementById("btn-prefs-close");
  const elBtnPrefsCancel = document.getElementById("btn-prefs-cancel");
  const elBtnPrefsSave = document.getElementById("btn-prefs-save");
  const elBtnPrefsReset = document.getElementById("btn-prefs-reset");
  const elDraftLabel = document.getElementById("prefs-draft-label");
  const elRegState = document.getElementById("prefs-reg-state");
  const elModeNote = document.getElementById("prefs-mode-note");
  const elBtnRecord = document.getElementById("btn-record");
  const elBtnRecordCancel = document.getElementById("btn-record-cancel");
  const elLiveHint = document.getElementById("prefs-live-hint");
  const elPresets = document.getElementById("prefs-presets");
  const elModifiers = document.getElementById("prefs-modifiers");
  const elKeySelect = document.getElementById("prefs-key-select");
  const elAppVersion = document.getElementById("prefs-app-version");
  const elAppUpdateText = document.getElementById("app-update-text");
  const elDataSyncText = document.getElementById("data-sync-text");
  const elDataSyncMeta = document.getElementById("data-sync-meta");
  const elBtnAppDownload = document.getElementById("btn-app-download");
  const elBtnSyncData = document.getElementById("btn-sync-data");
  const elCaution = document.getElementById("prefs-caution");
  const elPrefsMessage = document.getElementById("prefs-message");
  const elWinLayoutSummary = document.getElementById("win-layout-summary");
  const elBtnPrefsWinLock = document.getElementById("btn-prefs-win-lock");
  const elBtnPrefsWinReset = document.getElementById("btn-prefs-win-reset");
  const elEnvSummaryPill = document.getElementById("env-summary-pill");
  const elBtnEnvRecheck = document.getElementById("btn-env-recheck");
  const elEnvList = document.getElementById("env-list");
  const elEnvActionMsg = document.getElementById("env-action-msg");

  // ---- Iframe Navigation ----
  function normalizeRoute(route) {
    if (!route) return "/";
    return route.startsWith("/") ? route : `/${route}`;
  }

  let frameLoadedOnce = false;
  let frameLoadTimer = null;

  function loadWikiRoute(route, pushHistory = true) {
    const clean = normalizeRoute(route);
    if (pushHistory && state.currentRoute !== clean) {
      state.history.push(clean);
    }
    state.currentRoute = clean;
    elBtnBack.disabled = state.history.length <= 1;

    const targetSrc = `${getWikiBase()}/?embed=1#${clean}`;
    if (!frameLoadedOnce) {
      elFrameStatus.classList.remove("hidden");
      elFrameStatusText.textContent = "正在加载在线博物志…";
      elBtnFrameRetry.classList.add("hidden");
      window.clearTimeout(frameLoadTimer);
      frameLoadTimer = window.setTimeout(() => {
        if (!frameLoadedOnce) {
          elFrameStatusText.textContent = "加载时间较长，请检查网络连接后重试";
          elBtnFrameRetry.classList.remove("hidden");
        }
      }, 10000);
    }
    elFrame.src = targetSrc;
    renderCandidatesBar();
    renderCookingBanner();
    renderGiftBanner();
  }

  elFrame.addEventListener("load", () => {
    frameLoadedOnce = true;
    window.clearTimeout(frameLoadTimer);
    elFrameStatus.classList.add("hidden");
  });

  elBtnFrameRetry.addEventListener("click", () => {
    frameLoadedOnce = false;
    loadWikiRoute(state.currentRoute, false);
  });

  elBtnBack.addEventListener("click", () => {
    if (state.history.length > 1) {
      state.history.pop();
      const prev = state.history[state.history.length - 1] || "/";
      loadWikiRoute(prev, false);
    }
  });

  elBtnRescan.addEventListener("click", async () => {
    await invokeTauri("rescan_active_window");
  });

  elBtnHide.addEventListener("click", () => {
    void hideOverlay();
  });

  async function hideOverlay() {
    closePreferences();
    await invokeTauri("hide_overlay");
  }

  // ---- Search Bar ----
  let searchTimer = null;

  async function performSearch(query) {
    const q = query.trim();
    if (!q) {
      elSearchDropdown.classList.add("hidden");
      elSearchDropdown.innerHTML = "";
      return;
    }

    elSearchDropdown.classList.remove("hidden");
    elSearchDropdown.innerHTML = '<div class="search-empty">检索中…</div>';

    try {
      const results = await invokeTauri("search_catalog", { query: q, limit: 12 });
      if (!Array.isArray(results)) {
        elSearchDropdown.innerHTML =
          '<div class="search-empty">浏览器预览模式暂未连接本地索引</div>';
        return;
      }
      if (results.length === 0) {
        elSearchDropdown.innerHTML = '<div class="search-empty">未找到匹配条目</div>';
        return;
      }

      elSearchDropdown.innerHTML = results
        .map((it, idx) => {
          const iconSrc = it.icon ? imgUrl(it.icon) : "";
          const iconHtml = iconSrc
            ? `<img class="search-item-icon" src="${escapeHtml(iconSrc)}" alt="${escapeHtml(it.name)}" />`
            : "";
          return `
            <button type="button" class="search-item" data-idx="${idx}">
              <span class="search-item-main">
                ${iconHtml}
                <span class="search-item-name">${escapeHtml(it.name)}</span>
                <span class="search-item-id">#${escapeHtml(it.id)}</span>
              </span>
              <span class="search-item-kind">${escapeHtml(kindLabel(it.kind))}</span>
            </button>
          `;
        })
        .join("");

      Array.from(elSearchDropdown.querySelectorAll(".search-item")).forEach((btn) => {
        btn.addEventListener("click", () => {
          const item = results[Number(btn.getAttribute("data-idx"))];
          if (!item) return;
          elSearchDropdown.classList.add("hidden");
          elSearchInput.value = "";
          loadWikiRoute(item.route || `/items?q=${encodeURIComponent(item.name)}`);
        });
      });
    } catch {
      elSearchDropdown.innerHTML = '<div class="search-empty">检索失败，请稍后重试</div>';
    }
  }

  elSearchInput.addEventListener("input", () => {
    window.clearTimeout(searchTimer);
    const val = elSearchInput.value;
    searchTimer = window.setTimeout(() => void performSearch(val), 120);
  });

  elSearchInput.addEventListener("focus", () => {
    if (elSearchInput.value.trim() && elSearchDropdown.innerHTML) {
      elSearchDropdown.classList.remove("hidden");
    }
  });

  document.addEventListener("click", (e) => {
    if (!e.target.closest(".search-wrap")) {
      elSearchDropdown.classList.add("hidden");
    }
  });

  elSearchForm.addEventListener("submit", (e) => {
    e.preventDefault();
    const q = elSearchInput.value.trim();
    if (!q) return;
    elSearchDropdown.classList.add("hidden");
    elSearchInput.value = "";
    loadWikiRoute(`/items?q=${encodeURIComponent(q)}`);
  });

  // ---- Banner Renderers ----
  function renderElapsedBadge() {
    const ms = state.lookup.elapsed_ms || 0;
    if (ms <= 0) {
      elElapsedBadge.classList.add("hidden");
      return;
    }
    elElapsedBadge.classList.remove("hidden");
    elElapsedBadge.textContent = state.lookup.matched
      ? `${state.lookup.name} · ${ms}ms`
      : `未命中 · ${ms}ms`;
  }

  function renderCandidatesBar() {
    const { ocr_text, candidates, error } = state.lookup;
    if (!ocr_text && candidates.length <= 1 && !error) {
      elCandidatesBar.classList.add("hidden");
      elCandidatesBar.innerHTML = "";
      return;
    }

    elCandidatesBar.classList.remove("hidden");
    if (error) {
      elCandidatesBar.innerHTML = `<span class="cand-error">${escapeHtml(error)}</span>`;
      return;
    }

    if (candidates.length > 0) {
      const currentPath = state.currentRoute.split("?")[0];
      elCandidatesBar.innerHTML =
        '<span class="cand-label">识别候选:</span>' +
        candidates
          .map((cand, idx) => {
            const active = currentPath === cand.route ? "active" : "";
            return `
              <button type="button" class="cand-btn ${active}" data-cand-idx="${idx}">
                ${escapeHtml(cand.name)}
                <span class="cand-kind">(${escapeHtml(kindLabel(cand.kind))})</span>
              </button>
            `;
          })
          .join("");

      Array.from(elCandidatesBar.querySelectorAll(".cand-btn")).forEach((btn) => {
        btn.addEventListener("click", () => {
          const cand = candidates[Number(btn.getAttribute("data-cand-idx"))];
          if (cand && cand.route) loadWikiRoute(cand.route);
        });
      });
      return;
    }

    elCandidatesBar.innerHTML = `<span>OCR 原文：「${escapeHtml(ocr_text)}」（未精确命中，请在上方检索框直接输入）</span>`;
  }

  function renderCookingBanner() {
    const ctx = state.lookup.cooking_context;
    if (!ctx) {
      elCookingBanner.classList.add("hidden");
      elCookingBanner.innerHTML = "";
      return;
    }

    elCookingBanner.classList.remove("hidden");
    elCookingBanner.className = "cooking-banner";

    if (ctx.mode === "cooking_explore_item") {
      if (ctx.is_ingredient === true) elCookingBanner.classList.add("tone-ok");
      else if (ctx.is_ingredient === false) elCookingBanner.classList.add("tone-bad");
      else elCookingBanner.classList.add("tone-neutral");
    } else {
      elCookingBanner.classList.add("tone-dark");
    }

    let leftHtml = "";
    if (ctx.mode === "cooking_explore_item") {
      const badge =
        ctx.is_ingredient === true
          ? '<span class="badge-ok">✓ 可作食材</span>'
          : ctx.is_ingredient === false
            ? '<span class="badge-bad">✗ 非菜肴材料</span>'
            : "";

      let summaryText = `探索菜肴：${escapeHtml(ctx.dish_name)}`;
      if (state.lookup.matched && ctx.is_ingredient === true) {
        summaryText = `「${escapeHtml(state.lookup.name)}」是「${escapeHtml(ctx.dish_name)}」的材料之一`;
      } else if (state.lookup.matched && ctx.is_ingredient === false) {
        summaryText = `「${escapeHtml(state.lookup.name)}」不是「${escapeHtml(ctx.dish_name)}」所需材料`;
      }

      const slotsHint =
        Array.isArray(ctx.matched_slots) && ctx.matched_slots.length > 0
          ? `<span style="font-size:11px;opacity:.85">（命中 ${escapeHtml(ctx.matched_slots.join("、"))}）</span>`
          : "";

      leftHtml = `${badge}<strong>${summaryText}</strong>${slotsHint}`;
    } else {
      const modeLabel = ctx.mode === "cooking_explore_dish" ? "探索菜肴" : "烹饪菜肴";
      const ings = Array.isArray(ctx.ingredients) ? ctx.ingredients : [];
      const ingsHtml = ings.length
        ? `<span style="font-size:11px;color:#c8bba7">所需材料：</span>` +
          ings.map((i) => `<span class="ing-pill dark">${escapeHtml(i.name)}</span>`).join("")
        : "";
      leftHtml = `<span class="badge-tag">${modeLabel}</span><strong>${escapeHtml(ctx.dish_name)}</strong>${ingsHtml}`;
    }

    let rightHtml = "";
    if (ctx.mode === "cooking_explore_item" && Array.isArray(ctx.ingredients) && ctx.ingredients.length > 0) {
      rightHtml +=
        `<span style="font-size:11px;opacity:.75">菜肴需要:</span>` +
        ctx.ingredients
          .map(
            (i) =>
              `<span class="ing-pill ${i.matched ? "matched" : ""}">${escapeHtml(i.name)}</span>`
          )
          .join("");
    }
    const currentPath = state.currentRoute.split("?")[0];
    if (ctx.dish_route && currentPath !== ctx.dish_route) {
      rightHtml += `<button type="button" class="banner-jump-btn" id="btn-jump-dish">查看「${escapeHtml(ctx.dish_name)}」›</button>`;
    }

    elCookingBanner.innerHTML = `
      <div class="banner-row">${leftHtml}</div>
      <div class="banner-row">${rightHtml}</div>
    `;

    const jumpBtn = document.getElementById("btn-jump-dish");
    if (jumpBtn && ctx.dish_route) {
      jumpBtn.addEventListener("click", () => loadWikiRoute(ctx.dish_route));
    }
  }

  function renderFreeExploreDrawer() {
    const ctx = state.lookup.free_explore_context;
    if (!ctx || !Array.isArray(ctx.recipes)) {
      elFreeExploreDrawer.classList.add("hidden");
      elFreeExploreDrawer.innerHTML = "";
      return;
    }

    elFreeExploreDrawer.classList.remove("hidden");
    const recipes = ctx.recipes;
    const filtered = recipes.filter((r) => {
      if (state.freeSlotFilter !== null && r.slot_count !== state.freeSlotFilter) return false;
      if (state.freeCookwareFilter !== "全部" && r.cookware !== state.freeCookwareFilter) return false;
      return true;
    });

    const slotOptions = Array.from(new Set(recipes.map((r) => r.slot_count))).sort((a, b) => a - b);
    const cwOptions = ["全部", ...Array.from(new Set(recipes.map((r) => r.cookware).filter(Boolean)))];

    const countForSlot = (sc) =>
      recipes.filter((r) => {
        if (sc !== null && r.slot_count !== sc) return false;
        if (state.freeCookwareFilter !== "全部" && r.cookware !== state.freeCookwareFilter) return false;
        return true;
      }).length;

    const slotBadge = ctx.detected_slot_count
      ? `<span class="meta-chip">右侧 ${escapeHtml(ctx.detected_slot_count)} 个槽位</span>`
      : "";
    const cwBadge = ctx.detected_cookware
      ? `<span class="meta-chip cw">当前厨具: ${escapeHtml(ctx.detected_cookware)}</span>`
      : "";

    let bodyHtml = "";
    if (state.freeExploreExpanded) {
      const slotButtonsHtml =
        `<button type="button" class="filter-btn ${state.freeSlotFilter === null ? "active-slot" : ""}" data-slot="all">全部 (${countForSlot(null)})</button>` +
        slotOptions
          .map(
            (sc) =>
              `<button type="button" class="filter-btn ${state.freeSlotFilter === sc ? "active-slot" : ""}" data-slot="${sc}">${sc} 格材料 (${countForSlot(sc)})</button>`
          )
          .join("");

      const cwBarHtml =
        cwOptions.length > 2
          ? `<div class="filter-group"><span class="filter-label">厨具:</span>${cwOptions
              .map(
                (cw) =>
                  `<button type="button" class="filter-btn ${state.freeCookwareFilter === cw ? "active-cw" : ""}" data-cw="${escapeHtml(cw)}">${escapeHtml(cw)}</button>`
              )
              .join("")}</div>`
          : "";

      const gridHtml =
        filtered.length === 0
          ? '<div class="search-empty" style="color:#bfb3a0;background:#1f1b17;border:1px solid #433a31">当前筛选条件下暂无匹配菜肴，请切换「材料数量」或「厨具」为全部查看。</div>'
          : `<div class="dish-grid">${filtered
              .map((dish, idx) => {
                const iconHtml = dish.icon
                  ? `<img class="dish-icon" src="${escapeHtml(imgUrl(dish.icon))}" alt="${escapeHtml(dish.name)}" />`
                  : "";
                const ingsHtml = (dish.ingredients || [])
                  .map(
                    (i) =>
                      `<span class="dish-ing-chip ${i.matched ? "matched" : ""}">${i.matched ? "✓ " : ""}${escapeHtml(i.name)}</span>`
                  )
                  .join("");
                return `
                  <button type="button" class="dish-card" data-dish-idx="${idx}">
                    ${iconHtml}
                    <div class="dish-meta">
                      <div class="dish-top">
                        <span class="dish-name">${escapeHtml(dish.name)}</span>
                        <span class="dish-cw">${escapeHtml(dish.cookware)} · ${escapeHtml(dish.slot_count)}格</span>
                      </div>
                      <div class="dish-ings">${ingsHtml}</div>
                    </div>
                  </button>
                `;
              })
              .join("")}</div>`;

      bodyHtml = `
        <div class="free-body">
          <div class="filter-bars">
            <div class="filter-group"><span class="filter-label">材料数量:</span>${slotButtonsHtml}</div>
            ${cwBarHtml}
          </div>
          ${gridHtml}
        </div>
      `;
    }

    elFreeExploreDrawer.innerHTML = `
      <div class="free-head">
        <div class="banner-row">
          <span class="badge-gold">自由探索烹饪</span>
          <span><strong>「${escapeHtml(ctx.item_name)}」可制作菜肴</strong> <span style="color:#cbbfa9">(${filtered.length} / ${recipes.length})</span></span>
          ${slotBadge}
          ${cwBadge}
        </div>
        <button type="button" id="btn-free-toggle" class="btn-dark">${
          state.freeExploreExpanded ? "收起菜谱 ▴" : "展开菜谱 ▾"
        }</button>
      </div>
      ${bodyHtml}
    `;

    const toggleBtn = document.getElementById("btn-free-toggle");
    if (toggleBtn) {
      toggleBtn.addEventListener("click", () => {
        state.freeExploreExpanded = !state.freeExploreExpanded;
        renderFreeExploreDrawer();
      });
    }

    Array.from(elFreeExploreDrawer.querySelectorAll("[data-slot]")).forEach((btn) => {
      btn.addEventListener("click", () => {
        const val = btn.getAttribute("data-slot");
        state.freeSlotFilter = val === "all" ? null : Number(val);
        renderFreeExploreDrawer();
      });
    });

    Array.from(elFreeExploreDrawer.querySelectorAll("[data-cw]")).forEach((btn) => {
      btn.addEventListener("click", () => {
        state.freeCookwareFilter = btn.getAttribute("data-cw") || "全部";
        renderFreeExploreDrawer();
      });
    });

    Array.from(elFreeExploreDrawer.querySelectorAll("[data-dish-idx]")).forEach((btn) => {
      btn.addEventListener("click", () => {
        const dish = filtered[Number(btn.getAttribute("data-dish-idx"))];
        if (dish && dish.route) loadWikiRoute(dish.route);
      });
    });
  }

  function renderGiftBanner() {
    const ctx = state.lookup.gift_context;
    if (!ctx) {
      elGiftBanner.classList.add("hidden");
      elGiftBanner.innerHTML = "";
      return;
    }

    elGiftBanner.classList.remove("hidden");
    const verdict = ctx.verdict || "neutral";
    elGiftBanner.className = `gift-banner verdict-${verdict}`;

    let badgeLabel = "赠礼对象";
    if (verdict === "love") badgeLabel = `♥ ${ctx.verdict_label}`;
    else if (verdict === "like") badgeLabel = `✓ ${ctx.verdict_label}`;
    else if (verdict === "dislike") badgeLabel = `⚠ ${ctx.verdict_label}`;
    else if (ctx.mode === "gift_evaluate") badgeLabel = `○ ${ctx.verdict_label}`;

    const badgeCls =
      verdict === "love"
        ? "v-love"
        : verdict === "like"
          ? "v-like"
          : verdict === "dislike"
            ? "v-dislike"
            : "v-neutral";

    const npcIconHtml = ctx.npc_icon
      ? `<img class="gift-avatar" src="${escapeHtml(imgUrl(ctx.npc_icon))}" alt="${escapeHtml(ctx.npc_name)}" />`
      : "";

    let giftHtml = "";
    if (ctx.mode === "gift_evaluate" && ctx.gift_name) {
      const giftIconHtml = ctx.gift_icon
        ? `<img class="gift-icon" src="${escapeHtml(imgUrl(ctx.gift_icon))}" alt="${escapeHtml(ctx.gift_name)}" />`
        : "";
      const tagHtml = ctx.gift_tag
        ? `<span style="font-size:11px;opacity:.75">(${escapeHtml(ctx.gift_tag)})</span>`
        : "";
      giftHtml = `<span style="opacity:.65">◂ 收到礼物</span>${giftIconHtml}<strong>「${escapeHtml(ctx.gift_name)}」</strong>${tagHtml}`;
    }

    let detailHtml = "";
    if (ctx.mode === "gift_evaluate") {
      detailHtml =
        Array.isArray(ctx.matched_labels) && ctx.matched_labels.length > 0
          ? `<span style="font-size:11px">· 命中「${escapeHtml(ctx.matched_labels.join("、"))}」</span>`
          : `<span style="font-size:11px">· 未命中该居民的喜爱、好感或反感偏好</span>`;
    } else {
      detailHtml = `<span style="font-size:11px;opacity:.8">· 点选右侧任意礼品后按快捷键，可自动识别该礼品对 ${escapeHtml(ctx.npc_name)} 的喜好性质</span>`;
    }

    const currentPath = state.currentRoute.split("?")[0];
    let actionsHtml = "";
    if (ctx.gift_route && currentPath !== ctx.gift_route.split("?")[0]) {
      actionsHtml += `<button type="button" class="banner-jump-btn" id="btn-jump-gift">查看「${escapeHtml(ctx.gift_name)}」详情 ›</button>`;
    }
    if (ctx.npc_route && currentPath !== ctx.npc_route) {
      actionsHtml += `<button type="button" class="banner-jump-btn" id="btn-jump-npc">回到「${escapeHtml(ctx.npc_name)}」赠礼页 ›</button>`;
    }

    const loves = Array.isArray(ctx.loves) ? ctx.loves : [];
    const likes = Array.isArray(ctx.likes) ? ctx.likes : [];
    const dislikes = Array.isArray(ctx.dislikes) ? ctx.dislikes : [];
    let prefsHtml = "";
    if (loves.length || likes.length || dislikes.length) {
      prefsHtml = `<div class="gift-prefs-row">`;
      if (loves.length) {
        prefsHtml += `<span style="font-weight:600;color:#7e1f28">喜爱:</span>${loves
          .map((lv) => `<span class="gift-pref-chip-love">${escapeHtml(lv.label)}</span>`)
          .join("")}`;
      }
      if (likes.length) {
        prefsHtml += `<span style="font-weight:600;color:#2d6e39">好感:</span>${likes
          .map((lk) => `<span class="gift-pref-chip-like">${escapeHtml(lk)}</span>`)
          .join("")}`;
      }
      if (dislikes.length) {
        prefsHtml += `<span style="font-weight:600;color:#6e6359">反感:</span>${dislikes
          .map((dl) => `<span class="gift-pref-chip-dislike">${escapeHtml(dl)}</span>`)
          .join("")}`;
      }
      prefsHtml += `</div>`;
    }

    elGiftBanner.innerHTML = `
      <div class="gift-top">
        <div class="banner-row">
          <span class="gift-verdict-badge ${badgeCls}">${escapeHtml(badgeLabel)}</span>
          ${npcIconHtml}
          <strong>${escapeHtml(ctx.npc_name)}</strong>
          ${giftHtml}
          ${detailHtml}
        </div>
        <div class="banner-row">${actionsHtml}</div>
      </div>
      ${prefsHtml}
    `;

    const jumpGift = document.getElementById("btn-jump-gift");
    if (jumpGift && ctx.gift_route) {
      jumpGift.addEventListener("click", () => loadWikiRoute(ctx.gift_route));
    }
    const jumpNpc = document.getElementById("btn-jump-npc");
    if (jumpNpc && ctx.npc_route) {
      jumpNpc.addEventListener("click", () => loadWikiRoute(`${ctx.npc_route}?section=gift`));
    }
  }

  // ---- Apply Overlay Lookup ----
  function applyLookup(payload) {
    if (!payload) return;
    state.lookup = {
      matched: Boolean(payload.matched),
      name: payload.name || "",
      id: payload.id ?? null,
      kind: payload.kind || "",
      route: payload.route ?? null,
      ocr_text: payload.ocr_text || "",
      elapsed_ms: payload.elapsed_ms || 0,
      candidates: Array.isArray(payload.candidates) ? payload.candidates : [],
      error: payload.error ?? null,
      cooking_context: payload.cooking_context ?? null,
      free_explore_context: payload.free_explore_context ?? null,
      gift_context: payload.gift_context ?? null,
    };

    if (state.lookup.free_explore_context) {
      const ctx = state.lookup.free_explore_context;
      state.freeExploreExpanded = true;
      state.freeSlotFilter =
        ctx.detected_slot_count && ctx.recipes.some((r) => r.slot_count === ctx.detected_slot_count)
          ? ctx.detected_slot_count
          : null;
      state.freeCookwareFilter =
        ctx.detected_cookware && ctx.recipes.some((r) => r.cookware === ctx.detected_cookware)
          ? ctx.detected_cookware
          : "全部";
    }

    renderElapsedBadge();
    renderCandidatesBar();
    renderCookingBanner();
    renderFreeExploreDrawer();
    renderGiftBanner();

    if (payload.route) {
      loadWikiRoute(payload.route);
    }
  }

  // ---- Preferences / Hotkey Modal ----
  const KEY_TABLE = {
    F1: { label: "F1", vk: 0x70 },
    F2: { label: "F2", vk: 0x71 },
    F3: { label: "F3", vk: 0x72 },
    F4: { label: "F4", vk: 0x73 },
    F5: { label: "F5", vk: 0x74 },
    F6: { label: "F6", vk: 0x75 },
    F7: { label: "F7", vk: 0x76 },
    F8: { label: "F8", vk: 0x77 },
    F9: { label: "F9", vk: 0x78 },
    F10: { label: "F10", vk: 0x79 },
    F11: { label: "F11", vk: 0x7a },
    F12: { label: "F12", vk: 0x7b },
    Space: { label: "Space", vk: 0x20 },
    Tab: { label: "Tab", vk: 0x09 },
    Backquote: { label: "`", vk: 0xc0 },
    Minus: { label: "-", vk: 0xbd },
    Equal: { label: "=", vk: 0xbb },
    BracketLeft: { label: "[", vk: 0xdb },
    BracketRight: { label: "]", vk: 0xdd },
    Backslash: { label: "\\", vk: 0xdc },
    Semicolon: { label: ";", vk: 0xba },
    Quote: { label: "'", vk: 0xde },
    Comma: { label: ",", vk: 0xbc },
    Period: { label: ".", vk: 0xbe },
    Slash: { label: "/", vk: 0xbf },
    Insert: { label: "Insert", vk: 0x2d },
    Delete: { label: "Delete", vk: 0x2e },
    Home: { label: "Home", vk: 0x24 },
    End: { label: "End", vk: 0x23 },
    PageUp: { label: "PageUp", vk: 0x21 },
    PageDown: { label: "PageDown", vk: 0x22 },
    ArrowUp: { label: "Up", vk: 0x26 },
    ArrowDown: { label: "Down", vk: 0x28 },
    ArrowLeft: { label: "Left", vk: 0x25 },
    ArrowRight: { label: "Right", vk: 0x27 },
  };
  for (let i = 65; i <= 90; i++) {
    const ch = String.fromCharCode(i);
    KEY_TABLE[`Key${ch}`] = { label: ch, vk: i };
  }
  for (let i = 0; i <= 9; i++) {
    KEY_TABLE[`Digit${i}`] = { label: String(i), vk: 0x30 + i };
    KEY_TABLE[`Numpad${i}`] = { label: `Num${i}`, vk: 0x60 + i };
  }

  const SELECT_OPTIONS = [
    ...Array.from({ length: 12 }, (_, idx) => ({ label: `F${idx + 1}`, vk: 0x70 + idx })),
    ...Array.from({ length: 26 }, (_, idx) => ({ label: String.fromCharCode(65 + idx), vk: 65 + idx })),
    ...Array.from({ length: 10 }, (_, idx) => ({ label: String(idx), vk: 0x30 + idx })),
    { label: "`", vk: 0xc0 },
    { label: "Space", vk: 0x20 },
    { label: "Tab", vk: 0x09 },
    { label: "Insert", vk: 0x2d },
    { label: "Delete", vk: 0x2e },
    { label: "Home", vk: 0x24 },
    { label: "End", vk: 0x23 },
  ];

  const PRESETS = [
    { label: "F4 (默认)", modifiers: [], key: "F4", vk: 0x73 },
    { label: "F6", modifiers: [], key: "F6", vk: 0x75 },
    { label: "F8", modifiers: [], key: "F8", vk: 0x77 },
    { label: "Alt + Q", modifiers: ["Alt"], key: "Q", vk: 0x51 },
    { label: "Ctrl + F4", modifiers: ["Ctrl"], key: "F4", vk: 0x73 },
    { label: "Ctrl + Shift + E", modifiers: ["Ctrl", "Shift"], key: "E", vk: 0x45 },
  ];

  const ALL_MODIFIERS = ["Ctrl", "Alt", "Shift", "Win"];

  function initPrefsControls() {
    elKeySelect.innerHTML = SELECT_OPTIONS.map(
      (k) => `<option value="${k.vk}">${escapeHtml(k.label)}</option>`
    ).join("");
  }

  function applyHotkeyStatus(st) {
    if (!st) return;
    state.hotkeyStatus = {
      modifiers: Array.isArray(st.modifiers) ? st.modifiers : [],
      key: st.key || "F4",
      vk: typeof st.vk === "number" ? st.vk : 0x73,
      label: st.label || "F4",
      registered: Boolean(st.registered),
      fallback_polling: Boolean(st.fallback_polling),
      error: st.error ?? null,
    };
    elBtnPrefs.textContent = `快捷键: ${state.hotkeyStatus.label}`;
    elBtnHide.title = `按 ${state.hotkeyStatus.label} 或 ESC 关闭遮罩`;
  }

  function renderWindowLayoutPrefs() {
    const wp = state.windowPrefs || { locked: false, bounds: null };
    const locked = Boolean(wp.locked);
    if (elOverlayShell) {
      elOverlayShell.classList.toggle("is-locked", locked);
    }
    if (elBtnWinLock) {
      elBtnWinLock.classList.toggle("is-locked", locked);
      elBtnWinLock.textContent = locked ? "🔒 已锁定" : "🔓 可调整";
      elBtnWinLock.title = locked
        ? "窗口位置和大小已锁定；点击解锁后可拖动顶栏移动或拖动边框缩放"
        : "拖动顶栏移动位置、拖动边框调整大小；点击锁定防止误触";
    }
    if (elBtnPrefsWinLock) {
      elBtnPrefsWinLock.textContent = locked ? "🔒 解锁以调整" : "🔓 锁定窗口";
    }
    if (elWinLayoutSummary) {
      if (wp.bounds && typeof wp.bounds.width === "number" && typeof wp.bounds.height === "number") {
        elWinLayoutSummary.textContent = `已记忆：${wp.bounds.width} × ${wp.bounds.height} · 位置 (${wp.bounds.x}, ${wp.bounds.y})${locked ? "（已锁定）" : ""}`;
      } else {
        elWinLayoutSummary.textContent = locked
          ? "自适应居中（已锁定，解锁后可自由拖动调节）"
          : "自适应居中（拖动顶栏或边框后自动记忆）";
      }
    }
  }

  function applyWindowLayoutPrefs(prefs) {
    if (!prefs) return;
    state.windowPrefs = {
      locked: Boolean(prefs.locked),
      bounds: prefs.bounds || null,
    };
    renderWindowLayoutPrefs();
  }

  async function refreshPreferences() {
    try {
      const [hkRes, wpRes] = await Promise.all([
        invokeTauri("get_preferences"),
        invokeTauri("get_window_layout_prefs"),
      ]);
      if (hkRes) applyHotkeyStatus(hkRes);
      if (wpRes) applyWindowLayoutPrefs(wpRes);
    } catch {
      // ignore
    }
  }

  async function toggleWindowLocked() {
    const nextLocked = !(state.windowPrefs && state.windowPrefs.locked);
    try {
      const res = await invokeTauri("set_window_locked", { locked: nextLocked });
      if (res) {
        applyWindowLayoutPrefs(res);
      } else {
        applyWindowLayoutPrefs({ ...(state.windowPrefs || {}), locked: nextLocked });
      }
      if (state.preferencesOpen) {
        showPrefsMessage(
          true,
          nextLocked ? "已锁定悬浮窗位置与大小。" : "已解锁：可拖动顶栏移动，拖动边框缩放。"
        );
      }
    } catch (e) {
      if (state.preferencesOpen) showPrefsMessage(false, `切换锁定状态失败：${String(e)}`);
    }
  }

  if (elHeaderBar) {
    elHeaderBar.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      if (state.windowPrefs && state.windowPrefs.locked) return;
      const target = e.target;
      if (
        target &&
        typeof target.closest === "function" &&
        target.closest("button, input, select, textarea, a, .search-wrap, .resize-handle")
      ) {
        return;
      }
      e.preventDefault();
      void invokeTauri("start_window_drag");
    });
  }

  Array.from(document.querySelectorAll("[data-resize-dir]")).forEach((handle) => {
    handle.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      if (state.windowPrefs && state.windowPrefs.locked) return;
      const direction = handle.getAttribute("data-resize-dir");
      if (!direction) return;
      e.preventDefault();
      e.stopPropagation();
      void invokeTauri("start_window_resize", { direction });
    });
  });

  if (elBtnWinLock) {
    elBtnWinLock.addEventListener("click", () => {
      void toggleWindowLocked();
    });
  }
  if (elBtnPrefsWinLock) {
    elBtnPrefsWinLock.addEventListener("click", () => {
      void toggleWindowLocked();
    });
  }
  if (elBtnPrefsWinReset) {
    elBtnPrefsWinReset.addEventListener("click", async () => {
      elBtnPrefsWinReset.disabled = true;
      try {
        const res = await invokeTauri("reset_window_bounds");
        if (res) {
          applyWindowLayoutPrefs(res);
        } else {
          applyWindowLayoutPrefs({ ...(state.windowPrefs || {}), bounds: null });
        }
        showPrefsMessage(true, "已恢复默认自适应居中位置与大小。");
      } catch (e) {
        showPrefsMessage(false, `重置窗口失败：${String(e)}`);
      } finally {
        elBtnPrefsWinReset.disabled = false;
      }
    });
  }

  async function setHotkeyRecording(active) {
    state.recordingHotkey = active;
    elBtnRecord.classList.toggle("recording", active);
    elBtnRecord.textContent = active ? "请直接按下目标快捷键…" : "点击录制新快捷键 / 组合键";
    elBtnRecordCancel.classList.toggle("hidden", !active);
    if (!active) elLiveHint.classList.add("hidden");
    try {
      await invokeTauri("set_hotkey_recording", { recording: active });
    } catch {
      // ignore
    }
  }

  function renderPrefsModalState() {
    const label =
      state.draftModifiers.length > 0
        ? `${state.draftModifiers.join(" + ")} + ${state.draftKey}`
        : state.draftKey;
    elDraftLabel.textContent = label;
    elRegState.textContent = state.hotkeyStatus.registered
      ? "已全局注册"
      : state.hotkeyStatus.fallback_polling
        ? "兼容轮询中"
        : "未注册";
    elModeNote.textContent = state.hotkeyStatus.fallback_polling
      ? "使用兼容热键轮询（适用于部分独占全屏场景）"
      : "支持单键与多键组合，立即生效";

    elPresets.innerHTML = PRESETS.map((p, idx) => {
      const active =
        p.vk === state.draftVk &&
        p.modifiers.join("+") === state.draftModifiers.join("+")
          ? "active"
          : "";
      return `<button type="button" class="preset-btn ${active}" data-preset="${idx}">${escapeHtml(p.label)}</button>`;
    }).join("");

    Array.from(elPresets.querySelectorAll("[data-preset]")).forEach((btn) => {
      btn.addEventListener("click", () => {
        const p = PRESETS[Number(btn.getAttribute("data-preset"))];
        if (!p) return;
        void setHotkeyRecording(false);
        state.draftModifiers = [...p.modifiers];
        state.draftKey = p.key;
        state.draftVk = p.vk;
        elPrefsMessage.classList.add("hidden");
        renderPrefsModalState();
      });
    });

    elModifiers.innerHTML = ALL_MODIFIERS.map((m) => {
      const active = state.draftModifiers.includes(m) ? "active" : "";
      return `<button type="button" class="mod-btn ${active}" data-mod="${m}">${m}</button>`;
    }).join("");

    Array.from(elModifiers.querySelectorAll("[data-mod]")).forEach((btn) => {
      btn.addEventListener("click", () => {
        const mod = btn.getAttribute("data-mod");
        const next = new Set(state.draftModifiers);
        if (next.has(mod)) next.delete(mod);
        else next.add(mod);
        state.draftModifiers = ALL_MODIFIERS.filter((m) => next.has(m));
        elPrefsMessage.classList.add("hidden");
        renderPrefsModalState();
      });
    });

    elKeySelect.value = String(state.draftVk);

    let caution = "";
    if (state.draftModifiers.length === 0 && (state.draftKey === "F1" || state.draftKey === "F2")) {
      caution = `注意：单键 ${state.draftKey} 可能与游戏内默认功能冲突，建议使用 F4 或组合键。`;
    } else if (state.draftModifiers.length === 1 && state.draftModifiers[0] === "Alt" && state.draftKey === "F4") {
      caution = "注意：Alt + F4 是 Windows 关闭当前窗口快捷键，不建议设置为热键。";
    }
    if (caution) {
      elCaution.textContent = caution;
      elCaution.classList.remove("hidden");
    } else {
      elCaution.classList.add("hidden");
    }
  }

  function showPrefsMessage(ok, text) {
    elPrefsMessage.textContent = text;
    elPrefsMessage.classList.remove("hidden", "error");
    if (!ok) elPrefsMessage.classList.add("error");
  }

  function openPreferences() {
    state.preferencesOpen = true;
    void invokeTauri("set_modal_open", { open: true });
    state.draftModifiers = [...state.hotkeyStatus.modifiers];
    state.draftKey = state.hotkeyStatus.key;
    state.draftVk = state.hotkeyStatus.vk;
    elPrefsMessage.classList.add("hidden");
    elLiveHint.classList.add("hidden");
    elPrefsModal.classList.remove("hidden");
    renderPrefsModalState();
    void refreshPreferences();
    void recheckEnvironment(true);
  }

  function closePreferences() {
    void setHotkeyRecording(false);
    state.preferencesOpen = false;
    void invokeTauri("set_modal_open", { open: false });
    elPrefsModal.classList.add("hidden");
  }

  document.getElementById("overlay-backdrop").addEventListener("click", (e) => {
    if (e.target === e.currentTarget) void hideOverlay();
  });

  window.addEventListener("message", (e) => {
    if (e.data && e.data.type === "petit-wiki-escape") {
      if (state.preferencesOpen) {
        closePreferences();
      } else {
        void hideOverlay();
      }
    }
  });

  elBtnPrefs.addEventListener("click", openPreferences);
  elEnvWarnBadge.addEventListener("click", openPreferences);
  elSyncBadge.addEventListener("click", openPreferences);
  elAppUpdateBadge.addEventListener("click", openPreferences);
  elBtnPrefsClose.addEventListener("click", closePreferences);
  elBtnPrefsCancel.addEventListener("click", closePreferences);
  elPrefsModal.addEventListener("click", (e) => {
    if (e.target === elPrefsModal) closePreferences();
  });

  elKeySelect.addEventListener("change", () => {
    const vk = Number(elKeySelect.value);
    const hit = SELECT_OPTIONS.find((k) => k.vk === vk);
    if (hit) {
      state.draftKey = hit.label;
      state.draftVk = hit.vk;
      elPrefsMessage.classList.add("hidden");
      renderPrefsModalState();
    }
  });

  elBtnRecord.addEventListener("click", () => {
    elPrefsMessage.classList.add("hidden");
    elLiveHint.textContent = "请按下想要绑定的快捷键或组合键（例如 Ctrl + F4、Alt + Q）…";
    elLiveHint.classList.remove("hidden");
    void setHotkeyRecording(true);
  });

  elBtnRecordCancel.addEventListener("click", () => {
    void setHotkeyRecording(false);
  });

  elBtnPrefsReset.addEventListener("click", async () => {
    elBtnPrefsReset.disabled = true;
    try {
      const res = await invokeTauri("reset_hotkey");
      if (res) {
        applyHotkeyStatus(res);
      } else {
        applyHotkeyStatus({ modifiers: [], key: "F4", vk: 0x73, label: "F4", registered: true });
      }
      state.draftModifiers = [...state.hotkeyStatus.modifiers];
      state.draftKey = state.hotkeyStatus.key;
      state.draftVk = state.hotkeyStatus.vk;
      renderPrefsModalState();
      showPrefsMessage(true, `已恢复默认快捷键「${state.hotkeyStatus.label}」。`);
    } catch (e) {
      showPrefsMessage(false, `重置失败：${String(e)}`);
    } finally {
      elBtnPrefsReset.disabled = false;
    }
  });

  elBtnPrefsSave.addEventListener("click", async () => {
    elBtnPrefsSave.disabled = true;
    try {
      const payload = {
        modifiers: [...state.draftModifiers],
        key: state.draftKey,
        vk: state.draftVk,
      };
      const res = await invokeTauri("set_hotkey", payload);
      if (res) {
        applyHotkeyStatus(res);
        showPrefsMessage(
          !res.error,
          res.error
            ? `已更新为「${res.label}」（兼容模式：${res.error}）`
            : `已保存并生效：当前快捷键为「${res.label}」。`
        );
      } else {
        const label =
          payload.modifiers.length > 0 ? `${payload.modifiers.join(" + ")} + ${payload.key}` : payload.key;
        applyHotkeyStatus({ ...payload, label, registered: true });
        showPrefsMessage(true, `预览保存成功：${label}`);
      }
    } catch (e) {
      showPrefsMessage(false, `保存失败：${String(e)}`);
    } finally {
      elBtnPrefsSave.disabled = false;
    }
  });

  // Global keyboard handler (Escape / Hotkey recording)
  window.addEventListener("keydown", (e) => {
    if (state.preferencesOpen && state.recordingHotkey) {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        void setHotkeyRecording(false);
        return;
      }

      const mods = [];
      if (e.ctrlKey) mods.push("Ctrl");
      if (e.altKey) mods.push("Alt");
      if (e.shiftKey) mods.push("Shift");
      if (e.metaKey) mods.push("Win");

      const bareMods = new Set([
        "ControlLeft",
        "ControlRight",
        "AltLeft",
        "AltRight",
        "ShiftLeft",
        "ShiftRight",
        "MetaLeft",
        "MetaRight",
      ]);
      if (bareMods.has(e.code)) {
        elLiveHint.textContent = mods.length
          ? `${mods.join(" + ")} + …（请再按一个主键）`
          : "请按下一个主键…";
        return;
      }

      let def = KEY_TABLE[e.code];
      if (!def && e.keyCode > 0 && e.keyCode < 255) {
        const cleanKey = e.key && e.key.length === 1 ? e.key.toUpperCase() : e.code || `VK_${e.keyCode}`;
        def = { label: cleanKey, vk: e.keyCode };
      }
      if (!def) {
        elLiveHint.textContent = `未识别的按键 (${e.code})，请改用字母、数字或 F1~F12。`;
        return;
      }

      state.draftModifiers = mods;
      state.draftKey = def.label;
      state.draftVk = def.vk;
      void setHotkeyRecording(false);
      renderPrefsModalState();
      return;
    }

    if (e.key === "Escape") {
      if (state.preferencesOpen) {
        e.preventDefault();
        closePreferences();
        return;
      }
      e.preventDefault();
      void hideOverlay();
    }
  });

  // ---- Data Hot-Update Status & Manual Trigger ----
  function renderDataSyncStatus(st) {
    if (!st) return;
    state.dataSync = st;

    if (st.state === "updated" || st.state === "checking") {
      elSyncBadge.classList.remove("hidden", "checking");
      if (st.state === "checking") {
        elSyncBadge.classList.add("checking");
        elSyncBadge.textContent = "索引检查中…";
      } else {
        const count = Array.isArray(st.updated_files) ? st.updated_files.length : 0;
        elSyncBadge.textContent = count > 0 ? `索引已热更 (${count})` : "索引已切换";
      }
    } else {
      elSyncBadge.classList.add("hidden");
    }

    elDataSyncText.textContent = st.message || "识别索引状态正常";
    if (st.error) {
      elDataSyncMeta.textContent = `最近检查异常：${st.error}`;
    } else if (st.local_version) {
      elDataSyncMeta.textContent = `当前版本 v${st.local_version} · 目录：${st.data_dir || ""}`;
    } else {
      elDataSyncMeta.textContent = "图鉴新增道具 / 菜谱 / NPC 时将自动同步索引，无需重下程序";
    }
    elBtnSyncData.disabled = st.state === "checking";
    elBtnSyncData.textContent = st.state === "checking" ? "检查中…" : "检查更新";
  }

  function renderAppUpdateStatus(st) {
    if (!st) return;
    state.appUpdate = st;

    if (st.has_update && st.latest_version) {
      elAppUpdateBadge.classList.remove("hidden");
      elAppUpdateBadge.textContent = `新版 v${st.latest_version}`;
    } else {
      elAppUpdateBadge.classList.add("hidden");
    }

    const sizeMb =
      typeof st.size === "number" && st.size > 0
        ? ` (${(st.size / (1024 * 1024)).toFixed(1)} MB)`
        : "";
    const noteSuffix = st.notes ? ` · ${st.notes}` : "";
    elAppUpdateText.textContent = (st.message || "程序版本正常") + noteSuffix;

    if (st.has_update && st.download_url) {
      elBtnAppDownload.classList.remove("hidden");
      elBtnAppDownload.textContent = `下载新版 v${st.latest_version}${sizeMb}`;
    } else {
      elBtnAppDownload.classList.add("hidden");
    }
  }

  async function refreshDataSyncStatus() {
    try {
      const res = await invokeTauri("get_data_sync_status");
      if (res) renderDataSyncStatus(res);
    } catch {
      // ignore preview fallback
    }
  }

  async function refreshAppUpdateStatus() {
    try {
      const res = await invokeTauri("get_app_update_status");
      if (res) renderAppUpdateStatus(res);
    } catch {
      // ignore preview fallback
    }
  }

  async function refreshAppVersion() {
    let ver = window.__WIKI_APP_VERSION__ || "";
    if (!ver) {
      try {
        const res = await invokeTauri("get_app_version");
        if (typeof res === "string") ver = res;
      } catch {
        // ignore
      }
    }
    if (ver) {
      elAppVersion.textContent = `v${ver}`;
    }
  }

  elBtnAppDownload.addEventListener("click", async () => {
    const url = state.appUpdate && state.appUpdate.download_url;
    if (!url) return;
    try {
      await invokeTauri("open_external_url", { url });
      void hideOverlay();
    } catch {
      window.open(url, "_blank", "noopener");
    }
  });

  elBtnSyncData.addEventListener("click", async () => {
    renderDataSyncStatus({
      ...(state.dataSync || {}),
      state: "checking",
      message: "正在检查识别索引更新…",
      error: null,
    });
    renderAppUpdateStatus({
      ...(state.appUpdate || {}),
      state: "checking",
      message: "正在检查程序新版本…",
      error: null,
    });
    try {
      const [dataRes, appRes] = await Promise.all([
        invokeTauri("check_data_update"),
        invokeTauri("check_app_update"),
      ]);
      if (dataRes) {
        renderDataSyncStatus(dataRes);
      } else {
        renderDataSyncStatus({
          state: "idle",
          message: "当前未连接桌面端热更引擎",
        });
      }
      if (appRes) {
        renderAppUpdateStatus(appRes);
      } else {
        renderAppUpdateStatus({
          state: "idle",
          has_update: false,
          message: "当前未连接桌面端版本检查引擎",
        });
      }
    } catch (e) {
      renderDataSyncStatus({
        ...(state.dataSync || {}),
        state: "error",
        message: "检查更新失败，继续使用本地索引",
        error: String(e),
      });
    }
  });

  // ---- Environment Check & One-Click Repair ----
  function showEnvActionMsg(ok, text) {
    if (!text) {
      elEnvActionMsg.classList.add("hidden");
      elEnvActionMsg.textContent = "";
      return;
    }
    elEnvActionMsg.textContent = text;
    elEnvActionMsg.classList.remove("hidden", "error");
    if (!ok) elEnvActionMsg.classList.add("error");
  }

  function renderEnvReport(report) {
    if (!report || !Array.isArray(report.items)) return;
    state.envReport = report;

    const missingCount = Number(report.missing_count || 0);
    if (report.all_ok || missingCount === 0) {
      elEnvWarnBadge.classList.add("hidden");
      elEnvSummaryPill.textContent = "全部就绪";
      elEnvSummaryPill.className = "env-pill ok";
    } else {
      elEnvWarnBadge.classList.remove("hidden");
      elEnvWarnBadge.textContent = `环境缺项 (${missingCount})`;
      elEnvSummaryPill.textContent = `${missingCount} 项异常`;
      elEnvSummaryPill.className = "env-pill warn";
    }

    elEnvList.innerHTML = report.items
      .map((item) => {
        const cls = item.ok ? "ok" : "bad";
        const repairing = state.envRepairingId === item.id;
        const repairBtn =
          !item.ok && item.can_repair
            ? `<button type="button" class="env-repair-btn" data-env-repair="${escapeHtml(item.id)}" ${repairing ? "disabled" : ""}>${repairing ? "部署中…" : escapeHtml(item.repair_label || "一键修复")}</button>`
            : "";
        return `
          <div class="env-row ${cls}">
            <div class="env-main">
              <div class="env-title-line">
                <span class="env-dot ${cls}"></span>
                <span>${escapeHtml(item.name)}</span>
                <span class="env-status-tag">${escapeHtml(item.status)}</span>
              </div>
              <div class="env-detail">${escapeHtml(item.detail)}</div>
            </div>
            ${repairBtn}
          </div>
        `;
      })
      .join("");

    Array.from(elEnvList.querySelectorAll("[data-env-repair]")).forEach((btn) => {
      btn.addEventListener("click", () => {
        const id = btn.getAttribute("data-env-repair");
        if (id) void repairEnvItem(id);
      });
    });
  }

  async function refreshEnvironmentStatus() {
    try {
      const res = await invokeTauri("get_environment_status");
      if (res) {
        renderEnvReport(res);
      } else {
        renderEnvReport({
          all_ok: true,
          missing_count: 0,
          items: [
            {
              id: "preview",
              name: "桌面端环境检查",
              ok: true,
              status: "浏览器预览",
              detail: "运行桌面 exe 时将自动检查中文 OCR、WebView2、本地索引与权限",
              can_repair: false,
              repair_label: "",
            },
          ],
        });
      }
    } catch {
      // ignore preview fallback
    }
  }

  async function recheckEnvironment(silent = false) {
    elBtnEnvRecheck.disabled = true;
    elBtnEnvRecheck.textContent = "检测中…";
    if (!silent) showEnvActionMsg(true, "");
    try {
      const res = await invokeTauri("check_environment");
      if (res) renderEnvReport(res);
    } catch (e) {
      showEnvActionMsg(false, `环境检测失败：${String(e)}`);
    } finally {
      elBtnEnvRecheck.disabled = false;
      elBtnEnvRecheck.textContent = "重新检测";
    }
  }

  async function repairEnvItem(id) {
    if (state.envRepairingId) return;
    state.envRepairingId = id;
    if (state.envReport) renderEnvReport(state.envReport);
    showEnvActionMsg(
      true,
      id === "ocr"
        ? "正在后台调用系统 DISM / PowerShell 部署简体中文 OCR 组件，可能需要 1~3 分钟，请勿关闭程序…"
        : "正在后台自动下载并部署缺失组件，请稍候…"
    );
    try {
      const res = await invokeTauri("repair_environment_item", { id });
      state.envRepairingId = null;
      if (res) {
        if (res.report) renderEnvReport(res.report);
        showEnvActionMsg(Boolean(res.ok), res.message || (res.ok ? "修复完成" : "修复失败"));
      }
    } catch (e) {
      state.envRepairingId = null;
      if (state.envReport) renderEnvReport(state.envReport);
      showEnvActionMsg(false, `自动部署异常：${String(e)}`);
    }
  }

  elBtnEnvRecheck.addEventListener("click", () => {
    void recheckEnvironment(false);
  });

  // ---- Resolution-Adaptive Viewport Sizing ----
  function applyOverlayViewport(vp) {
    if (!vp || !elOverlayShell) return;
    if (typeof vp.width === "number" && vp.width > 0) {
      elOverlayShell.style.setProperty("--shell-w", `${vp.width}px`);
    }
    if (typeof vp.height === "number" && vp.height > 0) {
      elOverlayShell.style.setProperty("--shell-h", `${vp.height}px`);
    }
    const ox = typeof vp.offset_x === "number" ? vp.offset_x : 0;
    const oy = typeof vp.offset_y === "number" ? vp.offset_y : 0;
    elOverlayShell.style.setProperty("--shell-ox", `${ox}px`);
    elOverlayShell.style.setProperty("--shell-oy", `${oy}px`);
  }

  // ---- Tauri Native Bridge Hooks ----
  window.__setOverlayViewport = (vp) => {
    applyOverlayViewport(vp);
  };

  window.__handleWikiLookup = (payload) => {
    closePreferences();
    applyLookup(payload);
  };

  window.__openWikiPreferences = () => {
    openPreferences();
  };

  window.__handleDataSyncStatus = (status) => {
    renderDataSyncStatus(status);
  };

  window.__handleAppUpdateStatus = (status) => {
    renderAppUpdateStatus(status);
  };

  window.__handleEnvReport = (report) => {
    renderEnvReport(report);
  };

  window.__handleWindowLayoutPrefs = (prefs) => {
    applyWindowLayoutPrefs(prefs);
  };

  // Boot
  initPrefsControls();
  renderWindowLayoutPrefs();
  void refreshAppVersion();
  void refreshPreferences();
  void refreshDataSyncStatus();
  void refreshAppUpdateStatus();
  void refreshEnvironmentStatus();
  if (window.__PENDING_WINDOW_LAYOUT_PREFS__) {
    applyWindowLayoutPrefs(window.__PENDING_WINDOW_LAYOUT_PREFS__);
    delete window.__PENDING_WINDOW_LAYOUT_PREFS__;
  }
  if (window.__PENDING_OVERLAY_VIEWPORT__) {
    applyOverlayViewport(window.__PENDING_OVERLAY_VIEWPORT__);
    delete window.__PENDING_OVERLAY_VIEWPORT__;
  }
  if (window.__PENDING_WIKI_LOOKUP__) {
    applyLookup(window.__PENDING_WIKI_LOOKUP__);
    delete window.__PENDING_WIKI_LOOKUP__;
  } else {
    loadWikiRoute("/", false);
  }
  if (window.__PENDING_OPEN_PREFERENCES__) {
    openPreferences();
    delete window.__PENDING_OPEN_PREFERENCES__;
  }
  if (window.__PENDING_DATA_SYNC__) {
    renderDataSyncStatus(window.__PENDING_DATA_SYNC__);
    delete window.__PENDING_DATA_SYNC__;
  }
  if (window.__PENDING_APP_UPDATE__) {
    renderAppUpdateStatus(window.__PENDING_APP_UPDATE__);
    delete window.__PENDING_APP_UPDATE__;
  }
  if (window.__PENDING_ENV_REPORT__) {
    renderEnvReport(window.__PENDING_ENV_REPORT__);
    delete window.__PENDING_ENV_REPORT__;
  }
})();
