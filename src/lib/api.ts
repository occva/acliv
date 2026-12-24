import { invoke } from '@tauri-apps/api/core';
import { getLocale, translate, type TranslationKey } from './i18n';

export const WEB_TOKEN_STORAGE_KEY = 'acliv_token';

export interface WebLoginResult {
    token: string;
    username: string;
}

export interface WebAuthSession {
    username: string;
}

export interface WebAuthConfig {
    authEnabled: boolean;
    username: string;
}

export interface AppVersionInfo {
    version: string;
    runtime: 'desktop' | 'web' | string;
    platform: string;
    arch: string;
    updateChannel: string;
    image?: string;
    imageTag?: string;
    buildRef?: string;
}

export interface LatestReleaseInfo {
    version: string;
    tagName: string;
    url: string;
    publishedAt?: string;
}

export interface AppUpdateCheckInfo {
    runtime: 'desktop' | 'web' | string;
    updateChannel: string;
    currentVersion: string;
    currentImage: string;
    currentTag: string;
    currentBuildRef?: string;
    latestTag: string;
    latestDigest: string;
    latestBuildRef?: string;
    updateAvailable?: boolean | null;
    releaseUrl: string;
    updateCommand: string;
}

// ==================== 类型定义 ====================

/** 会话元信息（来自 Rust SessionMeta） */
export interface SessionMeta {
    providerId: string;
    sessionId: string;
    title?: string;           // 提取自第一条用户消息
    summary?: string;         // Hermes 为档案名和渠道，其他来源为摘要
    projectDir?: string | null; // Gemini 和 Hermes 无项目目录
    cwd?: string | null;
    model?: string | null;
    createdAt?: number;       // 毫秒时间戳
    lastActiveAt?: number;    // 毫秒时间戳
    sourcePath?: string;      // 文件路径或数据库虚拟路径，用于加载消息详情
    resumeCommand?: string;   // 恢复会话的 CLI 命令
    archived?: boolean;
    tokensUsed?: number;
    parentSessionId?: string;
    unknownRecords?: number;
}

/** 会话消息 */
export interface SessionMessage {
    msgUuid?: string;
    parentUuid?: string;
    role: string;    // 'user' | 'assistant' | 'tool' | 'system'
    kind?: string;
    name?: string;
    callId?: string;
    content: string;
    ts?: number;     // 毫秒时间戳（可选）
    model?: string;
    isError?: boolean;
    truncated?: boolean;
}

export interface DeleteSessionOptions {
    providerId: string;
    sessionId: string;
    sourcePath: string;
}

export interface SearchIndexStatus {
    dbPath: string;
    ready: boolean;
    sourcesCount: number;
    projectsCount: number;
    sessionsCount: number;
    messagesCount: number;
    lastIndexedAt?: string;
    lastSuccessfulSyncAt?: string;
    lastErrorAt?: string;
    dbSizeBytes: number;
    serverNowMs?: number;
    serverTimezoneOffsetMinutes?: number;
    errorCount: number;
    sources: Array<{
        providerId: string;
        projectsCount: number;
        sessionsCount: number;
        messagesCount: number;
    }>;
}

export interface ProviderPathInfo {
    providerId: string;
    name: string;
    path: string;
    exists: boolean;
    readable: boolean;
    envVar: string;
    source: 'env' | 'override' | 'default' | string;
    overridePath?: string;
}

export interface RebuildSearchIndexResult {
    dbPath: string;
    sourcesCount: number;
    projectsCount: number;
    indexedSessions: number;
    indexedMessages: number;
    errorSessions: number;
}

export interface RefreshSearchIndexResult {
    dbPath: string;
    scannedSessions: number;
    addedSessions: number;
    updatedSessions: number;
    removedSessions: number;
    skippedSessions: number;
    errorSessions: number;
    indexedSessions: number;
    indexedMessages: number;
}

export interface SearchIndexChangeStatus {
    changed: boolean;
    indexedSourceMtime?: number | null;
    latestSourceMtime?: number | null;
}

export interface IndexedSourceRef {
    providerId: string;
    sourcePath: string;
}

