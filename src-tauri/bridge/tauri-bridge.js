// window.electronAPI on top of Tauri's invoke(), so the unchanged app.js runs
// in the Tauri build. Mirrors preload.js method for method, including its
// input checks (same messages, same synchronous throws). The Rust commands
// validate everything again: the renderer is never trusted.
(function () {
    'use strict';
    const invoke = window.__TAURI__.core.invoke;

    window.electronAPI = Object.freeze({
        saveTodos: (todos) => {
            if (!Array.isArray(todos)) {
                throw new Error('Todos must be an array');
            }
            // Same 10 MB cap as preload.js (see docs/migration/findings.md, F-02).
            const todosJson = JSON.stringify(todos);
            if (todosJson.length > 10 * 1024 * 1024) {
                throw new Error('Todos data too large (max 10MB)');
            }
            return invoke('save_todos', { todos });
        },

        loadTodos: () => invoke('load_todos'),

        getAppVersion: () => invoke('get_app_version'),

        exportTodos: (todos) => {
            if (!Array.isArray(todos)) {
                throw new Error('Todos must be an array');
            }
            return invoke('export_todos', { todos });
        },

        importTodos: () => invoke('import_todos'),

        callClaude: (params) => {
            if (!params || typeof params !== 'object') {
                throw new Error('Invalid params: must be an object');
            }
            if (!params.systemPrompt || typeof params.systemPrompt !== 'string') {
                throw new Error('Invalid params: systemPrompt must be a string');
            }
            if (!Array.isArray(params.messages)) {
                throw new Error('Invalid params: messages must be an array');
            }
            return invoke('call_claude', { params });
        },

        checkClaudeAvailable: () => invoke('check_claude_available'),

        saveBrainstormFile: (content, suggestedFilename) => {
            if (typeof content !== 'string') {
                throw new Error('Content must be a string');
            }
            return invoke('save_brainstorm_file', { content, suggestedFilename: suggestedFilename ?? null });
        },

        getSettings: () => invoke('get_settings'),

        saveApiKey: (apiKey) => {
            if (apiKey !== null && apiKey !== undefined && typeof apiKey !== 'string') {
                throw new Error('API key must be a string or empty');
            }
            return invoke('save_api_key', { apiKey: apiKey ?? null });
        },

        testApiKey: (apiKey) => {
            if (!apiKey || typeof apiKey !== 'string') {
                throw new Error('API key must be a non-empty string');
            }
            return invoke('test_api_key', { apiKey });
        },

        saveAiSettings: (aiSettings) => {
            if (!aiSettings || typeof aiSettings !== 'object') {
                throw new Error('AI settings must be an object');
            }
            return invoke('save_ai_settings', { aiSettings });
        },

        listOllamaModels: (baseUrl) => {
            if (!baseUrl || typeof baseUrl !== 'string') {
                throw new Error('Base URL must be a non-empty string');
            }
            return invoke('list_ollama_models', { baseUrl });
        },

        testOllamaConnection: (params) => {
            if (!params || typeof params !== 'object') {
                throw new Error('Invalid params: must be an object');
            }
            return invoke('test_ollama_connection', { params });
        },
    });

    // Electron's setWindowOpenHandler equivalent: window.open never creates an
    // in-app window; the backend opens http(s)/mailto links in the system
    // browser and refuses everything else.
    window.open = (url) => {
        invoke('open_external', { url: String(url) }).catch(() => {});
        return null;
    };
})();
