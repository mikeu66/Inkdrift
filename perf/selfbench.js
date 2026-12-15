// InkDrift in-renderer self-benchmark.
//
// Injected into the renderer by the host (Electron main.js today, the Tauri
// shell later) when the perf harness launches the app. It only talks to the
// app through the same public surfaces the UI uses (window.electronAPI and the
// renderer's own globals), so the exact same file measures both
// implementations.
//
// Protocol: every result is a console line "INKDRIFT_PERF {json}" that the host
// forwards to stdout, where perf/harness.py reads it. Timeline:
//   ready -> (settle + idle window, harness samples memory/CPU) ->
//   workload_start -> one line per benchmark -> workload_end ->
//   (post-workload settle, harness samples memory) -> done (host quits)
(async () => {
    const cfg = Object.assign({
        settleMs: 5000,
        idleMs: 20000,
        idlePausedMs: 20000,
        postSettleMs: 3000,
        ipcIterations: 50,
        ioIterations: 20,
        renderIterations: 20,
        aiIterations: 20,
        runAi: false,
    }, window.__PERF_CONFIG || {});

    const api = window.electronAPI;
    const emit = (event, extra = {}) =>
        console.log('INKDRIFT_PERF ' + JSON.stringify({ event, t: Date.now(), ...extra }));
    const sleep = ms => new Promise(r => setTimeout(r, ms));
    const now = () => performance.now();

    function stats(samples) {
        const s = [...samples].sort((a, b) => a - b);
        const q = p => s[Math.min(s.length - 1, Math.floor(p * s.length))];
        const mean = s.reduce((a, b) => a + b, 0) / s.length;
        return { n: s.length, min: s[0], median: q(0.5), p95: q(0.95), max: s[s.length - 1], mean };
    }

    // Each sample times a batch of calls and divides by the batch size.
    // WebKit rounds performance.now() to 1 ms (Chromium: 0.1 ms), so a fast
    // call timed alone would read as 0 or 1 ms. The batch size is picked from
    // the warm-up so that one batch takes at least ~10 ms, and is recorded.
    async function bench(name, iterations, fn, warmup = 3) {
        try {
            const w0 = now();
            for (let i = 0; i < warmup; i++) await fn();
            const perCall = (now() - w0) / warmup;
            const batch = Math.min(200, Math.max(1, Math.ceil(10 / Math.max(perCall, 0.01))));
            const samples = [];
            for (let i = 0; i < iterations; i++) {
                const t0 = now();
                for (let j = 0; j < batch; j++) await fn();
                samples.push((now() - t0) / batch);
            }
            emit('bench', { name, unit: 'ms', batch, ...stats(samples) });
        } catch (err) {
            // A failing operation is a finding, not a harness crash: record it and move on.
            emit('bench', { name, failed: true, error: String(err && err.message || err) });
        }
    }

    try {
        // 1. Wait for the app's own init (loadTodos + first render).
        while (!window.__inkdriftReady) await sleep(5);
        // Two animation frames after init = the first frame showing real content.
        await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
        const firstFrame = performance.timeOrigin + performance.now();
        const paint = performance.getEntriesByType('paint')
            .reduce((o, e) => ({ ...o, [e.name]: performance.timeOrigin + e.startTime }), {});
        emit('ready', {
            readyAt: window.__inkdriftReady,
            firstFrame,
            timeOrigin: performance.timeOrigin,
            firstPaint: paint['first-paint'] || null,
            firstContentfulPaint: paint['first-contentful-paint'] || null,
            todoCount: appState.todos.length,
            userAgent: navigator.userAgent,
        });

        // 2. Idle phase: the harness samples memory and CPU during this window.
        await sleep(cfg.settleMs);
        emit('idle_start');
        await sleep(cfg.idleMs);
        emit('idle_end');

        // 2b. Same idle window with CSS animations paused: separates the cost of
        // the app's own infinite CSS animations from the runtime's idle cost.
        if (cfg.idlePausedMs > 0) {
            const style = document.createElement('style');
            style.textContent = '*, *::before, *::after { animation-play-state: paused !important; }';
            document.head.appendChild(style);
            await sleep(cfg.settleMs);
            emit('idle_paused_start');
            await sleep(cfg.idlePausedMs);
            emit('idle_paused_end');
            style.remove();
        }

        // 3. Workload.
        emit('workload_start');
        const todos = appState.todos;
        const payloadBytes = new Blob([JSON.stringify(todos)]).size;
        emit('info', { todoCount: todos.length, payloadBytes });

        // Pure IPC overhead: smallest possible request/response.
        await bench('ipc_roundtrip', cfg.ipcIterations, () => api.getAppVersion(), 20);
        // Load: IPC + disk read + JSON parse + validation + structured clone back.
        await bench('load_todos', cfg.ioIterations, () => api.loadTodos());
        // Save: structured clone + validation + JSON stringify + disk write.
        await bench('save_todos', cfg.ioIterations, () => api.saveTodos(todos));
        // Render: rebuild the list view and force layout.
        await bench('render_list', cfg.renderIterations, async () => {
            appState.currentView = 'list';
            render();
            void document.body.offsetHeight;
        });
        // AI request overhead against a zero-latency mock Ollama server.
        if (cfg.runAi) {
            const messages = [{ role: 'user', content: 'Plan a small project.' }];
            await bench('ai_call_mock', cfg.aiIterations, async () => {
                const r = await api.callClaude({ systemPrompt: 'You are terse.', messages, options: { max_tokens: 64 } });
                if (!r || !r.success) throw new Error('mock AI call failed: ' + JSON.stringify(r));
            });
        }
        emit('workload_end');

        await sleep(cfg.postSettleMs);
        emit('done');
    } catch (err) {
        emit('error', { message: String(err && err.stack || err) });
        emit('done');
    }
})();