export interface SearchFragmentHit {
    rank: number;
    providerId: string;
    sessionId: string;
    sourcePath: string;
    sessionTitle: string;
    project: string;
    lastActiveAt?: number;
    snippet: string;
    messageRole: string;
    messageTimestamp?: number;
    seq: number;
}

export interface SearchContentResult {
    totalCount: number;
    hits: SearchFragmentHit[];
}

export interface IndexedMessage {
    msgUuid?: string;
    parentUuid?: string;
    role: string;
    kind: string;
    name?: string;
    callId?: string;
    content: string;
    ts?: number;
    isSidechain: boolean;
    toolNames: string[];
    model?: string;
    isError: boolean;
    truncated: boolean;
    seq: number;
}

export interface IndexedSession {
    providerId: string;
    sessionId: string;
    sourcePath: string;
    title?: string;
    summary?: string;
    resumeCommand?: string;
    cwd?: string;
    model?: string;
    project: string;
    projectName: string;
    createdAt?: number;
    lastActiveAt?: number;
    messageCount: number;
    hasToolUse: boolean;
    archived?: boolean;
    tokensUsed?: number | null;
    sourceMissing?: boolean;
}

export interface IndexedProjectOption {
    project: string;
    projectName: string;
    sessionsCount: number;
}

export interface PagedIndexedSessionsResult {
    totalCount: number;
    items: IndexedSession[];
}

export interface HistoryCleanupScanRequest {
    preset: '3m' | '6m' | '1y' | 'custom';
    startDate?: string | null;
    endDate?: string | null;
    providerIds: string[];
    projectPaths: string[];
}

export interface HistoryCleanupFile {
    path: string;
    sizeBytes: number;
}

export interface HistoryCleanupCandidate {
    id: string;
    providerId: string;
    sessionId: string;
    title?: string | null;
    project: string;
    projectName: string;
    lastActiveAt?: number | null;
    archived: boolean;
    messageCount: number;
    category: 'both' | 'index_only' | 'local_only' | 'unconfirmed' | string;
    hasIndex: boolean;
    hasLocal: boolean;
    files: HistoryCleanupFile[];
    fileCount: number;
    fileSizeBytes: number;
    fileDeleteSupported: boolean;
    fileDeleteReason?: string | null;
    skipReason?: string | null;
    dependencies: string[];
    selectableIndex: boolean;
    selectableFiles: boolean;
}

export interface HistoryCleanupScanResult {
    scanToken: string;
    generatedAtMs: number;
    rangeStartMs?: number | null;
    rangeEndMs?: number | null;
    timezoneOffsetMinutes: number;
    checkedProviders: string[];
    failedProviders: string[];
    candidates: HistoryCleanupCandidate[];
}

export interface HistoryCleanupExecuteResult {
    completedItems: number;
    failedItems: number;
    skippedItems: number;
    deletedDbSessions: number;
    deletedMessages: number;
    deletedFiles: number;
    deletedFileBytes: number;
    excludedSessions: number;
    dbSizeBefore: number;
    dbSizeAfter: number;
    items: Array<{
        id: string;
        providerId: string;
        sessionId: string;
        title?: string | null;
        status: 'completed' | 'failed' | 'skipped' | 'pending_db' | string;
        dbDeleted: boolean;
        messagesDeleted: number;
        filesDeleted: number;
        fileBytesDeleted: number;
        error?: string | null;
    }>;
}

interface ApiResponse<T> {
    ok: boolean;
    data: T;
    error?: string;
    code?: string;
}

export interface ResumeTarget {
    id: string;
    name: string;
    icon: string | null;
}

interface ResumeRequest {
    command: string;
    sourcePath?: string;
}

interface LaunchRequest extends ResumeRequest {
    cwd?: string | null;
    terminalKind: string;
}

type ApiClientError = Error & {
    code?: string;
};

let webAuthEnabled = true;

