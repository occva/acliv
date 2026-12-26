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
    runtime: 'web';
    platform: string;
    arch: string;
    updateChannel: string;
    image?: string;
    imageTag?: string;
    buildRef?: string;
}

export interface AppUpdateCheckInfo {
    runtime: 'web';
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
};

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
    if (webAuthEnabled) {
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
    return fetchPublicApi('/api/auth/login', {
        method: 'POST',
        body: JSON.stringify({ username, password }),
    });
}

export async function getWebAuthConfig(): Promise<WebAuthConfig> {
    const config = await fetchPublicApi<WebAuthConfig>('/api/auth/config', { method: 'GET' });
    setWebAuthEnabled(config.authEnabled);
    return config;
}

export async function verifyWebAuth(): Promise<WebAuthSession> {
    return fetchApi('/api/auth/verify', { method: 'GET' });
}

// ==================== API 函数 ====================

/** 扫描并获取所有会话列表（已按 lastActiveAt 降序排列） */
export async function listSessions(): Promise<SessionMeta[]> {
    return fetchApi('/api/sessions', { method: 'GET' });
}

export async function listProviderPaths(): Promise<ProviderPathInfo[]> {
    return fetchApi('/api/provider/paths', { method: 'GET' });
}

export async function setProviderPath(
    providerId: string,
    path: string,
): Promise<ProviderPathInfo> {
    return fetchApi('/api/provider/path', {
        method: 'POST',
        body: JSON.stringify({ providerId, path }),
    });
}

export async function resetProviderPath(providerId: string): Promise<ProviderPathInfo> {
    return fetchApi('/api/provider/path/reset', {
        method: 'POST',
        body: JSON.stringify({ providerId }),
    });
}

/** 获取指定会话的消息列表 */
export async function getSessionMessages(
    providerId: string,
    sourcePath: string,
): Promise<SessionMessage[]> {
    return fetchApi('/api/session/messages', {
        method: 'POST',
        body: JSON.stringify({ providerId, sourcePath }),
    });
}

export async function listIndexedSessions(
    providerId?: string | null,
    limit?: number | null,
): Promise<IndexedSession[]> {
    const params = new URLSearchParams();
    if (providerId?.trim()) params.set('providerId', providerId.trim());
    if (limit != null) params.set('limit', String(limit));
    const query = params.toString();
    const path = query ? `/api/search/index/sessions?${query}` : '/api/search/index/sessions';
    return fetchApi(path, { method: 'GET' });
}

export async function listIndexedSessionsPage(
    providerId?: string | null,
    projectPath?: string | null,
    limit?: number | null,
    offset?: number | null,
): Promise<PagedIndexedSessionsResult> {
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
}

export async function listIndexedProjects(
    providerId?: string | null,
): Promise<IndexedProjectOption[]> {
    const params = new URLSearchParams();
    if (providerId?.trim()) params.set('providerId', providerId.trim());
    const query = params.toString();
    const path = query ? `/api/search/index/projects?${query}` : '/api/search/index/projects';
    return fetchApi(path, { method: 'GET' });
}

export async function listIndexedSessionsBySourcePaths(
    providerId: string,
    sourcePaths: string[],
): Promise<IndexedSession[]> {
    return fetchApi('/api/search/index/sessions/by-paths', {
        method: 'POST',
        body: JSON.stringify({ providerId, sourcePaths }),
    });
}

export async function scanHistoryCleanup(
    request: HistoryCleanupScanRequest,
): Promise<HistoryCleanupScanResult> {
    return fetchApi('/api/history-cleanup/scan', {
        method: 'POST',
        body: JSON.stringify(request),
    });
}

export async function executeHistoryCleanup(request: {
    scanToken: string;
    deleteFiles: boolean;
    selectedIds: string[];
}): Promise<HistoryCleanupExecuteResult> {
    return fetchApi('/api/history-cleanup/execute', {
        method: 'POST',
        body: JSON.stringify(request),
    });
}

export async function getIndexedSessionMessages(
    providerId: string,
    sourcePath: string,
): Promise<IndexedMessage[]> {
    return fetchApi('/api/search/index/session/messages', {
        method: 'POST',
        body: JSON.stringify({ providerId, sourcePath }),
    });
}

export async function searchContent(
    query: string,
    providerId?: string | null,
    sinceTs?: number | null,
    projectPath?: string | null,
    limit?: number | null,
    sortBy?: 'relevance' | 'recent' | null,
): Promise<SearchContentResult> {
    return fetchApi('/api/search/content', {
        method: 'POST',
        body: JSON.stringify({ query, providerId, sinceTs, projectPath, limit, sortBy }),
    });
}

export async function rebuildSearchIndex(): Promise<RebuildSearchIndexResult> {
    return fetchApi('/api/search/index/rebuild', { method: 'POST' });
}

export async function refreshSearchIndex(): Promise<RefreshSearchIndexResult> {
    return fetchApi('/api/search/index/refresh', { method: 'POST' });
}

export async function getSearchIndexStatus(): Promise<SearchIndexStatus> {
    return fetchApi('/api/search/index/status', { method: 'GET' });
}

export async function hasSearchIndexChanges(): Promise<SearchIndexChangeStatus> {
    return fetchApi('/api/search/index/changes', { method: 'GET' });
}

/** 删除指定会话及 provider 关联资源 */
export async function deleteSession(
    options: DeleteSessionOptions,
): Promise<boolean> {
    const { providerId, sessionId, sourcePath } = options;
    return fetchApi('/api/session/delete', {
        method: 'POST',
        body: JSON.stringify({ providerId, sessionId, sourcePath }),
    });
}

export async function getAppVersion(): Promise<AppVersionInfo> {
    return fetchPublicApi('/api/app/version', { method: 'GET' });
}

export async function checkAppUpdate(): Promise<AppUpdateCheckInfo> {
    return fetchPublicApi('/api/app/update-check', { method: 'GET' });
}
