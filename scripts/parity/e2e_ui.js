// End-to-end UI checks, injected into the running app exactly like
// perf/selfbench.js (INKDRIFT_PERF_SCRIPT), so the same file tests the
// Electron and the Tauri builds. It drives the real UI through DOM events and
// verifies results through the same window.electronAPI the UI uses.
// Reports "INKDRIFT_PERF {event:'check', name, ok, error}" lines, then "done".
// Run with scripts/parity/e2e.py.
(async () => {
    const cfg = window.__PERF_CONFIG || {};
    const api = window.electronAPI;
    const emit = (event, extra = {}) =>
        console.log('INKDRIFT_PERF ' + JSON.stringify({ event, t: Date.now(), ...extra }));
    const sleep = ms => new Promise(r => setTimeout(r, ms));
    const $ = sel => document.querySelector(sel);
    const $$ = sel => [...document.querySelectorAll(sel)];

    async function waitFor(what, predicate, timeoutMs = 8000) {
        const end = Date.now() + timeoutMs;
        while (Date.now() < end) {
            const v = await predicate();
            if (v) return v;
            await sleep(25);
        }
        throw new Error(`timed out waiting for ${what}`);
    }
    function type(el, value) {
        el.value = value;
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
    }
    const visible = el => el && el.offsetParent !== null;
    const stored = async () => api.loadTodos();
    const byText = (todos, text) => todos.find(t => t.text === text);

    async function check(name, fn) {
        try {
            await fn();
            emit('check', { name, ok: true });
        } catch (err) {
            emit('check', { name, ok: false, error: String(err && err.message || err) });
        }
    }

    while (!window.__inkdriftReady) await sleep(5);

    await check('loads existing tasks from disk', async () => {
        const texts = $$('#todoList .todo-text, #inProgressList .todo-text').map(e => e.textContent);
        for (const t of cfg.expectActive) {
            if (!texts.includes(t)) throw new Error(`"${t}" not shown; list has ${JSON.stringify(texts)}`);
        }
    });

    await check('adds a task and persists it', async () => {
        type($('#todoInput'), 'E2E new task');
        $('#addBtn').click();
        await waitFor('new task in list', () => $$('#todoList .todo-text').some(e => e.textContent === 'E2E new task'));
        await waitFor('new task on disk', async () => byText(await stored(), 'E2E new task'));
    });

    await check('completes a task and persists it', async () => {
        const li = $$('#todoList li').find(li => li.querySelector('.todo-text')?.textContent === 'E2E new task');
        const box = li.querySelector('input[type=checkbox]');
        box.checked = true;
        box.dispatchEvent(new Event('change', { bubbles: true }));
        await waitFor('completed on disk', async () => byText(await stored(), 'E2E new task')?.completed === true);
    });

    await check('opens the detail view and autosaves notes', async () => {
        $$('.todo-text').find(e => e.textContent === cfg.planTask).click();
        await waitFor('detail view', () => visible($('#detailView')) && $('#detailTitle').textContent.includes(cfg.planTask));
        type($('#notesInput'), 'Notes written by the E2E test');
        await waitFor('notes on disk', async () => byText(await stored(), cfg.planTask)?.notes === 'Notes written by the E2E test');
    });

    await check('generates AI action items from the plan (JSON path)', async () => {
        await waitFor('generate button', () => visible($('#generateActionItemsBtn')));
        $('#generateActionItemsBtn').click();
        await waitFor('3 action items rendered', () => $$('#actionItemsList .action-item-text').length === 3, 15000);
        await waitFor('action items on disk', async () => (byText(await stored(), cfg.planTask)?.actionItems || []).length === 3);
    });

    await check('brainstorm chat gets an AI reply', async () => {
        $('#brainstormBtn').click();
        await waitFor('brainstorm view', () => visible($('#brainstormView')));
        type($('#bsUserInput'), 'A small recipe app for my family');
        $('#bsSubmitBtn').click();
        await waitFor('assistant reply', () => $$('.bs-message-assistant').some(e => e.textContent.includes(cfg.mockReply)), 15000);
    });

    await check('settings: lists Ollama models, tests and saves the connection', async () => {
        $('#backBtnBrainstorm')?.click();
        navigateToView('list');
        $('#settingsBtn').click();
        await waitFor('settings view', () => visible($('#settingsView')));
        $('#providerOllama').click();
        await waitFor('ollama section', () => visible($('#ollamaSection')));
        type($('#ollamaUrlInput'), cfg.mockUrl);
        $('#refreshOllamaModelsBtn').click();
        await waitFor('mock model listed', () => [...$('#ollamaModelSelect').options].some(o => o.value === 'mock:latest'));
        $('#ollamaModelSelect').value = 'mock:latest';
        $('#ollamaModelSelect').dispatchEvent(new Event('change', { bubbles: true }));
        $('#testOllamaBtn').click();
        await waitFor('connected message', () => $('#ollamaMessage').textContent.includes('Connected! Model "mock:latest" is ready.'));
        $('#saveOllamaBtn').click();
        await waitFor('saved message', () => $('#ollamaMessage').textContent.includes('Ollama settings saved!'));
        const s = await api.getSettings();
        if (s.provider !== 'ollama' || s.ollamaModel !== 'mock:latest') throw new Error(JSON.stringify(s));
    });

    await check('rejects invalid data at the backend', async () => {
        let rejected = false;
        try {
            await api.saveTodos([{ text: 'x', completed: false, evil: true }]);
        } catch {
            rejected = true;
        }
        if (!rejected) throw new Error('backend accepted a todo with an unexpected property');
        if (!byText(await stored(), cfg.planTask)) throw new Error('valid data was lost');
    });

    await check('reports the app version', async () => {
        const v = await api.getAppVersion();
        if (v !== '1.0.0') throw new Error(`got ${v}`);
    });

    emit('done');
})();