const ERROR_KEY_BY_CODE: Record<string, TranslationKey> = {
    'auth.invalid_credentials': 'errors.auth.invalid_credentials',
    'auth.missing_credentials': 'errors.auth.missing_credentials',
    'auth.missing_token': 'errors.auth.missing_token',
    'auth.session_expired': 'errors.auth.session_expired',
    'request.bad_request': 'errors.request.bad_request',
    'request.not_found': 'errors.request.not_found',
    'request.path_outside_provider_root': 'errors.request.path_outside_provider_root',
    'request.internal_error': 'errors.request.internal_error',
    'feature.web_only': 'errors.feature.web_only',
    'feature.desktop_only': 'errors.feature.desktop_only',
};

interface BackendAdapter {
    listSessions: () => Promise<SessionMeta[]>;
    listProviderPaths: () => Promise<ProviderPathInfo[]>;
    setProviderPath: (providerId: string, path: string) => Promise<ProviderPathInfo>;
    resetProviderPath: (providerId: string) => Promise<ProviderPathInfo>;
    pickProviderDirectory: (providerId: string) => Promise<string | null>;
    listIndexedSessions: (
        providerId?: string | null,
        limit?: number | null,
    ) => Promise<IndexedSession[]>;
    listIndexedSessionsPage: (
        providerId?: string | null,
        projectPath?: string | null,
        limit?: number | null,
        offset?: number | null,
    ) => Promise<PagedIndexedSessionsResult>;
    listIndexedProjects: (
        providerId?: string | null,
    ) => Promise<IndexedProjectOption[]>;
    listIndexedSessionsBySourcePaths: (
        providerId: string,
        sourcePaths: string[],
    ) => Promise<IndexedSession[]>;
    getSessionMessages: (providerId: string, sourcePath: string) => Promise<SessionMessage[]>;
    getIndexedSessionMessages: (providerId: string, sourcePath: string) => Promise<IndexedMessage[]>;
    searchContent: (
        query: string,
        providerId?: string | null,
        sinceTs?: number | null,
        projectPath?: string | null,
        limit?: number | null,
        sortBy?: 'relevance' | 'recent' | null,
    ) => Promise<SearchContentResult>;
    rebuildSearchIndex: () => Promise<RebuildSearchIndexResult>;
    refreshSearchIndex: () => Promise<RefreshSearchIndexResult>;
    getSearchIndexStatus: () => Promise<SearchIndexStatus>;
    hasSearchIndexChanges: () => Promise<SearchIndexChangeStatus>;
    scanHistoryCleanup: (request: HistoryCleanupScanRequest) => Promise<HistoryCleanupScanResult>;
    executeHistoryCleanup: (request: {
        scanToken: string;
        deleteFiles: boolean;
        selectedIds: string[];
    }) => Promise<HistoryCleanupExecuteResult>;
    deleteSession: (options: DeleteSessionOptions) => Promise<boolean>;
    getAppVersion: () => Promise<AppVersionInfo>;
    getLatestRelease: () => Promise<LatestReleaseInfo>;
    checkAppUpdate: () => Promise<AppUpdateCheckInfo>;
    resumeTargets: (request: ResumeRequest) => Promise<ResumeTarget[]>;
    launchTerminal: (request: LaunchRequest) => Promise<void>;
    openInFileExplorer: (path: string) => Promise<boolean>;
}

function isTauriRuntime(): boolean {
    if (typeof window === 'undefined') return false;
    const win = window as unknown as Record<string, unknown>;
    return Boolean(win.__TAURI_INTERNALS__ || win.__TAURI__ || win.__TAURI_IPC__);
}

export function isWebMode(): boolean {
    return !isTauriRuntime();
}

function getWebToken(): string {
    if (typeof window === 'undefined') return '';
    return localStorage.getItem(WEB_TOKEN_STORAGE_KEY)?.trim() ?? '';
}

function createApiClientError(message: string, code?: string): ApiClientError {
    const error = new Error(message) as ApiClientError;
    if (code) {
        error.code = code;
    }
    return error;
}

function localizeKnownError(code?: string, fallback?: string): string {
    const key = code ? ERROR_KEY_BY_CODE[code] : undefined;
    if (key) {
        return translate(getLocale(), key);
    }
    return fallback?.trim() || translate(getLocale(), 'errors.request.internal_error');
}

