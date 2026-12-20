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

      // Load initial preset (prefer languages installed locally)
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

    $("#runBenchmarkBtn").addEventListener("click", runBenchmark);
    $("#exportMdBtn").addEventListener("click", exportMarkdown);
    $("#exportCsvBtn").addEventListener("click", exportCsv);
    $("#exportJsonBtn").addEventListener("click", exportJson);

    $("#langSearch").addEventListener("input", renderLanguagesManager);
    $("#rescanLangsBtn").addEventListener("click", async () => {
      const resp = await api("/api/languages");
      state.languages = resp.languages || [];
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

  function renderSystemPills() {
    const s = state.system;
    if (!s) return;
    const installedCount = state.languages.filter((l) => l.installed).length;
    $("#langCountBadge").textContent = `${installedCount}/${state.languages.length}`;
    const dockerClass = s.docker_version ? "ok" : "";
    const dockerText = s.docker_version ? "Docker: Ready" : "Docker: Not Detected";
    $("#systemPills").innerHTML = `
      <span class="sys-pill">${escapeHtml(s.os)} / ${escapeHtml(s.arch)}</span>
      <span class="sys-pill">${s.cpu_cores} CPU Threads</span>
      <span class="sys-pill ${dockerClass}">${dockerText}</span>
    `;
  }

  function renderDropdowns() {
    $("#presetSelect").innerHTML = state.presets
      .map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.name)}</option>`)
      .join("");

    // Sort installed languages first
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
            metricBadge = `<span class="target-metric-badge">${formatMs(lastRes.stats.median_ms)} &middot; ${formatBytes(lastRes.stats.peak_rss_bytes)}</span>`;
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
    label.textContent = "Benchmarking...";

    try {
      const payload = {
        warmup_runs: Math.max(0, Number($("#warmupInput").value) || 0),
        measured_runs: Math.max(1, Number($("#runsInput").value) || 5),
        timeout_ms: Math.max(1, Number($("#timeoutInput").value) || 30) * 1000,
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

  // ==================== RESULTS & SVG CHARTS ====================
  function renderResults(suite) {
    const sec = $("#resultsSection");
    sec.hidden = false;

    const when = new Date((suite.timestamp_unix || 0) * 1000).toLocaleString();
    $("#resultsMeta").textContent = `Run ${suite.id} · ${when} · Warmup: ${suite.warmup_runs}, Measured iterations: ${suite.measured_runs}`;

    const ok = (suite.results || []).filter((r) => r.success && r.stats);
    const byTime = [...ok].sort((a, b) => a.stats.median_ms - b.stats.median_ms);
    const byMem = [...ok].sort((a, b) => a.stats.peak_rss_bytes - b.stats.peak_rss_bytes);

    const fastest = byTime[0];
    const slowest = byTime[byTime.length - 1];
    const lightest = byMem[0];
    const heaviest = byMem[byMem.length - 1];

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
        <div class="summary-label">Targets Completed</div>
        <div class="summary-value">${ok.length} / ${(suite.results || []).length}</div>
        <div class="summary-sub">${(suite.results || []).length - ok.length === 0 ? "All targets succeeded" : "Check diagnostics below for errors"}</div>
      </div>
    `;

    renderBarChart(
      $("#timeChart"),
      byTime.map((r) => ({
        label: r.label,
        color: r.color,
        value: r.stats.median_ms,
        min: r.stats.min_ms,
        max: r.stats.max_ms,
        display: `${formatMs(r.stats.median_ms)} (${fastest && fastest.stats.median_ms > 0 ? (r.stats.median_ms / fastest.stats.median_ms).toFixed(2) + "x" : "1.00x"})`,
      })),
      true
    );

    renderBarChart(
      $("#memoryChart"),
      byMem.map((r) => ({
        label: r.label,
        color: r.color,
        value: r.stats.peak_rss_bytes,
        display: `${formatBytes(r.stats.peak_rss_bytes)} (${lightest && lightest.stats.peak_rss_bytes > 0 ? (r.stats.peak_rss_bytes / lightest.stats.peak_rss_bytes).toFixed(2) + "x" : "1.00x"})`,
      })),
      false
    );

    renderTimelineChart($("#timelineChart"), ok);
    renderMetricsTable(suite.results || [], fastest ? fastest.stats.median_ms : null);
    renderOutputs(suite.results || []);
  }

  function renderBarChart(container, items, showWhiskers) {
    if (!items.length) {
      container.innerHTML = `<p class="muted">No successful measurements to chart.</p>`;
      return;
    }

    const rowH = 38;
    const padTop = 12;
    const padBottom = 14;
    const labelW = 150;
    const valueW = 145;
    const width = 620;
    const barAreaW = width - labelW - valueW;
    const height = padTop + items.length * rowH + padBottom;
    const maxVal = Math.max(
      ...items.map((it) => (showWhiskers && it.max ? it.max : it.value)),
      1e-9
    );

    const rows = items
      .map((it, idx) => {
        const y = padTop + idx * rowH;
        const barW = Math.max(3, (it.value / maxVal) * barAreaW);
        let whisker = "";
        if (showWhiskers && it.min !== undefined && it.max !== undefined) {
          const x1 = labelW + (it.min / maxVal) * barAreaW;
          const x2 = labelW + (it.max / maxVal) * barAreaW;
          const cy = y + 14;
          whisker = `
            <line x1="${x1.toFixed(1)}" y1="${cy}" x2="${x2.toFixed(1)}" y2="${cy}" stroke="#f8fafc" stroke-width="1.5" stroke-opacity="0.75" />
            <line x1="${x1.toFixed(1)}" y1="${cy - 4}" x2="${x1.toFixed(1)}" y2="${cy + 4}" stroke="#f8fafc" stroke-width="1.5" stroke-opacity="0.75" />
            <line x1="${x2.toFixed(1)}" y1="${cy - 4}" x2="${x2.toFixed(1)}" y2="${cy + 4}" stroke="#f8fafc" stroke-width="1.5" stroke-opacity="0.75" />
          `;
        }
        return `
          <g>
            <text x="${labelW - 10}" y="${y + 18}" text-anchor="end" fill="#cbd5e1" font-size="12" font-weight="600">${escapeHtml(it.label.slice(0, 20))}</text>
            <rect x="${labelW}" y="${y + 4}" width="${barAreaW}" height="20" rx="5" fill="#0d1320" />
            <rect x="${labelW}" y="${y + 4}" width="${barW.toFixed(1)}" height="20" rx="5" fill="${escapeHtml(it.color)}" fill-opacity="0.88" />
            ${whisker}
            <text x="${labelW + barAreaW + 10}" y="${y + 18}" fill="#e2e8f0" font-size="11.5" font-family="monospace">${escapeHtml(it.display)}</text>
          </g>
        `;
      })
      .join("");

    container.innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="img">${rows}</svg>`;
  }

  function renderTimelineChart(container, results) {
    const series = results.filter((r) => (r.memory_timeline || []).length > 0);
    if (!series.length) {
      container.innerHTML = `<p class="muted">No memory timeline samples captured for this run.</p>`;
      return;
    }

    const width = 920;
    const height = 240;
    const pad = { top: 20, right: 24, bottom: 38, left: 74 };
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
      <svg viewBox="0 0 ${width} ${height}" role="img">
        ${gridSvg}
        ${linesSvg}
      </svg>
    `;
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
              <td colspan="10"><span class="badge-error">ERROR</span> ${escapeHtml(r.error || "Execution failed")}</td>
            </tr>
          `;
        }
        const st = r.stats;
        const cpuTotal = (st.mean_user_cpu_ms || 0) + (st.mean_kernel_cpu_ms || 0);
        let rel = "-";
        if (bestMs && bestMs > 0) {
          const ratio = st.median_ms / bestMs;
          rel =
            Math.abs(ratio - 1.0) < 0.01
              ? `<span class="badge-fastest">1.00x fastest</span>`
              : `${ratio.toFixed(2)}x`;
        }
        return `
          <tr>
            <td><span class="lang-dot" style="display:inline-block;margin-right:8px;background:${escapeHtml(r.color)}"></span><strong>${escapeHtml(r.label)}</strong></td>
            <td>${escapeHtml(r.mode)}</td>
            <td class="num">${r.compile_time_ms !== null ? formatMs(r.compile_time_ms) : "-"}</td>
            <td class="num">${formatMs(st.min_ms)}</td>
            <td class="num"><strong>${formatMs(st.median_ms)}</strong></td>
            <td class="num">${formatMs(st.mean_ms)}</td>
            <td class="num">${formatMs(st.p95_ms)}</td>
            <td class="num">&plusmn;${formatMs(st.stddev_ms)}</td>
            <td class="num">${formatMs(cpuTotal)}</td>
            <td class="num">${formatBytes(st.peak_rss_bytes)}</td>
            <td class="num">${Math.round(st.mean_page_faults || 0).toLocaleString()}</td>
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
          `<button class="output-tab ${idx === state.activeOutputIdx ? "active" : ""}" data-idx="${idx}">${escapeHtml(r.label)}</button>`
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
            `Run #${i + 1}: wall=${formatMs(run.wall_time_ms)}  cpu=${formatMs(run.total_cpu_ms)}  peak_rss=${formatBytes(run.peak_rss_bytes)}  faults=${run.page_faults}`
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
      "label,lang_id,mode,success,compile_ms,min_ms,median_ms,mean_ms,p95_ms,stddev_ms,peak_rss_bytes,user_cpu_ms,kernel_cpu_ms,error",
    ];
    for (const r of state.lastSuite.results || []) {
      if (r.success && r.stats) {
        const s = r.stats;
        rows.push(
          `"${r.label.replace(/"/g, '""')}",${r.lang_id},${r.mode},true,${r.compile_time_ms ?? ""},${s.min_ms},${s.median_ms},${s.mean_ms},${s.p95_ms},${s.stddev_ms},${s.peak_rss_bytes},${s.mean_user_cpu_ms},${s.mean_kernel_cpu_ms},`
        );
      } else {
        rows.push(
          `"${r.label.replace(/"/g, '""')}",${r.lang_id},${r.mode},false,,,,,,,,,,"${(r.error || "").replace(/"/g, '""')}"`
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
      "| Target | Mode | Compile | Min | Median | Mean | Peak RSS | Relative |",
      "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ];
    for (const r of state.lastSuite.results || []) {
      if (r.success && r.stats) {
        const s = r.stats;
        const rel = best && best > 0 ? `${(s.median_ms / best).toFixed(2)}x` : "-";
        lines.push(
          `| ${r.label} | ${r.mode} | ${r.compile_time_ms !== null ? formatMs(r.compile_time_ms) : "-"} | ${formatMs(s.min_ms)} | **${formatMs(s.median_ms)}** | ${formatMs(s.mean_ms)} | ${formatBytes(s.peak_rss_bytes)} | ${rel} |`
        );
      } else {
        lines.push(`| ${r.label} | ${r.mode} | - | - | FAILED | - | - | - |`);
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
