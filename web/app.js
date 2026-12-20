(() => {
  const state = {
    system: null,
    languages: [],
    presets: [],
    targets: [],
    lastSuite: null,
    history: [],
    activeOutputIdx: 0,
    nextCardId: 1,
  };

  const $ = (sel) => document.querySelector(sel);

  function showToast(msg) {
    const el = $("#toast");
    el.textContent = msg;
    el.hidden = false;
    clearTimeout(el._timer);
    el._timer = setTimeout(() => {
      el.hidden = true;
    }, 3000);
  }

  function showTooltip(evt, html) {
    const tip = $("#chartTooltip");
    tip.innerHTML = html;
    tip.hidden = false;
    const pad = 14;
    const x = Math.min(evt.clientX + pad, window.innerWidth - tip.offsetWidth - 12);
    const y = Math.min(evt.clientY + pad, window.innerHeight - tip.offsetHeight - 12);
    tip.style.left = `${Math.max(8, x)}px`;
    tip.style.top = `${Math.max(8, y)}px`;
  }

  function hideTooltip() {
    $("#chartTooltip").hidden = true;
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function formatMs(ms) {
    if (ms === null || ms === undefined || Number.isNaN(ms)) return "-";
    if (ms < 1) return `${(ms * 1000).toFixed(1)} us`;
    if (ms < 1000) return `${ms.toFixed(2)} ms`;
    return `${(ms / 1000).toFixed(3)} s`;
  }

  function formatBytes(bytes) {
    if (!bytes || bytes <= 0) return "0 B";
    const kb = 1024;
    const mb = kb * 1024;
    const gb = mb * 1024;
    if (bytes >= gb) return `${(bytes / gb).toFixed(2)} GB`;
    if (bytes >= mb) return `${(bytes / mb).toFixed(2)} MB`;
    if (bytes >= kb) return `${(bytes / kb).toFixed(1)} KB`;
    return `${bytes} B`;
  }

  function formatCycles(cycles) {
    if (!cycles || cycles <= 0) return "-";
    if (cycles >= 1e9) return `${(cycles / 1e9).toFixed(2)} G`;
    if (cycles >= 1e6) return `${(cycles / 1e6).toFixed(2)} M`;
    if (cycles >= 1e3) return `${(cycles / 1e3).toFixed(1)} K`;
    return `${cycles}`;
  }

  function findLang(id) {
    return state.languages.find((l) => l.id === id);
  }

  async function api(path, opts = {}) {
    const res = await fetch(path, {
      headers: { "Content-Type": "application/json" },
      ...opts,
    });
    const data = await res.json();
    if (!res.ok) {
      throw new Error(data.error || `HTTP ${res.status}`);
    }
    return data;
  }

  // ==================== INIT ====================
  async function init() {
    bindEvents();
    try {
      const [sys, langResp, presets, history] = await Promise.all([
        api("/api/system"),
        api("/api/languages"),
        api("/api/presets"),
        api("/api/history"),
      ]);
      state.system = sys;
      state.languages = langResp.languages || [];
      state.presets = presets || [];
      state.history = history || [];

      renderSystemPills();
      renderDropdowns();
      renderLanguagesManager();
      renderHistory();

      if (state.presets.length > 0) {
        loadPreset(state.presets[0].id, true);
      } else if (state.languages.length > 0) {
        addTargetCard(state.languages[0].id);
      }
    } catch (err) {
      showToast(`Failed to connect to PolyGauge API: ${err.message}`);
    }
  }

  function bindEvents() {
    document.querySelectorAll(".nav-tab").forEach((btn) => {
      btn.addEventListener("click", () => {
        const view = btn.dataset.view;
        document.querySelectorAll(".nav-tab").forEach((b) => b.classList.toggle("active", b === btn));
        document.querySelectorAll(".view").forEach((v) => v.classList.toggle("active", v.id === `view-${view}`));
        if (view === "history") refreshHistory();
      });
    });

    $("#loadPresetBtn").addEventListener("click", () => {
      loadPreset($("#presetSelect").value, false);
    });

    $("#addTargetBtn").addEventListener("click", () => {
      const langId = $("#addLangSelect").value;
      if (langId) addTargetCard(langId);
    });

    $("#toggleStdinBtn").addEventListener("click", () => {
      const panel = $("#stdinPanel");
      panel.hidden = !panel.hidden;
    });

    $("#saveSuiteBtn").addEventListener("click", exportSuiteConfig);
    $("#loadSuiteBtn").addEventListener("click", () => $("#loadSuiteFileInput").click());
    $("#loadSuiteFileInput").addEventListener("change", importSuiteConfig);

    $("#runBenchmarkBtn").addEventListener("click", runBenchmark);
    $("#exportMdBtn").addEventListener("click", exportMarkdown);
    $("#exportCsvBtn").addEventListener("click", exportCsv);
    $("#exportJsonBtn").addEventListener("click", exportJson);

    $("#langSearch").addEventListener("input", renderLanguagesManager);
    $("#rescanLangsBtn").addEventListener("click", async () => {
      const resp = await api("/api/languages");
      state.languages = resp.languages || [];
      renderSystemPills();
      renderDropdowns();
      renderLanguagesManager();
      renderTargets();
      showToast("Rescanned local compilers & Docker");
    });

    $("#addLangForm").addEventListener("submit", saveCustomLanguage);
    $("#resetLangFormBtn").addEventListener("click", () => $("#addLangForm").reset());

    $("#clearHistoryBtn").addEventListener("click", async () => {
      await api("/api/history", { method: "DELETE" });
      state.history = [];
      renderHistory();
      showToast("History cleared");
    });
  }

  function exportSuiteConfig() {
    if (state.targets.length === 0) {
      showToast("No targets to export.");
      return;
    }
    const maxMemRaw = Number($("#maxMemInput").value);
    const payload = {
      format: "polygauge-suite-v1",
      warmup_runs: Math.max(0, Number($("#warmupInput").value) || 0),
      measured_runs: Math.max(1, Number($("#runsInput").value) || 5),
      timeout_ms: Math.max(1, Number($("#timeoutInput").value) || 30) * 1000,
      max_memory_mb: maxMemRaw > 0 ? maxMemRaw : null,
      verify_output: $("#verifyOutputInput").checked,
      calibrate_startup: $("#calibrateInput").checked,
      stdin_data: $("#stdinInput").value || "",
      targets: state.targets.map((t) => ({
        lang_id: t.lang_id,
        label: t.label,
        code: t.code,
        use_docker: t.use_docker,
      })),
    };
    downloadFile("suite.polygauge.json", JSON.stringify(payload, null, 2), "application/json");
    showToast("Exported suite.polygauge.json");
  }

  async function importSuiteConfig(e) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const data = JSON.parse(text);
      if (!Array.isArray(data.targets) || data.targets.length === 0) {
        throw new Error("Suite file must contain a non-empty 'targets' array.");
      }
      if (data.warmup_runs !== undefined) $("#warmupInput").value = data.warmup_runs;
      if (data.measured_runs !== undefined) $("#runsInput").value = data.measured_runs;
      if (data.timeout_ms !== undefined) $("#timeoutInput").value = Math.round(data.timeout_ms / 1000);
      if (data.max_memory_mb !== undefined && data.max_memory_mb !== null) {
        $("#maxMemInput").value = data.max_memory_mb;
      } else {
        $("#maxMemInput").value = "";
      }
      if (data.verify_output !== undefined) $("#verifyOutputInput").checked = Boolean(data.verify_output);
      if (data.calibrate_startup !== undefined) $("#calibrateInput").checked = Boolean(data.calibrate_startup);
      if (data.stdin_data !== undefined) {
        $("#stdinInput").value = data.stdin_data;
        if (data.stdin_data) $("#stdinPanel").hidden = false;
      }

      state.targets = data.targets.map((t) => ({
        uid: state.nextCardId++,
        lang_id: t.lang_id,
        label: t.label || findLang(t.lang_id)?.name || t.lang_id,
        code: t.code || "",
        use_docker: Boolean(t.use_docker),
      }));
      renderTargets();
      showToast(`Loaded ${state.targets.length} target(s) from ${file.name}`);
    } catch (err) {
      showToast(`Import failed: ${err.message}`);
    }
  }

  function renderSystemPills() {
    const s = state.system;
    if (!s) return;
    const installedCount = state.languages.filter((l) => l.installed).length;
    $("#langCountBadge").textContent = `${installedCount}/${state.languages.length}`;
    const dockerClass = s.docker_version ? "ok" : "";
    const dockerText = s.docker_version ? "Docker: Ready" : "Docker: Not Detected";
    $("#systemPills").innerHTML = `
      <span class="sys-pill">v${escapeHtml(s.version)}</span>
      <span class="sys-pill">${escapeHtml(s.os)} / ${escapeHtml(s.arch)}</span>
      <span class="sys-pill">${s.cpu_cores} CPU Threads</span>
      <span class="sys-pill ${dockerClass}">${dockerText}</span>
    `;
  }

  function renderDropdowns() {
    $("#presetSelect").innerHTML = state.presets
      .map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.name)}</option>`)
      .join("");

    const sorted = [...state.languages].sort((a, b) => Number(b.installed) - Number(a.installed));
    $("#addLangSelect").innerHTML = sorted
      .map((l) => {
        const tag = l.installed ? "[Local]" : l.docker_available ? "[Docker]" : "[Not Installed]";
        return `<option value="${escapeHtml(l.id)}">${escapeHtml(l.name)} ${tag}</option>`;
      })
      .join("");
  }

  function loadPreset(presetId, preferInstalledOnly) {
    const preset = state.presets.find((p) => p.id === presetId);
    if (!preset) return;
    state.targets = [];

    let items = preset.targets || [];
    if (preferInstalledOnly) {
      const installedItems = items.filter((it) => {
        const l = findLang(it.lang_id);
        return l && (l.installed || l.docker_available);
      });
      if (installedItems.length >= 2) {
        items = installedItems;
      }
    }

    for (const item of items) {
      const lang = findLang(item.lang_id);
      if (!lang) continue;
      state.targets.push({
        uid: state.nextCardId++,
        lang_id: lang.id,
        label: lang.name,
        code: item.code,
        use_docker: !lang.installed && lang.docker_available,
      });
    }
    renderTargets();
  }

  function addTargetCard(langId, codeOverride, labelOverride) {
    const lang = findLang(langId);
    if (!lang) return;
    state.targets.push({
      uid: state.nextCardId++,
      lang_id: lang.id,
      label: labelOverride || lang.name,
      code: codeOverride !== undefined ? codeOverride : lang.sample_code || "",
      use_docker: !lang.installed && lang.docker_available,
    });
    renderTargets();
  }

  function renderTargets() {
    const grid = $("#targetsGrid");
    if (state.targets.length === 0) {
      grid.innerHTML = `<div class="card"><p class="muted">No language cards yet. Pick a preset or click <strong>+ Add Card</strong> above.</p></div>`;
      return;
    }

    grid.innerHTML = state.targets
      .map((t) => {
        const lang = findLang(t.lang_id) || {
          name: t.lang_id,
          color: "#38bdf8",
          installed: false,
          docker_available: false,
          extension: "txt",
        };
        const chipClass = t.use_docker ? "docker" : lang.installed ? "installed" : "missing";
        const chipText = t.use_docker ? "Docker" : lang.installed ? "Local OK" : "Not Installed";
        const lastRes = state.lastSuite?.results?.find(
          (r) => r.lang_id === t.lang_id && r.label === t.label
        );
        let metricBadge = `<span class="muted">.${escapeHtml(lang.extension)}</span>`;
        if (lastRes) {
          if (lastRes.success && lastRes.stats) {
            const verTag =
              lastRes.output_verified === true
                ? " · Match"
                : lastRes.output_verified === false
                  ? " · MISMATCH"
                  : "";
            metricBadge = `<span class="target-metric-badge ${lastRes.output_verified === false ? "err" : ""}">${formatMs(lastRes.stats.median_ms)} &middot; ${formatBytes(lastRes.stats.peak_rss_bytes)}${verTag}</span>`;
          } else {
            metricBadge = `<span class="target-metric-badge err">Failed</span>`;
          }
        }
        const lineCount = (t.code || "").split("\n").length;

        return `
          <div class="target-card" data-uid="${t.uid}">
            <div class="target-head">
              <div class="target-title-wrap">
                <span class="lang-dot" style="background:${escapeHtml(lang.color)}"></span>
                <input class="target-label-input" data-action="label" value="${escapeHtml(t.label)}" title="Rename benchmark card" />
                <span class="status-chip ${chipClass}">${chipText}</span>
              </div>
              <div class="target-controls">
                <label class="docker-toggle" title="${lang.docker_available ? "Run inside Docker container" : "Docker not available or no image configured"}">
                  <input type="checkbox" data-action="docker" ${t.use_docker ? "checked" : ""} ${!lang.docker_available ? "disabled" : ""} />
                  Docker
                </label>
                <button class="btn btn-ghost btn-icon" data-action="dup" title="Duplicate card">Copy</button>
                <button class="btn btn-ghost btn-icon" data-action="remove" title="Remove card">&times;</button>
              </div>
            </div>
            <textarea class="code-editor" data-action="code" spellcheck="false">${escapeHtml(t.code)}</textarea>
            <div class="target-foot">
              <span>${escapeHtml(lang.name)} &middot; ${lineCount} lines</span>
              ${metricBadge}
            </div>
          </div>
        `;
      })
      .join("");

    grid.querySelectorAll(".target-card").forEach((card) => {
      const uid = Number(card.dataset.uid);
      const target = state.targets.find((t) => t.uid === uid);
      if (!target) return;

      card.querySelector('[data-action="label"]').addEventListener("input", (e) => {
        target.label = e.target.value;
      });
      card.querySelector('[data-action="docker"]').addEventListener("change", (e) => {
        target.use_docker = e.target.checked;
        renderTargets();
      });
      card.querySelector('[data-action="dup"]').addEventListener("click", () => {
        addTargetCard(target.lang_id, target.code, `${target.label} (copy)`);
      });
      card.querySelector('[data-action="remove"]').addEventListener("click", () => {
        state.targets = state.targets.filter((t) => t.uid !== uid);
        renderTargets();
      });

      const editor = card.querySelector('[data-action="code"]');
      editor.addEventListener("input", (e) => {
        target.code = e.target.value;
      });
      editor.addEventListener("keydown", (e) => {
        if (e.key === "Tab") {
          e.preventDefault();
          const start = editor.selectionStart;
          const end = editor.selectionEnd;
          editor.value = editor.value.substring(0, start) + "    " + editor.value.substring(end);
          editor.selectionStart = editor.selectionEnd = start + 4;
          target.code = editor.value;
        }
      });
    });
  }

  // ==================== BENCHMARK EXECUTION ====================
  async function runBenchmark() {
    if (state.targets.length === 0) {
      showToast("Add at least one language card first.");
      return;
    }

    const btn = $("#runBenchmarkBtn");
    const spinner = $("#runSpinner");
    const label = $("#runBtnLabel");
    btn.disabled = true;
    spinner.hidden = false;
    label.textContent = $("#calibrateInput").checked ? "Calibrating & Benchmarking..." : "Benchmarking...";

    try {
      const maxMemVal = Number($("#maxMemInput").value);
      const payload = {
        warmup_runs: Math.max(0, Number($("#warmupInput").value) || 0),
        measured_runs: Math.max(1, Number($("#runsInput").value) || 5),
        timeout_ms: Math.max(1, Number($("#timeoutInput").value) || 30) * 1000,
        max_memory_mb: maxMemVal > 0 ? maxMemVal : null,
        verify_output: $("#verifyOutputInput").checked,
        calibrate_startup: $("#calibrateInput").checked,
        stdin_data: $("#stdinInput").value || "",
        targets: state.targets.map((t) => ({
          lang_id: t.lang_id,
          label: t.label,
          code: t.code,
          use_docker: t.use_docker,
        })),
      };

      const suite = await api("/api/benchmark", {
        method: "POST",
        body: JSON.stringify(payload),
      });

      state.lastSuite = suite;
      state.activeOutputIdx = 0;
      renderTargets();
      renderResults(suite);
      $("#resultsSection").scrollIntoView({ behavior: "smooth", block: "start" });
      showToast("Benchmark complete!");
    } catch (err) {
      showToast(`Benchmark failed: ${err.message}`);
    } finally {
      btn.disabled = false;
      spinner.hidden = true;
      label.textContent = "Run Benchmark";
    }
  }

  // ==================== RESULTS & INTERACTIVE SVG CHARTS ====================
  function renderResults(suite) {
    const sec = $("#resultsSection");
    sec.hidden = false;

    const when = new Date((suite.timestamp_unix || 0) * 1000).toLocaleString();
    const extraMeta = [
      suite.max_memory_mb ? `Max RAM: ${suite.max_memory_mb} MB` : null,
      suite.calibrate_startup ? "Startup Calibration: ON" : null,
    ]
      .filter(Boolean)
      .join(" · ");
    $("#resultsMeta").textContent = `Run ${suite.id} · ${when} · Warmup: ${suite.warmup_runs}, Runs: ${suite.measured_runs}${extraMeta ? ` · ${extraMeta}` : ""}`;

    // Output Verification Banner
    const banner = $("#verifyBanner");
    const ov = suite.output_verification;
    if (ov) {
      banner.hidden = false;
      if (ov.all_match) {
        banner.className = "verify-banner ok";
        banner.innerHTML = `<span>Output Verified: All languages produced identical stdout</span><span style="font-family:var(--mono);font-size:12px;opacity:0.9;">"${escapeHtml(ov.baseline_stdout.slice(0, 72))}"</span>`;
      } else {
        banner.className = "verify-banner mismatch";
        banner.innerHTML = `<span>Output Mismatch Detected! Baseline (${escapeHtml(ov.baseline_label)}) differs from: ${escapeHtml((ov.mismatched_labels || []).join(", "))}</span><span>Inspect outputs below</span>`;
      }
    } else {
      banner.hidden = true;
    }

    const ok = (suite.results || []).filter((r) => r.success && r.stats);
    const byTime = [...ok].sort((a, b) => a.stats.median_ms - b.stats.median_ms);
    const byMem = [...ok].sort((a, b) => a.stats.peak_rss_bytes - b.stats.peak_rss_bytes);

    const fastest = byTime[0];
    const slowest = byTime[byTime.length - 1];
    const lightest = byMem[0];
    const heaviest = byMem[byMem.length - 1];
    const totalOutliers = ok.reduce((sum, r) => sum + (r.stats.outlier_count || 0), 0);

    const speedupText =
      fastest && slowest && fastest.stats.median_ms > 0 && byTime.length > 1
        ? `${(slowest.stats.median_ms / fastest.stats.median_ms).toFixed(2)}x faster than ${slowest.label}`
        : "Single successful target";

    const memRatioText =
      lightest && heaviest && lightest.stats.peak_rss_bytes > 0 && byMem.length > 1
        ? `${(heaviest.stats.peak_rss_bytes / lightest.stats.peak_rss_bytes).toFixed(2)}x lighter than ${heaviest.label}`
        : "OS peak working set (RSS)";

    $("#summaryCards").innerHTML = `
      <div class="summary-card">
        <div class="summary-label">Fastest Execution</div>
        <div class="summary-value" style="color:${fastest ? escapeHtml(fastest.color) : "#94a3b8"}">
          ${fastest ? `${escapeHtml(fastest.label)} (${formatMs(fastest.stats.median_ms)})` : "N/A"}
        </div>
        <div class="summary-sub">${escapeHtml(speedupText)}</div>
      </div>
      <div class="summary-card">
        <div class="summary-label">Lowest Peak Memory</div>
        <div class="summary-value" style="color:${lightest ? escapeHtml(lightest.color) : "#94a3b8"}">
          ${lightest ? `${escapeHtml(lightest.label)} (${formatBytes(lightest.stats.peak_rss_bytes)})` : "N/A"}
        </div>
        <div class="summary-sub">${escapeHtml(memRatioText)}</div>
      </div>
      <div class="summary-card">
        <div class="summary-label">Targets &amp; Stability</div>
        <div class="summary-value">${ok.length} / ${(suite.results || []).length}</div>
        <div class="summary-sub">${totalOutliers === 0 ? "No IQR timing outliers detected" : `${totalOutliers} timing outlier(s) flagged`}</div>
      </div>
    `;

    renderTimeBarChart($("#timeChart"), byTime, fastest ? fastest.stats.median_ms : null);
    renderMemoryBarChart($("#memoryChart"), byMem, lightest ? lightest.stats.peak_rss_bytes : null);
    renderTimelineChart($("#timelineChart"), ok);
    renderMetricsTable(suite.results || [], fastest ? fastest.stats.median_ms : null);
    renderOutputs(suite.results || []);
  }

  function renderTimeBarChart(container, items, bestMs) {
    if (!items.length) {
      container.innerHTML = `<p class="muted">No successful measurements to chart.</p>`;
      return;
    }

    const rowH = 42;
    const padTop = 12;
    const padBottom = 14;
    const labelW = 150;
    const valueW = 150;
    const width = 640;
    const barAreaW = width - labelW - valueW;
    const height = padTop + items.length * rowH + padBottom;
    const maxVal = Math.max(
      ...items.map((r) => Math.max(r.stats.max_ms || 0, r.stats.median_ms || 0)),
      1e-9
    );

    const rows = items
      .map((r, idx) => {
        const y = padTop + idx * rowH;
        const st = r.stats;
        const totalW = Math.max(3, (st.median_ms / maxVal) * barAreaW);
        const bootMs = st.startup_overhead_ms ?? null;
        const bootW = bootMs !== null ? Math.min(totalW, (bootMs / maxVal) * barAreaW) : 0;

        let barRects = "";
        if (bootMs !== null && bootW > 1) {
          barRects = `
            <rect x="${labelW}" y="${y + 5}" width="${bootW.toFixed(1)}" height="20" rx="4" fill="${escapeHtml(r.color)}" fill-opacity="0.32" />
            <rect x="${(labelW + bootW).toFixed(1)}" y="${y + 5}" width="${Math.max(2, totalW - bootW).toFixed(1)}" height="20" rx="4" fill="${escapeHtml(r.color)}" fill-opacity="0.92" />
          `;
        } else {
          barRects = `<rect x="${labelW}" y="${y + 5}" width="${totalW.toFixed(1)}" height="20" rx="5" fill="${escapeHtml(r.color)}" fill-opacity="0.88" />`;
        }

        const x1 = labelW + (st.min_ms / maxVal) * barAreaW;
        const x2 = labelW + (st.max_ms / maxVal) * barAreaW;
        const cy = y + 15;
        const whisker = `
          <line x1="${x1.toFixed(1)}" y1="${cy}" x2="${x2.toFixed(1)}" y2="${cy}" stroke="#f8fafc" stroke-width="1.4" stroke-opacity="0.7" />
          <line x1="${x1.toFixed(1)}" y1="${cy - 4}" x2="${x1.toFixed(1)}" y2="${cy + 4}" stroke="#f8fafc" stroke-width="1.4" stroke-opacity="0.7" />
          <line x1="${x2.toFixed(1)}" y1="${cy - 4}" x2="${x2.toFixed(1)}" y2="${cy + 4}" stroke="#f8fafc" stroke-width="1.4" stroke-opacity="0.7" />
        `;

        // Individual iteration distribution dots (highlight outliers in amber)
        const dots = (r.runs || [])
          .map((run, ri) => {
            const dx = labelW + (run.wall_time_ms / maxVal) * barAreaW;
            const fill = run.is_outlier ? "#f59e0b" : "#f8fafc";
            const radius = run.is_outlier ? 3.5 : 2.3;
            return `<circle class="run-dot" cx="${dx.toFixed(1)}" cy="${cy}" r="${radius}" fill="${fill}" stroke="#0b0f17" stroke-width="0.9" data-idx="${idx}" data-run="${ri}" />`;
          })
          .join("");

        const rel = bestMs && bestMs > 0 ? `${(st.median_ms / bestMs).toFixed(2)}x` : "1.00x";
        const display = `${formatMs(st.median_ms)} (${rel})`;

        return `
          <g class="bar-row" data-idx="${idx}" style="cursor:pointer;">
            <text x="${labelW - 10}" y="${y + 19}" text-anchor="end" fill="#cbd5e1" font-size="12" font-weight="600">${escapeHtml(r.label.slice(0, 20))}</text>
            <rect x="${labelW}" y="${y + 5}" width="${barAreaW}" height="20" rx="5" fill="#0d1320" />
            ${barRects}
            ${whisker}
            ${dots}
            <text x="${labelW + barAreaW + 10}" y="${y + 19}" fill="#e2e8f0" font-size="11.5" font-family="monospace">${escapeHtml(display)}</text>
          </g>
        `;
      })
      .join("");

    container.innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="img">${rows}</svg>`;

    container.querySelectorAll(".bar-row").forEach((g) => {
      const r = items[Number(g.dataset.idx)];
      g.addEventListener("mousemove", (evt) => {
        const st = r.stats;
        let extra = "";
        if (st.startup_overhead_ms !== null && st.startup_overhead_ms !== undefined) {
          extra += `<div>Startup: ${formatMs(st.startup_overhead_ms)}</div><div>Net Compute: ${formatMs(st.net_compute_ms)}</div>`;
        }
        if (st.mean_cpu_cycles > 0) {
          extra += `<div>CPU Cycles: ${formatCycles(st.mean_cpu_cycles)}</div>`;
        }
        showTooltip(
          evt,
          `<div style="color:${escapeHtml(r.color)};font-weight:700;">${escapeHtml(r.label)}</div>
           <div>Median: ${formatMs(st.median_ms)}</div>
           <div>Min / Max: ${formatMs(st.min_ms)} / ${formatMs(st.max_ms)}</div>
           <div>P95 / StdDev: ${formatMs(st.p95_ms)} / &plusmn;${formatMs(st.stddev_ms)}</div>
           ${extra}`
        );
      });
      g.addEventListener("mouseleave", hideTooltip);
    });

    container.querySelectorAll(".run-dot").forEach((dot) => {
      dot.addEventListener("mousemove", (evt) => {
        evt.stopPropagation();
        const r = items[Number(dot.dataset.idx)];
        const ri = Number(dot.dataset.run);
        const run = r.runs[ri];
        showTooltip(
          evt,
          `<div style="color:${escapeHtml(r.color)};font-weight:700;">${escapeHtml(r.label)} · Run #${ri + 1}</div>
           <div>Wall: ${formatMs(run.wall_time_ms)} ${run.is_outlier ? '<span style="color:#fbbf24;">(OUTLIER)</span>' : ""}</div>
           <div>Peak RSS: ${formatBytes(run.peak_rss_bytes)}</div>
           <div>Cycles: ${formatCycles(run.cpu_cycles)}</div>`
        );
      });
      dot.addEventListener("mouseleave", hideTooltip);
    });
  }

  function renderMemoryBarChart(container, items, lightestBytes) {
    if (!items.length) {
      container.innerHTML = `<p class="muted">No successful measurements to chart.</p>`;
      return;
    }

    const rowH = 42;
    const padTop = 12;
    const padBottom = 14;
    const labelW = 150;
    const valueW = 150;
    const width = 640;
    const barAreaW = width - labelW - valueW;
    const height = padTop + items.length * rowH + padBottom;
    const maxVal = Math.max(...items.map((r) => r.stats.peak_rss_bytes || 0), 1);

    const rows = items
      .map((r, idx) => {
        const y = padTop + idx * rowH;
        const st = r.stats;
        const barW = Math.max(3, (st.peak_rss_bytes / maxVal) * barAreaW);
        const rel =
          lightestBytes && lightestBytes > 0
            ? `${(st.peak_rss_bytes / lightestBytes).toFixed(2)}x`
            : "1.00x";
        const display = `${formatBytes(st.peak_rss_bytes)} (${rel})`;

        return `
          <g class="mem-row" data-idx="${idx}" style="cursor:pointer;">
            <text x="${labelW - 10}" y="${y + 19}" text-anchor="end" fill="#cbd5e1" font-size="12" font-weight="600">${escapeHtml(r.label.slice(0, 20))}</text>
            <rect x="${labelW}" y="${y + 5}" width="${barAreaW}" height="20" rx="5" fill="#0d1320" />
            <rect x="${labelW}" y="${y + 5}" width="${barW.toFixed(1)}" height="20" rx="5" fill="${escapeHtml(r.color)}" fill-opacity="0.88" />
            <text x="${labelW + barAreaW + 10}" y="${y + 19}" fill="#e2e8f0" font-size="11.5" font-family="monospace">${escapeHtml(display)}</text>
          </g>
        `;
      })
      .join("");

    container.innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="img">${rows}</svg>`;

    container.querySelectorAll(".mem-row").forEach((g) => {
      const r = items[Number(g.dataset.idx)];
      g.addEventListener("mousemove", (evt) => {
        const st = r.stats;
        const jobMem = st.peak_job_memory_bytes
          ? `<div>Job Tree Peak Commit: ${formatBytes(st.peak_job_memory_bytes)}</div>`
          : "";
        showTooltip(
          evt,
          `<div style="color:${escapeHtml(r.color)};font-weight:700;">${escapeHtml(r.label)}</div>
           <div>Peak RSS: ${formatBytes(st.peak_rss_bytes)}</div>
           <div>Median RSS: ${formatBytes(st.median_rss_bytes)}</div>
           ${jobMem}
           <div>Avg Page Faults: ${Math.round(st.mean_page_faults || 0).toLocaleString()}</div>`
        );
      });
      g.addEventListener("mouseleave", hideTooltip);
    });
  }

  function interpolateRss(timeline, t) {
    if (!timeline || timeline.length === 0) return null;
    if (t <= timeline[0].time_ms) return timeline[0].rss_bytes;
    const last = timeline[timeline.length - 1];
    if (t > last.time_ms) return null;
    for (let i = 1; i < timeline.length; i++) {
      const a = timeline[i - 1];
      const b = timeline[i];
      if (t >= a.time_ms && t <= b.time_ms) {
        const span = Math.max(b.time_ms - a.time_ms, 1e-9);
        const ratio = (t - a.time_ms) / span;
        return a.rss_bytes + ratio * (b.rss_bytes - a.rss_bytes);
      }
    }
    return last.rss_bytes;
  }

  function renderTimelineChart(container, results) {
    const series = results.filter((r) => (r.memory_timeline || []).length > 0);
    if (!series.length) {
      container.innerHTML = `<p class="muted">No memory timeline samples captured for this run.</p>`;
      return;
    }

    const width = 920;
    const height = 248;
    const pad = { top: 20, right: 24, bottom: 38, left: 76 };
    const plotW = width - pad.left - pad.right;
    const plotH = height - pad.top - pad.bottom;

    let maxT = 1;
    let maxMem = 1024;
    for (const r of series) {
      for (const p of r.memory_timeline) {
        if (p.time_ms > maxT) maxT = p.time_ms;
        if (p.rss_bytes > maxMem) maxMem = p.rss_bytes;
      }
    }

    const xOf = (t) => pad.left + (t / maxT) * plotW;
    const yOf = (m) => pad.top + plotH - (m / maxMem) * plotH;

    let gridSvg = "";
    for (let i = 0; i <= 4; i++) {
      const val = (maxMem * i) / 4;
      const y = yOf(val);
      gridSvg += `
        <line x1="${pad.left}" y1="${y.toFixed(1)}" x2="${width - pad.right}" y2="${y.toFixed(1)}" stroke="#243047" stroke-dasharray="3,3" />
        <text x="${pad.left - 8}" y="${(y + 4).toFixed(1)}" text-anchor="end" fill="#8ea0bc" font-size="11" font-family="monospace">${formatBytes(val)}</text>
      `;
    }

    for (let i = 0; i <= 4; i++) {
      const t = (maxT * i) / 4;
      const x = xOf(t);
      gridSvg += `
        <text x="${x.toFixed(1)}" y="${height - 12}" text-anchor="middle" fill="#8ea0bc" font-size="11" font-family="monospace">${formatMs(t)}</text>
      `;
    }

    const linesSvg = series
      .map((r) => {
        const pts = r.memory_timeline
          .map((p) => `${xOf(p.time_ms).toFixed(1)},${yOf(p.rss_bytes).toFixed(1)}`)
          .join(" ");
        return `<polyline fill="none" stroke="${escapeHtml(r.color)}" stroke-width="2.4" stroke-linejoin="round" points="${pts}" />`;
      })
      .join("");

    const legend = series
      .map(
        (r) =>
          `<span style="display:inline-flex;align-items:center;gap:6px;margin-right:14px;font-size:12px;">
            <span style="width:10px;height:10px;border-radius:50%;background:${escapeHtml(r.color)}"></span>
            ${escapeHtml(r.label)}
          </span>`
      )
      .join("");

    container.innerHTML = `
      <div style="margin-bottom:8px;">${legend}</div>
      <svg id="timelineSvg" viewBox="0 0 ${width} ${height}" role="img">
        ${gridSvg}
        ${linesSvg}
        <line id="timelineCrosshair" x1="0" y1="${pad.top}" x2="0" y2="${pad.top + plotH}" stroke="#94a3b8" stroke-width="1" stroke-dasharray="4,3" visibility="hidden" />
        <g id="timelineHoverDots"></g>
        <rect id="timelineOverlay" x="${pad.left}" y="${pad.top}" width="${plotW}" height="${plotH}" fill="transparent" style="cursor:crosshair;" />
      </svg>
    `;

    const svg = container.querySelector("#timelineSvg");
    const overlay = container.querySelector("#timelineOverlay");
    const crosshair = container.querySelector("#timelineCrosshair");
    const hoverDots = container.querySelector("#timelineHoverDots");

    overlay.addEventListener("mousemove", (evt) => {
      const rect = svg.getBoundingClientRect();
      const svgX = ((evt.clientX - rect.left) / rect.width) * width;
      const clampedX = Math.max(pad.left, Math.min(pad.left + plotW, svgX));
      const t = ((clampedX - pad.left) / plotW) * maxT;

      crosshair.setAttribute("x1", clampedX.toFixed(1));
      crosshair.setAttribute("x2", clampedX.toFixed(1));
      crosshair.setAttribute("visibility", "visible");

      let dotsHtml = "";
      let tipRows = `<div style="color:#94a3b8;margin-bottom:4px;">t = ${formatMs(t)}</div>`;
      for (const r of series) {
        const rss = interpolateRss(r.memory_timeline, t);
        if (rss !== null) {
          const cy = yOf(rss);
          dotsHtml += `<circle cx="${clampedX.toFixed(1)}" cy="${cy.toFixed(1)}" r="4" fill="${escapeHtml(r.color)}" stroke="#0b0f17" stroke-width="1.5" />`;
          tipRows += `<div><span style="color:${escapeHtml(r.color)};">&#9679;</span> ${escapeHtml(r.label)}: ${formatBytes(rss)}</div>`;
        }
      }
      hoverDots.innerHTML = dotsHtml;
      showTooltip(evt, tipRows);
    });

    overlay.addEventListener("mouseleave", () => {
      crosshair.setAttribute("visibility", "hidden");
      hoverDots.innerHTML = "";
      hideTooltip();
    });
  }

  function renderMetricsTable(results, bestMs) {
    const tbody = $("#metricsTable tbody");
    tbody.innerHTML = results
      .map((r) => {
        if (!r.success || !r.stats) {
          return `
            <tr>
              <td><span class="lang-dot" style="display:inline-block;margin-right:8px;background:${escapeHtml(r.color)}"></span><strong>${escapeHtml(r.label)}</strong></td>
              <td>${escapeHtml(r.mode)}</td>
              <td colspan="11"><span class="badge-error">ERROR</span> ${escapeHtml(r.error || "Execution failed")}</td>
            </tr>
          `;
        }
        const st = r.stats;
        let rel = "-";
        if (bestMs && bestMs > 0) {
          const ratio = st.median_ms / bestMs;
          rel =
            Math.abs(ratio - 1.0) < 0.01
              ? `<span class="badge-fastest">1.00x fastest</span>`
              : `${ratio.toFixed(2)}x`;
        }
        const outBadge =
          r.output_verified === true
            ? `<span class="badge-fastest">Match</span>`
            : r.output_verified === false
              ? `<span class="badge-error">Mismatch</span>`
              : "-";
        const netComputeStr =
          st.net_compute_ms !== null && st.net_compute_ms !== undefined
            ? `${formatMs(st.net_compute_ms)} <span class="muted" style="font-size:11px;">(boot ${formatMs(st.startup_overhead_ms)})</span>`
            : "-";
        const outlierBadge =
          st.outlier_count > 0
            ? ` <span class="badge-warn" title="IQR timing outliers">${st.outlier_count} out</span>`
            : "";

        return `
          <tr>
            <td><span class="lang-dot" style="display:inline-block;margin-right:8px;background:${escapeHtml(r.color)}"></span><strong>${escapeHtml(r.label)}</strong>${outlierBadge}</td>
            <td>${escapeHtml(r.mode)}</td>
            <td class="num">${r.compile_time_ms !== null ? formatMs(r.compile_time_ms) : "-"}</td>
            <td class="num">${formatMs(st.min_ms)}</td>
            <td class="num"><strong>${formatMs(st.median_ms)}</strong></td>
            <td class="num">${netComputeStr}</td>
            <td class="num">${formatMs(st.p95_ms)}</td>
            <td class="num">&plusmn;${formatMs(st.stddev_ms)}</td>
            <td class="num">${formatCycles(st.mean_cpu_cycles)}</td>
            <td class="num">${formatBytes(st.peak_rss_bytes)}</td>
            <td class="num">${Math.round(st.mean_page_faults || 0).toLocaleString()}</td>
            <td class="num">${outBadge}</td>
            <td class="num">${rel}</td>
          </tr>
        `;
      })
      .join("");
  }

  function renderOutputs(results) {
    const tabs = $("#outputTabs");
    const body = $("#outputBody");
    if (!results.length) {
      tabs.innerHTML = "";
      body.innerHTML = "";
      return;
    }

    if (state.activeOutputIdx >= results.length) state.activeOutputIdx = 0;

    tabs.innerHTML = results
      .map(
        (r, idx) =>
          `<button class="output-tab ${idx === state.activeOutputIdx ? "active" : ""}" data-idx="${idx}">${escapeHtml(r.label)}${r.output_verified === false ? " (!)" : ""}</button>`
      )
      .join("");

    tabs.querySelectorAll(".output-tab").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.activeOutputIdx = Number(btn.dataset.idx);
        renderOutputs(results);
      });
    });

    const cur = results[state.activeOutputIdx];
    let html = "";
    if (cur.error) {
      html += `<div class="muted"><strong>Error</strong></div><pre class="output-pre" style="border-color:#ef4444;color:#fca5a5;">${escapeHtml(cur.error)}</pre>`;
    }
    if (cur.compile_stderr && cur.compile_stderr.trim()) {
      html += `<div class="muted"><strong>Compiler Output</strong></div><pre class="output-pre">${escapeHtml(cur.compile_stderr)}</pre>`;
    }
    html += `<div class="muted"><strong>stdout</strong></div><pre class="output-pre">${escapeHtml(cur.stdout || "(empty)")}</pre>`;
    if (cur.stderr && cur.stderr.trim()) {
      html += `<div class="muted"><strong>stderr</strong></div><pre class="output-pre">${escapeHtml(cur.stderr)}</pre>`;
    }
    if (cur.runs && cur.runs.length) {
      const perRun = cur.runs
        .map(
          (run, i) =>
            `Run #${i + 1}: wall=${formatMs(run.wall_time_ms)}  cycles=${formatCycles(run.cpu_cycles)}  peak_rss=${formatBytes(run.peak_rss_bytes)}  job_mem=${formatBytes(run.peak_job_memory_bytes)}  faults=${run.page_faults}${run.is_outlier ? "  [OUTLIER]" : ""}`
        )
        .join("\n");
      html += `<div class="muted"><strong>Per-Iteration Breakdown</strong></div><pre class="output-pre">${escapeHtml(perRun)}</pre>`;
    }
    body.innerHTML = html;
  }

  // ==================== EXPORTS ====================
  function downloadFile(filename, content, mime) {
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    a.click();
    URL.revokeObjectURL(url);
  }

  function exportJson() {
    if (!state.lastSuite) return;
    downloadFile(
      `${state.lastSuite.id}.json`,
      JSON.stringify(state.lastSuite, null, 2),
      "application/json"
    );
  }

  function exportCsv() {
    if (!state.lastSuite) return;
    const rows = [
      "label,lang_id,mode,success,compile_ms,min_ms,median_ms,mean_ms,p95_ms,stddev_ms,mean_cpu_cycles,peak_rss_bytes,peak_job_memory_bytes,startup_ms,net_compute_ms,output_verified,error",
    ];
    for (const r of state.lastSuite.results || []) {
      if (r.success && r.stats) {
        const s = r.stats;
        rows.push(
          `"${r.label.replace(/"/g, '""')}",${r.lang_id},${r.mode},true,${r.compile_time_ms ?? ""},${s.min_ms},${s.median_ms},${s.mean_ms},${s.p95_ms},${s.stddev_ms},${s.mean_cpu_cycles},${s.peak_rss_bytes},${s.peak_job_memory_bytes},${s.startup_overhead_ms ?? ""},${s.net_compute_ms ?? ""},${r.output_verified ?? ""},`
        );
      } else {
        rows.push(
          `"${r.label.replace(/"/g, '""')}",${r.lang_id},${r.mode},false,,,,,,,,,,,,,"${(r.error || "").replace(/"/g, '""')}"`
        );
      }
    }
    downloadFile(`${state.lastSuite.id}.csv`, rows.join("\n"), "text/csv");
  }

  async function exportMarkdown() {
    if (!state.lastSuite) return;
    const ok = (state.lastSuite.results || []).filter((r) => r.success && r.stats);
    const best = ok.length ? Math.min(...ok.map((r) => r.stats.median_ms)) : null;
    const lines = [
      "| Target | Mode | Compile | Min | Median | Peak RSS | Cycles | Output | Relative |",
      "| --- | --- | ---: | ---: | ---: | ---: | ---: | :---: | ---: |",
    ];
    for (const r of state.lastSuite.results || []) {
      if (r.success && r.stats) {
        const s = r.stats;
        const rel = best && best > 0 ? `${(s.median_ms / best).toFixed(2)}x` : "-";
        const out = r.output_verified === true ? "Match" : r.output_verified === false ? "MISMATCH" : "-";
        lines.push(
          `| ${r.label} | ${r.mode} | ${r.compile_time_ms !== null ? formatMs(r.compile_time_ms) : "-"} | ${formatMs(s.min_ms)} | **${formatMs(s.median_ms)}** | ${formatBytes(s.peak_rss_bytes)} | ${formatCycles(s.mean_cpu_cycles)} | ${out} | ${rel} |`
        );
      } else {
        lines.push(`| ${r.label} | ${r.mode} | - | - | FAILED | - | - | - | - |`);
      }
    }
    const md = lines.join("\n");
    try {
      await navigator.clipboard.writeText(md);
      showToast("Markdown table copied to clipboard!");
    } catch {
      downloadFile(`${state.lastSuite.id}.md`, md, "text/markdown");
    }
  }

  // ==================== LANGUAGES MANAGER ====================
  function renderLanguagesManager() {
    const q = ($("#langSearch").value || "").trim().toLowerCase();
    const list = state.languages.filter(
      (l) =>
        !q ||
        l.id.toLowerCase().includes(q) ||
        l.name.toLowerCase().includes(q) ||
        l.extension.toLowerCase().includes(q)
    );

    $("#languagesList").innerHTML = list
      .map((l) => {
        const badge = l.installed
          ? `<span class="status-chip installed">Installed</span>`
          : l.docker_available
            ? `<span class="status-chip docker">Docker Ready</span>`
            : `<span class="status-chip missing">Missing</span>`;
        return `
          <div class="lang-tile">
            <div class="lang-tile-head">
              <div class="lang-tile-title">
                <span class="lang-dot" style="background:${escapeHtml(l.color)}"></span>
                <span>${escapeHtml(l.name)}</span>
              </div>
              ${badge}
            </div>
            <div class="lang-tile-cmd" title="${escapeHtml(l.version || l.run_cmd)}">
              ${escapeHtml(l.version || `Run: ${l.run_cmd}`)}
            </div>
            <div class="lang-tile-cmd">.${escapeHtml(l.extension)} ${l.docker_image ? `· ${escapeHtml(l.docker_image)}` : ""}</div>
            <div class="lang-tile-foot">
              <button class="btn btn-ghost btn-icon" data-edit="${escapeHtml(l.id)}">Edit</button>
              <button class="btn btn-danger btn-icon" data-del="${escapeHtml(l.id)}">Delete</button>
            </div>
          </div>
        `;
      })
      .join("");

    $("#languagesList")
      .querySelectorAll("[data-edit]")
      .forEach((btn) => {
        btn.addEventListener("click", () => {
          const l = findLang(btn.dataset.edit);
          if (!l) return;
          $("#langId").value = l.id;
          $("#langName").value = l.name;
          $("#langExt").value = l.extension;
          $("#langColor").value = l.color || "#38bdf8";
          $("#langCompile").value = l.compile_cmd || "";
          $("#langRun").value = l.run_cmd || "";
          $("#langVersion").value = l.version_cmd || "";
          $("#langDocker").value = l.docker_image || "";
          $("#langSample").value = l.sample_code || "";
        });
      });

    $("#languagesList")
      .querySelectorAll("[data-del]")
      .forEach((btn) => {
        btn.addEventListener("click", async () => {
          const id = btn.dataset.del;
          try {
            await api(`/api/languages/${encodeURIComponent(id)}`, { method: "DELETE" });
            state.languages = state.languages.filter((l) => l.id !== id);
            renderSystemPills();
            renderDropdowns();
            renderLanguagesManager();
            showToast(`Removed language '${id}'`);
          } catch (err) {
            showToast(err.message);
          }
        });
      });
  }

  async function saveCustomLanguage(e) {
    e.preventDefault();
    const payload = {
      id: $("#langId").value.trim().toLowerCase(),
      name: $("#langName").value.trim(),
      extension: $("#langExt").value.trim().replace(/^\./, ""),
      color: $("#langColor").value || "#38bdf8",
      compile_cmd: $("#langCompile").value.trim(),
      run_cmd: $("#langRun").value.trim(),
      version_cmd: $("#langVersion").value.trim(),
      docker_image: $("#langDocker").value.trim(),
      sample_code: $("#langSample").value,
    };

    try {
      const saved = await api("/api/languages", {
        method: "POST",
        body: JSON.stringify(payload),
      });
      const idx = state.languages.findIndex((l) => l.id === saved.id);
      if (idx >= 0) state.languages[idx] = saved;
      else state.languages.push(saved);

      renderSystemPills();
      renderDropdowns();
      renderLanguagesManager();
      showToast(`Saved language '${saved.name}' (${saved.installed ? "Detected locally" : "Added"})`);
    } catch (err) {
      showToast(`Error: ${err.message}`);
    }
  }

  // ==================== HISTORY ====================
  async function refreshHistory() {
    try {
      state.history = await api("/api/history");
      renderHistory();
    } catch (err) {
      showToast(err.message);
    }
  }

  function renderHistory() {
    const list = $("#historyList");
    if (!state.history.length) {
      list.innerHTML = `<p class="muted">No saved benchmarks yet. Run a benchmark in the Arena to record history.</p>`;
      return;
    }

    list.innerHTML = state.history
      .map((suite, idx) => {
        const when = new Date((suite.timestamp_unix || 0) * 1000).toLocaleString();
        const badges = (suite.results || [])
          .map((r) => {
            const val = r.success && r.stats ? `${formatMs(r.stats.median_ms)} · ${formatBytes(r.stats.peak_rss_bytes)}` : "ERR";
            return `<span class="sys-pill">${escapeHtml(r.label)}: ${escapeHtml(val)}</span>`;
          })
          .join("");

        return `
          <div class="history-item">
            <div>
              <strong>${escapeHtml(suite.id)}</strong> <span class="muted">· ${escapeHtml(when)} · ${suite.measured_runs} runs</span>
              <div class="history-badges">${badges}</div>
            </div>
            <button class="btn btn-secondary" data-load-hist="${idx}">Inspect Results</button>
          </div>
        `;
      })
      .join("");

    list.querySelectorAll("[data-load-hist]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const suite = state.history[Number(btn.dataset.loadHist)];
        if (!suite) return;
        state.lastSuite = suite;
        state.activeOutputIdx = 0;
        document.querySelector('.nav-tab[data-view="arena"]').click();
        renderResults(suite);
        $("#resultsSection").scrollIntoView({ behavior: "smooth" });
      });
    });
  }

  init();
})();