function throwLocalizedError(code?: string, fallback?: string): never {
    throw createApiClientError(localizeKnownError(code, fallback), code);
}

export function getErrorCode(error: unknown): string | undefined {
    if (!error || typeof error !== 'object') {
        return undefined;
    }

    const candidate = (error as { code?: unknown }).code;
    return typeof candidate === 'string' ? candidate : undefined;
}

export function getErrorTranslationKey(error: unknown): TranslationKey | undefined {
    const code = getErrorCode(error);
    return code ? ERROR_KEY_BY_CODE[code] : undefined;
}

export function setWebToken(token: string) {
    if (typeof window === 'undefined') return;
    localStorage.setItem(WEB_TOKEN_STORAGE_KEY, token.trim());
}

export function clearWebToken() {
    if (typeof window === 'undefined') return;
    localStorage.removeItem(WEB_TOKEN_STORAGE_KEY);
}

export function isWebAuthEnabled(): boolean {
    return webAuthEnabled;
}

export function setWebAuthEnabled(enabled: boolean) {
    webAuthEnabled = enabled;
}

function assertWebToken(): string {
    const token = getWebToken();
    if (!token) {
        throwLocalizedError('auth.missing_token', 'Missing web token. Login required.');
    }
    return token;
}

async function parseApiResponse<T>(response: Response): Promise<T> {
    let payload: ApiResponse<T> | null = null;
    try {
        payload = await response.json() as ApiResponse<T>;
    } catch {
        // keep payload as null and throw fallback message below
    }

    if (!response.ok || !payload?.ok) {
        throwLocalizedError(payload?.code, payload?.error ?? `Request failed: ${response.status}`);
    }

    return payload.data;
}

async function fetchPublicApi<T>(path: string, init: RequestInit): Promise<T> {
    const headers = new Headers(init.headers);
    if (init.body && !headers.has('Content-Type')) {
        headers.set('Content-Type', 'application/json');
    }

    const response = await fetch(path, {
        ...init,
        headers,
    });

    return parseApiResponse<T>(response);
}

async function fetchApi<T>(path: string, init: RequestInit): Promise<T> {
    const headers = new Headers(init.headers);
    if (isWebMode() && webAuthEnabled) {
        const token = assertWebToken();
        headers.set('Authorization', `Bearer ${token}`);
    }
    if (init.body && !headers.has('Content-Type')) {
        headers.set('Content-Type', 'application/json');
    }

    const response = await fetch(path, {
        ...init,
        headers,
    });

    if (response.status === 401) {
        clearWebToken();
    }

    return parseApiResponse<T>(response);
}

export async function loginWeb(username: string, password: string): Promise<WebLoginResult> {
    if (!isWebMode()) {
        throwLocalizedError('feature.desktop_only', 'Not supported outside web mode');
    }

    return fetchPublicApi('/api/auth/login', {
        method: 'POST',
        body: JSON.stringify({ username, password }),
    });
}

export async function getWebAuthConfig(): Promise<WebAuthConfig> {
    if (!isWebMode()) {
        throwLocalizedError('feature.desktop_only', 'Not supported outside web mode');
    }

    const config = await fetchPublicApi<WebAuthConfig>('/api/auth/config', { method: 'GET' });
    setWebAuthEnabled(config.authEnabled);
    return config;
}

export async function verifyWebAuth(): Promise<WebAuthSession> {
    if (!isWebMode()) {
        throwLocalizedError('feature.desktop_only', 'Not supported outside web mode');
    }

    return fetchApi('/api/auth/verify', { method: 'GET' });
}

const tauriAdapter: BackendAdapter = {
    listSessions: () => invoke('list_sessions'),
    listProviderPaths: () => invoke('list_provider_paths'),
    setProviderPath: (providerId, path) =>
        invoke('set_provider_path', { providerId, path }),
    resetProviderPath: (providerId) =>
        invoke('reset_provider_path', { providerId }),
    pickProviderDirectory: (providerId) =>
        invoke('pick_provider_directory', { providerId }),
    listIndexedSessions: (providerId, limit) =>
        invoke('list_indexed_sessions', { providerId, limit }),
    listIndexedSessionsPage: (providerId, projectPath, limit, offset) =>
        invoke('list_indexed_sessions_page', { providerId, projectPath, limit, offset }),
    listIndexedProjects: (providerId) =>
        invoke('list_indexed_projects', { providerId }),
    listIndexedSessionsBySourcePaths: (providerId, sourcePaths) =>
        invoke('list_indexed_sessions_by_source_paths', { providerId, sourcePaths }),
    getSessionMessages: (providerId, sourcePath) =>
        invoke('get_session_messages', { providerId, sourcePath }),
    getIndexedSessionMessages: (providerId, sourcePath) =>
        invoke('get_indexed_session_messages', { providerId, sourcePath }),
    searchContent: (query, providerId, sinceTs, projectPath, limit, sortBy) =>
        invoke('search_content', { query, providerId, sinceTs, projectPath, limit, sortBy }),
    rebuildSearchIndex: () => invoke('rebuild_search_index'),
    refreshSearchIndex: () => invoke('refresh_search_index'),
    getSearchIndexStatus: () => invoke('get_search_index_status'),
    hasSearchIndexChanges: () => invoke('has_search_index_changes'),
    scanHistoryCleanup: (request) => invoke('scan_history_cleanup', { request }),
    executeHistoryCleanup: (request) =>
        invoke('execute_history_cleanup', { request }),
    deleteSession: ({ providerId, sessionId, sourcePath }) =>
        invoke('delete_session', { providerId, sessionId, sourcePath }),
    getAppVersion: () => invoke('get_app_version'),
    getLatestRelease: () => fetchLatestRelease(),
    checkAppUpdate: async () => {
        throwLocalizedError('feature.web_only', 'Not supported in desktop mode');
    },
    resumeTargets: ({ command, sourcePath }) => invoke('resume_targets', { command, sourcePath }),
    launchTerminal: ({ command, cwd, sourcePath, terminalKind }) =>
        invoke('launch_session_terminal', { command, cwd, sourcePath, terminalKind }),
    openInFileExplorer: (path) =>
        invoke('open_in_file_explorer', { path }),
};

const webAdapter: BackendAdapter = {
    listSessions: () => fetchApi('/api/sessions', { method: 'GET' }),
    listProviderPaths: () => fetchApi('/api/provider/paths', { method: 'GET' }),
    setProviderPath: (providerId, path) =>
        fetchApi('/api/provider/path', {
            method: 'POST',
            body: JSON.stringify({ providerId, path }),
        }),
    resetProviderPath: (providerId) =>
        fetchApi('/api/provider/path/reset', {
            method: 'POST',
            body: JSON.stringify({ providerId }),
        }),
    pickProviderDirectory: async () => {
        throwLocalizedError('feature.web_only', 'Not supported in web mode');
    },
    listIndexedSessions: (providerId, limit) => {
        const params = new URLSearchParams();
        if (providerId?.trim()) params.set('providerId', providerId.trim());
        if (limit != null) params.set('limit', String(limit));
        const query = params.toString();
        const path = query ? `/api/search/index/sessions?${query}` : '/api/search/index/sessions';
        return fetchApi(path, { method: 'GET' });
    },
    listIndexedSessionsPage: (providerId, projectPath, limit, offset) => {
        const params = new URLSearchParams();
        if (providerId?.trim()) params.set('providerId', providerId.trim());
        if (projectPath?.trim()) params.set('projectPath', projectPath.trim());
        if (limit != null) params.set('limit', String(limit));
        if (offset != null) params.set('offset', String(offset));
        const query = params.toString();
        const path = query
            ? `/api/search/index/sessions/page?${query}`
            : '/api/search/index/sessions/page';
        return fetchApi(path, { method: 'GET' });
    },
    listIndexedProjects: (providerId) => {
        const params = new URLSearchParams();
        if (providerId?.trim()) params.set('providerId', providerId.trim());
        const query = params.toString();
        const path = query
            ? `/api/search/index/projects?${query}`
            : '/api/search/index/projects';
        return fetchApi(path, { method: 'GET' });
    },
    listIndexedSessionsBySourcePaths: (providerId, sourcePaths) =>
        fetchApi('/api/search/index/sessions/by-paths', {
            method: 'POST',
            body: JSON.stringify({ providerId, sourcePaths }),
        }),
    getSessionMessages: (providerId, sourcePath) =>
        fetchApi('/api/session/messages', {
            method: 'POST',
            body: JSON.stringify({ providerId, sourcePath }),
        }),
    getIndexedSessionMessages: (providerId, sourcePath) =>
        fetchApi('/api/search/index/session/messages', {
            method: 'POST',
            body: JSON.stringify({ providerId, sourcePath }),
        }),
    searchContent: (query, providerId, sinceTs, projectPath, limit, sortBy) =>
        fetchApi('/api/search/content', {
            method: 'POST',
            body: JSON.stringify({ query, providerId, sinceTs, projectPath, limit, sortBy }),
        }),
    rebuildSearchIndex: () =>
        fetchApi('/api/search/index/rebuild', {
            method: 'POST',
        }),
    refreshSearchIndex: () =>
        fetchApi('/api/search/index/refresh', {
            method: 'POST',
        }),
    getSearchIndexStatus: () =>
        fetchApi('/api/search/index/status', { method: 'GET' }),
    hasSearchIndexChanges: () =>
        fetchApi('/api/search/index/changes', { method: 'GET' }),
    scanHistoryCleanup: (request) =>
        fetchApi('/api/history-cleanup/scan', {
            method: 'POST',
            body: JSON.stringify(request),
        }),
    executeHistoryCleanup: (request) =>
        fetchApi('/api/history-cleanup/execute', {
            method: 'POST',
            body: JSON.stringify(request),
        }),
    deleteSession: ({ providerId, sessionId, sourcePath }) =>
        fetchApi('/api/session/delete', {
            method: 'POST',
            body: JSON.stringify({ providerId, sessionId, sourcePath }),
        }),
    getAppVersion: () => fetchPublicApi('/api/app/version', { method: 'GET' }),
    getLatestRelease: () => fetchLatestRelease(),
    checkAppUpdate: () => fetchPublicApi('/api/app/update-check', { method: 'GET' }),
    resumeTargets: async () => [],
    launchTerminal: async () => {
        throwLocalizedError('feature.web_only', 'Not supported in web mode');
    },
    openInFileExplorer: async () => {
        throwLocalizedError('feature.web_only', 'Not supported in web mode');
    },
};

function getAdapter(): BackendAdapter {
    return isTauriRuntime() ? tauriAdapter : webAdapter;
}

// ==================== API 函数 ====================

/** 扫描并获取所有会话列表（已按 lastActiveAt 降序排列） */
export async function listSessions(): Promise<SessionMeta[]> {
    return getAdapter().listSessions();
}

export async function listProviderPaths(): Promise<ProviderPathInfo[]> {
    return getAdapter().listProviderPaths();
}

export async function setProviderPath(
    providerId: string,
    path: string,
): Promise<ProviderPathInfo> {
    return getAdapter().setProviderPath(providerId, path);
}

export async function resetProviderPath(providerId: string): Promise<ProviderPathInfo> {
    return getAdapter().resetProviderPath(providerId);
}

export async function pickProviderDirectory(providerId: string): Promise<string | null> {
    return getAdapter().pickProviderDirectory(providerId);
}

/** 获取指定会话的消息列表 */
export async function getSessionMessages(
    providerId: string,
    sourcePath: string,
): Promise<SessionMessage[]> {
    return getAdapter().getSessionMessages(providerId, sourcePath);
}

export async function listIndexedSessions(
    providerId?: string | null,
    limit?: number | null,
): Promise<IndexedSession[]> {
    return getAdapter().listIndexedSessions(providerId, limit);
}

export async function listIndexedSessionsPage(
    providerId?: string | null,
    projectPath?: string | null,
    limit?: number | null,
    offset?: number | null,
): Promise<PagedIndexedSessionsResult> {
    return getAdapter().listIndexedSessionsPage(providerId, projectPath, limit, offset);
}

export async function listIndexedProjects(
    providerId?: string | null,
): Promise<IndexedProjectOption[]> {
    return getAdapter().listIndexedProjects(providerId);
}

export async function listIndexedSessionsBySourcePaths(
    providerId: string,
    sourcePaths: string[],
): Promise<IndexedSession[]> {
    return getAdapter().listIndexedSessionsBySourcePaths(providerId, sourcePaths);
}

export async function scanHistoryCleanup(
    request: HistoryCleanupScanRequest,
): Promise<HistoryCleanupScanResult> {
    return getAdapter().scanHistoryCleanup(request);
}

export async function executeHistoryCleanup(request: {
    scanToken: string;
    deleteFiles: boolean;
    selectedIds: string[];
}): Promise<HistoryCleanupExecuteResult> {
    return getAdapter().executeHistoryCleanup(request);
}

export async function getIndexedSessionMessages(
    providerId: string,
    sourcePath: string,
): Promise<IndexedMessage[]> {
    return getAdapter().getIndexedSessionMessages(providerId, sourcePath);
}

export async function searchContent(
    query: string,
    providerId?: string | null,
    sinceTs?: number | null,
    projectPath?: string | null,
    limit?: number | null,
    sortBy?: 'relevance' | 'recent' | null,
): Promise<SearchContentResult> {
    return getAdapter().searchContent(query, providerId, sinceTs, projectPath, limit, sortBy);
}

export async function rebuildSearchIndex(): Promise<RebuildSearchIndexResult> {
    return getAdapter().rebuildSearchIndex();
}

export async function refreshSearchIndex(): Promise<RefreshSearchIndexResult> {
    return getAdapter().refreshSearchIndex();
}

export async function getSearchIndexStatus(): Promise<SearchIndexStatus> {
    return getAdapter().getSearchIndexStatus();
}

export async function hasSearchIndexChanges(): Promise<SearchIndexChangeStatus> {
    return getAdapter().hasSearchIndexChanges();
}

/** 删除指定会话及 provider 关联资源 */
export async function deleteSession(
    options: DeleteSessionOptions,
): Promise<boolean> {
    return getAdapter().deleteSession(options);
}

export async function getAppVersion(): Promise<AppVersionInfo> {
    return getAdapter().getAppVersion();
}

export async function getLatestRelease(): Promise<LatestReleaseInfo> {
    return getAdapter().getLatestRelease();
}

export async function checkAppUpdate(): Promise<AppUpdateCheckInfo> {
    return getAdapter().checkAppUpdate();
}

export function resumeTargets(request: ResumeRequest): Promise<ResumeTarget[]> {
    return getAdapter().resumeTargets(request);
}

export function launchTerminal(request: LaunchRequest): Promise<void> {
    return getAdapter().launchTerminal(request);
}

/** 在文件管理器中打开目录或定位文件（仅 Tauri 支持） */
export async function openInFileExplorer(path: string): Promise<boolean> {
    return getAdapter().openInFileExplorer(path);
}

async function fetchLatestRelease(): Promise<LatestReleaseInfo> {
    const response = await fetch('https://api.github.com/repos/occva/acliv/releases/latest', {
        method: 'GET',
        headers: {
            Accept: 'application/vnd.github+json',
        },
    });

    if (!response.ok) {
        throw createApiClientError(`GitHub release request failed: ${response.status}`);
    }

    const release = await response.json() as {
        tag_name?: string;
        html_url?: string;
        published_at?: string;
    };
    const tagName = release.tag_name?.trim();
    if (!tagName) {
        throw createApiClientError('Latest release tag is missing');
    }

    return {
        version: tagName.replace(/^v/i, ''),
        tagName,
        url: release.html_url || 'https://github.com/occva/acliv/releases/latest',
        publishedAt: release.published_at,
    };
}
