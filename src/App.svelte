<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import * as api from './lib/api';
  import type { UpdateHandle } from './lib/updater';
  import { checkForUpdate, relaunchApp } from './lib/updater';
  import {
    getInitialLocale,
    setLocale as persistLocale,
    translate,
    type Locale,
    type TranslationKey,
    type TranslationParams,
  } from './lib/i18n';
  import { cn } from './lib/utils';
  import ToolCallGroup from './lib/components/ToolCallGroup.svelte';
  import { groupToolCallBlocks, isToolBlock, type MessageBlock } from './lib/toolCalls';
  import {
    ArrowDownWideNarrow, ArrowLeft, BookOpen, Bookmark, CalendarDays, Check, ChevronDown, ChevronLeft, ChevronRight, CircleAlert,
    Clock, Copy, Folder, FolderOpen, FolderSearch, HardDrive, Inbox, Info, ListFilter, ListTree,
    Ellipsis, LoaderCircle, MessageSquare, Monitor, Moon, Pencil, RotateCcw, RotateCw, ScrollText, Search, Settings2,
    Sparkles, SquareTerminal, Sun, Terminal, Trash2, X,
  } from '@lucide/svelte';


  // ---- 本地类型（与旧 api.ts 同构，模板字段名不变）----
  interface SessionMeta {
    providerId: string; sessionId: string; title?: string; summary?: string;
    projectDir?: string | null; cwd?: string | null; model?: string | null;
    createdAt?: number; lastActiveAt?: number; sourcePath?: string; resumeCommand?: string;
    archived?: boolean; tokensUsed?: number; sourceMissing?: boolean;
  }
  interface ProjectInfo { name: string; conversation_count: number; latest_date: string; }
  interface ConvSummary {
    session_id: string; project_path: string; source_type: string;
    display_id: string;
    title: string; timestamp: string; message_count: number; date: string;
    summary?: string;
  }
  interface Stats { projects_count: number; conversations_count: number; messages_count: number; }
  interface SearchResultLocal {
    project: string;
    source_type: string;
    session_id: string;
    display_id: string;
    title: string;
    date: string;
    summary?: string;
    snippet?: string;
    match_role?: string;
    match_seq?: number;
    search_query?: string;
    timestamp?: number;
  }
  interface ConversationLike {
      session_id: string;
      project_path: string;
      source_type: string;
      title: string;
      timestamp: string;
      messages: ConversationMessageView[];
  }
  interface ConversationMessage {
      msgUuid?: string;
      parentUuid?: string;
      role: string;
      kind?: string;
      name?: string;
      callId?: string;
      content: string;
      ts?: number;
      seq: number;
      model?: string;
      isError?: boolean;
      truncated?: boolean;
  }
  interface ConversationMessageView {
      role: string;
      kind?: string;
      name?: string;
      callId?: string;
      content: string;
      timestamp: string;
      seq: number;
      model?: string;
      isError?: boolean;
      truncated?: boolean;
  }
  type UiMessage =
      | { kind: 'key'; key: TranslationKey; params?: TranslationParams }
      | { kind: 'text'; text: string };
  interface SearchIndexSyncEvent {
      phase: string;
      message?: string;
      indexedSessions?: number;
      indexedMessages?: number;
      addedSessions?: number;
      updatedSessions?: number;
      removedSessions?: number;
      skippedSessions?: number;
      errorSessions?: number;
      changedSources?: api.IndexedSourceRef[];
      status?: api.SearchIndexStatus;
  }
  const searchRanges = ['all', '7d', '30d', '90d'] as const;
  type SearchTimeRange = typeof searchRanges[number];
  type SearchSort = 'relevance' | 'recent';
  const settingsPages = [
      { id: 'general', label: 'index.general', icon: Settings2 },
      { id: 'overview', label: 'index.overview', icon: HardDrive },
      { id: 'cleanup', label: 'index.history_cleanup', icon: Trash2 },
      { id: 'sessions', label: 'index.indexed_sessions', icon: MessageSquare },
      { id: 'providers', label: 'index.provider_paths', icon: FolderOpen },
      { id: 'about', label: 'about.title', icon: Info },
  ] as const;
  type IndexModalTab = typeof settingsPages[number]['id'];
  type UpdateStatus = 'idle' | 'checking' | 'available' | 'unknown' | 'current' | 'updating' | 'restarting' | 'error';
  type IndexLibraryItem = api.IndexedSession;
  type RouteMode = 'push' | 'replace' | 'none';
  type MarkdownComponentType = typeof import('./lib/components/Markdown.svelte').default;
  interface SelectConversationOptions {
      routeMode?: RouteMode;
      restoreScroll?: boolean;
      scrollToBottom?: boolean;
  }
  interface DetailScrollState {
      top: number;
      atBottom: boolean;
  }
  interface ConversationProgressAnchor {
      key: string;
      label: string;
      preview: string;
      top: number | null;
  }
  const INDEX_LIBRARY_PAGE_SIZE = 50;
  const AUTO_SYNC_INTERVAL_WEB_MS = 300000;
  const AUTO_SYNC_INTERVAL_DESKTOP_MS = 300000;
  const DETAIL_SCROLL_STORAGE_PREFIX = 'acliv:detail-scroll:';
  const DETAIL_SCROLL_BOTTOM_THRESHOLD = 40;
  const DETAIL_PROGRESS_HOVER_OPEN_MS = 180;
  const DETAIL_PROGRESS_HOVER_CLOSE_MS = 120;
  const SOURCE_STORAGE_KEY = 'source';
  const PANE_LAYOUT_STORAGE_KEY = 'acliv:pane-layout';
  const paneLayouts = ['comfortable', 'compact'] as const;
  type PaneLayout = typeof paneLayouts[number];
  const PROJECT_LIST_PATH_MODE_STORAGE_KEY = 'acliv:project-list-path-mode';
  const SESSION_ID_VISIBILITY_STORAGE_KEY = 'acliv:show-session-ids';
  const PROCESS_DETAILS_STORAGE_KEY = 'acliv:show-process-details';
  const SIDEBAR_WIDTH_STORAGE_KEY = 'acliv:sidebar-width';
  const SIDEBAR_COLLAPSED_STORAGE_KEY = 'acliv:sidebar-collapsed';
  const TERMINAL_STORAGE_KEY = 'acliv:resume-terminal';
  const SIDEBAR_DEFAULT_WIDTH = 288;
  const SIDEBAR_MIN_WIDTH = 220;
  const SIDEBAR_MAX_WIDTH = 420;

  function clampSidebarWidth(value: number, max = SIDEBAR_MAX_WIDTH): number {
      return Math.min(Math.max(value, SIDEBAR_MIN_WIDTH), max);
  }

  function getStoredSidebarWidth(): number {
      const stored = Number(localStorage.getItem(SIDEBAR_WIDTH_STORAGE_KEY));
      return Number.isFinite(stored) && stored > 0
          ? clampSidebarWidth(stored)
          : SIDEBAR_DEFAULT_WIDTH;
  }
  const APP_VERSION = import.meta.env.VITE_APP_VERSION || '1.0.13';
  let locale = $state<Locale>(getInitialLocale());

  function t(key: TranslationKey, params?: TranslationParams): string {
    return translate(locale, key, params);
  }

  function keyMessage(key: TranslationKey, params?: TranslationParams): UiMessage {
    return { kind: 'key', key, params };
  }

  function textMessage(text: string): UiMessage {
    return { kind: 'text', text };
  }

  function resolveMessage(message?: UiMessage | null): string {
    if (!message) return '';
    return message.kind === 'key' ? t(message.key, message.params) : message.text;
  }

  function uiMessageFromError(
    error: unknown,
    fallbackKey: TranslationKey = 'errors.request.internal_error',
  ): UiMessage {
    const key = api.getErrorTranslationKey(error);
    if (key) {
      return keyMessage(key);
    }

    if (error instanceof Error && error.message.trim()) {
      return textMessage(error.message);
    }

    return keyMessage(fallbackKey);
  }

  function updateLocale(nextLocale: Locale) {
    locale = nextLocale;
    persistLocale(nextLocale);
  }

  // ---- 适配函数 ----
  const GEMINI_GROUP = 'Gemini CLI Sessions';
  const isWebMode = api.isWebMode();
  const isMacDesktop = !isWebMode
      && typeof document !== 'undefined'
      && document.documentElement.dataset.platform === 'macos';
  const PROVIDER_GROUPS: Record<string, string> = {
    gemini: GEMINI_GROUP,
    codex: 'Codex Sessions',
    openclaw: 'OpenClaw Sessions',
    opencode: 'OpenCode Sessions',
    claude: 'Claude Code Sessions',
    pi: 'Pi Sessions',
    omp: 'omp Sessions',
    dsh: 'DeepSeek Harness Sessions',
    hermes: 'Hermes Agent Sessions',
    zcode: 'ZCode Sessions',
  };

  function formatTimestamp(ms?: number): string {
    if (!ms) return t('common.na');
    return new Intl.DateTimeFormat(locale, {
      year: 'numeric',
      month: 'numeric',
      day: 'numeric',
      hour: 'numeric',
      minute: '2-digit',
      second: '2-digit',
    }).format(new Date(ms));
  }
  function baseName(value?: string | null): string {
    if (!value?.trim()) return '';
    const normalized = value.trim().replace(/[\\/]+$/, '');
    const parts = normalized.split(/[\\/]/).filter(Boolean);
    return parts[parts.length - 1] ?? normalized;
  }
  function defaultSessionTitle(projectDir?: string | null): string {
    return baseName(projectDir) || projectDir?.trim() || t('common.conversation');
  }
  function sessionTitle(s: SessionMeta): string {
    return s.title?.trim() || defaultSessionTitle(s.projectDir);
  }
  function indexedSessionTitle(item: IndexLibraryItem): string {
    return item.title?.trim()
      || item.projectName?.trim()
      || item.project?.trim()
      || t('common.conversation');
  }
  function getStoredSource(): string | null {
    const source = localStorage.getItem(SOURCE_STORAGE_KEY)?.trim();
    return source && sources.includes(source) ? source : null;
  }
  function pickDefaultSource(sessions: SessionMeta[]): string {
    const storedSource = getStoredSource();
    if (storedSource) return storedSource;

    return sources.find(source => sessions.some(session => session.providerId === source)) ?? sources[0];
  }
  function sessionDir(s: SessionMeta): string {
    if (s.projectDir && s.projectDir.trim()) return s.projectDir;
    return PROVIDER_GROUPS[s.providerId] ?? 'Unknown';
  }
  function sessionWorkspaceDir(s?: SessionMeta | null): string {
    return s?.cwd?.trim() || s?.projectDir?.trim() || '';
  }
  function displaySessionId(session: SessionMeta): string {
    if (session.providerId !== 'hermes' || !session.sourcePath) return session.sessionId;
    // Hermes 的内部 ID 用于区分档案，虚拟路径的片段保留原始会话 ID。
    return decodeURIComponent(session.sourcePath.slice(session.sourcePath.lastIndexOf('#') + 1));
  }
  function sessionCacheKey(s: SessionMeta): string {
    return `${s.providerId}:${s.sourcePath ?? s.sessionId}`;
  }
  function sessionMessageCount(s: SessionMeta): number {
    return messageCountCache[sessionCacheKey(s)] ?? 0;
  }
  function toSessionMeta(indexed: api.IndexedSession): SessionMeta {
    return {
      providerId: indexed.providerId,
      sessionId: indexed.sessionId,
      title: indexed.title,
      summary: indexed.summary,
      projectDir: indexed.providerId === 'hermes' ? null : indexed.project,
      cwd: indexed.providerId === 'hermes' ? null : indexed.cwd ?? indexed.project,
      model: indexed.model,
      createdAt: indexed.createdAt,
      lastActiveAt: indexed.lastActiveAt,
      sourcePath: indexed.sourcePath,
      resumeCommand: indexed.sourceMissing ? undefined : indexed.resumeCommand,
      archived: indexed.archived,
      tokensUsed: indexed.tokensUsed ?? undefined,
      sourceMissing: indexed.sourceMissing,
    };
  }

  // SessionMeta[] → ConvSummary[]（按 source + projectDir 过滤）
  function buildConversations(sessions: SessionMeta[], source: string, project: string): ConvSummary[] {
    return sessions
      .filter(s => s.providerId === source && sessionDir(s) === project)
      .map(s => ({
        session_id: s.sessionId, project_path: s.projectDir ?? '',
        display_id: displaySessionId(s),
        source_type: s.providerId, title: sessionTitle(s),
        summary: s.providerId === 'hermes' ? s.summary : undefined,
        timestamp: formatTimestamp(s.lastActiveAt ?? s.createdAt),
        message_count: sessionMessageCount(s),
        date: formatTimestamp(s.lastActiveAt ?? s.createdAt),
      }));
  }

  // 从 allSessions 重新计算 projects / stats（切换 source 或刷新后调用）
  function refreshFromSessions() {
    const projectMap = new Map<string, { count: number; latest: number }>();
    let sourceConversationCount = 0;
    let sourceMessageCount = 0;
    const nextConversations: ConvSummary[] = [];

    for (const session of allSessions) {
      if (session.providerId !== currentSource) continue;

      sourceConversationCount++;
      const messageCount = sessionMessageCount(session);
      sourceMessageCount += messageCount;

      const dir = sessionDir(session);
      const project = projectMap.get(dir) ?? { count: 0, latest: 0 };
      project.count++;
      const displayAt = session.lastActiveAt ?? session.createdAt;
      const sortAt = displayAt ?? 0;
      if (sortAt > project.latest) project.latest = sortAt;
      projectMap.set(dir, project);

      if (currentProject && dir === currentProject) {
        nextConversations.push({
          session_id: session.sessionId,
          project_path: session.projectDir ?? '',
          display_id: displaySessionId(session),
          source_type: session.providerId,
          title: sessionTitle(session),
          summary: session.providerId === 'hermes' ? session.summary : undefined,
          timestamp: formatTimestamp(displayAt),
          message_count: messageCount,
          date: formatTimestamp(displayAt),
        });
      }
    }

    const projs = [...projectMap.entries()].map(([name, { count, latest }]) => ({
      name,
      conversation_count: count,
      latest_date: formatTimestamp(latest),
    })).sort((a,b) => b.conversation_count - a.conversation_count);
    projects = projs;
    stats = {
      projects_count: projs.length,
      conversations_count: sourceConversationCount,
      messages_count: sourceMessageCount,
    };

    const currentProjectStillExists =
      currentProject && projs.some(project => project.name === currentProject);

    if (currentProject && !currentProjectStillExists) {
      currentProject = null;
      currentConversation = null;
    }

    if (!currentProject && projs.length > 0) selectProject(projs[0].name, false);

    conversations = currentProject
      ? (nextConversations.length > 0
          ? nextConversations
          : buildConversations(allSessions, currentSource, currentProject))
      : [];
  }

  // --- State (Svelte 5 Runes) ---
  let allSessions = $state<SessionMeta[]>([]);
  let messageCountCache = $state<Record<string, number>>({});
  let countJobToken = 0;
  let countWarmupTimer: ReturnType<typeof setTimeout> | null = null;
  let searchIndexBootstrapTimer: ReturnType<typeof setTimeout> | null = null;
  const messageLoadPromises = new Map<string, Promise<ConversationMessage[]>>();
  let projects = $state<ProjectInfo[]>([]);
  let currentProject = $state<string | null>(null);
  let conversations = $state<ConvSummary[]>([]);
  let currentConversation = $state<any>(null);
  let stats = $state<Stats>({ projects_count: 0, conversations_count: 0, messages_count: 0 });
  const sources = ['claude', 'codex', 'gemini', 'openclaw', 'opencode', 'pi', 'omp', 'dsh', 'hermes', 'zcode'];
  let currentSource = $state(getStoredSource() ?? sources[0]);

  // UI State
  let currentView = $state('list');
  let isSearchModalOpen = $state(false);
  let isIndexModalOpen = $state(false);
  let indexModalTab = $state<IndexModalTab>('general');
  const cleanupPresets = ['3m', '6m', '1y', 'custom'] as const;
  type CleanupPreset = typeof cleanupPresets[number];
  let cleanupPreset = $state<CleanupPreset>('1y');
  let cleanupStartDate = $state('');
  let cleanupEndDate = $state('');
  let cleanupProviderIds = $state<string[]>([...sources]);
  let cleanupProjectPaths = $state<string[]>([]);
  let cleanupProjectOptions = $state<api.IndexedProjectOption[]>([]);
  let cleanupDeleteFiles = $state(false);
  let cleanupStep = $state<'filters' | 'results'>('filters');
  let cleanupScan = $state<api.HistoryCleanupScanResult | null>(null);
  let cleanupSelected = $state<Record<string, boolean>>({});
  let cleanupExpanded = $state<Record<string, boolean>>({});
  let cleanupOnlySelected = $state(false);
  let cleanupScanning = $state(false);
  let cleanupExecuting = $state(false);
  let cleanupError = $state('');
  let cleanupResult = $state<api.HistoryCleanupExecuteResult | null>(null);
  let cleanupConfirmOpen = $state(false);
  let cleanupDatePickerField = $state<'start' | 'end' | null>(null);
  let cleanupCalendarMonth = $state(new Date(new Date().getFullYear(), new Date().getMonth(), 1).getTime());
  let cleanupDatePickerPosition = $state({ left: 0, top: 0, width: 296 });
  let cleanupAsyncEpoch = 0;
  let cleanupDatePickerTrigger: HTMLElement | null = null;
  const cleanupShowingResults = $derived(cleanupStep === 'results' && cleanupScan !== null);
  const cleanupCalendarDays = $derived.by(() => {
      const first = new Date(cleanupCalendarMonth);
      const year = first.getFullYear();
      const month = first.getMonth();
      const leading = new Date(year, month, 1).getDay();
      const total = Math.ceil((leading + new Date(year, month + 1, 0).getDate()) / 7) * 7;
      return Array.from({ length: total }, (_, index) => {
          const date = new Date(year, month, 1 - leading + index);
          const iso = cleanupIsoDate(date);
          return { iso, day: date.getDate(), inMonth: date.getMonth() === month };
      });
  });
  const cleanupCalendarMonthLabel = $derived(
      new Intl.DateTimeFormat(locale === 'zh' ? 'zh-CN' : 'en-US', { year: 'numeric', month: 'long' }).format(new Date(cleanupCalendarMonth)),
  );
  const cleanupCalendarWeekdays = $derived(
      Array.from({ length: 7 }, (_, index) => new Intl.DateTimeFormat(
          locale === 'zh' ? 'zh-CN' : 'en-US',
          { weekday: 'short' },
      ).format(new Date(2021, 7, 1 + index))),
  );
  const settingsHeader = $derived.by(() => {
      const page = settingsPages.find(page => page.id === indexModalTab) ?? settingsPages[0];
      if (indexModalTab === 'providers') {
          return { title: t(page.label), subtitle: t(isWebMode ? 'index.web_server_paths' : 'index.desktop_paths') };
      }
      if (indexModalTab === 'cleanup') {
          return {
              title: t(cleanupShowingResults ? 'cleanup.select_title' : page.label),
              subtitle: '',
          };
      }
      return { title: t(page.label), subtitle: '' };
  });
  let searchQuery = $state('');
  let searchResults = $state<SearchResultLocal[]>([]);
  let searchInput = $state<HTMLInputElement>();
  let searchPending = $state(false);
  let searchSelection = $state(0);
  let searchIndexReady = $state(false);
  let searchIndexBootstrapping = $state(false);
  let searchIndexStatus = $state<api.SearchIndexStatus | null>(null);
  let searchIndexStatusReceivedAt = 0;
  let providerPaths = $state<api.ProviderPathInfo[]>([]);
  let editingPath = $state<{ id: string; path: string } | null>(null);
  let pathMenu = $state<{ id: string; above: boolean; height: number } | null>(null);
  let pathList = $state<HTMLDivElement>();
  let settingsDialog = $state<HTMLDivElement>();
  let isProviderPathsLoading = $state(false);
  let providerPathSaving = $state<string | null>(null);
  let indexLibraryItems = $state<IndexLibraryItem[]>([]);
  let indexProjectOptions = $state<api.IndexedProjectOption[]>([]);
  let indexLibraryTotalCount = $state(0);
  let indexLibraryPage = $state(1);
  let indexLibraryProviderFilter = $state('all');
  let indexLibraryProjectFilter = $state('all');
  let isIndexProviderDropdownOpen = $state(false);
  let isIndexProjectDropdownOpen = $state(false);
  let isOtherSourceOptionsExpanded = $state(false);
  let isOtherIndexSourcesExpanded = $state(false);
  let isOtherProviderPathsExpanded = $state(false);
  let isIndexLibraryLoading = $state(false);
  let searchRequestToken = 0;
  let searchTimeRange = $state<SearchTimeRange>('all');
  let searchSort = $state<SearchSort>('relevance');
  let searchProjectOnly = $state(false);
  let searchTotalCount = $state(0);
  let activeSearchMatch = $state<{
      session_id: string;
      source_type: string;
      role: string;
      seq: number;
      query: string;
  } | null>(null);
  let visibleMessageTimestamps = $state<Record<string, boolean>>({});
  let previewFirstConversationHover = $state(false);
  let hideFunctionCalls = $state(false);
  const initialShowProcessDetails = localStorage.getItem(PROCESS_DETAILS_STORAGE_KEY) === 'shown';
  let showProcessDetails = $state(initialShowProcessDetails);
  let renderedProcessDetails = $state(initialShowProcessDetails);
  let hasMountedProcessDetails = $state(initialShowProcessDetails);
  let paneLayout = $state<PaneLayout>(localStorage.getItem(PANE_LAYOUT_STORAGE_KEY) === 'compact' ? 'compact' : 'comfortable');
  const comfortablePanes = $derived(paneLayout === 'comfortable');
  let compactProjectPaths = $state(localStorage.getItem(PROJECT_LIST_PATH_MODE_STORAGE_KEY) !== 'full');
  let showSessionIds = $state(localStorage.getItem(SESSION_ID_VISIBILITY_STORAGE_KEY) !== 'hidden');
  let isSourceDropdownOpen = $state(false);
  let theme = $state(localStorage.getItem('theme') || 'dark');
  let sidebarWidth = $state(getStoredSidebarWidth());
  let isSidebarCollapsed = $state(localStorage.getItem(SIDEBAR_COLLAPSED_STORAGE_KEY) === 'true');
  let isSidebarResizing = $state(false);
  let sidebarResizeStartX = 0;
  let sidebarResizeStartWidth = SIDEBAR_DEFAULT_WIDTH;
  let isLoading = $state(false);
  let isRefreshing = $state(false);
  let isDeleting = $state(false);
  let isIndexActionRunning = $state(false);
  let watcherSyncing = $state(false);
  let activeIndexSyncs = $state(0);
  let lastSyncResult = $state<number | 'failed' | null>(null);
  let showToast = $state(false);
  let toastType = $state<'syncing' | 'success' | 'error'>('syncing');
  let toastMessage = $state<UiMessage>(keyMessage('toast.history_updated'));
  let MarkdownComponent = $state<MarkdownComponentType | null>(null);
  let deleteTarget = $state<SessionMeta | null>(null);
  let isProjectMenuOpen = $state(false);
  let isTerminalMenuOpen = $state(false);
  let resumeTargets = $state.raw<api.ResumeTarget[]>([]);
  let isLaunchingTerminal = $state(false);
  let terminalPreferences = $state.raw({ last: localStorage.getItem(TERMINAL_STORAGE_KEY) });
  let isConversationRefreshing = $state(false);
  let appVersionInfo = $state<api.AppVersionInfo | null>(null);
  let latestRelease = $state<api.LatestReleaseInfo | null>(null);
  let webUpdateInfo = $state<api.AppUpdateCheckInfo | null>(null);
  let desktopUpdateHandle = $state<UpdateHandle | null>(null);
  let updateDownloadedBytes = $state(0);
  let updateTotalBytes = $state(0);
  let updateStatus = $state<UpdateStatus>('idle');
  let updateError = $state<UiMessage | null>(null);
  let updateErrorStage = $state<'check' | 'install' | null>(null);
  let authInitialized = $state(!isWebMode);
  let isAuthenticated = $state(!isWebMode);
  let showAuthCheckingCard = $state(false);
  let loginUsername = $state('admin');
  let loginPassword = $state('');
  let loginError = $state<UiMessage | null>(null);
  let isLoggingIn = $state(false);

  // Timers
  let autoRefreshInterval: any;
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let watcherReloadTimer: any;
  let markdownRendererPromise: Promise<MarkdownComponentType | null> | null = null;
  let searchIndexEventUnsubscribers: Array<() => void> = [];
  let watcherReloadRunning = false;
  let watcherReloadQueued = false;
  let pendingWatcherSources = new Map<string, api.IndexedSourceRef>();
  let conversationDetailElement = $state<HTMLDivElement | null>(null);
  let conversationHeaderElement = $state<HTMLDivElement | null>(null);
  let messagesContainerElement = $state<HTMLDivElement | null>(null);
  let conversationProgressAnchors = $state<ConversationProgressAnchor[]>([]);
  let activeConversationProgressKey = $state<string | null>(null);
  let hoveredConversationProgressKey = $state<string | null>(null);
  let conversationProgressResizeObserver: ResizeObserver | null = null;
  let conversationProgressFrame = 0;
  let processDetailsTimer: ReturnType<typeof setTimeout> | null = null;
  let conversationProgressPreviewTimer: ReturnType<typeof setTimeout> | null = null;

  function hasStoredWebToken(): boolean {
    if (!isWebMode) return false;
    return !!localStorage.getItem(api.WEB_TOKEN_STORAGE_KEY)?.trim();
  }

  async function refreshWebAuthState(): Promise<boolean> {
    if (!isWebMode) return true;
    showAuthCheckingCard = false;

    try {
      const config = await api.getWebAuthConfig();
      loginUsername = config.username || loginUsername;
      if (!config.authEnabled) {
        api.clearWebToken();
        authInitialized = true;
        isAuthenticated = true;
        loginPassword = '';
        loginError = null;
        return true;
      }

      if (!hasStoredWebToken()) {
        authInitialized = true;
        isAuthenticated = false;
        loginPassword = '';
        loginError = null;
        return false;
      }

      showAuthCheckingCard = true;
      const session = await api.verifyWebAuth();
      authInitialized = true;
      isAuthenticated = true;
      loginUsername = session.username || loginUsername;
      loginError = null;
      return true;
    } catch (e) {
      api.clearWebToken();
      authInitialized = true;
      isAuthenticated = false;
      loginPassword = '';
      loginError = api.getErrorCode(e) === 'auth.missing_token' ? null : uiMessageFromError(e);
      return false;
    } finally {
      showAuthCheckingCard = false;
    }
  }

  async function bootstrapAuthenticatedApp() {
    await loadAppVersionInfo();
    await loadData();
    void refreshProviderPaths();
    await syncConversationFromRoute();
    scheduleSearchIndexBootstrap();
  }

  async function loadAppVersionInfo() {
    try {
      appVersionInfo = await api.getAppVersion();
    } catch (e) {
      console.error('Failed to load app version:', e);
      appVersionInfo = {
        version: APP_VERSION,
        runtime: isWebMode ? 'web' : 'desktop',
        platform: document.documentElement.dataset.platform || 'unknown',
        arch: 'unknown',
        updateChannel: isWebMode ? 'docker-image' : 'desktop-release',
      };
    }
  }

  function loadMarkdownRenderer(): Promise<MarkdownComponentType | null> {
    if (MarkdownComponent) {
      return Promise.resolve(MarkdownComponent);
    }
    if (!markdownRendererPromise) {
      markdownRendererPromise = import('./lib/components/Markdown.svelte')
        .then((module) => {
          MarkdownComponent = module.default;
          return module.default;
        })
        .catch((error) => {
          console.error('Failed to load Markdown renderer:', error);
          markdownRendererPromise = null;
          return null;
        });
    }
    return markdownRendererPromise;
  }

  async function handleLoginSubmit() {
    if (!isWebMode || isLoggingIn) return;

    const username = loginUsername.trim();
    const password = loginPassword.trim();
    if (!username || !password) {
      loginError = keyMessage('errors.auth.missing_credentials');
      return;
    }

    isLoggingIn = true;
    loginError = null;
    try {
      const result = await api.loginWeb(username, password);
      api.setWebToken(result.token);
      authInitialized = true;
      isAuthenticated = true;
      loginUsername = result.username;
      loginPassword = '';
      await bootstrapAuthenticatedApp();
    } catch (e) {
      api.clearWebToken();
      isAuthenticated = false;
      loginError = uiMessageFromError(e);
    } finally {
      isLoggingIn = false;
    }
  }

  function routeSessionId(): string | null {
    if (!isWebMode) return null;

    const segments = window.location.pathname.split('/').filter(Boolean);
    if (segments.length !== 1) return null;

    return decodeURIComponent(segments[0]).trim() || null;
  }

  function updateConversationRoute(sessionId: string | null, mode: Exclude<RouteMode, 'none'> = 'push') {
    if (!isWebMode) return;

    const url = new URL(window.location.href);
    url.pathname = sessionId ? `/${encodeURIComponent(sessionId)}` : '/';
    const nextUrl = `${url.pathname}${url.search}${url.hash}`;
    const currentUrl = `${window.location.pathname}${window.location.search}${window.location.hash}`;
    if (nextUrl === currentUrl) return;

    if (mode === 'replace') {
      window.history.replaceState({}, '', nextUrl);
    } else {
      window.history.pushState({}, '', nextUrl);
    }
  }

  function detailScrollStorageKey(providerId: string, sessionId: string): string {
    return `${DETAIL_SCROLL_STORAGE_PREFIX}${providerId}:${sessionId}`;
  }

  function isScrolledNearBottom(element: HTMLElement): boolean {
    return element.scrollHeight - element.scrollTop - element.clientHeight <= DETAIL_SCROLL_BOTTOM_THRESHOLD;
  }

  function currentConversationTarget(): SessionMeta | null {
    return currentConversation
      ? getSessionById(currentConversation.session_id, currentConversation.source_type)
      : null;
  }

  function persistConversationScrollState(target: SessionMeta | null = currentConversationTarget()) {
    if (!target || !conversationDetailElement) return;

    const payload: DetailScrollState = {
      top: conversationDetailElement.scrollTop,
      atBottom: isScrolledNearBottom(conversationDetailElement),
    };

    try {
      sessionStorage.setItem(
        detailScrollStorageKey(target.providerId, target.sessionId),
        JSON.stringify(payload),
      );
    } catch (e) {
      console.error('Failed to persist conversation scroll state:', e);
    }
  }

  function readConversationScrollState(target: SessionMeta): DetailScrollState | null {
    try {
      const raw = sessionStorage.getItem(detailScrollStorageKey(target.providerId, target.sessionId));
      if (!raw) return null;

      const parsed = JSON.parse(raw) as Partial<DetailScrollState>;
      if (typeof parsed.top !== 'number' || typeof parsed.atBottom !== 'boolean') {
        return null;
      }

      return {
        top: parsed.top,
        atBottom: parsed.atBottom,
      };
    } catch (e) {
      console.error('Failed to read conversation scroll state:', e);
      return null;
    }
  }

  async function restoreConversationViewport(
    target: SessionMeta,
    options: { restoreScroll: boolean; scrollToBottom: boolean; highlightSearchMatch: boolean },
  ) {
    await tick();

    if (!conversationDetailElement) return;
    syncConversationProgressObserverTargets();

    if (options.highlightSearchMatch) {
      scrollActiveSearchMatchIntoView();
    } else if (options.scrollToBottom) {
      conversationDetailElement.scrollTo({
        top: conversationDetailElement.scrollHeight,
        behavior: 'auto',
      });
      persistConversationScrollState(target);
    } else if (options.restoreScroll) {
      const saved = readConversationScrollState(target);
      if (saved) {
        const maxScrollTop = Math.max(
          0,
          conversationDetailElement.scrollHeight - conversationDetailElement.clientHeight,
        );
        conversationDetailElement.scrollTop = saved.atBottom
          ? maxScrollTop
          : Math.min(Math.max(saved.top, 0), maxScrollTop);
      }
    }

    scheduleConversationProgressUpdate();
  }

  function handleConversationDetailScroll() {
    if (currentView !== 'detail') return;
    persistConversationScrollState();
    updateConversationProgressActiveAnchor();
  }

  function syncConversationContext(target: SessionMeta) {
    if (currentSource !== target.providerId) {
      currentSource = target.providerId;
      localStorage.setItem(SOURCE_STORAGE_KEY, target.providerId);
    }

    currentProject = sessionDir(target);
    refreshFromSessions();
    conversations = currentProject
      ? buildConversations(allSessions, currentSource, currentProject)
      : [];
  }

  function goToConversationList(routeMode: RouteMode = isWebMode ? 'push' : 'none') {
    persistConversationScrollState();
    isProjectMenuOpen = false;
    isTerminalMenuOpen = false;
    activeSearchMatch = null;
    clearConversationProgress();
    conversationProgressResizeObserver?.disconnect();
    currentView = 'list';

    if (routeMode !== 'none') {
      updateConversationRoute(null, routeMode);
    }
  }

  async function syncConversationFromRoute() {
    const sessionId = routeSessionId();
    if (!sessionId) {
      const firstConversation = conversations[0];
      if (firstConversation) {
        await selectConversation(firstConversation.session_id, firstConversation.source_type, null, {
          routeMode: isWebMode ? 'replace' : 'none',
          restoreScroll: false,
          scrollToBottom: true,
        });
      } else {
        goToConversationList('none');
      }
      return;
    }

    const target = getSessionById(sessionId);
    if (!target) {
      currentConversation = null;
      goToConversationList('replace');
      return;
    }

    await selectConversation(target.sessionId, target.providerId, null, {
      routeMode: 'none',
      restoreScroll: true,
    });

  }

  function handleBrowserPopState() {
    void syncConversationFromRoute();
  }

  function scheduleSearchIndexBootstrap(delayMs = isWebMode ? 8000 : 1500) {
    if (searchIndexBootstrapTimer) clearTimeout(searchIndexBootstrapTimer);
    searchIndexBootstrapTimer = setTimeout(() => {
      searchIndexBootstrapTimer = null;
      void bootstrapSearchIndex();
    }, delayMs);
  }

  async function subscribeSearchIndexEvents() {
    if (isWebMode) return;

    const unlisten = await listen<SearchIndexSyncEvent>('search-index-sync', async (event) => {
      const payload = event.payload;
      if (payload.phase === 'refreshing' || payload.phase === 'scanning' || payload.phase === 'syncing') {
        watcherSyncing = true;
        return;
      }

      if (payload.phase === 'error') {
        watcherSyncing = false;
        lastSyncResult = 'failed';
        toastType = 'error';
        toastMessage = payload.message ? textMessage(payload.message) : keyMessage('toast.index_refresh_failed');
        showToast = true;
        setTimeout(() => {
          showToast = false;
        }, 3000);
        return;
      }

      if (payload.phase !== 'updated') return;

      watcherSyncing = false;
      lastSyncResult = Date.now();
      if (payload.status) {
        searchIndexStatus = payload.status;
        searchIndexStatusReceivedAt = Date.now();
        searchIndexReady = payload.status.ready && payload.status.sessionsCount > 0;
      } else {
        searchIndexReady = (payload.indexedSessions ?? 0) > 0;
      }
      const changedCount =
        (payload.addedSessions ?? 0) +
        (payload.updatedSessions ?? 0) +
        (payload.removedSessions ?? 0);

      if (changedCount > 0 || (payload.errorSessions ?? 0) > 0) {
        scheduleWatcherReload(payload.changedSources ?? []);
      }
    });

    searchIndexEventUnsubscribers = [unlisten];
  }

  async function refreshSearchIndexStatus() {
    try {
      searchIndexStatus = await api.getSearchIndexStatus();
      searchIndexStatusReceivedAt = Date.now();
      searchIndexReady = searchIndexStatus.ready && searchIndexStatus.sessionsCount > 0;
      return searchIndexReady;
    } catch (e) {
      console.error('Failed to refresh search index status:', e);
      return false;
    }
  }

  async function refreshProviderPaths() {
    isProviderPathsLoading = true;
    try {
      const paths = await api.listProviderPaths();
      providerPaths = paths;
    } catch (e) {
      if (handleWebUnauthorized(e)) {
        return;
      }
      console.error('Failed to load provider paths:', e);
      showFeedback(uiMessageFromError(e), 'error');
    } finally {
      isProviderPathsLoading = false;
    }
  }

  function getSearchSinceTs(range: SearchTimeRange): number | null {
    if (range === 'all') return null;

    const days = range === '7d' ? 7 : range === '30d' ? 30 : 90;
    return Date.now() - days * 24 * 60 * 60 * 1000;
  }

  function inSearchScope(session: SessionMeta, source: string, since: number | null) {
    return session.providerId === source
      && (!searchProjectOnly || !currentProject || sessionDir(session) === currentProject)
      && (since === null || (session.lastActiveAt ?? session.createdAt ?? 0) >= since);
  }

  function watcherSourceKey(source: api.IndexedSourceRef): string {
    return `${source.providerId}:${source.sourcePath}`;
  }

  function mergeIndexedSessions(
    baseSessions: SessionMeta[],
    changedSources: api.IndexedSourceRef[],
    replacements: api.IndexedSession[],
  ): SessionMeta[] {
    const changedKeys = new Set(changedSources.map(watcherSourceKey));
    const replacementSessions = replacements.map(toSessionMeta);
    const nextCounts = { ...messageCountCache };

    for (const source of changedSources) {
      delete nextCounts[watcherSourceKey(source)];
    }
    for (const item of replacements) {
      nextCounts[`${item.providerId}:${item.sourcePath}`] = item.messageCount;
    }
    messageCountCache = nextCounts;

    return [...baseSessions.filter(session => {
      const sourcePath = session.sourcePath?.trim();
      if (!sourcePath) return true;
      return !changedKeys.has(`${session.providerId}:${sourcePath}`);
    }), ...replacementSessions].sort((a, b) =>
      (b.lastActiveAt ?? b.createdAt ?? 0) - (a.lastActiveAt ?? a.createdAt ?? 0),
    );
  }

  async function refreshChangedSessions(changedSources: api.IndexedSourceRef[]): Promise<boolean> {
    const uniqueSources = Array.from(
      new Map(
        changedSources
          .filter(source => source.providerId?.trim() && source.sourcePath?.trim())
          .map(source => [watcherSourceKey(source), source]),
      ).values(),
    );
    if (uniqueSources.length === 0) return false;

    const grouped = new Map<string, string[]>();
    for (const source of uniqueSources) {
      const paths = grouped.get(source.providerId) ?? [];
      paths.push(source.sourcePath);
      grouped.set(source.providerId, paths);
    }

    const replacements: api.IndexedSession[] = [];
    for (const [providerId, sourcePaths] of grouped) {
      const items = await api.listIndexedSessionsBySourcePaths(providerId, sourcePaths);
      replacements.push(...items);
    }

    const currentSession = currentConversation
      ? getSessionById(currentConversation.session_id, currentConversation.source_type)
      : null;
    const currentSessionKey = currentSession?.sourcePath
      ? `${currentSession.providerId}:${currentSession.sourcePath}`
      : null;
    const changedKeys = new Set(uniqueSources.map(watcherSourceKey));
    const replacementKeys = new Set(replacements.map(item => `${item.providerId}:${item.sourcePath}`));

    const nextSessions = mergeIndexedSessions(allSessions, uniqueSources, replacements);
    applyLoadedSessions(nextSessions);

    if (currentSessionKey && changedKeys.has(currentSessionKey)) {
      if (replacementKeys.has(currentSessionKey) && currentConversation) {
        await selectConversation(currentConversation.session_id, currentConversation.source_type, null, {
          routeMode: 'none',
          restoreScroll: true,
        });
      } else {
        currentConversation = null;
        goToConversationList('replace');
      }
    }

    return true;
  }

  async function syncSearchIndex(kind: 'refresh' | 'rebuild') {
    activeIndexSyncs++;
    try {
      const result = kind === 'refresh' ? await api.refreshSearchIndex() : await api.rebuildSearchIndex();
      searchIndexReady = result.indexedSessions > 0;
      lastSyncResult = Date.now();
    } catch (error) {
      lastSyncResult = 'failed';
      throw error;
    } finally {
      activeIndexSyncs--;
    }
  }

  async function runSearchIndexAction(kind: 'refresh' | 'rebuild') {
    if (isIndexActionRunning) return;

    isIndexActionRunning = true;
    toastType = 'syncing';
    toastMessage = kind === 'refresh' ? keyMessage('toast.refreshing_index') : keyMessage('toast.rebuilding_index');
    showToast = true;

    try {
      await syncSearchIndex(kind);
      await refreshSearchIndexStatus();
      const sessions = await loadSessionInventory(searchIndexReady);
      applyLoadedSessions(sessions);
      if (isIndexModalOpen && indexModalTab === 'sessions') {
        await refreshIndexLibrary(false, true);
      }
      if (currentProject) scheduleMessageCountWarmup(currentProject);

      toastType = 'success';
      toastMessage = kind === 'refresh' ? keyMessage('toast.index_refreshed') : keyMessage('toast.index_rebuilt');
    } catch (e) {
      console.error(`Failed to ${kind} search index:`, e);
      toastType = 'error';
      toastMessage = kind === 'refresh' ? keyMessage('toast.index_refresh_failed') : keyMessage('toast.index_rebuild_failed');
    } finally {
      showToast = true;
      setTimeout(() => {
        showToast = false;
      }, 2500);
      isIndexActionRunning = false;
    }
  }

  async function togglePathMenu(event: MouseEvent, id: string) {
    event.stopPropagation();
    if (pathMenu?.id === id) {
      pathMenu = null;
      return;
    }
    const trigger = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const bounds = pathList!.getBoundingClientRect();
    const above = trigger.top - bounds.top;
    const below = bounds.bottom - trigger.bottom;
    pathMenu = { id, above: above > below, height: Math.max(above, below) - 8 };
    await tick();
    document.querySelector<HTMLButtonElement>('#path-actions button:enabled')?.focus({ preventScroll: true });
  }

  async function editProviderPath(provider: api.ProviderPathInfo) {
    pathMenu = null;
    editingPath = { id: provider.providerId, path: provider.path };
    await tick();
    document.getElementById('edit-provider-path')?.focus();
  }

  async function closePathAction(id: string) {
    pathMenu = null;
    editingPath = null;
    await tick();
    document.getElementById(`path-actions-${id}`)?.focus({ preventScroll: true });
  }

  async function saveProviderPath(providerId: string) {
    if (providerPathSaving || !editingPath) return;
    const path = editingPath.path.trim();
    if (!path) {
      showFeedback(keyMessage('toast.provider_path_required'), 'error');
      return;
    }

    providerPathSaving = providerId;
    try {
      await api.setProviderPath(providerId, path);
      editingPath = null;
      await refreshProviderPaths();
      await runSearchIndexAction('rebuild');
      showFeedback(keyMessage('toast.provider_path_saved'), 'success');
    } catch (e) {
      if (!handleWebUnauthorized(e)) {
        console.error('Failed to save provider path:', e);
        showFeedback(uiMessageFromError(e), 'error');
      }
    } finally {
      providerPathSaving = null;
    }
  }

  async function resetProviderPath(providerId: string) {
    if (providerPathSaving) return;

    providerPathSaving = providerId;
    try {
      await api.resetProviderPath(providerId);
      await refreshProviderPaths();
      await runSearchIndexAction('rebuild');
      showFeedback(keyMessage('toast.provider_path_reset'), 'success');
    } catch (e) {
      if (!handleWebUnauthorized(e)) {
        console.error('Failed to reset provider path:', e);
        showFeedback(uiMessageFromError(e), 'error');
      }
    } finally {
      providerPathSaving = null;
    }
  }

  async function chooseProviderDirectory(providerId: string) {
    if (isWebMode || providerPathSaving) return;

    providerPathSaving = providerId;
    try {
      const selected = await api.pickProviderDirectory(providerId);
      if (!selected) return;
      await api.setProviderPath(providerId, selected);
      await refreshProviderPaths();
      await runSearchIndexAction('rebuild');
      showFeedback(keyMessage('toast.provider_path_saved'), 'success');
    } catch (e) {
      console.error('Failed to choose provider directory:', e);
      showFeedback(uiMessageFromError(e), 'error');
    } finally {
      providerPathSaving = null;
    }
  }

  onMount(async () => {
    setTheme(theme);
    void loadMarkdownRenderer();
    if (isWebMode) {
      await refreshWebAuthState();
      if (isAuthenticated) {
        await bootstrapAuthenticatedApp();
      }
    } else {
      await bootstrapAuthenticatedApp();
    }
    await subscribeSearchIndexEvents();
    autoRefreshInterval = setInterval(
      silentRefresh,
      isWebMode ? AUTO_SYNC_INTERVAL_WEB_MS : AUTO_SYNC_INTERVAL_DESKTOP_MS,
    );
    window.addEventListener('keydown', handleGlobalKeydown);
    window.addEventListener('click', handleWindowClick);
    if (isWebMode) {
      window.addEventListener('popstate', handleBrowserPopState);
    }
    window.addEventListener('pointermove', clearFirstConversationHoverPreview);
  });

  onDestroy(() => {
    document.body.classList.remove('sidebar-resizing');
    if (autoRefreshInterval) clearInterval(autoRefreshInterval);
    if (searchTimer) clearTimeout(searchTimer);
    if (watcherReloadTimer) clearTimeout(watcherReloadTimer);
    if (conversationProgressFrame) cancelAnimationFrame(conversationProgressFrame);
    if (processDetailsTimer) clearTimeout(processDetailsTimer);
    if (conversationProgressPreviewTimer) clearTimeout(conversationProgressPreviewTimer);
    conversationProgressResizeObserver?.disconnect();
    window.removeEventListener('pointermove', clearFirstConversationHoverPreview);
    countJobToken++;
    for (const unlisten of searchIndexEventUnsubscribers) {
      unlisten();
    }
    searchIndexEventUnsubscribers = [];
    messageLoadPromises.clear();
    if (countWarmupTimer) {
      clearTimeout(countWarmupTimer);
      countWarmupTimer = null;
    }
    if (searchIndexBootstrapTimer) {
      clearTimeout(searchIndexBootstrapTimer);
      searchIndexBootstrapTimer = null;
    }
    window.removeEventListener('keydown', handleGlobalKeydown);
    window.removeEventListener('click', handleWindowClick);
    if (isWebMode) {
      window.removeEventListener('popstate', handleBrowserPopState);
    }
  });

  function scheduleWatcherReload(changedSources: api.IndexedSourceRef[] = []) {
    for (const source of changedSources) {
      if (source.providerId?.trim() && source.sourcePath?.trim()) {
        pendingWatcherSources.set(watcherSourceKey(source), source);
      }
    }
    if (watcherReloadTimer) return;
    watcherReloadTimer = setTimeout(() => {
      watcherReloadTimer = null;
      void flushWatcherReload();
    }, 200);
  }

  async function flushWatcherReload() {
    if (watcherReloadRunning) {
      watcherReloadQueued = true;
      return;
    }

    watcherReloadRunning = true;
    try {
      const pendingSources = Array.from(pendingWatcherSources.values());
      pendingWatcherSources.clear();

      let appliedIncremental = false;
      if (pendingSources.length > 0 && pendingSources.length <= 200) {
        try {
          appliedIncremental = await refreshChangedSessions(pendingSources);
        } catch (e) {
          console.error('Incremental indexed session refresh failed, falling back to full reload:', e);
        }
      }

      if (!appliedIncremental) {
        if (!searchIndexStatus) {
          await refreshSearchIndexStatus();
        }
        const sessions = await loadSessionInventory(searchIndexReady);
        applyLoadedSessions(sessions);
      }

        if (isIndexModalOpen && indexModalTab === 'sessions') {
          await refreshIndexLibrary(false, true);
        }
        if (currentProject) scheduleMessageCountWarmup(currentProject);
    } catch (e) {
      console.error('Failed to reload sessions after watcher refresh:', e);
    } finally {
      watcherReloadRunning = false;
      if (watcherReloadQueued) {
        watcherReloadQueued = false;
        scheduleWatcherReload();
      }
    }
  }
  async function loadIndexedSessions(): Promise<SessionMeta[]> {
    const indexed = await api.listIndexedSessions(null, 5000);
    const nextCounts = { ...messageCountCache };
    const sessions = indexed.map(item => {
      const session = toSessionMeta(item);
      nextCounts[sessionCacheKey(session)] = item.messageCount;
      return session;
    });
    messageCountCache = nextCounts;
    return sessions;
  }

  function normalizeIndexedProjectOptions(items: api.IndexedProjectOption[]): api.IndexedProjectOption[] {
      const byProject = new Map<string, api.IndexedProjectOption>();
      for (const item of items) {
          const existing = byProject.get(item.project);
          if (existing) {
              existing.sessionsCount += item.sessionsCount;
              if (!existing.projectName && item.projectName) existing.projectName = item.projectName;
          } else {
              byProject.set(item.project, { ...item });
          }
      }
      return [...byProject.values()];
  }

  function currentIndexProviderFilter(): string | null {
    return indexLibraryProviderFilter === 'all' ? null : indexLibraryProviderFilter;
  }

  function currentIndexProjectFilter(): string | null {
    return indexLibraryProjectFilter === 'all' ? null : indexLibraryProjectFilter;
  }

  async function refreshIndexProjects() {
    try {
      indexProjectOptions = normalizeIndexedProjectOptions(await api.listIndexedProjects(currentIndexProviderFilter()));
      if (
        indexLibraryProjectFilter !== 'all' &&
        !indexProjectOptions.some(project => project.project === indexLibraryProjectFilter)
      ) {
        indexLibraryProjectFilter = 'all';
      }
    } catch (e) {
      console.error('Failed to load indexed projects:', e);
      indexProjectOptions = [];
      indexLibraryProjectFilter = 'all';
    }
  }

  async function refreshIndexLibrary(resetPage = false, reloadProjects = false) {
    if (reloadProjects) {
      await refreshIndexProjects();
    }

    isIndexLibraryLoading = true;
    try {
      let nextPage = resetPage ? 1 : indexLibraryPage;

      while (true) {
        const offset = Math.max(0, (nextPage - 1) * INDEX_LIBRARY_PAGE_SIZE);
        const result = await api.listIndexedSessionsPage(
          currentIndexProviderFilter(),
          currentIndexProjectFilter(),
          INDEX_LIBRARY_PAGE_SIZE,
          offset,
        );
        const pageCount = Math.max(1, Math.ceil(result.totalCount / INDEX_LIBRARY_PAGE_SIZE));

        if (result.totalCount > 0 && nextPage > pageCount) {
          nextPage = pageCount;
          continue;
        }

        indexLibraryPage = nextPage;
        indexLibraryTotalCount = result.totalCount;
        indexLibraryItems = result.items;
        break;
      }
    } catch (e) {
      console.error('Failed to load indexed sessions:', e);
      indexLibraryTotalCount = 0;
      indexLibraryItems = [];
    } finally {
      isIndexLibraryLoading = false;
    }
  }

  async function loadSessionInventory(preferIndexed = searchIndexReady): Promise<SessionMeta[]> {
    if (preferIndexed) {
      try {
        const sessions = await loadIndexedSessions();
        searchIndexReady = sessions.length > 0;
        return sessions;
      } catch (e) {
        console.error('Indexed session list failed:', e);
        if (isWebMode) {
          throw e;
        }
        searchIndexReady = false;
      }
    }

    const sessions = await api.listSessions();
    return sessions;
  }

  function applyLoadedSessions(sessions: SessionMeta[]) {
    allSessions = sessions;
    const nextSource = pickDefaultSource(sessions);
    if (currentSource !== nextSource) {
      currentSource = nextSource;
      localStorage.setItem(SOURCE_STORAGE_KEY, nextSource);
    }
    refreshFromSessions();
    if (currentProject) {
      conversations = buildConversations(allSessions, currentSource, currentProject);
    }
  }

  function scheduleMessageCountWarmup(projectName: string, delayMs = isWebMode ? 3000 : 800) {
    countJobToken++;
    if (countWarmupTimer) clearTimeout(countWarmupTimer);
    countWarmupTimer = setTimeout(() => {
      countWarmupTimer = null;
      void warmupMessageCounts(projectName);
    }, delayMs);
  }

  async function warmupMessageCounts(projectName: string) {
    if (isWebMode) return;
    if (searchIndexReady) return;
    const token = ++countJobToken;
    const targets = allSessions
      .filter(s => s.providerId === currentSource && sessionDir(s) === projectName && !!s.sourcePath)
      .filter(s => messageCountCache[sessionCacheKey(s)] === undefined);
    if (!targets.length) return;

    const LIMIT = isWebMode ? 8 : 20;
    const BATCH_SIZE = isWebMode ? 1 : 2;
    const subset = targets.slice(0, LIMIT);
    for (let i = 0; i < subset.length; i += BATCH_SIZE) {
      if (token !== countJobToken) return;
      const batch = subset.slice(i, i + BATCH_SIZE);
      const results = await Promise.all(batch.map(async (s) => {
        try {
          const list = await loadConversationMessages(s);
          return { key: sessionCacheKey(s), count: list.length };
        } catch {
          return { key: sessionCacheKey(s), count: 0 };
        }
      }));
      if (token !== countJobToken) return;
      const next = { ...messageCountCache };
      for (const r of results) next[r.key] = r.count;
      messageCountCache = next;
      refreshFromSessions();
      if (currentProject) {
        conversations = buildConversations(allSessions, currentSource, currentProject);
      }
    }
  }
  async function loadData() {
    isLoading = true;
    try {
        let sessions: SessionMeta[];
        if (isWebMode) {
            sessions = await loadSessionInventory(true);
            void refreshSearchIndexStatus();
        } else {
            await refreshSearchIndexStatus();
            sessions = await loadSessionInventory(searchIndexReady);
        }
        applyLoadedSessions(sessions);
    } catch (e) {
      if (handleWebUnauthorized(e)) {
          return;
      }
      console.error("Failed to load data:", e);
      showFeedback(uiMessageFromError(e), 'error');
    } finally {
        isLoading = false;
    }
  }
  async function silentRefresh() {
      if (isWebMode && !isAuthenticated) return;
      if (isLoading || isRefreshing || isIndexActionRunning || searchIndexBootstrapping) return;
      isRefreshing = true;
      if (!isWebMode) {
          toastType = 'syncing';
          toastMessage = keyMessage('toast.syncing_history');
          showToast = true;
      }
      
      try {
          let shouldReloadSessions = !searchIndexReady;
          if (searchIndexReady) {
              try {
                  const changes = await api.hasSearchIndexChanges();
                  if (!changes.changed) {
                      return;
                  }
                  await syncSearchIndex('refresh');
                  shouldReloadSessions = true;
              } catch (indexError) {
                  console.error('Search index refresh failed:', indexError);
                  if (!isWebMode) {
                      searchIndexReady = false;
                      shouldReloadSessions = true;
                  }
              }
          }
          if (!shouldReloadSessions) return;
          await refreshSearchIndexStatus();
          const sessions = await loadSessionInventory(searchIndexReady);
          applyLoadedSessions(sessions);
          if (currentProject) scheduleMessageCountWarmup(currentProject);
      } catch(e) { 
          if (handleWebUnauthorized(e)) {
              return;
          }
          console.error("Silent refresh failed:", e); 
      } finally {
          if (!isWebMode) showToast = false;
          isRefreshing = false;
      }
  }
  function getSessionById(sessionId: string, sourceType?: string): SessionMeta | null {
      return allSessions.find(s =>
          s.sessionId === sessionId && (!sourceType || s.providerId === sourceType)) ?? null;
  }

  function canDeleteSession(session: SessionMeta | null): boolean {
      if (!session?.sourcePath || session.providerId === 'hermes' || session.providerId === 'zcode') return false;
      const databaseBacked = (session.providerId === 'opencode' || session.providerId === 'openclaw')
          && session.sourcePath.includes('#');
      return !databaseBacked;
  }

  function openDeleteDialog() {
      const target = currentConversation
          ? getSessionById(currentConversation.session_id, currentConversation.source_type)
          : null;
      if (!canDeleteSession(target) || isDeleting) return;
      deleteTarget = target;
  }

  function closeDeleteDialog() {
      if (isDeleting) return;
      deleteTarget = null;
  }

  async function confirmDeleteSession() {
      if (!deleteTarget?.sourcePath || isDeleting) return;

      isDeleting = true;
      try {
          await api.deleteSession({
              providerId: deleteTarget.providerId,
              sessionId: deleteTarget.sessionId,
              sourcePath: deleteTarget.sourcePath,
          });

          const deletedProject = sessionDir(deleteTarget);
          deleteTarget = null;
          currentConversation = null;
          goToConversationList('replace');

          const sessions = await loadSessionInventory(searchIndexReady);
          await refreshSearchIndexStatus();
          applyLoadedSessions(sessions);

          const projectStillExists = sessions.some(
              s => s.providerId === currentSource && sessionDir(s) === deletedProject,
          );
          currentProject = projectStillExists ? deletedProject : null;
          conversations = currentProject ? buildConversations(sessions, currentSource, currentProject) : [];
          if (currentProject) scheduleMessageCountWarmup(currentProject);

          toastType = 'success';
          toastMessage = keyMessage('toast.session_deleted');
          showToast = true;
          setTimeout(() => {
              showToast = false;
          }, 3000);
      } catch (e) {
          console.error('Failed to delete session:', e);
          toastType = 'error';
          toastMessage = keyMessage('toast.delete_failed');
          showToast = true;
          setTimeout(() => {
              showToast = false;
          }, 3000);
      } finally {
          isDeleting = false;
      }
  }
  function selectProject(name: string, clearRoute = true) {
    const changedProject = currentProject !== name;
    currentProject = name;
    conversations = buildConversations(allSessions, currentSource, name);
    if (clearRoute) {
      goToConversationList('replace');
    } else {
      currentView = 'list';
      activeSearchMatch = null;
    }
    scheduleMessageCountWarmup(name);
    previewFirstConversationHover = clearRoute && changedProject && conversations.length > 0;
  }

  function showFeedback(message: string | UiMessage, type: 'success' | 'error' | 'syncing' = 'success') {
      toastType = type;
      toastMessage = typeof message === 'string' ? textMessage(message) : message;
      showToast = true;
      setTimeout(() => {
          showToast = false;
      }, 2500);
  }

  function handleWebUnauthorized(error: unknown): boolean {
      if (!isWebMode || !api.isWebAuthEnabled()) return false;

      const message = error instanceof Error ? error.message : String(error);
      const code = api.getErrorCode(error);
      if (code !== 'auth.missing_token' && message !== 'Unauthorized' && message !== 'Missing web token. Login required.') {
          return false;
      }

      api.clearWebToken();
      authInitialized = true;
      isAuthenticated = false;
      loginPassword = '';
      loginError = keyMessage('errors.auth.session_expired');
      currentConversation = null;
      currentView = 'list';
      return true;
  }

  async function copyText(text: string, message: UiMessage) {
      try {
          await navigator.clipboard.writeText(text);
          showFeedback(message, 'success');
      } catch (e) {
          console.error('Copy failed:', e);
          showFeedback(keyMessage('toast.copy_failed'), 'error');
      }
  }

  function fileManagerOpenLabel(): string {
      return isMacDesktop ? t('actions.open_in_finder') : t('actions.open_in_explorer');
  }

  function fileManagerOpenedMessage(): UiMessage {
      return isMacDesktop ? keyMessage('toast.opened_in_finder') : keyMessage('toast.opened_in_explorer');
  }

  function fileManagerOpenFailedMessage(): UiMessage {
      return isMacDesktop ? keyMessage('toast.open_finder_failed') : keyMessage('toast.open_explorer_failed');
  }

  async function openResumeTerminal(target: api.ResumeTarget, remember = false) {
      const session = selectedSession;
      if (!session?.resumeCommand || isLaunchingTerminal) return;
      isTerminalMenuOpen = false;
      isLaunchingTerminal = true;
      try {
          await api.launchTerminal({
              command: session.resumeCommand,
              sourcePath: session.sourcePath,
              cwd: session.cwd ?? session.projectDir,
              terminalKind: target.id,
          });
          if (remember) localStorage.setItem(`${TERMINAL_STORAGE_KEY}:${session.providerId}`, target.id);
          localStorage.setItem(TERMINAL_STORAGE_KEY, target.id);
          terminalPreferences = { last: target.id };
          showFeedback(keyMessage('toast.opened_in', { app: target.name }));
      } catch (error) {
          showFeedback(uiMessageFromError(error, 'toast.launch_terminal_failed'), 'error');
      } finally {
          isLaunchingTerminal = false;
      }
  }

  function toggleTerminalMenu(event: MouseEvent) {
      event.stopPropagation();
      isProjectMenuOpen = false;
      isTerminalMenuOpen = !isTerminalMenuOpen;
  }

  function toggleProjectMenu(event: MouseEvent) {
      event.stopPropagation();
      isTerminalMenuOpen = false;
      isProjectMenuOpen = !isProjectMenuOpen;
  }

  async function handleProjectPathCopy(event?: MouseEvent) {
      event?.stopPropagation();
      const workspaceDir = sessionWorkspaceDir(selectedSession);
      if (!workspaceDir) return;
      isProjectMenuOpen = false;
      await copyText(workspaceDir, keyMessage('toast.project_path_copied'));
  }

  async function openProjectInExplorer(event?: MouseEvent) {
      event?.stopPropagation();
      if (isWebMode) {
          showFeedback(keyMessage('errors.feature.web_only'), 'error');
          return;
      }
      const target = currentConversation
          ? getSessionById(currentConversation.session_id, currentConversation.source_type)
          : null;
      const workspaceDir = sessionWorkspaceDir(target);
      if (!workspaceDir) return;
      isProjectMenuOpen = false;

      try {
          await api.openInFileExplorer(workspaceDir);
          showFeedback(fileManagerOpenedMessage(), 'success');
      } catch (e) {
          console.error('Open in file manager failed:', e);
          showFeedback(fileManagerOpenFailedMessage(), 'error');
      }
  }
  function mergeMessageContent(current: string, next: string) {
      if (!current) return next;
      if (!next) return current;
      const needsSingleNewline = current.endsWith('\n') || next.startsWith('\n');
      return `${current}${needsSingleNewline ? '\n' : '\n\n'}${next}`;
  }

  function messageTimestampKey(seq: number): string {
      return `${currentConversation?.source_type || ''}:${currentConversation?.session_id || ''}:${seq}`;
  }

  function toggleMessageTimestamp(seq: number) {
      const key = messageTimestampKey(seq);
      visibleMessageTimestamps[key] = !visibleMessageTimestamps[key];
  }

  function isMessageTimestampVisible(seq: number): boolean {
      return !!visibleMessageTimestamps[messageTimestampKey(seq)];
  }

  function normalizeMessageKind(message: ConversationMessageView): string {
      return message.kind?.trim() || 'message';
  }

  function canMergeMessageBlock(current: MessageBlock, next: ConversationMessageView): boolean {
      return current.kind === 'message'
          && normalizeMessageKind(next) === 'message'
          && current.role.toLowerCase() === (next.role || '').toLowerCase()
          && !current.name
          && !(next.name || '').trim();
  }

  function buildMessageBlocks(messages: ConversationMessageView[]): MessageBlock[] {
      const blocks: MessageBlock[] = [];

      for (const message of messages) {
          const role = message.role || 'unknown';
          const kind = normalizeMessageKind(message);
          const content = message.content || '';
          const timestamp = message.timestamp || '';
          const seq = message.seq;
          const last = blocks[blocks.length - 1];

          if (last && canMergeMessageBlock(last, message)) {
              last.content = mergeMessageContent(last.content, content);
              last.timestamp = timestamp || last.timestamp;
              last.seqEnd = seq;
              last.model = message.model || last.model;
              last.isError = last.isError || message.isError;
              last.truncated = last.truncated || message.truncated;
              continue;
          }

          blocks.push({
              role,
              kind,
              name: message.name,
              callId: message.callId,
              content,
              model: message.model,
              isError: message.isError,
              truncated: message.truncated,
              timestamp,
              seqStart: seq,
              seqEnd: seq,
          });
      }

      return blocks;
  }

  function transformConversation(conv: ConversationLike | null) {
      if (!conv) return null;
      const messages = conv.messages || [];
      return { ...conv, blocks: buildMessageBlocks(messages) };
  }
  function isFinalAnswerBlock(block: MessageBlock): boolean {
      if (block.kind !== 'message' || isInstructionContextBlock(block)) return false;
      const role = block.role.toLowerCase();
      return role === 'user' || role === 'human' || role === 'assistant';
  }

  function getMountedConversationBlocks(blocks: MessageBlock[]) {
      if (!hasMountedProcessDetails) {
          return blocks.filter(isFinalAnswerBlock);
      }

      return groupToolCallBlocks(hideFunctionCalls ? blocks.filter(block => !isToolBlock(block)) : blocks);
  }
  function isBlockSearchMatch(block: MessageBlock): boolean {
      if (!activeSearchMatch) return false;
      const blockRole = block.role.toLowerCase();
      if (block.kind !== 'message') return false;
      if (blockRole !== activeSearchMatch.role && !(blockRole === 'human' && activeSearchMatch.role === 'user')) {
          return false;
      }
      return activeSearchMatch.seq >= block.seqStart && activeSearchMatch.seq <= block.seqEnd;
  }


  type MessageBlockVariant = 'instruction' | 'tool-result' | 'assistant' | 'developer' | 'user';

  function getMessageBlockVariant(block: MessageBlock): MessageBlockVariant {
      if (isInstructionContextBlock(block)) return 'instruction';
      const role = block.role.toLowerCase();
      if (role === 'assistant') return 'assistant';
      if (role === 'developer') return 'developer';
      if (role === 'human' || role === 'user') return 'user';
      return 'tool-result';
  }

  const MESSAGE_BUBBLE_CLASS: Record<MessageBlockVariant, string> = {
      instruction: 'mr-auto w-full rounded-md border border-accent-yellow/20 bg-accent-yellow/6',
      'tool-result': 'mr-auto w-full rounded-md border border-accent-green/20 bg-accent-green/6',
      assistant: 'mr-auto w-full rounded-none border-0 bg-transparent px-0.5 pb-2',
      developer: 'mr-auto w-full rounded-md border border-accent-yellow/20 bg-accent-yellow/6',
      user: 'ml-auto max-w-[82%] rounded-xl border border-transparent bg-user-bg px-4 py-3',
  };

  function getMessageBlockClass(block: MessageBlock): string {
      const bubble = MESSAGE_BUBBLE_CLASS[getMessageBlockVariant(block)];
      return block.isError ? `${bubble} border-accent-red/28 bg-accent-red/7` : bubble;
  }

  const CONTEXT_BLOCK_VIEWS: Record<string, { label: TranslationKey; icon: typeof Info }> = {
      'system-prompt': { label: 'detail.system_prompt', icon: ScrollText },
      'agent-instructions': { label: 'detail.workspace_instructions', icon: BookOpen },
      'runtime-context': { label: 'detail.runtime_context', icon: Monitor },
      'skill-catalog': { label: 'detail.skill_catalog', icon: Sparkles },
      'time-context': { label: 'detail.time_context', icon: Clock },
      'tool-jobs': { label: 'detail.background_job', icon: SquareTerminal },
  };

  function getCollapsibleBlockView(block: MessageBlock): { label: string; preview: string; icon: typeof Info } {
      const preview = (block.content || '').replace(/<\/?system-reminder>/gi, ' ').replace(/\s+/g, ' ').trim();
      const name = (block.name || '').trim();
      const context = CONTEXT_BLOCK_VIEWS[name.toLowerCase()];
      if (context) return { label: t(context.label), preview, icon: context.icon };
      if (name) return { label: name, preview, icon: Info };
      if (isInstructionContextBlock(block)) {
          return { label: t('detail.startup_instructions'), preview, icon: BookOpen };
      }
      const kind = (block.kind || '').trim().toLowerCase();
      if (kind === 'compact_summary') return { label: t('detail.compact_summary'), preview, icon: ListTree };
      if (kind === 'meta') return { label: t('detail.meta'), preview, icon: ScrollText };
      const role = block.role.toLowerCase();
      if (role === 'developer') return { label: t('detail.developer'), preview, icon: Info };
      if (role === 'system') return { label: t('detail.meta'), preview, icon: ScrollText };
      if (role === 'assistant') return { label: t('detail.assistant'), preview, icon: MessageSquare };
      if (role === 'tool') return { label: t('detail.tool'), preview, icon: Terminal };
      return { label: t('detail.message'), preview, icon: Info };
  }

  function isInstructionContextBlock(block: MessageBlock): boolean {
      if (block.kind !== 'message') return false;
      const content = (block.content || '').trim();
      if (!content) return false;

      return content.startsWith('# AGENTS.md instructions')
          || content.startsWith('# CLAUDE.md instructions')
          || content.startsWith('# AGENT.md instructions')
          || content.startsWith('# INSTRUCTIONS')
          || (
              content.includes('<INSTRUCTIONS>')
              && (content.includes('## Skills') || content.includes('## Plugins') || content.includes('AGENTS.md'))
          );
  }

  function isConversationProgressBlock(block: MessageBlock): boolean {
      if (block.kind !== 'message' || isInstructionContextBlock(block)) return false;
      const role = block.role.toLowerCase();
      return (role === 'user' || role === 'human') && !!getConversationProgressText(block.content);
  }

  function getConversationProgressKey(block: MessageBlock): string {
      return `${block.role.toLowerCase()}:${block.seqStart}:${block.seqEnd}`;
  }

  function getConversationProgressText(content: string): string {
      const normalized = content
          .replace(/The user interrupted the previous turn on purpose\.[\s\S]*?verify current state before retrying\.\s*/gi, ' ')
          .replace(/<turn_aborted>[\s\S]*?<\/turn_aborted>/gi, ' ')
          .replace(/<turn_aborted>[\s\S]*$/gi, ' ')
          .replace(/<image\b[^>]*>[\s\S]*?<\/image>/gi, ' ')
          .replace(/<image\b[^>]*\/?>/gi, ' ')
          .replace(/\s+/g, ' ')
          .trim();

      if (!normalized) return '';
      if (/^the user interrupted the previous turn on purpose\b/i.test(normalized)) {
          return '';
      }

      return normalized;
  }

  function getConversationProgressPreview(block: MessageBlock): string {
      const normalized = getConversationProgressText(block.content);
      if (!normalized) return t('detail.empty_progress');
      return Array.from(normalized).slice(0, 32).join('');
  }

  function getConversationProgressLabel(block: MessageBlock): string {
      return getConversationProgressText(block.content) || t('detail.empty_progress');
  }

  function buildConversationProgressAnchors(blocks: MessageBlock[]): ConversationProgressAnchor[] {
      return blocks
          .filter(isConversationProgressBlock)
          .map(block => ({
              key: getConversationProgressKey(block),
              label: getConversationProgressLabel(block),
              preview: getConversationProgressPreview(block),
              top: null,
          }));
  }

  function isCollapsibleBlock(block: MessageBlock): boolean {
      return block.kind !== 'message' || isInstructionContextBlock(block) || block.role.toLowerCase() === 'developer';
  }

  function scrollActiveSearchMatchIntoView() {
      setTimeout(() => {
          const el = document.querySelector('.message.search-hit');
          if (el instanceof HTMLElement) {
              el.scrollIntoView({ block: 'center', behavior: 'smooth' });
          }
      }, 80);
  }

  function clearConversationProgress() {
      conversationProgressAnchors = [];
      activeConversationProgressKey = null;
      hoveredConversationProgressKey = null;
      if (conversationProgressPreviewTimer) clearTimeout(conversationProgressPreviewTimer);
      conversationProgressPreviewTimer = null;
  }

  function scheduleConversationProgressUpdate() {
      if (conversationProgressFrame) return;
      conversationProgressFrame = requestAnimationFrame(() => {
          conversationProgressFrame = 0;
          updateConversationProgressAnchors();
      });
  }

  function syncConversationProgressObserverTargets() {
      if (typeof ResizeObserver === 'undefined') return;

      if (!conversationProgressResizeObserver) {
          conversationProgressResizeObserver = new ResizeObserver(() => {
              scheduleConversationProgressUpdate();
          });
      }

      conversationProgressResizeObserver.disconnect();
      if (conversationDetailElement) {
          conversationProgressResizeObserver.observe(conversationDetailElement);
      }
      if (conversationHeaderElement) {
          conversationProgressResizeObserver.observe(conversationHeaderElement);
      }
      if (messagesContainerElement) {
          conversationProgressResizeObserver.observe(messagesContainerElement);
      }
  }

  function getConversationAnchorOffset(element: HTMLElement): number {
      if (!conversationDetailElement) return 0;
      const containerRect = conversationDetailElement.getBoundingClientRect();
      const elementRect = element.getBoundingClientRect();
      return elementRect.top - containerRect.top + conversationDetailElement.scrollTop;
  }

  function updateConversationProgressActiveAnchor(anchors: ConversationProgressAnchor[] = conversationProgressAnchors) {
      if (!conversationDetailElement || anchors.length === 0) {
          activeConversationProgressKey = null;
          return;
      }

      const readingLine = conversationDetailElement.scrollTop + 32;
      let low = 0;
      let high = anchors.length - 1;
      let activeIndex = -1;
      while (low <= high) {
          const middle = (low + high) >> 1;
          const top = anchors[middle]?.top;
          if (top !== null && top !== undefined && top <= readingLine) {
              activeIndex = middle;
              low = middle + 1;
          } else {
              high = middle - 1;
          }
      }
      activeConversationProgressKey = anchors[Math.max(activeIndex, 0)]?.key ?? null;
  }

  function updateConversationProgressAnchors() {
      if (currentView !== 'detail' || !currentConversation || !conversationDetailElement) {
          clearConversationProgress();
          return;
      }

      const elements = Array.from(
          conversationDetailElement.querySelectorAll<HTMLElement>('[data-progress-anchor="true"]'),
      );
      const elementsByKey = new Map(
          elements.map(element => [element.dataset.progressKey, element] as const),
      );
      let changed = false;
      const anchors = conversationProgressAnchors.map(anchor => {
          const element = elementsByKey.get(anchor.key);
          const top = element ? getConversationAnchorOffset(element) : null;
          if (top !== anchor.top) changed = true;
          return top === anchor.top ? anchor : { ...anchor, top };
      });
      if (changed) conversationProgressAnchors = anchors;
      updateConversationProgressActiveAnchor(anchors);
  }

  function jumpToConversationProgressAnchor(anchor: ConversationProgressAnchor) {
      if (!conversationDetailElement) return;

      const target = conversationDetailElement.querySelector<HTMLElement>(
          `[data-progress-anchor="true"][data-progress-key="${CSS.escape(anchor.key)}"]`,
      );
      const top = target ? getConversationAnchorOffset(target) : anchor.top;
      if (top === null) return;

      activeConversationProgressKey = anchor.key;
      conversationDetailElement.scrollTo({
          top: Math.max(top - 16, 0),
          behavior: 'smooth',
      });
  }

  function getConversationProgressNavHeight(count: number): string {
      return `min(${Math.max(48, count * 12)}px, calc(100vh - 236px))`;
  }

  function openConversationProgressPreview(key: string) {
      if (conversationProgressPreviewTimer) clearTimeout(conversationProgressPreviewTimer);
      conversationProgressPreviewTimer = setTimeout(() => {
          conversationProgressPreviewTimer = null;
          hoveredConversationProgressKey = key;
      }, DETAIL_PROGRESS_HOVER_OPEN_MS);
  }

  function closeConversationProgressPreview() {
      if (conversationProgressPreviewTimer) clearTimeout(conversationProgressPreviewTimer);
      conversationProgressPreviewTimer = setTimeout(() => {
          conversationProgressPreviewTimer = null;
          hoveredConversationProgressKey = null;
      }, DETAIL_PROGRESS_HOVER_CLOSE_MS);
  }

  function focusConversationProgressPreview(key: string) {
      if (conversationProgressPreviewTimer) clearTimeout(conversationProgressPreviewTimer);
      conversationProgressPreviewTimer = null;
      hoveredConversationProgressKey = key;
  }

  async function loadIndexedConversationMessages(target: SessionMeta): Promise<ConversationMessage[]> {
      if (!target.sourcePath) return [];
      const indexed = await api.getIndexedSessionMessages(target.providerId, target.sourcePath);
      return indexed.map(msg => ({
          role: msg.role,
          kind: msg.kind,
          name: msg.name,
          callId: msg.callId,
          content: msg.content,
          ts: msg.ts,
          model: msg.model,
          isError: msg.isError,
          truncated: msg.truncated,
          seq: msg.seq,
      }));
  }

  function isRecoverableIndexedMessageError(error: unknown): boolean {
      const code = api.getErrorCode(error);
      if (code === 'request.not_found' || code === 'request.bad_request') {
          return true;
      }

      const message = typeof error === 'string'
          ? error
          : error instanceof Error
            ? error.message
            : '';
      return message.includes('Indexed session not found');
  }

  async function loadRawConversationMessages(target: SessionMeta): Promise<ConversationMessage[]> {
      if (!target.sourcePath) return [];
      const raw = await api.getSessionMessages(target.providerId, target.sourcePath);
      return raw.map((msg, index) => ({
          msgUuid: msg.msgUuid,
          parentUuid: msg.parentUuid,
          role: msg.role,
          kind: msg.kind,
          name: msg.name,
          callId: msg.callId,
          content: msg.content,
          ts: msg.ts,
          model: msg.model,
          isError: msg.isError,
          truncated: msg.truncated,
          seq: index,
      }));
  }

  async function loadConversationMessages(target: SessionMeta): Promise<ConversationMessage[]> {
      if (!target.sourcePath) return [];

      const cacheKey = sessionCacheKey(target);
      const existing = messageLoadPromises.get(cacheKey);
      if (existing) return existing;

      const promise = loadConversationMessagesOnce(target);
      messageLoadPromises.set(cacheKey, promise);
      try {
          return await promise;
      } finally {
          if (messageLoadPromises.get(cacheKey) === promise) {
              messageLoadPromises.delete(cacheKey);
          }
      }
  }

  async function loadConversationMessagesOnce(target: SessionMeta): Promise<ConversationMessage[]> {
      if (searchIndexReady) {
          try {
              return await loadIndexedConversationMessages(target);
          } catch (e) {
              const recoverable = isRecoverableIndexedMessageError(e);
              if (!recoverable) {
                  console.error('Indexed message read failed, falling back to source file:', e);
              }
          }
      }

      return loadRawConversationMessages(target);
  }

  async function selectConversation(
      sessionId: string,
      sourceType?: string,
      searchMatch?: SearchResultLocal | null,
      options: SelectConversationOptions = {},
  ) {
      const target = allSessions.find(s => s.sessionId === sessionId && (!sourceType || s.providerId === sourceType));
      previewFirstConversationHover = false;
      if (!target) return;

      syncConversationContext(target);

      const rawMsgs = await loadConversationMessages(target);
      messageCountCache = {
        ...messageCountCache,
        [sessionCacheKey(target)]: rawMsgs.length,
      };
      const convLike = {
        session_id: target.sessionId,
        project_path: target.projectDir ?? '',
        source_type: target.providerId,
        title: sessionTitle(target),
        timestamp: formatTimestamp(target.lastActiveAt ?? target.createdAt),
        messages: rawMsgs.map(m => ({
          role: m.role,
          kind: m.kind,
          name: m.name,
          callId: m.callId,
          content: m.content,
          timestamp: formatTimestamp(m.ts),
          model: m.model,
          isError: m.isError,
          truncated: m.truncated,
          seq: m.seq,
        })),
      };
      void loadMarkdownRenderer();
      renderedProcessDetails = showProcessDetails;
      hasMountedProcessDetails = showProcessDetails;
      currentConversation = transformConversation(convLike as any);
      conversationProgressAnchors = buildConversationProgressAnchors(currentConversation.blocks);
      activeConversationProgressKey = conversationProgressAnchors[0]?.key ?? null;
      void tick().then(scheduleConversationProgressUpdate);
      const matchRole = searchMatch?.match_role?.toLowerCase() ?? '';
      const canHighlight = (matchRole === 'assistant' || matchRole === 'user' || matchRole === 'human'
          || matchRole === 'developer' || matchRole === 'system')
          && searchMatch?.match_seq !== undefined;
      activeSearchMatch = canHighlight
          ? {
              session_id: target.sessionId,
              source_type: target.providerId,
              role: matchRole === 'human' ? 'user' : matchRole,
              seq: searchMatch!.match_seq!,
              query: searchMatch.search_query ?? searchQuery,
          }
          : null;
      isProjectMenuOpen = false;
      isTerminalMenuOpen = false;
      currentView = 'detail';

      const routeMode = options.routeMode ?? (isWebMode ? 'push' : 'none');
      if (routeMode !== 'none') {
          updateConversationRoute(target.sessionId, routeMode);
      }

      await restoreConversationViewport(target, {
          restoreScroll: options.restoreScroll ?? !canHighlight,
          scrollToBottom: options.scrollToBottom ?? false,
          highlightSearchMatch: canHighlight,
      });
  }

  async function refreshCurrentConversation() {
      const currentTarget = currentConversationTarget();
      if (!currentTarget?.sourcePath || isConversationRefreshing) return;

      persistConversationScrollState(currentTarget);
      const keepBottomPinned = conversationDetailElement
          ? isScrolledNearBottom(conversationDetailElement)
          : false;

      isConversationRefreshing = true;
      toastType = 'syncing';
      toastMessage = keyMessage('toast.conversation_refreshing');
      showToast = true;
      let abortedForUnauthorized = false;

      try {
          const latestMessages: ConversationMessage[] = currentTarget.sourceMissing
              ? await loadIndexedConversationMessages(currentTarget)
              : await loadRawConversationMessages(currentTarget);

          messageCountCache = {
              ...messageCountCache,
              [sessionCacheKey(currentTarget)]: latestMessages.length,
          };

          const latestTimestamp = latestMessages.length > 0
              ? latestMessages[latestMessages.length - 1].ts
              : undefined;

          allSessions = allSessions
              .map(session =>
                  session.sessionId === currentTarget.sessionId && session.providerId === currentTarget.providerId
                      ? {
                          ...session,
                          lastActiveAt: latestTimestamp ?? session.lastActiveAt,
                        }
                      : session,
              )
              .sort((a, b) => (b.lastActiveAt ?? b.createdAt ?? 0) - (a.lastActiveAt ?? a.createdAt ?? 0));

          const convLike = {
              session_id: currentTarget.sessionId,
              project_path: currentTarget.projectDir ?? '',
              source_type: currentTarget.providerId,
              title: sessionTitle(currentTarget),
              timestamp: formatTimestamp(latestTimestamp ?? currentTarget.lastActiveAt ?? currentTarget.createdAt),
              messages: latestMessages.map(message => ({
                  role: message.role,
                  kind: message.kind,
                  name: message.name,
                  callId: message.callId,
                  content: message.content,
                  timestamp: formatTimestamp(message.ts),
                  model: message.model,
                  isError: message.isError,
                  truncated: message.truncated,
                  seq: message.seq,
              })),
          };

          currentConversation = transformConversation(convLike as any);
          conversationProgressAnchors = buildConversationProgressAnchors(currentConversation.blocks);
          activeConversationProgressKey = conversationProgressAnchors[0]?.key ?? null;
          void tick().then(scheduleConversationProgressUpdate);
          conversations = currentProject
              ? buildConversations(allSessions, currentSource, currentProject)
              : conversations;
          stats = {
              projects_count: projects.length,
              conversations_count: allSessions.filter(s => s.providerId === currentSource).length,
              messages_count: allSessions
                  .filter(s => s.providerId === currentSource)
                  .reduce((sum, s) => sum + sessionMessageCount(s), 0),
          };

          await restoreConversationViewport(currentTarget, {
              restoreScroll: !keepBottomPinned,
              scrollToBottom: keepBottomPinned,
              highlightSearchMatch: false,
          });

          toastType = 'success';
          toastMessage = keyMessage('toast.conversation_refreshed');
      } catch (e) {
          if (handleWebUnauthorized(e)) {
              abortedForUnauthorized = true;
              showToast = false;
              return;
          }
          console.error('Failed to refresh conversation:', e);
          toastType = 'error';
          toastMessage = keyMessage('toast.conversation_refresh_failed');
      } finally {
          if (!abortedForUnauthorized) {
              showToast = true;
              setTimeout(() => {
                  showToast = false;
              }, 2500);
          }
          isConversationRefreshing = false;
      }
  }

  function setTheme(newTheme: string) {
      theme = newTheme;
      document.documentElement.setAttribute('data-theme', theme);
      localStorage.setItem('theme', theme);
  }

  function toggleTheme() {
      setTheme(theme === 'dark' ? 'light' : 'dark');
  }
  function toggleHideFunctionCalls() {
      hideFunctionCalls = !hideFunctionCalls;
  }
  function toggleProcessDetails() {
      showProcessDetails = !showProcessDetails;

      if (processDetailsTimer) clearTimeout(processDetailsTimer);
      processDetailsTimer = setTimeout(() => {
          processDetailsTimer = null;
          if (showProcessDetails) {
              hasMountedProcessDetails = true;
          }
          renderedProcessDetails = showProcessDetails;
          localStorage.setItem(PROCESS_DETAILS_STORAGE_KEY, showProcessDetails ? 'shown' : 'hidden');
          void tick().then(scheduleConversationProgressUpdate);
      }, 120);
  }
  function setPaneLayout(layout: PaneLayout) {
      paneLayout = layout;
      localStorage.setItem(PANE_LAYOUT_STORAGE_KEY, layout);
  }
  function toggleCompactProjectPaths() {
      compactProjectPaths = !compactProjectPaths;
      localStorage.setItem(PROJECT_LIST_PATH_MODE_STORAGE_KEY, compactProjectPaths ? 'compact' : 'full');
  }
  function toggleShowSessionIds() {
      showSessionIds = !showSessionIds;
      localStorage.setItem(SESSION_ID_VISIBILITY_STORAGE_KEY, showSessionIds ? 'shown' : 'hidden');
  }
  function selectSource(source: string) {
      if (currentSource === source) {
          closeSourceDropdown();
          return;
      }
      currentSource = source;
      localStorage.setItem(SOURCE_STORAGE_KEY, source);
      closeSourceDropdown();
      isProjectMenuOpen = false;
      currentProject = null;
      currentConversation = null;
      goToConversationList('replace');
      refreshFromSessions();
  }
  function currentSidebarMaxWidth(): number {
      return Math.max(
          SIDEBAR_MIN_WIDTH,
          Math.min(SIDEBAR_MAX_WIDTH, window.innerWidth - 520),
      );
  }

  function persistSidebarWidth() {
      localStorage.setItem(SIDEBAR_WIDTH_STORAGE_KEY, String(Math.round(sidebarWidth)));
  }

  function toggleSidebarCollapsed() {
      isSidebarCollapsed = !isSidebarCollapsed;
      localStorage.setItem(SIDEBAR_COLLAPSED_STORAGE_KEY, String(isSidebarCollapsed));
  }

  function startSidebarResize(event: PointerEvent) {
      if (event.button !== 0 || !(event.currentTarget instanceof HTMLElement)) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      sidebarResizeStartX = event.clientX;
      sidebarResizeStartWidth = sidebarWidth;
      isSidebarResizing = true;
      document.body.classList.add('sidebar-resizing');
  }

  function updateSidebarResize(event: PointerEvent) {
      if (!isSidebarResizing) return;
      const delta = event.clientX - sidebarResizeStartX;
      sidebarWidth = clampSidebarWidth(sidebarResizeStartWidth + delta, currentSidebarMaxWidth());
  }

  function finishSidebarResize(event: PointerEvent) {
      if (!isSidebarResizing) return;
      if (event.currentTarget instanceof HTMLElement && event.currentTarget.hasPointerCapture(event.pointerId)) {
          event.currentTarget.releasePointerCapture(event.pointerId);
      }
      isSidebarResizing = false;
      document.body.classList.remove('sidebar-resizing');
      persistSidebarWidth();
  }

  function handleSidebarResizeKeydown(event: KeyboardEvent) {
      let nextWidth = sidebarWidth;
      if (event.key === 'ArrowLeft') nextWidth -= 16;
      else if (event.key === 'ArrowRight') nextWidth += 16;
      else if (event.key === 'Home') nextWidth = SIDEBAR_MIN_WIDTH;
      else if (event.key === 'End') nextWidth = currentSidebarMaxWidth();
      else return;

      event.preventDefault();
      sidebarWidth = clampSidebarWidth(nextWidth, currentSidebarMaxWidth());
      persistSidebarWidth();
  }
  function sessionSearchRow(session: SessionMeta): SearchResultLocal {
      const timestamp = session.lastActiveAt ?? session.createdAt;
      return {
          project: sessionDir(session),
          source_type: session.providerId,
          session_id: session.sessionId,
          title: sessionTitle(session),
          display_id: displaySessionId(session),
          summary: session.providerId === 'hermes' ? session.summary : undefined,
          date: formatTimestamp(timestamp),
          timestamp,
      };
  }

  const searchClock = $derived(new Intl.DateTimeFormat(locale, { hour: 'numeric', minute: '2-digit' }));
  const searchCalendar = $derived(new Intl.DateTimeFormat(locale, { month: 'short', day: 'numeric' }));

  function searchRowTime(result: SearchResultLocal) {
      if (!result.timestamp) return result.date;
      const date = new Date(result.timestamp);
      const now = new Date();
      if (date.toDateString() === now.toDateString()) return searchClock.format(date);
      if (date.getFullYear() === now.getFullYear()) return searchCalendar.format(date);
      return date.toLocaleDateString(locale);
  }

  const searchRows = $derived.by(() => {
      if (!isSearchModalOpen || searchQuery.trim()) return searchResults;
      const since = getSearchSinceTs(searchTimeRange);
      const recent: SearchResultLocal[] = [];
      // The session inventory is already ordered by last activity.
      for (const session of allSessions) {
          if (!inSearchScope(session, currentSource, since)) continue;
          recent.push(sessionSearchRow(session));
          if (recent.length === 4) break;
      }
      return recent;
  });

  function buildMetadataSearchResults(query: string, source: string): SearchResultLocal[] {
      const since = getSearchSinceTs(searchTimeRange);
      const needle = query.toLowerCase();
      const results = allSessions.filter(session => inSearchScope(session, source, since)
          && [displaySessionId(session), session.title, session.summary, session.projectDir]
              .some(field => field?.toLowerCase().includes(needle)));
      if (searchSort === 'recent') {
          results.sort((a, b) => (b.lastActiveAt ?? b.createdAt ?? 0) - (a.lastActiveAt ?? a.createdAt ?? 0));
      }
      searchTotalCount = results.length;
      return results.slice(0, 50).map(sessionSearchRow);
  }

  async function bootstrapSearchIndex() {
      if (searchIndexBootstrapping) return;
      searchIndexBootstrapping = true;
      try {
          const status = await api.getSearchIndexStatus();
          searchIndexReady = status.ready && status.sessionsCount > 0;
          if (searchIndexReady) {
              const changes = await api.hasSearchIndexChanges();
              if (changes.changed) await syncSearchIndex('refresh');
          } else {
              await syncSearchIndex('rebuild');
          }
          if (searchIndexReady) {
              await refreshSearchIndexStatus();
              const sessions = await loadSessionInventory(true);
              applyLoadedSessions(sessions);
          }
      } catch (e) {
          console.error('Search index bootstrap failed:', e);
      } finally {
          searchIndexBootstrapping = false;
      }
  }

  async function performSearch(query: string, source: string, token: number) {
      try {
          const result = await api.searchContent(
              query,
              source,
              getSearchSinceTs(searchTimeRange),
              searchProjectOnly ? currentProject : null,
              50,
              searchSort,
          );
          if (token !== searchRequestToken) return;
          searchTotalCount = result.totalCount;
          if (result.hits.length > 0) {
              searchResults = result.hits.map(hit => ({
                  project: hit.project,
                  source_type: hit.providerId,
                  session_id: hit.sessionId,
                  display_id: displaySessionId(hit),
                  title: hit.sessionTitle,
                  summary: hit.providerId === 'hermes' ? getSessionById(hit.sessionId, hit.providerId)?.summary : undefined,
                  date: formatTimestamp(hit.messageTimestamp ?? hit.lastActiveAt),
                  snippet: hit.snippet,
                  match_role: hit.messageRole?.trim() || 'user',
                  match_seq: hit.seq,
                  search_query: query,
                  timestamp: hit.messageTimestamp ?? hit.lastActiveAt,
              }));
              searchIndexReady = true;
              return;
          }
          searchResults = [];
          return;
      } catch (e) {
          console.error('Indexed search failed, falling back to metadata filter:', e);
      }

      if (token !== searchRequestToken) return;
      searchResults = buildMetadataSearchResults(query, source);
  }

  function updateSearch(value: string) {
      searchQuery = value;
      const query = value.trim();
      const token = ++searchRequestToken;
      clearTimeout(searchTimer);
      searchSelection = 0;
      searchResults = [];
      searchTotalCount = 0;
      searchPending = !!query;
      if (!query) return;
      const source = currentSource;
      searchTimer = setTimeout(async () => {
          try {
              await performSearch(query, source, token);
          } finally {
              if (token === searchRequestToken) searchPending = false;
          }
      }, 180);
  }

  function openSearch() {
      closeIndexModal();
      isSearchModalOpen = true;
  }

  function showModalDialog(dialog: HTMLDialogElement) {
      dialog.showModal();
      return { destroy: () => dialog.close() };
  }

  function closeSearch() {
      isSearchModalOpen = false;
      updateSearch('');
      searchTimeRange = 'all';
      searchSort = 'relevance';
      searchProjectOnly = false;
  }

  function refocusSearch(value = searchQuery) {
      updateSearch(value);
      searchInput?.focus();
  }

  function handleSearchKeydown(event: KeyboardEvent) {
      if (event.isComposing || !searchRows.length) return;
      if (event.key === 'Enter') {
          event.preventDefault();
          handleSearchResultClick(searchRows[searchSelection] ?? searchRows[0]);
      } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault();
          const delta = event.key === 'ArrowDown' ? 1 : -1;
          searchSelection = (searchSelection + delta + searchRows.length) % searchRows.length;
          document.getElementById(`search-hit-${searchSelection}`)?.scrollIntoView({ block: 'nearest' });
      }
  }

  async function openIndexModal() {
      if (isIndexModalOpen) return;
      closeSearch();
      resetCleanupWorkflow();
      indexModalTab = 'general';
      isIndexModalOpen = true;
      isOtherIndexSourcesExpanded = false;
      isOtherProviderPathsExpanded = false;
      await tick();
      settingsDialog?.focus();
      await refreshSearchIndexStatus();
  }

  function closeIndexModal() {
      pathMenu = null;
      editingPath = null;
      resetCleanupWorkflow();
      isIndexModalOpen = false;
      isIndexProviderDropdownOpen = false;
      isIndexProjectDropdownOpen = false;
  }

  function getUpdateButtonLabel(): string {
      if (updateStatus === 'checking') return t('about.checking');
      if (updateStatus === 'updating') return t('about.updating');
      if (updateStatus === 'restarting') return t('about.restarting');
      if (updateStatus === 'available' || updateStatus === 'current' || updateStatus === 'unknown') {
          return t('about.recheck_updates');
      }
      return t('about.check_updates');
  }

  function getUpdateProgressPercent(): number {
      if (updateTotalBytes <= 0) return 0;
      return Math.min(100, Math.round((updateDownloadedBytes / updateTotalBytes) * 100));
  }

  function getUpdateProgressText(): string {
      if (updateTotalBytes <= 0 || updateStatus !== 'updating') return '';
      return t('about.update_progress', { percent: getUpdateProgressPercent() });
  }

  async function checkForUpdates() {
      if (updateStatus === 'checking' || updateStatus === 'updating' || updateStatus === 'restarting') return;

      updateStatus = 'checking';
      updateError = null;
      updateErrorStage = null;
      webUpdateInfo = null;
      updateDownloadedBytes = 0;
      updateTotalBytes = 0;

      try {
          if (isWebMode) {
              const update = await api.checkAppUpdate();
              webUpdateInfo = update;
              latestRelease = {
                  version: update.latestTag.replace(/^v/i, ''),
                  tagName: update.latestTag,
                  url: update.releaseUrl,
              };
              if (update.updateAvailable === true) {
                  updateStatus = 'available';
              } else if (update.updateAvailable === false) {
                  updateStatus = 'current';
                  showFeedback(keyMessage('about.up_to_date'), 'success');
              } else {
                  updateStatus = 'unknown';
              }
              return;
          }

          const result = await checkForUpdate({ timeout: 30000 });
          if (result.status === 'available') {
              desktopUpdateHandle = result.update;
              latestRelease = {
                  version: result.info.availableVersion,
                  tagName: `v${result.info.availableVersion}`,
                  url: `https://github.com/occva/acliv/releases/tag/v${result.info.availableVersion}`,
                  publishedAt: result.info.pubDate,
              };
              updateStatus = 'available';
          } else {
              desktopUpdateHandle = null;
              updateStatus = 'current';
              showFeedback(keyMessage('about.up_to_date'), 'success');
          }
      } catch (e) {
          console.error('Check update failed:', e);
          updateStatus = 'error';
          updateError = uiMessageFromError(e);
          updateErrorStage = 'check';
          showFeedback(keyMessage('about.check_failed'), 'error');
      }
  }

  async function installDesktopUpdate() {
      if (!desktopUpdateHandle) return;

      updateStatus = 'updating';
      updateError = null;
      updateErrorStage = null;
      updateDownloadedBytes = 0;
      updateTotalBytes = 0;

      try {
          await desktopUpdateHandle.downloadAndInstall((event) => {
              if (event.event === 'Started') {
                  updateTotalBytes = event.total ?? 0;
                  updateDownloadedBytes = 0;
              } else if (event.event === 'Progress') {
                  updateDownloadedBytes += event.downloaded ?? 0;
              }
          });
          updateStatus = 'restarting';
          await relaunchApp();
      } catch (e) {
          console.error('Install update failed:', e);
          updateStatus = 'error';
          updateError = uiMessageFromError(e);
          updateErrorStage = 'install';
          showFeedback(keyMessage('about.update_failed'), 'error');
      }
  }

  async function copyWebUpdateCommand() {
      await copyText(
          webUpdateInfo?.updateCommand ?? 'curl -fsSL https://raw.githubusercontent.com/occva/acliv/master/deploy/install.sh | sudo bash',
          keyMessage('toast.update_command_copied'),
      );
  }

  function cleanupCandidates(): api.HistoryCleanupCandidate[] {
      return cleanupScan?.candidates ?? [];
  }
  function cleanupCategoryLabel(category: string): TranslationKey {
      switch (category) {
          case 'both': return 'cleanup.category.both';
          case 'index_only': return 'cleanup.category.index_only';
          case 'local_only': return 'cleanup.category.local_only';
          default: return 'cleanup.category.unconfirmed';
      }
  }
  function cleanupCanSelect(candidate: api.HistoryCleanupCandidate): boolean {
      if (candidate.category === 'unconfirmed' || candidate.skipReason) return false;
      if (cleanupDeleteFiles) {
          return candidate.hasLocal ? candidate.selectableFiles : candidate.selectableIndex;
      }
      return candidate.selectableIndex;
  }
  function cleanupSelectedList(): api.HistoryCleanupCandidate[] {
      return cleanupCandidates().filter(c => cleanupSelected[c.id]);
  }
  function cleanupSelectableList(): api.HistoryCleanupCandidate[] {
      return cleanupCandidates().filter(cleanupCanSelect);
  }
  function cleanupBatchSelectableList(): api.HistoryCleanupCandidate[] {
      return cleanupSelectableList().filter(candidate => candidate.category !== 'local_only');
  }
  function cleanupVisibleList(): api.HistoryCleanupCandidate[] {
      const list = cleanupCandidates();
      return cleanupOnlySelected ? list.filter(c => cleanupSelected[c.id]) : list;
  }
  function cleanupDependencyReady(): boolean {
      const selected = cleanupSelectedList();
      return selected.every(c => c.dependencies.every(dep => cleanupSelected[dep]));
  }
  function cleanupTotals() {
      const selected = cleanupSelectedList();
      const files = cleanupDeleteFiles ? selected.filter(c => c.hasLocal) : [];
      return {
          count: selected.length,
          sessions: selected.filter(c => c.hasIndex).length,
          messages: selected.filter(c => c.hasIndex).reduce((sum, c) => sum + c.messageCount, 0),
          files: files.reduce((sum, c) => sum + c.fileCount, 0),
          size: files.reduce((sum, c) => sum + c.fileSizeBytes, 0),
      };
  }
  function cleanupTimeText(ms?: number | null): string {
      if (!ms) return t('common.na');
      return new Date(ms).toLocaleString(locale === 'zh' ? 'zh-CN' : 'en-US', {
          year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit',
      });
  }
  function cleanupRangeText(): string {
      if (!cleanupScan) return '';
      const start = cleanupScan.rangeStartMs ?? null;
      const end = cleanupScan.rangeEndMs ?? null;
      if (start && end) return `${cleanupTimeText(start)} → ${cleanupTimeText(end - 1)}`;
      if (end) return `< ${cleanupTimeText(end)}`;
      if (start) return `≥ ${cleanupTimeText(start)}`;
      return t('common.na');
  }
  function cleanupTimezoneText(): string {
      const minutes = cleanupScan?.timezoneOffsetMinutes
          ?? searchIndexStatus?.serverTimezoneOffsetMinutes
          ?? -new Date().getTimezoneOffset();
      const sign = minutes >= 0 ? '+' : '-';
      const abs = Math.abs(minutes);
      return `UTC${sign}${String(Math.floor(abs / 60)).padStart(2, '0')}:${String(abs % 60).padStart(2, '0')}`;
  }
  async function resetCleanupBodyScroll() {
      await tick();
      if (indexModalTab !== 'cleanup') return;
      document.querySelector<HTMLElement>('.settings-scope .settings-body')?.scrollTo({ top: 0 });
  }
  function resetCleanupWorkflow(options: { clearResult?: boolean } = {}) {
      cleanupAsyncEpoch += 1;
      cleanupStep = 'filters';
      cleanupScan = null;
      cleanupSelected = {};
      cleanupExpanded = {};
      cleanupOnlySelected = false;
      cleanupConfirmOpen = false;
      cleanupScanning = false;
      cleanupDatePickerField = null;
      cleanupDatePickerTrigger = null;
      cleanupError = '';
      if (options.clearResult !== false) cleanupResult = null;
  }
  async function cleanupBackToFilters() {
      resetCleanupWorkflow();
      await resetCleanupBodyScroll();
  }
  function cleanupResetPreview(clearResult = false) {
      resetCleanupWorkflow({ clearResult });
  }
  function cleanupParseIsoDate(value: string): Date | null {
      const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
      if (!match) return null;
      const year = Number(match[1]);
      const month = Number(match[2]) - 1;
      const day = Number(match[3]);
      const date = new Date(year, month, day);
      return date.getFullYear() === year && date.getMonth() === month && date.getDate() === day
          ? date
          : null;
  }
  function cleanupIsoDate(date: Date): string {
      return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
  }
  function cleanupDateDisplay(value: string): string {
      const date = cleanupParseIsoDate(value);
      if (!date) return '';
      return new Intl.DateTimeFormat(locale === 'zh' ? 'zh-CN' : 'en-US', {
          year: 'numeric', month: '2-digit', day: '2-digit',
      }).format(date);
  }
  function cleanupServerTodayIso(): string {
      const status = searchIndexStatus;
      if (
          status?.serverNowMs &&
          typeof status.serverTimezoneOffsetMinutes === 'number' &&
          searchIndexStatusReceivedAt > 0
      ) {
          const elapsed = Date.now() - searchIndexStatusReceivedAt;
          const wall = new Date(
              status.serverNowMs + elapsed + status.serverTimezoneOffsetMinutes * 60_000,
          );
          return `${wall.getUTCFullYear()}-${String(wall.getUTCMonth() + 1).padStart(2, '0')}-${String(wall.getUTCDate()).padStart(2, '0')}`;
      }
      return cleanupIsoDate(new Date());
  }
  function cleanupCloseDatePicker(restoreFocus = false) {
      const trigger = cleanupDatePickerTrigger;
      cleanupDatePickerField = null;
      cleanupDatePickerTrigger = null;
      if (restoreFocus && trigger) {
          void tick().then(() => trigger.focus());
      }
  }
  function cleanupOpenDatePicker(field: 'start' | 'end', target: HTMLElement) {
      if (cleanupDatePickerField === field) {
          cleanupCloseDatePicker(true);
          return;
      }
      const rect = target.getBoundingClientRect();
      const width = Math.min(296, window.innerWidth - 24);
      const height = 326;
      const left = Math.min(Math.max(12, rect.left), window.innerWidth - width - 12);
      let top = rect.bottom + 6;
      if (top + height > window.innerHeight - 12) {
          top = Math.max(12, rect.top - height - 6);
      }
      const value = field === 'start' ? cleanupStartDate : cleanupEndDate;
      const selected = cleanupParseIsoDate(value)
          ?? cleanupParseIsoDate(cleanupServerTodayIso())
          ?? new Date();
      cleanupCalendarMonth = new Date(selected.getFullYear(), selected.getMonth(), 1).getTime();
      cleanupDatePickerPosition = { left, top, width };
      cleanupDatePickerTrigger = target;
      cleanupDatePickerField = field;
      const selectedIso = cleanupIsoDate(selected);
      void tick().then(() => {
          const picker = document.querySelector('[data-cleanup-date-picker]');
          const day = picker?.querySelector<HTMLElement>(`[data-cleanup-date-day="${selectedIso}"]`)
              ?? picker?.querySelector<HTMLElement>('[data-cleanup-date-day]:not(:disabled)');
          day?.focus();
      });
  }
  function cleanupFocusCalendarDay(iso: string) {
      const date = cleanupParseIsoDate(iso);
      if (!date) return;
      cleanupCalendarMonth = new Date(date.getFullYear(), date.getMonth(), 1).getTime();
      void tick().then(() => {
          document.querySelector<HTMLElement>(`[data-cleanup-date-day="${iso}"]`)?.focus();
      });
  }
  function cleanupHandleCalendarKeydown(event: KeyboardEvent, iso: string) {
      const deltas: Record<string, number> = {
          ArrowLeft: -1,
          ArrowRight: 1,
          ArrowUp: -7,
          ArrowDown: 7,
      };
      const delta = deltas[event.key];
      if (!delta) return;
      event.preventDefault();
      const date = cleanupParseIsoDate(iso);
      if (!date) return;
      date.setDate(date.getDate() + delta);
      const targetIso = cleanupIsoDate(date);
      if (targetIso <= cleanupServerTodayIso()) cleanupFocusCalendarDay(targetIso);
  }
  function cleanupShiftCalendarMonth(offset: number) {
      const base = new Date(cleanupCalendarMonth);
      cleanupCalendarMonth = new Date(base.getFullYear(), base.getMonth() + offset, 1).getTime();
  }
  function cleanupSelectDate(iso: string) {
      if (iso > cleanupServerTodayIso()) return;
      const trigger = cleanupDatePickerTrigger;
      if (cleanupDatePickerField === 'start') {
          cleanupStartDate = iso;
          if (cleanupEndDate && cleanupEndDate < iso) cleanupEndDate = iso;
      } else if (cleanupDatePickerField === 'end') {
          cleanupEndDate = iso;
          if (cleanupStartDate && cleanupStartDate > iso) cleanupStartDate = iso;
      }
      cleanupResetPreview(true);
      if (trigger) void tick().then(() => trigger.focus());
  }
  function cleanupClearPickedDate() {
      const trigger = cleanupDatePickerTrigger;
      if (cleanupDatePickerField === 'start') cleanupStartDate = '';
      else if (cleanupDatePickerField === 'end') cleanupEndDate = '';
      cleanupResetPreview(true);
      if (trigger) void tick().then(() => trigger.focus());
  }
  $effect(() => {
      if (!cleanupDatePickerField || !isIndexModalOpen) return;
      const close = () => {
          cleanupCloseDatePicker(false);
      };
      const onPointerDown = (event: PointerEvent) => {
          const element = event.target instanceof Element ? event.target : null;
          if (element?.closest('[data-cleanup-date-trigger], [data-cleanup-date-picker]')) return;
          close();
      };
      const onKeyDown = (event: KeyboardEvent) => {
          if (event.key !== 'Escape') return;
          event.preventDefault();
          event.stopPropagation();
          cleanupCloseDatePicker(true);
      };
      window.addEventListener('pointerdown', onPointerDown, true);
      window.addEventListener('keydown', onKeyDown, true);
      window.addEventListener('resize', close);
      window.addEventListener('scroll', close, true);
      return () => {
          window.removeEventListener('pointerdown', onPointerDown, true);
          window.removeEventListener('keydown', onKeyDown, true);
          window.removeEventListener('resize', close);
          window.removeEventListener('scroll', close, true);
      };
  });
  function cleanupToggleProvider(id: string) {
      cleanupProviderIds = cleanupProviderIds.includes(id)
          ? cleanupProviderIds.filter(value => value !== id)
          : [...cleanupProviderIds, id];
      cleanupResetPreview(true);
  }
  function cleanupToggleProject(project: string) {
      cleanupProjectPaths = cleanupProjectPaths.includes(project)
          ? cleanupProjectPaths.filter(value => value !== project)
          : [...cleanupProjectPaths, project];
      cleanupResetPreview(true);
  }
  function cleanupToggleSelection(id: string) {
      const candidate = cleanupCandidates().find(c => c.id === id);
      if (!candidate || !cleanupCanSelect(candidate)) return;
      const next = { ...cleanupSelected };
      if (next[id]) delete next[id]; else next[id] = true;
      cleanupSelected = next;
  }
  function cleanupSelectAll() {
      const next: Record<string, boolean> = {};
      for (const c of cleanupBatchSelectableList()) next[c.id] = true;
      cleanupSelected = next;
  }
  function cleanupClearSelection() {
      cleanupSelected = {};
  }
  function cleanupToggleExpanded(id: string) {
      cleanupExpanded = { ...cleanupExpanded, [id]: !cleanupExpanded[id] };
  }
  async function cleanupLoadProjectOptions() {
      const indexed = await api.listIndexedProjects().catch(() => []);
      let localSessions: SessionMeta[] = [];
      try {
          localSessions = await api.listSessions();
      } catch {
          localSessions = [];
      }
      const merged = new Map<string, api.IndexedProjectOption>();
      for (const option of normalizeIndexedProjectOptions(indexed)) {
          merged.set(option.project, option);
      }
      for (const session of localSessions) {
          const project = (session.cwd || session.projectDir || '').trim();
          if (!project || merged.has(project)) continue;
          merged.set(project, {
              project,
              projectName: baseName(project) || project,
              sessionsCount: 1,
          });
      }
      cleanupProjectOptions = [...merged.values()];
  }
  function cleanupSelectedScopeText(): string {
      const selected = cleanupSelectedList();
      const providers = [...new Set(selected.map(candidate => providerDisplayName(candidate.providerId)))];
      const projects = [...new Set(selected.map(candidate => candidate.projectName || candidate.project).filter(Boolean))];
      return [providers.join(', '), projects.join(', ')].filter(Boolean).join(' · ');
  }
  async function cleanupRunScan() {
      if (cleanupScanning) return;
      if (!cleanupProviderIds.length) {
          cleanupError = t('cleanup.select_provider_required');
          return;
      }
      if (cleanupPreset === 'custom') {
          if (!cleanupEndDate) {
              cleanupError = t('cleanup.custom_end_required');
              return;
          }
          if (cleanupEndDate > cleanupServerTodayIso()) {
              cleanupError = t('cleanup.custom_future_end');
              return;
          }
      }
      resetCleanupWorkflow();
      const epoch = cleanupAsyncEpoch;
      cleanupScanning = true;
      try {
          const scan = await api.scanHistoryCleanup({
              preset: cleanupPreset,
              startDate: cleanupPreset === 'custom' ? cleanupStartDate || null : null,
              endDate: cleanupPreset === 'custom' ? cleanupEndDate || null : null,
              providerIds: cleanupProviderIds,
              projectPaths: cleanupProjectPaths,
          });
          if (epoch !== cleanupAsyncEpoch || indexModalTab !== 'cleanup' || !isIndexModalOpen) return;
          cleanupScan = scan;
          cleanupStep = 'results';
          await resetCleanupBodyScroll();
      } catch (error) {
          if (epoch === cleanupAsyncEpoch && indexModalTab === 'cleanup' && isIndexModalOpen) {
              cleanupError = t('cleanup.error_scan', { message: resolveMessage(uiMessageFromError(error)) });
          }
      } finally {
          if (epoch === cleanupAsyncEpoch) cleanupScanning = false;
      }
  }
  async function cleanupRunExecute() {
      if (cleanupExecuting || !cleanupScan) return;
      const selected = cleanupSelectedList();
      if (!selected.length) {
          cleanupError = t('cleanup.no_selection');
          return;
      }
      if (!cleanupDependencyReady()) {
          cleanupError = t('cleanup.dependency_warning');
          return;
      }
      if (cleanupDeleteFiles && selected.some(c => c.hasLocal && !c.fileDeleteSupported)) {
          cleanupError = t('cleanup.file_unsupported');
          return;
      }
      const selectedIds = selected.map(candidate => candidate.id);
      const selectedIdSet = new Set(selectedIds);
      const currentConversationId = currentConversation
          ? `${currentConversation.source_type || ''}:${currentConversation.session_id || ''}`
          : null;
      const epoch = cleanupAsyncEpoch;
      cleanupExecuting = true;
      cleanupError = '';
      try {
          const result = await api.executeHistoryCleanup({
              scanToken: cleanupScan.scanToken,
              deleteFiles: cleanupDeleteFiles,
              selectedIds,
          });
          cleanupResult = result;
          resetCleanupWorkflow({ clearResult: false });
          await resetCleanupBodyScroll();
          if (currentConversationId && selectedIdSet.has(currentConversationId)) {
              goToConversationList('replace');
          }
          await refreshSearchIndexStatus();
          const sessions = await loadSessionInventory(searchIndexReady);
          applyLoadedSessions(sessions);
      } catch (error) {
          cleanupConfirmOpen = false;
          if (epoch === cleanupAsyncEpoch) {
              cleanupError = t('cleanup.error_execute', { message: resolveMessage(uiMessageFromError(error)) });
          }
      } finally {
          cleanupExecuting = false;
      }
  }
  async function setIndexModalTab(tab: IndexModalTab) {
      if (tab === indexModalTab) return;
      pathMenu = null;
      editingPath = null;
      if (indexModalTab === 'cleanup') resetCleanupWorkflow();
      cleanupConfirmOpen = false;
      indexModalTab = tab;
      if (tab === 'sessions') {
          await refreshIndexLibrary(false, true);
      } else if (tab === 'providers') {
          isOtherProviderPathsExpanded = false;
          await refreshProviderPaths();
      } else if (tab === 'cleanup') {
          resetCleanupWorkflow();
          await cleanupLoadProjectOptions();
          await resetCleanupBodyScroll();
      } else if (tab === 'about' && !appVersionInfo) {
          await loadAppVersionInfo();
      }
  }

  async function setIndexLibraryProviderFilter(providerId: string) {
      indexLibraryProviderFilter = providerId;
      indexLibraryProjectFilter = 'all';
      indexLibraryPage = 1;
      await refreshIndexLibrary(true, true);
  }

  async function setIndexLibraryProjectFilter(projectPath: string) {
      indexLibraryProjectFilter = projectPath;
      await refreshIndexLibrary(true, false);
  }

  async function changeIndexLibraryPage(nextPage: number) {
      const boundedPage = Math.max(1, nextPage);
      if (boundedPage === indexLibraryPage) return;
      indexLibraryPage = boundedPage;
      await refreshIndexLibrary(false, false);
  }

  function handleSearchResultClick(result: SearchResultLocal) {
      closeSearch();
      if (currentProject !== result.project) {
          currentProject = result.project;
      }
      selectConversation(result.session_id, result.source_type, result);
  }

  function handleIndexSessionClick(item: IndexLibraryItem) {
      const session = toSessionMeta(item);
      const targetProject = sessionDir(session);
      currentSource = item.providerId;
      localStorage.setItem(SOURCE_STORAGE_KEY, item.providerId);
      refreshFromSessions();
      currentProject = targetProject;
      conversations = buildConversations(allSessions, item.providerId, targetProject);
      closeIndexModal();
      void selectConversation(item.sessionId, item.providerId);
  }

  function handleModalBackdropClick(e: MouseEvent) {
      if (e.target === e.currentTarget) {
          closeSearch();
      }
  }

  function handleIndexModalBackdropClick(e: MouseEvent) {
      if (e.target === e.currentTarget) {
          closeIndexModal();
      }
  }

  function handleWindowClick(event: MouseEvent) {
      const target = event.target;
      pathMenu = null;
      if (isSourceDropdownOpen && target instanceof Node && !document.querySelector('.provider-menu')?.contains(target)) {
          closeSourceDropdown();
      }
      if (isProjectMenuOpen) {
          isProjectMenuOpen = false;
      }
      if (isTerminalMenuOpen) {
          isTerminalMenuOpen = false;
      }
      if (isIndexProviderDropdownOpen) {
          isIndexProviderDropdownOpen = false;
      }
      if (isIndexProjectDropdownOpen) {
          isIndexProjectDropdownOpen = false;
      }
  }

  function clearFirstConversationHoverPreview() {
      if (previewFirstConversationHover) {
          previewFirstConversationHover = false;
      }
  }

  function closeEscapeTarget(options: { allowNavigation?: boolean } = {}): boolean {
      const allowNavigation = options.allowNavigation ?? true;
      if (isIndexModalOpen && cleanupConfirmOpen) {
          if (!cleanupExecuting) cleanupConfirmOpen = false;
          return true;
      }
      if (isSourceDropdownOpen) {
          closeSourceDropdown();
          return true;
      }
      if (isIndexProviderDropdownOpen) {
          isIndexProviderDropdownOpen = false;
          return true;
      }
      if (isIndexProjectDropdownOpen) {
          isIndexProjectDropdownOpen = false;
          return true;
      }
      if (isTerminalMenuOpen) {
          isTerminalMenuOpen = false;
          return true;
      }
      if (isProjectMenuOpen) {
          isProjectMenuOpen = false;
          return true;
      }
      if (isIndexModalOpen) {
          const activePath = pathMenu?.id ?? editingPath?.id;
          if (activePath) void closePathAction(activePath);
          else closeIndexModal();
          return true;
      }
      if (allowNavigation && currentView === 'detail') {
          goToConversationList();
          return true;
      }

      return false;
  }

  function handleGlobalKeydown(e: KeyboardEvent) {
      if (
          deleteTarget ||
          (isIndexModalOpen && cleanupConfirmOpen) ||
          document.querySelector('.mermaid-image-modal')
      ) {
          return;
      }

      if (isSearchModalOpen && e.key === 'Escape') {
          if (!e.isComposing) {
              e.preventDefault();
              closeSearch();
          }
          return;
      }

      if ((e.metaKey || e.ctrlKey) && e.key === ',') {
          e.preventDefault();
          void openIndexModal();
          return;
      }

      if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key === '/') {
          e.preventDefault();
          if (!e.repeat) toggleSidebarCollapsed();
          return;
      }

      // Disable global hotkeys while user is typing.
      if (document.activeElement?.tagName === 'INPUT' || document.activeElement?.tagName === 'TEXTAREA') {
          if (e.key === 'Escape' && closeEscapeTarget({ allowNavigation: false })) e.preventDefault();
          return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === 'k') {
          e.preventDefault();
          openSearch();
      }
      if (e.key === 'Escape') {
          closeEscapeTarget();
      }
      
      if (!isSearchModalOpen && !isIndexModalOpen && currentView === 'list' && projects.length > 0) {
          if (e.key === 'j' || e.key === 'ArrowDown') {
             navigateProject(1);
          } else if (e.key === 'k' || e.key === 'ArrowUp') {
             navigateProject(-1);
          }
      }
  }

  function navigateProject(dir: number) {
      if (!projects.length) return;
      const idx = projects.findIndex(p => p.name === currentProject);
      let newIdx = idx + dir;
      if (newIdx < 0) newIdx = 0;
      if (newIdx >= projects.length) newIdx = projects.length - 1;
      
      if (newIdx !== idx) {
          const proj = projects[newIdx];
          selectProject(proj.name);
           const el = document.querySelector(`[data-project="${proj.name}"]`);
           el?.scrollIntoView({ block: 'nearest' });
      }
  }

  function parseIndexDate(iso?: string): Date | null {
      if (!iso) return null;
      const normalized = /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(iso)
          ? iso.replace(' ', 'T') + 'Z'
          : iso;
      const date = new Date(normalized);
      return Number.isNaN(date.getTime()) ? null : date;
  }


  function providerDisplayName(providerId: string): string {
      return ({
          claude: 'Claude Code',
          codex: 'Codex',
          gemini: 'Gemini CLI',
          openclaw: 'OpenClaw',
          opencode: 'OpenCode',
          pi: 'Pi',
          omp: 'omp',
          dsh: 'DeepSeek Harness',
          hermes: 'Hermes Agent',
          zcode: 'ZCode',
      } as Record<string, string>)[providerId] ?? providerId;
  }

  function providerPathIsReadable(providerId: string): boolean | null {
      const provider = providerPaths.find(item => item.providerId === providerId);
      return provider ? provider.exists && provider.readable : null;
  }

  function providerHasSessions(providerId: string): boolean {
      return allSessions.some(session => session.providerId === providerId) ||
          (searchIndexStatus?.sources.some(source =>
              source.providerId === providerId && source.sessionsCount > 0
          ) ?? false);
  }

  function providerIsLocal(providerId: string): boolean {
      return providerPathIsReadable(providerId) ?? providerHasSessions(providerId);
  }

  function primarySourceOptions(): string[] {
      return sources.filter(source => source === currentSource || providerIsLocal(source));
  }

  function otherSourceOptions(): string[] {
      return sources.filter(source => source !== currentSource && !providerIsLocal(source));
  }

  function primaryIndexSourceStats() {
      return (searchIndexStatus?.sources ?? []).filter(source => providerIsLocal(source.providerId));
  }

  function otherIndexSourceStats() {
      return (searchIndexStatus?.sources ?? []).filter(source => !providerIsLocal(source.providerId));
  }

  const primaryPaths = $derived(providerPaths.filter(provider => provider.exists && provider.readable));
  const otherPaths = $derived(providerPaths.filter(provider => !provider.exists || !provider.readable));

  function groupedIndexSourceStats() {
      return [...primaryIndexSourceStats(), ...otherIndexSourceStats()];
  }

  function indexedProviderOptions(): string[] {
      const indexed = new Set(
          (searchIndexStatus?.sources ?? [])
              .filter(source => source.sessionsCount > 0)
              .map(source => source.providerId),
      );
      return sources.filter(source => indexed.has(source));
  }

  function closeSourceDropdown() {
      isSourceDropdownOpen = false;
      isOtherSourceOptionsExpanded = false;
  }

  function toggleSourceDropdown() {
      if (isSourceDropdownOpen) {
          closeSourceDropdown();
      } else {
          isSourceDropdownOpen = true;
      }
  }

  function providerPathSourceLabel(source: string): string {
      if (source === 'env') return t('index.path_source.env');
      if (source === 'override') return t('index.path_source.override');
      if (source === 'default') return t('index.path_source.default');
      return source;
  }

  function indexProviderFilterLabel(): string {
      return indexLibraryProviderFilter === 'all'
          ? t('index.all_providers')
          : providerDisplayName(indexLibraryProviderFilter);
  }

  function indexProjectOptionLabel(project: api.IndexedProjectOption): string {
      return `${project.projectName || baseName(project.project) || project.project} (${project.sessionsCount})`;
  }

  function indexProjectFilterLabel(): string {
      if (indexLibraryProjectFilter === 'all') return t('index.all_projects');
      const project = indexProjectOptions.find(item => item.project === indexLibraryProjectFilter);
      return project ? indexProjectOptionLabel(project) : baseName(indexLibraryProjectFilter) || indexLibraryProjectFilter;
  }

  function toggleIndexProviderDropdown(event: MouseEvent) {
      event.stopPropagation();
      isIndexProviderDropdownOpen = !isIndexProviderDropdownOpen;
      isIndexProjectDropdownOpen = false;
  }

  function toggleIndexProjectDropdown(event: MouseEvent) {
      event.stopPropagation();
      isIndexProjectDropdownOpen = !isIndexProjectDropdownOpen;
      isIndexProviderDropdownOpen = false;
  }

  async function chooseIndexProviderFilter(providerId: string, event?: MouseEvent) {
      event?.stopPropagation();
      isIndexProviderDropdownOpen = false;
      await setIndexLibraryProviderFilter(providerId);
  }

  async function chooseIndexProjectFilter(projectPath: string, event?: MouseEvent) {
      event?.stopPropagation();
      isIndexProjectDropdownOpen = false;
      await setIndexLibraryProjectFilter(projectPath);
  }

  async function openProviderPath(path: string) {
      try {
          await api.openInFileExplorer(path);
          showFeedback(fileManagerOpenedMessage(), 'success');
      } catch (e) {
          console.error('Open provider path failed:', e);
          showFeedback(fileManagerOpenFailedMessage(), 'error');
      }
  }

  function formatConversationSessionId(sessionId: string): string {
      return `(#${sessionId})`;
  }

  function getProjectListLabel(projectPath: string): string {
      if (!compactProjectPaths) return projectPath;
      return baseName(projectPath) || projectPath;
  }

  function formatBytes(bytes?: number): string {
      if (!bytes || bytes <= 0) return '0 B';
      const units = ['B', 'KB', 'MB', 'GB'];
      let value = bytes;
      let unitIndex = 0;
      while (value >= 1024 && unitIndex < units.length - 1) {
          value /= 1024;
          unitIndex += 1;
      }
      return `${value >= 10 || unitIndex === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[unitIndex]}`;
  }

  function providerIconSrc(source: string): string {
      const filenames: Record<string, string> = {
          claude: 'claude-code.png',
          codex: 'codex.png',
          gemini: 'gemini.png',
          openclaw: 'openclaw.png',
          opencode: theme === 'dark' ? 'opencode.png' : 'opencode-light.png',
          pi: theme === 'dark' ? 'pi.png' : 'pi-light.png',
          omp: 'omp.png',
          dsh: 'deepseek.png',
          hermes: theme === 'dark' ? 'hermes.png' : 'hermes-light.png',
          zcode: 'zcode.png',
      };
      return `./brands/${filenames[source] ?? 'claude-code.png'}`;
  }

  const sourceLabel = $derived(providerDisplayName(currentSource) || t('common.history'));
  const selectedSession = $derived(
      currentConversation
          ? getSessionById(currentConversation.session_id, currentConversation.source_type)
          : null,
  );
  const resumeCommand = $derived(selectedSession?.resumeCommand);
  const resumeSource = $derived(selectedSession?.sourcePath);
  $effect(() => {
      const command = resumeCommand;
      const sourcePath = resumeSource;
      resumeTargets = [];
      isTerminalMenuOpen = false;
      if (isWebMode || !command || currentView !== 'detail') return;
      let cancelled = false;
      api.resumeTargets({ command, sourcePath }).then(targets => {
          if (!cancelled) resumeTargets = targets;
      }).catch(error => console.error('Failed to discover resume targets:', error));
      return () => { cancelled = true; };
  });
  const defaultTerminal = $derived.by(() => {
      if (!resumeTargets.length || !selectedSession) return null;
      const { last } = terminalPreferences;
      const preferred = localStorage.getItem(`${TERMINAL_STORAGE_KEY}:${selectedSession.providerId}`);
      return resumeTargets.find(t => t.id === preferred)
          ?? resumeTargets.find(t => t.id === last)
          ?? resumeTargets[0];
  });
  const indexSessionPreviewCount = $derived(indexLibraryItems.length);
  const indexLibraryPageCount = $derived(
      Math.max(1, Math.ceil(indexLibraryTotalCount / INDEX_LIBRARY_PAGE_SIZE)),
  );
  const indexPaginationText = $derived(
      t('index.page_info', {
          page: indexLibraryPage,
          pages: indexLibraryPageCount,
          loaded: indexSessionPreviewCount,
      }),
  );
  const lastSyncAt = $derived(lastSyncResult ?? parseIndexDate(
      searchIndexStatus?.lastSuccessfulSyncAt ?? searchIndexStatus?.lastIndexedAt,
  )?.getTime());
  let syncAgeMinutes = $state(0);

  $effect(() => {
      if (!isIndexModalOpen || indexModalTab !== 'overview') return;
      const updatedAt = lastSyncAt;
      if (typeof updatedAt !== 'number') return;

      let timer: ReturnType<typeof setTimeout>;
      const updateAge = () => {
          const elapsed = Math.max(0, Date.now() - updatedAt);
          syncAgeMinutes = Math.floor(elapsed / 60_000);
          timer = setTimeout(updateAge, 60_000 - elapsed % 60_000);
      };
      updateAge();
      return () => clearTimeout(timer);
  });

  const relativeTime = $derived(new Intl.RelativeTimeFormat(locale));
  const indexSyncText = $derived.by(() => {
      if (watcherSyncing || activeIndexSyncs > 0) return t('index.sync_phase.syncing');
      if (lastSyncAt === 'failed') return t('index.sync_failed');
      if (lastSyncAt == null) return t('index.never_synced');
      const minutes = syncAgeMinutes;
      const time = minutes < 1 ? t('common.just_now')
          : minutes < 60 ? relativeTime.format(-minutes, 'minute')
          : minutes < 1440 ? relativeTime.format(-Math.floor(minutes / 60), 'hour')
          : relativeTime.format(-Math.floor(minutes / 1440), 'day');
      return t('index.updated', { time });
  });

</script>

{#if isWebMode && !authInitialized && showAuthCheckingCard}
<div class="relative flex min-h-screen items-center justify-center bg-background p-6">
  <div class="flex w-full max-w-[420px] flex-col gap-4 rounded-xl border border-border bg-card p-6 text-center shadow-lg">
    <div class="inline-flex min-h-6 items-center self-start rounded-full border border-accent-blue/24 bg-accent-blue/12 px-2 text-xs font-bold uppercase tracking-[0.04em] text-accent-blue">ACLIV Web</div>
    <h1 class="text-4xl">{t('auth.checking_status_title')}</h1>
    <p class="leading-[1.6] text-secondary-foreground">{t('auth.checking_status_body')}</p>
  </div>
</div>
{:else if isWebMode && !authInitialized}
<div class="relative min-h-screen bg-background" aria-hidden="true"></div>
{:else if isWebMode && !isAuthenticated}
<div class="relative flex min-h-screen items-center justify-center bg-background p-6">
  <button class="absolute top-6 right-6 flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-border bg-transparent text-secondary-foreground transition-colors duration-150 hover:border-border-light hover:bg-hover hover:text-foreground" onclick={toggleTheme} type="button" title={t('common.theme.toggle')}>
      {#if theme === 'light'}
        <Moon size={18} />
      {:else}
        <Sun size={18} />
      {/if}
  </button>
  <div class="flex w-full max-w-[420px] flex-col gap-4 rounded-xl border border-border bg-card p-6 shadow-lg">
    <div class="inline-flex min-h-6 items-center self-start rounded-full border border-accent-blue/24 bg-accent-blue/12 px-2 text-xs font-bold uppercase tracking-[0.04em] text-accent-blue">ACLIV Web</div>
    <h1 class="text-4xl">{t('auth.login_title')}</h1>
    <form class="flex flex-col gap-3" onsubmit={(event) => { event.preventDefault(); void handleLoginSubmit(); }}>
      <label class="flex flex-col gap-2 text-base text-secondary-foreground">
        <span>{t('auth.username')}</span>
        <input class="min-h-[42px] w-full rounded-sm border border-border bg-background px-3 text-foreground outline-none focus:border-accent-blue focus:ring-[3px] focus:ring-accent-blue/16" bind:value={loginUsername} type="text" autocomplete="username" placeholder="admin" />
      </label>
      <label class="flex flex-col gap-2 text-base text-secondary-foreground">
        <span>{t('auth.password')}</span>
        <input class="min-h-[42px] w-full rounded-sm border border-border bg-background px-3 text-foreground outline-none focus:border-accent-blue focus:ring-[3px] focus:ring-accent-blue/16" bind:value={loginPassword} type="password" autocomplete="current-password" placeholder={t('auth.password_placeholder')} />
      </label>
      {#if loginError}
        <div class="rounded-md border border-accent-red/28 bg-accent-red/12 px-3 py-2 text-base text-accent-red">{resolveMessage(loginError)}</div>
      {/if}
      <button class="min-h-[42px] w-full cursor-pointer rounded-sm border border-primary bg-primary font-semibold text-white transition-colors duration-150 enabled:hover:bg-[color-mix(in_srgb,var(--primary)_88%,white)] disabled:cursor-wait disabled:opacity-60" type="submit" disabled={isLoggingIn}>
        {isLoggingIn ? t('auth.submitting') : t('auth.submit')}
      </button>
    </form>
  </div>
</div>
{:else}
<div class={cn('relative flex h-screen overflow-hidden', comfortablePanes && 'bg-sidebar', isSidebarCollapsed && 'sidebar-collapsed')}>
  <div
      class="window-drag-region hidden"
      data-tauri-drag-region
      aria-hidden="true"
  ></div>
  <aside class={cn('sidebar chrome-scope flex w-[var(--sidebar-width)] max-w-[420px] min-w-[220px] flex-none flex-col overflow-visible bg-sidebar max-md:fixed max-md:inset-y-0 max-md:-left-full max-md:z-[100] max-md:transition-[left] max-md:duration-300', !comfortablePanes && 'border-r border-divider', isSidebarCollapsed && 'hidden')} style={`width: ${sidebarWidth}px`}>
    <div class="sidebar-content min-h-0 flex-1 overflow-y-auto p-0" id="projectsList">
        <div class="flex flex-col gap-1 p-2">
            {#each projects as project}
                <button class={cn('flex min-h-[42px] w-full cursor-pointer items-center justify-between gap-2 rounded-sm border border-transparent bg-transparent px-2 text-left transition-colors duration-150 hover:bg-hover', currentProject === project.name && 'border-border bg-hover')}
                     data-project={project.name}
                     title={compactProjectPaths ? project.name : undefined}
                     onclick={() => selectProject(project.name)}
                     type="button">
                    <span class="flex min-w-0 flex-1 items-center gap-2">
                        <span class="inline-flex shrink-0 items-center justify-center text-secondary-foreground" aria-hidden="true">
                            <FolderOpen size={15} class="stroke-2" />
                        </span>
                        <span class="truncate font-medium text-foreground">{getProjectListLabel(project.name)}</span>
                    </span>
                    <span class="min-w-[22px] shrink-0 text-center text-xs text-muted-foreground">{project.conversation_count}</span>
                </button>
            {/each}
        </div>
    </div>

    <div class="relative z-[1500] mt-auto shrink-0 bg-sidebar p-2">
      <div class="provider-menu relative m-0">
        <div class={cn('absolute bottom-[calc(100%+8px)] left-0 top-auto z-[100] max-h-[min(520px,calc(100dvh-112px))] w-[264px] max-w-[calc(100vw-16px)] flex-col overflow-hidden rounded-2xl border border-border bg-background p-3 shadow-lg', isSourceDropdownOpen ? 'flex' : 'hidden')} role="menu" aria-label={t('common.provider')}>
            <div class="flex shrink-0 items-center gap-3 pb-3">
                <span class="inline-flex size-8 shrink-0 items-center justify-center" aria-hidden="true"><img class="block size-full object-contain" src={providerIconSrc(currentSource)} alt="" /></span>
                <span class="flex min-w-0 flex-1 flex-col items-start">
                    <strong class="max-w-full truncate text-base leading-[1.4] font-semibold text-foreground">{sourceLabel}</strong>
                    <small class="max-w-full truncate text-xs leading-[1.4] font-normal text-muted-foreground">{t('common.provider')}</small>
                </span>
            </div>

            <div class="grid shrink-0 grid-cols-3 gap-2" aria-label={t('common.provider')}>
                <span class="flex min-w-0 flex-col items-center gap-0.5 rounded-sm bg-muted px-1 py-2">
                    <strong class="text-base leading-[1.2] text-foreground">{stats.projects_count}</strong>
                    <small class="text-xs leading-[1.2] text-muted-foreground">{t('index.projects')}</small>
                </span>
                <span class="flex min-w-0 flex-col items-center gap-0.5 rounded-sm bg-muted px-1 py-2">
                    <strong class="text-base leading-[1.2] text-foreground">{stats.conversations_count}</strong>
                    <small class="text-xs leading-[1.2] text-muted-foreground">{t('index.sessions')}</small>
                </span>
                <span class="flex min-w-0 flex-col items-center gap-0.5 rounded-sm bg-muted px-1 py-2">
                    <strong class="text-base leading-[1.2] text-foreground">{stats.messages_count}</strong>
                    <small class="text-xs leading-[1.2] text-muted-foreground">{t('index.messages')}</small>
                </span>
            </div>

            <div class="shrink-0 px-2 pb-2 pt-3 text-xs font-medium text-muted-foreground">{t('common.provider')}</div>
            <div class="-mr-3 flex min-h-0 flex-[0_1_auto] flex-col gap-0.5 overflow-y-auto overscroll-contain pr-3">
                {#each primarySourceOptions() as src}
                    <button
                        class={cn('flex min-h-9 w-full shrink-0 cursor-pointer items-center gap-2 truncate rounded-sm border-none px-2 py-1 text-left text-base transition-colors duration-150', currentSource === src ? 'bg-selection text-foreground' : 'bg-transparent text-foreground hover:bg-hover')}
                        onclick={() => selectSource(src)}
                        type="button"
                        role="menuitemradio"
                        aria-checked={currentSource === src}
                    >
                        <span class="inline-flex size-5 shrink-0 items-center justify-center" aria-hidden="true"><img class="block size-full object-contain" src={providerIconSrc(src)} alt="" /></span>
                        <span class="min-w-0 flex-1 truncate">{providerDisplayName(src)}</span>
                        {#if currentSource === src}
                            <span class="inline-flex shrink-0 text-secondary-foreground" aria-hidden="true"><Check size={14} /></span>
                        {/if}
                    </button>
                {/each}
                {#if otherSourceOptions().length > 0}
                    <button
                        class="flex min-h-[34px] w-full cursor-pointer items-center justify-between gap-2 rounded-sm border-0 bg-transparent px-2 text-xs font-semibold text-muted-foreground hover:bg-hover hover:text-secondary-foreground"
                        type="button"
                        aria-expanded={isOtherSourceOptionsExpanded}
                        onclick={(event) => {
                            event.stopPropagation();
                            isOtherSourceOptionsExpanded = !isOtherSourceOptionsExpanded;
                        }}
                    >
                        <span>{t('common.other_count', { count: otherSourceOptions().length })}</span>
                        <span class={cn('shrink-0 transition-transform duration-200', isOtherSourceOptionsExpanded && 'rotate-180')} aria-hidden="true"><ChevronDown size={16} /></span>
                    </button>
                    {#if isOtherSourceOptionsExpanded}
                        <div class="flex flex-col gap-1 border-t border-divider pt-1">
                            {#each otherSourceOptions() as src}
                                <button
                                    class="flex min-h-9 w-full shrink-0 cursor-pointer items-center gap-2 truncate rounded-sm border-none bg-transparent px-2 py-1 text-left text-base text-foreground transition-colors duration-150 hover:bg-hover"
                                    onclick={() => selectSource(src)}
                                    type="button"
                                    role="menuitemradio"
                                    aria-checked="false"
                                >
                                    <span class="inline-flex size-5 shrink-0 items-center justify-center" aria-hidden="true"><img class="block size-full object-contain" src={providerIconSrc(src)} alt="" /></span>
                                    <span class="min-w-0 flex-1 truncate">{providerDisplayName(src)}</span>
                                </button>
                            {/each}
                        </div>
                    {/if}
                {/if}
            </div>
            <div class="mt-2 grid shrink-0 grid-cols-2 gap-2 border-t border-divider pt-2">
                <button
                    class="relative flex min-h-8 min-w-0 cursor-pointer items-center justify-center gap-2.5 rounded-[10px] border-0 bg-muted px-2.5 text-[14px] leading-5 text-secondary-foreground hover:bg-hover hover:text-foreground"
                    onclick={() => {
                        closeSourceDropdown();
                        void openIndexModal();
                    }}
                    type="button"
                    role="menuitem"
                >
                    <span class="inline-flex shrink-0 items-center justify-center leading-none [&_svg]:size-4" aria-hidden="true"><Settings2 size={16} class="stroke-2" /></span>
                    <span class="min-w-0 truncate">{t('index.title')}</span>
                </button>
                <button class="relative flex min-h-8 min-w-0 cursor-pointer items-center justify-center gap-2.5 rounded-[10px] border-0 bg-muted px-2.5 text-[14px] leading-5 text-secondary-foreground hover:bg-hover hover:text-foreground" onclick={toggleTheme} type="button" role="menuitem">
                    <span class="inline-flex shrink-0 items-center justify-center leading-none [&_svg]:size-4" aria-hidden="true">
                        {#if theme === 'light'}
                            <Moon size={16} class="stroke-2" />
                        {:else}
                            <Sun size={16} class="stroke-2" />
                        {/if}
                    </span>
                    <span class="min-w-0 truncate">{t('common.theme.toggle')}</span>
                </button>
            </div>
        </div>

        <button
            class={cn('flex min-h-[52px] w-full cursor-pointer items-center justify-between gap-2 rounded-md border border-transparent bg-transparent px-2 py-1 text-left transition-colors duration-150 hover:bg-hover hover:border-transparent hover:shadow-none', isSourceDropdownOpen && 'bg-hover')}
            aria-expanded={isSourceDropdownOpen}
            aria-haspopup="menu"
            onclick={toggleSourceDropdown}
            type="button"
        >
            <span class="inline-flex size-7 shrink-0 items-center justify-center" aria-hidden="true"><img class="block size-full object-contain" src={providerIconSrc(currentSource)} alt="" /></span>
            <span class="flex min-w-0 flex-1 flex-col items-start">
                <strong class="max-w-full truncate text-base leading-[1.4] font-semibold text-foreground">{sourceLabel}</strong>
                <small class="max-w-full truncate text-xs leading-[1.4] font-normal text-muted-foreground">{t('common.count.sessions', { count: stats.conversations_count })} · {t('common.count.messages', { count: stats.messages_count })}</small>
            </span>
            <span class={cn('shrink-0 transition-transform duration-200', isSourceDropdownOpen && 'rotate-180')}><ChevronDown size={16} class="stroke-2" /></span>
        </button>
      </div>
    </div>
  </aside>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
      class={cn('group relative z-[130] -mx-1 w-2 flex-none basis-2 cursor-col-resize touch-none border-none bg-transparent p-0 outline-none max-md:hidden', isSidebarCollapsed && 'hidden')}
      role="separator"
      aria-label={t('actions.resize_sidebar')}
      aria-orientation="vertical"
      aria-valuemin={SIDEBAR_MIN_WIDTH}
      aria-valuemax={SIDEBAR_MAX_WIDTH}
      aria-valuenow={Math.round(sidebarWidth)}
      tabindex="0"
      onpointerdown={startSidebarResize}
      onpointermove={updateSidebarResize}
      onpointerup={finishSidebarResize}
      onpointercancel={finishSidebarResize}
      onlostpointercapture={finishSidebarResize}
      onkeydown={handleSidebarResizeKeydown}
  >
      <span class={cn('absolute left-[3px] w-0.5 bg-transparent transition-colors duration-150 group-hover:bg-accent-blue/55 group-focus-visible:bg-accent-blue/55', comfortablePanes ? 'inset-y-5 rounded-full' : 'inset-y-0', isSidebarResizing && 'bg-accent-blue/55')} aria-hidden="true"></span>
  </div>

  <main class={cn('relative flex min-w-0 flex-1 flex-col overflow-hidden bg-background', comfortablePanes && 'm-2 rounded-lg border border-border', comfortablePanes && !isSidebarCollapsed && 'md:ml-0')}>
     <div class={cn('h-full flex-col overflow-hidden', currentView === 'list' ? 'flex' : 'hidden')} id="listView">
         <div class="flex-1 overflow-y-auto px-3 pb-3 pt-2" id="conversationsList">
            {#if conversations.length === 0}
               <div class="flex h-full flex-col items-center justify-center p-6 text-center text-muted-foreground">
                   <Inbox size={48} class="mb-4 size-16 opacity-50" />
                   <h3 class="mb-2 text-2xl">{t('detail.no_conversations')}</h3>
               </div>
            {:else}
                {#each conversations as conv, index}
                    <button class={cn('mb-1 block w-full cursor-pointer rounded-md border border-transparent bg-transparent px-4 py-3 text-left text-inherit transition-colors duration-150 hover:border-border hover:bg-card', previewFirstConversationHover && index === 0 && 'border-border bg-card')} onclick={() => selectConversation(conv.session_id, conv.source_type)} type="button">
                        <div class="mb-2 line-clamp-2 font-medium text-foreground">
                            <span>{conv.title}</span>
                            {#if showSessionIds}
                                <span class="font-normal text-muted-foreground">{formatConversationSessionId(conv.display_id)}</span>
                            {/if}
                        </div>
                        <div class="flex flex-1 flex-wrap items-center gap-3 overflow-hidden text-base text-secondary-foreground">
                            {#if conv.summary}<span class="inline-flex max-w-full items-center gap-1 whitespace-nowrap last:text-muted-foreground">{conv.summary}</span>{/if}
                            <span class="inline-flex max-w-full items-center gap-1 whitespace-nowrap last:text-muted-foreground"><MessageSquare size={12} /> {t('common.count.messages', { count: conv.message_count })}</span>
                            <span class="inline-flex max-w-full items-center gap-1 whitespace-nowrap last:text-muted-foreground"><Clock size={12} /> {conv.date}</span>
                        </div>
                    </button>
               {/each}
            {/if}
         </div>
     </div>

     <div class={cn('h-full flex-col overflow-hidden', currentView === 'detail' ? 'flex' : 'hidden')} id="detailView">
     <div class="sticky top-0 z-[5] flex h-11 min-h-11 shrink-0 items-center gap-2 border-b border-foreground/5 bg-background px-3 py-2 max-sm:px-2">
            <button class="flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-transparent bg-transparent p-0 text-secondary-foreground transition-colors duration-150 enabled:hover:bg-foreground/4 enabled:hover:text-foreground" id="backBtn" onclick={() => goToConversationList()} type="button" aria-label={t('actions.back')} title={t('actions.back')}>
                <ArrowLeft size={16} />
            </button>
              <h2 class="min-w-0 flex-1 truncate text-lg font-medium text-foreground" title={selectedSession ? sessionTitle(selectedSession) : currentConversation?.title || t('common.conversation')}>{selectedSession ? sessionTitle(selectedSession) : currentConversation?.title || t('common.conversation')}</h2>
              {#if selectedSession?.sourceMissing}
                  <span class="shrink-0 rounded-[4px] bg-muted px-1.5 py-0.5 text-[10px] leading-none text-secondary-foreground" title={t('detail.source_missing_hint')}>{t('detail.source_missing_badge')}</span>
              {/if}
             {#if currentConversation}
                 <div class="ml-auto flex shrink-0 items-center gap-2">
                     <button
                        class={cn('flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-transparent bg-transparent p-0 text-secondary-foreground transition-colors duration-150 enabled:hover:bg-foreground/4 enabled:hover:text-foreground', showProcessDetails && 'bg-foreground/7 text-foreground')}
                        onclick={toggleProcessDetails}
                        type="button"
                        aria-pressed={showProcessDetails}
                        aria-label={t('detail.process_details')}
                        title={showProcessDetails ? t('detail.hide_process') : t('detail.show_process')}
                     >
                        <ListFilter size={16} />
                     </button>
                     <button
                         class="flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-transparent bg-transparent p-0 text-secondary-foreground transition-colors duration-150 enabled:hover:bg-foreground/4 enabled:hover:text-foreground disabled:cursor-wait disabled:opacity-45"
                         type="button"
                         onclick={() => void refreshCurrentConversation()}
                         disabled={isConversationRefreshing}
                         aria-label={t('detail.refresh_current')}
                         title={t('detail.refresh_current')}
                     >
                         <span class={cn('inline-flex shrink-0 items-center justify-center leading-none', isConversationRefreshing && 'animate-spin')} aria-hidden="true">
                             <RotateCw size={16} />
                         </span>
                     </button>
                    <button class="flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-sm border border-transparent bg-transparent p-0 text-secondary-foreground transition-colors duration-150 enabled:hover:bg-accent-red/10 enabled:hover:text-accent-red disabled:cursor-not-allowed disabled:opacity-45" onclick={openDeleteDialog} type="button" disabled={isDeleting || !canDeleteSession(selectedSession)} aria-label={isDeleting ? t('actions.deleting') : t('actions.delete_session')} title={t('actions.delete_session')}>
                        <Trash2 size={16} />
                    </button>
                </div>
            {/if}
        </div>
        <div
            class="flex-1 overflow-y-auto scroll-smooth px-6 pt-3 pb-6 max-sm:px-4"
            id="conversationDetail"
            bind:this={conversationDetailElement}
            onscroll={handleConversationDetailScroll}
        >
            {#if currentConversation}
                {@const workspace = sessionWorkspaceDir(selectedSession)}
                {@const provider = currentConversation.source_type}
                {@const command = resumeCommand}
                <div class="@container mx-auto mb-5 max-w-[860px] px-1" bind:this={conversationHeaderElement}>
                    <div class="relative flex min-h-7 flex-wrap items-center gap-x-3 gap-y-1 text-sm text-secondary-foreground">
                        <div class="flex min-w-0 items-center gap-2 @min-[480px]:max-w-[32%] @max-[480px]:flex-1">
                            <span class="inline-flex shrink-0 items-center gap-1.5 font-medium text-foreground">
                                <img class="size-4 object-contain" src={providerIconSrc(provider)} alt={providerDisplayName(provider)} />
                                <span class="@max-[400px]:hidden" aria-hidden="true">{providerDisplayName(provider)}</span>
                            </span>
                            {#if workspace}
                                <span class="text-muted-foreground" aria-hidden="true">/</span>
                                <div class="relative min-w-0">
                                    <button
                                        class="-mx-1.5 flex h-7 max-w-[calc(100%+12px)] cursor-pointer items-center gap-1 rounded-[6px] px-1.5 font-medium transition-colors hover:bg-hover hover:text-foreground aria-expanded:bg-hover"
                                        type="button"
                                        title={workspace}
                                        aria-expanded={isProjectMenuOpen}
                                        onclick={toggleProjectMenu}
                                    >
                                        <span class="truncate">{baseName(workspace) || workspace}</span>
                                        <ChevronDown size={12} />
                                    </button>
                                    {#if isProjectMenuOpen}
                                        <div class="conversation-menu left-0">
                                            <button type="button" onclick={handleProjectPathCopy}>
                                                <Copy size={14} />{t('actions.copy_path')}
                                            </button>
                                            {#if !isWebMode}
                                                <button type="button" onclick={openProjectInExplorer}>
                                                    <FolderOpen size={14} />{fileManagerOpenLabel()}
                                                </button>
                                            {/if}
                                        </div>
                                    {/if}
                                </div>
                            {/if}
                        </div>
                        <div class="flex min-w-0 flex-1 items-center gap-3 @max-[480px]:order-last @max-[480px]:basis-full">
                            <span class="inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap tabular-nums">
                                <Clock size={12} />{currentConversation.timestamp || t('common.na')}
                            </span>
                            {#if showSessionIds}
                                {@const sessionId = selectedSession ? displaySessionId(selectedSession) : currentConversation.session_id}
                                <span class="truncate font-mono text-xs text-muted-foreground select-all" title={sessionId}>{t('common.id')}: {sessionId}</span>
                            {/if}
                        </div>
                        {#if command}
                            <div class="ml-auto flex shrink-0 items-center gap-1.5">
                                <div class="group/command">
                                    <button
                                        class="flex size-7 cursor-pointer items-center justify-center rounded-[6px] transition-colors hover:bg-hover hover:text-foreground"
                                        type="button"
                                        aria-label={t('detail.copy_resume_command')}
                                        aria-describedby="resume-command"
                                        onclick={() => copyText(command, keyMessage('toast.resume_command_copied'))}
                                    >
                                        <Copy size={15} />
                                    </button>
                                    <div id="resume-command" role="tooltip" class="absolute top-full right-0 z-10 hidden max-w-full pt-1 group-hover/command:block group-has-[:focus-visible]/command:block">
                                        <code class="block select-all rounded-[6px] border border-border bg-background px-3 py-2 font-mono text-sm text-foreground shadow-md [overflow-wrap:anywhere]">{command}</code>
                                    </div>
                                </div>
                                {#if defaultTerminal}
                                    {@const current = defaultTerminal}
                                    {@const label = t('detail.resume_in', { app: current.name })}
                                    {#snippet appIcon(target: api.ResumeTarget)}
                                        {#if target.icon}
                                            <img class="size-[18px] object-contain" src={target.icon} alt="" />
                                        {:else}
                                            <Terminal size={16} />
                                        {/if}
                                    {/snippet}
                                    <div class="relative">
                                        <div class="flex h-7 items-center rounded-[6px] bg-[#f2f2f5] text-[#343438] ring-1 ring-inset ring-black/10 light:bg-white">
                                            <button
                                                class="flex h-full w-8 cursor-pointer items-center justify-center rounded-l-[6px] hover:bg-black/5 disabled:cursor-wait disabled:opacity-50"
                                                type="button"
                                                aria-label={label}
                                                title={label}
                                                disabled={isLaunchingTerminal}
                                                onclick={() => openResumeTerminal(current)}
                                            >
                                                {@render appIcon(current)}
                                            </button>
                                            <span class="h-3.5 w-px bg-black/15" aria-hidden="true"></span>
                                            <button
                                                class="flex h-full w-[22px] cursor-pointer items-center justify-center rounded-r-[6px] hover:bg-black/5 aria-expanded:bg-black/10 disabled:cursor-wait"
                                                type="button"
                                                aria-label={t('detail.choose_terminal')}
                                                title={t('detail.choose_terminal')}
                                                aria-expanded={isTerminalMenuOpen}
                                                disabled={isLaunchingTerminal}
                                                onclick={toggleTerminalMenu}
                                            >
                                                <ChevronDown size={12} />
                                            </button>
                                        </div>
                                        {#if isTerminalMenuOpen}
                                            <div class="conversation-menu right-0">
                                                {#each resumeTargets as target (target.id)}
                                                    <button type="button" onclick={() => openResumeTerminal(target, true)}>
                                                        {@render appIcon(target)}
                                                        <span class="flex-1">{target.name}</span>
                                                        {#if current.id === target.id}<Check size={14} />{/if}
                                                    </button>
                                                {/each}
                                            </div>
                                        {/if}
                                    </div>
                                {/if}
                            </div>
                        {/if}
                    </div>
                    {#if provider === 'hermes' && selectedSession?.summary}
                        <p class="mt-1 text-sm text-secondary-foreground [overflow-wrap:anywhere]">{selectedSession.summary}</p>
                    {/if}
                </div>
                <div
                    class="messages-container mx-auto flex w-full max-w-[860px] flex-col gap-2 px-1 pb-8 [&.process-details-hidden>.process-detail]:hidden"
                    class:process-details-hidden={!renderedProcessDetails}
                    bind:this={messagesContainerElement}
                >
                    {#each getMountedConversationBlocks(currentConversation.blocks) as block}
                        {#if Array.isArray(block)}
                            {#key messageTimestampKey(block[0].primary.seqStart)}
                                <ToolCallGroup rows={block} {t} {MarkdownComponent} />
                            {/key}
                        {:else if isCollapsibleBlock(block)}
                            {@const view = getCollapsibleBlockView(block)}
                            {@const BlockIcon = view.icon}
                            <details
                                class={cn(
                                    'message message-collapsible group w-full min-w-0 overflow-hidden rounded-md border border-border bg-background',
                                    block.isError && 'border-accent-red/28',
                                    !isFinalAnswerBlock(block) && 'process-detail',
                                    isBlockSearchMatch(block) && 'search-hit border-accent-yellow ring-2 ring-accent-yellow/18'
                                )}
                            >
                                <summary
                                    class={cn(
                                        'flex h-[35px] cursor-pointer list-none items-center gap-2 bg-muted/75 px-3.5 text-base text-secondary-foreground hover:bg-muted hover:text-foreground group-open:border-b group-open:border-border focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary [&::-webkit-details-marker]:hidden',
                                        isBlockSearchMatch(block) && 'bg-accent-yellow/8'
                                    )}
                                    title={view.label}
                                    onclick={() => toggleMessageTimestamp(block.seqStart)}
                                >
                                    <BlockIcon size={14} class="shrink-0" aria-hidden="true" />
                                    <span class="max-w-[45%] shrink-0 truncate font-medium text-foreground">{view.label}</span>
                                    <span class="min-w-0 flex-1 truncate">{view.preview}</span>
                                    {#if block.isError}
                                        <CircleAlert size={14} class="shrink-0 text-accent-red" aria-label={t('detail.tool_failed')} />
                                    {/if}
                                    <ChevronRight size={13} class="shrink-0 group-open:rotate-90" aria-hidden="true" />
                                </summary>
                                <div class="border-t border-border bg-card px-3.5 py-3">
                                    {#if block.callId}
                                        <div class="text-xs tracking-[0.2px] text-muted-foreground">{t('detail.call_id')}: {block.callId}</div>
                                    {/if}
                                    {#if MarkdownComponent}
                                        <MarkdownComponent content={block.content} class="pt-2" />
                                    {:else}
                                        <pre class="message-content message-raw-content m-0 whitespace-pre-wrap font-mono [overflow-wrap:anywhere] rounded-sm bg-muted/72 p-2">{block.content}</pre>
                                    {/if}
                                    {#if isMessageTimestampVisible(block.seqStart) && block.timestamp}
                                        <div class="mt-2 flex justify-end"><span class="whitespace-nowrap text-2xs text-muted-foreground">{block.timestamp}</span></div>
                                    {/if}
                                </div>
                            </details>
                        {:else}
                            <div
                                class={cn(
                                    'message',
                                    getMessageBlockClass(block),
                                    !isFinalAnswerBlock(block) && 'process-detail',
                                    isBlockSearchMatch(block) && 'search-hit border-accent-yellow ring-2 ring-accent-yellow/18'
                                )}
                                data-progress-anchor={isConversationProgressBlock(block) ? 'true' : undefined}
                                data-progress-key={isConversationProgressBlock(block) ? getConversationProgressKey(block) : undefined}
                                role="button"
                                tabindex="0"
                                onclick={() => toggleMessageTimestamp(block.seqStart)}
                                onkeydown={(event) => {
                                    if (event.target === event.currentTarget && (event.key === 'Enter' || event.key === ' ')) {
                                        event.preventDefault();
                                        toggleMessageTimestamp(block.seqStart);
                                    }
                                }}
                            >
                                {#if block.name}<div class="rounded-full bg-white/45 px-2 py-0.5 text-sm font-semibold text-foreground">{block.name}</div>{/if}
                                {#if MarkdownComponent}
                                    <MarkdownComponent content={block.content} />
                                {:else}
                                    <pre class="message-content message-raw-content m-0 whitespace-pre-wrap font-mono [overflow-wrap:anywhere]">{block.content}</pre>
                                {/if}
                                {#if isMessageTimestampVisible(block.seqStart) && block.timestamp}
                                    <div class="mt-2 flex justify-end"><span class="whitespace-nowrap text-2xs text-muted-foreground">{block.timestamp}</span></div>
                                {/if}
                            </div>
                        {/if}
                    {/each}
                </div>
            {/if}
        </div>
     </div>

      {#if currentView === 'detail' && currentConversation}
        {#if conversationProgressAnchors.length > 0}
            <div
                class="group/nav absolute top-[132px] left-1 z-[1050] min-h-12 w-4 overflow-visible max-md:top-[108px] max-md:min-h-10"
                style={`height: ${getConversationProgressNavHeight(conversationProgressAnchors.length)}`}
                role="group"
                aria-label={t('detail.conversation_progress')}
                onmouseleave={closeConversationProgressPreview}
            >
                <div class="absolute inset-0 flex w-4 flex-col items-stretch justify-between py-1.5">
                    {#each conversationProgressAnchors as anchor}
                        <button
                            class="group relative min-h-1 max-h-3.5 w-4 flex-1 basis-0 cursor-pointer border-0 bg-transparent p-0 opacity-48 shadow-none transition-opacity duration-150 hover:opacity-100 focus-visible:opacity-100 focus-visible:outline-none group-focus-within/nav:opacity-100 group-hover/nav:opacity-100"
                            type="button"
                            data-progress-key={anchor.key}
                            aria-current={anchor.key === activeConversationProgressKey ? 'location' : undefined}
                            aria-label={anchor.label}
                            onmouseenter={() => openConversationProgressPreview(anchor.key)}
                            onfocus={() => focusConversationProgressPreview(anchor.key)}
                            onblur={closeConversationProgressPreview}
                            onclick={() => jumpToConversationProgressAnchor(anchor)}
                        >
                            <span
                                class={cn(
                                    'absolute top-1/2 left-0 h-0.5 w-2 -translate-y-1/2 rounded-full bg-muted-foreground/38 transition-[width,height,background-color] duration-150 group-hover:w-4 group-hover:bg-secondary-foreground/72 group-focus-visible:w-4 group-focus-visible:bg-secondary-foreground/72 max-md:w-1.5 max-md:group-hover:w-2.5',
                                    anchor.key === activeConversationProgressKey && 'h-[3px] w-4 bg-foreground/74 group-hover:bg-foreground/74 max-md:w-3.5'
                                )}
                                aria-hidden="true"
                            ></span>
                            {#if hoveredConversationProgressKey === anchor.key}
                                <span class="pointer-events-none absolute top-1/2 left-6 flex min-h-[38px] w-[min(360px,42vw)] -translate-y-1/2 items-center gap-2 rounded-lg border border-border/76 bg-card/92 py-0 pl-[13px] pr-[11px] text-secondary-foreground shadow-sm backdrop-blur-[10px] max-md:hidden" aria-hidden="true">
                                    <span class="min-w-0 flex-1 truncate text-left text-sm font-medium leading-[1.35]">{anchor.preview}</span>
                                    <Bookmark class="size-4 shrink-0 text-muted-foreground" size={16} />
                                </span>
                            {/if}
                        </button>
                    {/each}
                </div>
            </div>
        {/if}
     {/if}

  <div class={cn('pointer-events-none fixed right-6 bottom-6 z-[2200] max-w-[min(360px,calc(100vw-48px))] transition-[transform,opacity] duration-150', showToast ? 'translate-y-0 opacity-100' : 'translate-y-20 opacity-0')} role="status" aria-live="polite" aria-atomic="true" aria-hidden={!showToast}>
      <div class="flex min-h-[42px] items-center gap-2 rounded-lg bg-chrome-bg px-4 py-3 text-base font-medium text-chrome-text shadow-md">
          {#if toastType === 'syncing'}
              <LoaderCircle class="animate-spin" size={14} />
              <span>{resolveMessage(toastMessage)}</span>
          {:else if toastType === 'error'}
              <CircleAlert size={14} />
              <span>{resolveMessage(toastMessage)}</span>
          {:else}
              <Check size={14} />
              <span>{resolveMessage(toastMessage)}</span>
          {/if}
      </div>
  </div>
</main>

  <button
      class="fixed right-6 bottom-6 z-[1200] inline-flex size-11 cursor-pointer items-center justify-center rounded-full border border-border bg-card p-0 text-foreground shadow-md transition-[background-color,color,border-color,transform] duration-150 hover:-translate-y-px hover:border-accent-blue hover:bg-hover"
      id="openSearchBtn"
      onclick={openSearch}
      type="button"
      aria-keyshortcuts="Meta+K Control+K"
      aria-label={t('search.placeholder')}
      title={t('search.placeholder')}
  >
      <Search size={18} />
  </button>

  {#if isSearchModalOpen}
      <dialog use:showModalDialog id="searchModal" class="chrome-scope search-palette mx-auto mt-[min(9dvh,72px)] w-[min(720px,calc(100vw-40px))] animate-modal overflow-hidden rounded-xl border border-border bg-background p-0 text-foreground shadow-lg backdrop:bg-black/35 light:backdrop:bg-black/20 max-sm:mt-4 max-sm:w-[calc(100vw-24px)]"
              aria-label={t('search.placeholder')} oncancel={closeSearch} onclick={handleModalBackdropClick}>
          <div class="flex max-h-[min(584px,80dvh)] flex-col max-sm:max-h-[calc(100dvh-36px)]">
              <div class="flex h-14 shrink-0 items-center gap-3 px-5 max-sm:px-4">
                  <Search size={19} class="text-secondary-foreground" />
                  <input bind:this={searchInput} id="searchInput" type="text" role="combobox" autocomplete="off" spellcheck="false"
                         class="min-w-0 flex-1 border-none bg-transparent py-2 text-[16px] leading-6 text-foreground caret-accent-blue outline-none placeholder:text-secondary-foreground"
                         placeholder={t('search.placeholder')} aria-label={t('search.placeholder')} aria-autocomplete="list" aria-controls="searchModalResults" aria-expanded={searchRows.length > 0}
                         aria-activedescendant={searchRows.length ? `search-hit-${searchSelection}` : undefined}
                         value={searchQuery} oninput={(event) => { if (!(event instanceof InputEvent && event.isComposing)) updateSearch(event.currentTarget.value); }}
                         oncompositionend={(event) => updateSearch(event.currentTarget.value)} onkeydown={handleSearchKeydown} />
                  {#if searchQuery}
                      <button class="inline-flex size-6 cursor-pointer items-center justify-center rounded-[6px] text-secondary-foreground hover:bg-hover hover:text-foreground" onclick={() => refocusSearch('')} type="button" aria-label={t('search.clear')} title={t('search.clear')}><X size={15} /></button>
                  {/if}
                  <button class="cursor-pointer rounded-[5px] border border-border px-1.5 text-[11px] leading-5 text-secondary-foreground hover:bg-hover hover:text-foreground" onclick={closeSearch} type="button" aria-label={t('actions.close')} title={t('actions.close')}>Esc</button>
              </div>
              <div class="flex shrink-0 flex-wrap items-center justify-between gap-x-3 border-b border-border px-5 max-sm:px-4">
                  <div class="flex gap-5 max-sm:gap-4" role="group" aria-label={t('search.time_range')}>
                      {#each searchRanges as range}
                          <button class="relative h-10 cursor-pointer whitespace-nowrap text-[13px] text-secondary-foreground hover:text-foreground aria-pressed:font-medium aria-pressed:text-foreground aria-pressed:after:absolute aria-pressed:after:inset-x-0 aria-pressed:after:bottom-0 aria-pressed:after:h-0.5 aria-pressed:after:rounded-full aria-pressed:after:bg-primary" aria-pressed={searchTimeRange === range} type="button" onclick={() => { searchTimeRange = range; refocusSearch(); }}>
                              {range === 'all' ? t('search.all') : t('search.last_days', { days: parseInt(range, 10) })}
                          </button>
                      {/each}
                  </div>
                  <div class="flex min-h-10 items-center gap-1">
                      <label class="search-filter">
                          <ArrowDownWideNarrow size={14} />
                          <select aria-label={t('search.sort_by')} value={searchSort} onchange={(event) => { searchSort = event.currentTarget.value as SearchSort; refocusSearch(); }}>
                              <option value="relevance">{t('search.relevance')}</option>
                              <option value="recent">{t('search.recent')}</option>
                          </select>
                          <ChevronDown size={12} />
                      </label>
                      {#if currentProject}
                          <label class="search-filter" title={searchProjectOnly ? currentProject : t('search.all_projects')}>
                              <Folder size={14} />
                              <select aria-label={t('search.scope')} value={searchProjectOnly ? 'current' : 'all'} onchange={(event) => { searchProjectOnly = event.currentTarget.value === 'current'; refocusSearch(); }}>
                                  <option value="all">{t('search.all_projects')}</option>
                                  <option value="current">{t('search.current_project')}</option>
                              </select>
                              <ChevronDown size={12} />
                          </label>
                      {/if}
                  </div>
              </div>
              <div class="min-h-0 overflow-y-auto overscroll-contain px-2 pb-2" id="searchModalResults" role="listbox" aria-label={t('search.placeholder')} aria-busy={searchPending} style:height={searchQuery.trim() && (searchPending || searchRows.length) ? '446px' : undefined}>
                  {#if searchRows.length}
                      <div class="px-3 pt-3 pb-1.5 text-[12px] font-medium text-secondary-foreground" role="presentation">
                          {searchQuery.trim() ? t('common.count.results', { count: searchTotalCount }) : t('search.recent_sessions')}
                      </div>
                      {#each searchRows as result, i}
                          <button id="search-hit-{i}" role="option" aria-selected={searchSelection === i} tabindex="-1" type="button" title={result.title}
                                  class="block w-full cursor-pointer rounded-sm px-3 py-2.5 text-left aria-selected:bg-selection" onpointermove={() => searchSelection = i} onclick={() => handleSearchResultClick(result)}>
                              <span class="flex items-center gap-2.5">
                                  <MessageSquare size={15} class="text-secondary-foreground" />
                                  <span class="min-w-0 flex-1 truncate text-[14px] font-medium leading-5">{result.title}{#if showSessionIds} <span class="font-normal text-secondary-foreground">{formatConversationSessionId(result.display_id)}</span>{/if}</span>
                                  <span class="flex max-w-[46%] items-center gap-2 text-[12px] text-secondary-foreground max-sm:max-w-[36%]">
                                      <span class="truncate" title={result.project}>{getProjectListLabel(result.project)}</span>
                                      <span class="shrink-0 text-right tabular-nums" title={result.date}>{searchRowTime(result)}</span>
                                  </span>
                              </span>
                              {#if result.snippet}
                                  <span class="mt-1 line-clamp-2 pl-[25px] text-[13px] leading-5 text-secondary-foreground [overflow-wrap:anywhere] [&_mark]:rounded-[3px] [&_mark]:bg-accent-yellow/25 [&_mark]:text-foreground">{@html result.snippet}</span>
                              {/if}
                              {#if result.summary}<span class="mt-1 block truncate pl-[25px] text-[12px] text-secondary-foreground" title={result.summary}>{result.summary}</span>{/if}
                          </button>
                      {/each}
                  {:else}
                      <div class="flex h-full min-h-28 items-center justify-center gap-2 text-[13px] text-secondary-foreground" role="presentation">
                          {#if searchPending}<LoaderCircle size={15} class="animate-spin" />{t('search.searching')}
                          {:else if searchQuery.trim()}{t('search.no_results')}
                          {:else}{t('search.type_to_search')}{/if}
                      </div>
                  {/if}
              </div>
              <footer class="flex h-10 shrink-0 items-center justify-between gap-3 border-t border-border bg-muted px-5 text-[12px] text-secondary-foreground max-sm:px-4">
                  <span class="inline-flex min-w-0 items-center gap-1.5"><img src={providerIconSrc(currentSource)} alt="" class="size-4 shrink-0 object-contain" /><span class="truncate">{sourceLabel}</span></span>
                  <span role="status" class="sr-only">{searchPending ? t('search.searching') : searchQuery.trim() ? t('common.count.results', { count: searchTotalCount }) : t('search.recent_sessions')}</span>
                  {#if searchRows.length}
                      <span class="flex items-center gap-1 whitespace-nowrap"><kbd>↑</kbd><kbd>↓</kbd>{t('search.navigate')}<kbd class="ml-3">↵</kbd>{t('search.open')}</span>
                  {/if}
              </footer>
          </div>
      </dialog>
  {/if}

  <div
      class={cn('fixed inset-0 z-[2050] justify-center bg-black/30 p-4 light:bg-black/20 max-sm:p-3', isIndexModalOpen ? 'flex items-center' : 'hidden')}
      role="presentation"
      onclick={handleIndexModalBackdropClick}
  >
      <div bind:this={settingsDialog} class="chrome-scope settings-scope grid h-[min(700px,calc(100dvh-32px))] w-full max-w-[960px] animate-modal grid-cols-[200px_minmax(0,1fr)] grid-rows-[minmax(0,1fr)] overflow-hidden rounded-xl border border-border bg-background text-base text-foreground shadow-lg outline-none max-sm:h-[min(620px,calc(100dvh-24px))] max-sm:grid-cols-1 max-sm:grid-rows-[auto_minmax(0,1fr)]" role="dialog" aria-modal="true" aria-label={t('index.title')} tabindex="-1">
          <aside class="flex min-h-0 flex-col border-r border-border bg-background max-sm:border-r-0 max-sm:border-b">
              <h3 class="flex h-10 shrink-0 items-center px-5 text-[14px] leading-6 font-medium max-sm:hidden">{t('index.title')}</h3>
              <nav class="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2.5 pb-2.5 max-sm:flex-row max-sm:gap-1 max-sm:overflow-x-auto max-sm:overflow-y-hidden max-sm:p-2" aria-label={t('index.title')}>
                  {#each settingsPages as page}
                      <button class={cn('flex h-8 min-w-0 shrink-0 cursor-pointer items-center gap-2.5 rounded-[10px] px-2.5 text-[14px] leading-5 transition-colors max-sm:text-[13px]', page.id === 'about' && 'sm:mt-auto', indexModalTab === page.id ? 'bg-muted font-medium text-foreground' : 'text-foreground hover:bg-muted')} aria-current={indexModalTab === page.id ? 'page' : undefined} type="button" onclick={() => void setIndexModalTab(page.id)}>
                          <span class="inline-flex size-4 items-center justify-center max-sm:hidden"><page.icon size={16} class="stroke-2" /></span>
                          <span class="truncate">{t(page.label)}</span>
                      </button>
                  {/each}
              </nav>
          </aside>
          <div class="flex min-h-0 min-w-0 flex-col overflow-hidden bg-background">
              <header class="flex shrink-0 items-start justify-between gap-3 px-6 pt-6 pb-4 max-sm:px-4 max-sm:pt-4 max-sm:pb-3">
                  <div class="min-w-0">
                      <h4 class="text-[18px] font-semibold leading-6 tracking-[-0.01em]">{settingsHeader.title}</h4>
                      {#if settingsHeader.subtitle}
                          <p class="mt-1 text-xs text-secondary-foreground">{settingsHeader.subtitle}</p>
                      {/if}
                  </div>
                  <button class="inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-[6px] text-secondary-foreground transition-colors hover:bg-muted hover:text-foreground" onclick={closeIndexModal} type="button" aria-label={t('actions.close')} title={t('actions.close')}><X size={15} /></button>
              </header>
          {#if indexModalTab === 'general'}
              {#snippet preference(label: TranslationKey, hint: TranslationKey, checked: boolean, toggle: () => void)}
                  <button class="flex min-h-[58px] w-full cursor-pointer items-center justify-between gap-4 px-4 py-2 text-left transition-colors hover:bg-hover" type="button" role="switch" aria-checked={checked} onclick={toggle}>
                      <span class="flex flex-col gap-0.5"><span class="text-[14px] leading-5">{t(label)}</span><small class="text-xs text-secondary-foreground">{t(hint)}</small></span>
                      <span class={cn('relative h-5 w-[34px] shrink-0 rounded-full transition-colors', checked ? 'bg-primary' : 'bg-foreground/20')} aria-hidden="true"><span class={cn('absolute top-0.5 left-0.5 size-4 rounded-full bg-white shadow-sm transition-transform', checked && 'translate-x-[14px]')}></span></span>
                  </button>
              {/snippet}
              <div class="settings-body">
                  <label class="settings-group flex min-h-11 items-center justify-between gap-4 px-4 py-2 text-[14px]">
                      {t('index.language')}
                      <span class="relative">
                          <select class="h-7 w-28 cursor-pointer appearance-none rounded-[6px] border border-border bg-muted pl-2.5 pr-7 text-[13px] transition-colors hover:border-border-light" value={locale} onchange={(event) => updateLocale(event.currentTarget.value as Locale)}>
                              <option value="zh">{t('index.locale.zh')}</option>
                              <option value="en">{t('index.locale.en')}</option>
                          </select>
                          <ChevronDown size={13} class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-secondary-foreground" />
                      </span>
                  </label>
                  <section>
                      <h5 class="mb-2 text-xs font-medium text-secondary-foreground">{t('index.display')}</h5>
                      <div class="settings-group divide-y divide-border overflow-hidden">
                          <div class="flex min-h-[58px] flex-wrap items-center justify-between gap-x-4 gap-y-2 px-4 py-2">
                              <span id="pane-layout-label" class="text-[14px] leading-5">{t('index.panes')}</span>
                              <div class="grid grid-cols-2 rounded-sm border border-border bg-muted p-0.5" role="radiogroup" aria-labelledby="pane-layout-label">
                                  {#each paneLayouts as layout}
                                      <label class="relative cursor-pointer">
                                          <input class="peer absolute inset-0 size-full cursor-pointer opacity-0" type="radio" name="pane-layout" value={layout} checked={paneLayout === layout} onchange={() => setPaneLayout(layout)} />
                                          <span class="block rounded-[6px] border border-transparent px-3 py-1 text-center text-[13px] leading-5 text-secondary-foreground transition-colors peer-hover:text-foreground peer-checked:border-border peer-checked:bg-background peer-checked:font-medium peer-checked:text-foreground peer-focus-visible:outline-2 peer-focus-visible:-outline-offset-2 peer-focus-visible:outline-primary">{t(`index.panes.${layout}`)}</span>
                                      </label>
                                  {/each}
                              </div>
                          </div>
                          {@render preference('index.compact_paths', 'index.compact_paths_hint', compactProjectPaths, toggleCompactProjectPaths)}
                          {@render preference('index.hide_tool_calls', 'index.hide_tool_calls_hint', hideFunctionCalls, toggleHideFunctionCalls)}
                          {@render preference('index.show_session_ids', 'index.show_session_ids_hint', showSessionIds, toggleShowSessionIds)}
                      </div>
                  </section>
              </div>
          {:else if indexModalTab === 'overview'}
              <div class="settings-body">
                  <section class="settings-group flex flex-col gap-4 p-4">
                      <div class="flex min-w-0 flex-col gap-1">
                          <span class="text-xs leading-[1.45] text-secondary-foreground">{t('index.database')}</span>
                          <span class="text-[14px] leading-[1.45] text-foreground [overflow-wrap:anywhere]">{searchIndexStatus?.dbPath || t('common.unavailable')}</span>
                      </div>
                      <div class="grid grid-cols-4 gap-4 border-t border-border pt-4 max-[540px]:grid-cols-2">
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('index.projects')}</span>
                              <strong class="text-[20px] font-semibold leading-[1.25] tabular-nums text-foreground">{searchIndexStatus?.projectsCount ?? 0}</strong>
                          </div>
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('index.sessions')}</span>
                              <strong class="text-[20px] font-semibold leading-[1.25] tabular-nums text-foreground">{searchIndexStatus?.sessionsCount ?? 0}</strong>
                          </div>
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('index.messages')}</span>
                              <strong class="text-[20px] font-semibold leading-[1.25] tabular-nums text-foreground">{searchIndexStatus?.messagesCount ?? 0}</strong>
                          </div>
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('index.database_size')}</span>
                              <strong class="text-[20px] font-semibold leading-[1.25] tabular-nums text-foreground">{formatBytes(searchIndexStatus?.dbSizeBytes)}</strong>
                          </div>
                      </div>
                  </section>
                  <div class="settings-group flex items-center justify-between gap-4 px-4 py-2.5">
                      <span class="text-[13px] font-medium">{t('index.sync_status')}</span>
                      <span class="text-xs tabular-nums text-secondary-foreground" role="status">{indexSyncText}</span>
                  </div>
                  {#if searchIndexStatus?.sources?.length}
                      <div class="settings-group flex flex-col divide-y divide-border overflow-hidden">
                          {#each groupedIndexSourceStats() as source, index}
                              {#if index === primaryIndexSourceStats().length && otherIndexSourceStats().length > 0}
                                  <button
                                      class="flex h-8 w-full cursor-pointer items-center justify-between gap-2 px-4 text-xs text-secondary-foreground transition-colors duration-150 hover:bg-muted hover:text-foreground"
                                      type="button"
                                      aria-expanded={isOtherIndexSourcesExpanded}
                                      onclick={() => isOtherIndexSourcesExpanded = !isOtherIndexSourcesExpanded}
                                  >
                                      <span>{t('common.other_count', { count: otherIndexSourceStats().length })}</span>
                                      <span class={cn('shrink-0 transition-transform duration-200', isOtherIndexSourcesExpanded && 'rotate-180')} aria-hidden="true"><ChevronDown size={13} /></span>
                                  </button>
                              {/if}
                              {#if index < primaryIndexSourceStats().length || isOtherIndexSourcesExpanded}
                                  <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-0.5 px-4 py-2.5">
                                      <strong class="inline-flex items-center gap-1.5 text-[13px] font-medium"><img class="size-4 object-contain" src={providerIconSrc(source.providerId)} alt="" />{providerDisplayName(source.providerId)}</strong>
                                      <span class="text-xs text-secondary-foreground">{t('common.count.sessions', { count: source.sessionsCount })} · {t('common.count.projects', { count: source.projectsCount })} · {t('common.count.messages', { count: source.messagesCount })}</span>
                                  </div>
                              {/if}
                          {/each}
                      </div>
                  {/if}
                  <div class="flex flex-wrap gap-2">
                      <button class="settings-action" type="button" onclick={() => runSearchIndexAction('refresh')} disabled={isIndexActionRunning}>
                          {t('actions.sync')}
                      </button>
                      <button class="settings-action" type="button" onclick={() => runSearchIndexAction('rebuild')} disabled={isIndexActionRunning}>
                          {t('actions.rebuild')}
                      </button>
                      <button class="settings-action" type="button" onclick={() => void setIndexModalTab('cleanup')}>
                          {t('index.history_cleanup')}
                      </button>
                  </div>
              </div>
          {:else if indexModalTab === 'cleanup'}
              <div class="settings-body !gap-4">
                  {#if cleanupShowingResults}
                      <div class="sticky top-0 z-20 -mx-6 flex flex-wrap items-center justify-between gap-2 border-b border-border bg-background/95 px-6 py-2.5 backdrop-blur max-sm:-mx-4 max-sm:px-4">
                          <button class="settings-action h-8" type="button" onclick={() => void cleanupBackToFilters()}>
                              <ArrowLeft size={13} /> {t('cleanup.back_to_filters')}
                          </button>
                          <span class="text-right text-[11px] leading-[1.45] text-secondary-foreground" title={`${t('cleanup.timezone')}: ${cleanupTimezoneText()}`}>
                              {t('cleanup.range_label')} {cleanupRangeText()}
                          </span>
                      </div>
                  {/if}
                  {#if !cleanupShowingResults}
                      <section class="settings-group divide-y divide-border overflow-hidden">
                          <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-4 py-2">
                              <span class="text-[14px] leading-5">{t('cleanup.time_range')}</span>
                              <div class="grid grid-cols-4 rounded-sm border border-border bg-muted p-0.5" role="group" aria-label={t('cleanup.time_range')}>
                                  {#each cleanupPresets as preset}
                                      <button
                                          class={cn('cursor-pointer rounded-[6px] border border-transparent px-2.5 py-1 text-center text-[13px] leading-5 transition-colors', cleanupPreset === preset ? 'border-border bg-background font-medium text-foreground shadow-[0_1px_1px_rgba(0,0,0,0.04)]' : 'text-secondary-foreground hover:text-foreground')}
                                          type="button"
                                          aria-pressed={cleanupPreset === preset}
                                          onclick={() => { cleanupPreset = preset; cleanupResetPreview(true); }}
                                      >
                                          {t(`cleanup.preset.${preset}`)}
                                      </button>
                                  {/each}
                              </div>
                          </div>
                          {#if cleanupPreset === 'custom'}
                              <div class="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2.5 px-4 py-2.5 max-sm:grid-cols-1">
                                  <div class="flex min-w-0 items-center gap-2 text-[13px]">
                                      <span class="shrink-0 text-secondary-foreground">{t('cleanup.start_date')}</span>
                                      <button
                                          class={cn('flex h-8 min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 rounded-[6px] border border-border bg-muted px-2.5 text-left text-[13px] text-foreground transition-colors hover:border-border-light', cleanupDatePickerField === 'start' && 'border-border-light bg-background')}
                                          type="button"
                                          data-cleanup-date-trigger
                                          aria-haspopup="dialog"
                                          aria-expanded={cleanupDatePickerField === 'start'}
                                          aria-label={`${t('cleanup.start_date')}: ${cleanupStartDate ? cleanupDateDisplay(cleanupStartDate) : t('cleanup.select_date')}`}
                                          onclick={(event) => cleanupOpenDatePicker('start', event.currentTarget)}
                                      >
                                          <span class={cn('truncate tabular-nums', !cleanupStartDate && 'text-secondary-foreground')}>{cleanupStartDate ? cleanupDateDisplay(cleanupStartDate) : t('cleanup.select_date')}</span>
                                          <CalendarDays size={14} class="shrink-0 text-secondary-foreground" aria-hidden="true" />
                                      </button>
                                  </div>
                                  <span class="text-xs text-secondary-foreground max-sm:hidden" aria-hidden="true">→</span>
                                  <div class="flex min-w-0 items-center gap-2 text-[13px]">
                                      <span class="shrink-0 text-secondary-foreground">{t('cleanup.end_date')}</span>
                                      <button
                                          class={cn('flex h-8 min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 rounded-[6px] border border-border bg-muted px-2.5 text-left text-[13px] text-foreground transition-colors hover:border-border-light', cleanupDatePickerField === 'end' && 'border-border-light bg-background')}
                                          type="button"
                                          data-cleanup-date-trigger
                                          aria-haspopup="dialog"
                                          aria-expanded={cleanupDatePickerField === 'end'}
                                          aria-label={`${t('cleanup.end_date')}: ${cleanupEndDate ? cleanupDateDisplay(cleanupEndDate) : t('cleanup.select_date')}`}
                                          onclick={(event) => cleanupOpenDatePicker('end', event.currentTarget)}
                                      >
                                          <span class={cn('truncate tabular-nums', !cleanupEndDate && 'text-secondary-foreground')}>{cleanupEndDate ? cleanupDateDisplay(cleanupEndDate) : t('cleanup.select_date')}</span>
                                          <CalendarDays size={14} class="shrink-0 text-secondary-foreground" aria-hidden="true" />
                                      </button>
                                  </div>
                              </div>
                          {/if}
                      </section>

                      <section>
                          <h5 class="mb-2 px-1 text-xs font-medium text-secondary-foreground">{t('cleanup.scope')}</h5>
                          <div class="settings-group divide-y divide-border overflow-hidden">
                              <details class="group">
                                  <summary class="flex min-h-11 cursor-pointer select-none items-center justify-between gap-3 px-4 py-2 text-[14px] leading-5">
                                      <span>{t('cleanup.providers')}</span>
                                      <span class="inline-flex items-center gap-1 text-xs text-secondary-foreground">
                                          {#if cleanupProviderIds.length === sources.length}
                                              {t('cleanup.all_sources')}
                                          {:else}
                                              {t('cleanup.selected_sources', { count: cleanupProviderIds.length })}
                                          {/if}
                                          <ChevronDown size={13} class="transition-transform group-open:rotate-180" />
                                      </span>
                                  </summary>
                                  <div class="flex max-h-48 flex-wrap gap-1.5 overflow-y-auto overscroll-contain px-4 pb-3">
                                      <button
                                          class={cn('inline-flex h-7 cursor-pointer items-center gap-1 rounded-[6px] border px-2 text-[12px] transition-colors', cleanupProviderIds.length === sources.length ? 'border-border bg-background font-medium text-foreground' : 'border-transparent bg-muted/65 text-secondary-foreground hover:bg-hover hover:text-foreground')}
                                          type="button"
                                          role="checkbox"
                                          aria-checked={cleanupProviderIds.length === sources.length}
                                          onclick={() => { cleanupProviderIds = [...sources]; cleanupResetPreview(true); }}
                                      >
                                          {#if cleanupProviderIds.length === sources.length}<Check size={11} />{/if}
                                          {t('cleanup.all_sources')}
                                      </button>
                                      {#each sources as provider}
                                          {@const selected = cleanupProviderIds.includes(provider)}
                                          <button
                                              class={cn('inline-flex h-7 cursor-pointer items-center gap-1 rounded-[6px] border px-2 text-[12px] transition-colors', selected ? 'border-border bg-background font-medium text-foreground' : 'border-transparent bg-muted/65 text-secondary-foreground hover:bg-hover hover:text-foreground')}
                                              type="button"
                                              role="checkbox"
                                              aria-checked={selected}
                                              onclick={() => cleanupToggleProvider(provider)}
                                          >
                                              {#if selected}<Check size={11} />{/if}
                                              <img class="size-3.5 object-contain" src={providerIconSrc(provider)} alt="" />
                                              {providerDisplayName(provider)}
                                          </button>
                                      {/each}
                                  </div>
                              </details>
                              <details class="group">
                                  <summary class="flex min-h-11 cursor-pointer select-none items-center justify-between gap-3 px-4 py-2 text-[14px] leading-5">
                                      <span>{t('cleanup.projects')}</span>
                                      <span class="inline-flex items-center gap-1 text-xs text-secondary-foreground">
                                          {#if cleanupProjectPaths.length === 0}
                                              {t('cleanup.all_projects')}
                                          {:else}
                                              {t('cleanup.selected_projects', { count: cleanupProjectPaths.length })}
                                          {/if}
                                          <ChevronDown size={13} class="transition-transform group-open:rotate-180" />
                                      </span>
                                  </summary>
                                  <div class="flex max-h-48 flex-wrap gap-1.5 overflow-y-auto overscroll-contain px-4 pb-3">
                                      <button
                                          class={cn('inline-flex h-7 max-w-full cursor-pointer items-center gap-1 rounded-[6px] border px-2 text-[12px] transition-colors', cleanupProjectPaths.length === 0 ? 'border-border bg-background font-medium text-foreground' : 'border-transparent bg-muted/65 text-secondary-foreground hover:bg-hover hover:text-foreground')}
                                          type="button"
                                          role="checkbox"
                                          aria-checked={cleanupProjectPaths.length === 0}
                                          onclick={() => { cleanupProjectPaths = []; cleanupResetPreview(true); }}
                                      >
                                          {#if cleanupProjectPaths.length === 0}<Check size={11} />{/if}
                                          {t('cleanup.all_projects')}
                                      </button>
                                      {#each cleanupProjectOptions as project (project.project)}
                                          {@const selected = cleanupProjectPaths.includes(project.project)}
                                          <button
                                              class={cn('inline-flex h-7 max-w-[220px] cursor-pointer items-center gap-1 truncate rounded-[6px] border px-2 text-[12px] transition-colors', selected ? 'border-border bg-background font-medium text-foreground' : 'border-transparent bg-muted/65 text-secondary-foreground hover:bg-hover hover:text-foreground')}
                                              type="button"
                                              role="checkbox"
                                              aria-checked={selected}
                                              title={project.project}
                                              onclick={() => cleanupToggleProject(project.project)}
                                          >
                                              {#if selected}<Check size={11} class="shrink-0" />{/if}
                                              <span class="truncate">{project.projectName}</span>
                                          </button>
                                      {/each}
                                  </div>
                              </details>
                          </div>
                      </section>

                      <section>
                          <h5 class="mb-2 px-1 text-xs font-medium text-secondary-foreground">{t('cleanup.delete_location')}</h5>
                          <div class="settings-group divide-y divide-border overflow-hidden" role="radiogroup" aria-label={t('cleanup.delete_location')}>
                              <button class="flex min-h-11 w-full cursor-pointer items-center justify-between gap-4 px-4 py-2 text-left transition-colors hover:bg-hover" type="button" role="radio" aria-checked={!cleanupDeleteFiles} onclick={() => { cleanupDeleteFiles = false; cleanupResetPreview(true); }}>
                                  <span class="text-[14px] leading-5">{t('cleanup.index_only')}</span>
                                  <span class={cn('flex size-5 shrink-0 items-center justify-center rounded-full border transition-colors', !cleanupDeleteFiles ? 'border-primary' : 'border-border-light')}>
                                      {#if !cleanupDeleteFiles}<span class="size-2 rounded-full bg-primary"></span>{/if}
                                  </span>
                              </button>
                              <button class="flex min-h-11 w-full cursor-pointer items-center justify-between gap-4 px-4 py-2 text-left transition-colors hover:bg-hover" type="button" role="radio" aria-checked={cleanupDeleteFiles} onclick={() => { cleanupDeleteFiles = true; cleanupResetPreview(true); }}>
                                  <span class="text-[14px] leading-5">{t('cleanup.index_and_files')}</span>
                                  <span class={cn('flex size-5 shrink-0 items-center justify-center rounded-full border transition-colors', cleanupDeleteFiles ? 'border-primary' : 'border-border-light')}>
                                      {#if cleanupDeleteFiles}<span class="size-2 rounded-full bg-primary"></span>{/if}
                                  </span>
                              </button>
                          </div>
                          {#if cleanupDeleteFiles}
                              <p class="px-1 text-[11px] leading-4 text-accent-red">{t('cleanup.delete_files_warning')}</p>
                          {/if}
                      </section>

                      <div class="flex flex-wrap items-center gap-2">
                          <button class="inline-flex h-8 cursor-pointer items-center justify-center gap-1.5 rounded-[6px] bg-foreground px-3 text-[12px] font-medium text-background transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45" type="button" onclick={() => void cleanupRunScan()} disabled={cleanupScanning}>
                              {#if cleanupScanning}<LoaderCircle size={13} class="animate-spin" />{:else}<Search size={13} />{/if}
                              {t(cleanupScanning ? 'cleanup.scanning' : 'cleanup.scan_action')}
                          </button>
                      </div>
                  {/if}
                  {#if cleanupDatePickerField}
                      {@const pickerSelected = cleanupDatePickerField === 'start' ? cleanupStartDate : cleanupEndDate}
                      {@const pickerToday = cleanupServerTodayIso()}
                      <div
                          class="fixed z-[2090] rounded-[10px] border border-border bg-background p-1 shadow-lg"
                          data-cleanup-date-picker
                          role="dialog"
                          aria-modal="false"
                          aria-label={t(cleanupDatePickerField === 'start' ? 'cleanup.start_date' : 'cleanup.end_date')}
                          style:left="{cleanupDatePickerPosition.left}px"
                          style:top="{cleanupDatePickerPosition.top}px"
                          style:width="{cleanupDatePickerPosition.width}px"
                      >
                          <div class="flex items-center justify-between gap-1 px-1 pt-1 pb-1.5">
                              <button class="flex size-7 cursor-pointer items-center justify-center rounded-[6px] text-secondary-foreground transition-colors hover:bg-hover hover:text-foreground" type="button" aria-label={t('cleanup.prev_month')} onclick={() => cleanupShiftCalendarMonth(-1)}>
                                  <ChevronLeft size={15} />
                              </button>
                              <span class="text-[13px] font-medium leading-5">{cleanupCalendarMonthLabel}</span>
                              <button class="flex size-7 cursor-pointer items-center justify-center rounded-[6px] text-secondary-foreground transition-colors hover:bg-hover hover:text-foreground" type="button" aria-label={t('cleanup.next_month')} onclick={() => cleanupShiftCalendarMonth(1)}>
                                  <ChevronRight size={15} />
                              </button>
                          </div>
                          <div class="grid grid-cols-7 px-1 pb-1 text-center text-[11px] leading-4 text-secondary-foreground">
                              {#each cleanupCalendarWeekdays as weekday}
                                  <span>{weekday}</span>
                              {/each}
                          </div>
                          <div class="grid grid-cols-7 gap-0.5 px-1 pb-2">
                              {#each cleanupCalendarDays as day (day.iso)}
                                  {@const isSelected = day.iso === pickerSelected}
                                  {@const isToday = day.iso === pickerToday}
                                  {@const isFuture = day.iso > pickerToday}
                                  <button
                                      class={cn('mx-auto flex size-8 items-center justify-center rounded-[6px] text-[12px] tabular-nums transition-colors', isFuture ? 'cursor-not-allowed text-secondary-foreground/25' : 'cursor-pointer', !isFuture && !day.inMonth && 'text-secondary-foreground/40 hover:bg-hover', !isFuture && day.inMonth && !isSelected && 'text-foreground hover:bg-hover', isSelected && 'bg-primary font-medium text-white', isToday && !isSelected && 'border border-primary/45 text-primary')}
                                      type="button"
                                      data-cleanup-date-day={day.iso}
                                      disabled={isFuture}
                                      aria-pressed={isSelected}
                                      aria-label={cleanupDateDisplay(day.iso)}
                                      onclick={() => cleanupSelectDate(day.iso)}
                                      onkeydown={(event) => cleanupHandleCalendarKeydown(event, day.iso)}
                                  >
                                      {day.day}
                                  </button>
                              {/each}
                          </div>
                          <div class="flex items-center justify-between border-t border-border px-2 pt-2 pb-1">
                              <button class="cursor-pointer rounded-[5px] px-1.5 py-0.5 text-xs text-secondary-foreground transition-colors hover:bg-hover hover:text-foreground" type="button" onclick={cleanupClearPickedDate}>
                                  {t('cleanup.clear_date')}
                              </button>
                              <button class="cursor-pointer rounded-[5px] px-1.5 py-0.5 text-xs text-secondary-foreground transition-colors hover:bg-hover hover:text-foreground" type="button" onclick={() => cleanupSelectDate(pickerToday)}>
                                  {t('cleanup.today')}
                              </button>
                          </div>
                      </div>
                  {/if}
                  {#if cleanupScan?.failedProviders.length}
                      <p class="rounded-[8px] border border-accent-red/25 bg-accent-red/10 px-3 py-2 text-[11px] text-accent-red">{t('cleanup.failed_providers', { providers: cleanupScan.failedProviders.map(providerDisplayName).join(', ') })}</p>
                  {/if}
                  {#if cleanupError}
                      <p class="rounded-[8px] border border-accent-red/25 bg-accent-red/10 px-3 py-2 text-xs text-accent-red" role="alert">{cleanupError}</p>
                  {/if}
                  {#if cleanupResult}
                      <section class="settings-group p-4">
                          <div class="flex items-start gap-3">
                              <span class={cn('flex size-8 shrink-0 items-center justify-center rounded-full', cleanupResult.failedItems > 0 ? 'bg-accent-red/10 text-accent-red' : 'bg-accent-blue/10 text-accent-blue')}>
                                  {#if cleanupResult.failedItems > 0}<CircleAlert size={16} />{:else}<Check size={16} />{/if}
                              </span>
                              <div class="min-w-0 flex-1">
                                  <h5 class="text-[13px] font-medium leading-5">{t('cleanup.result_title')}</h5>
                                  <p class="mt-0.5 text-xs text-secondary-foreground">{t('cleanup.result_summary', { completed: cleanupResult.completedItems, failed: cleanupResult.failedItems, skipped: cleanupResult.skippedItems })}</p>
                              </div>
                          </div>
                          <div class="mt-3 flex flex-col gap-1 border-t border-border pt-3 text-[11px] leading-[1.5] text-secondary-foreground">
                              {#if cleanupResult.deletedDbSessions > 0 || cleanupResult.deletedMessages > 0}
                                  <span>{t('cleanup.result_db', { sessions: cleanupResult.deletedDbSessions, messages: cleanupResult.deletedMessages })}</span>
                              {/if}
                              {#if cleanupResult.deletedFiles > 0}
                                  <span>{t('cleanup.result_files', { files: cleanupResult.deletedFiles, size: formatBytes(cleanupResult.deletedFileBytes) })}</span>
                              {/if}
                              <span>{t('cleanup.result_size', { before: formatBytes(cleanupResult.dbSizeBefore), after: formatBytes(cleanupResult.dbSizeAfter) })}</span>
                              {#if cleanupResult.items.some(item => item.status === 'pending_db')}
                                  <span class="text-accent-red">{t('cleanup.result_pending')}</span>
                              {/if}
                              {#each cleanupResult.items.filter(item => item.error) as item}
                                  <span class="text-accent-red">{item.title || item.sessionId}: {item.error}</span>
                              {/each}
                          </div>
                      </section>
                  {/if}
                  {#if cleanupShowingResults}
                      <section class="settings-group flex flex-wrap items-center justify-between gap-3 px-4 py-2.5">
                          <div class="flex items-center gap-2">
                              <h5 class="text-[13px] font-medium leading-5">{t('cleanup.results_title')}</h5>
                              <span class="text-xs tabular-nums text-secondary-foreground">{cleanupVisibleList().length}</span>
                          </div>
                          <div class="ml-auto flex items-center gap-2">
                              <label class="inline-flex h-8 cursor-pointer items-center gap-1.5 border-r border-border pr-3 text-xs text-secondary-foreground">
                                  <input class="size-3.5 cursor-pointer" type="checkbox" bind:checked={cleanupOnlySelected} />
                                  {t('cleanup.only_selected')}
                              </label>
                              <button class="settings-action min-w-[52px] justify-center" type="button" onclick={cleanupSelectAll}>{t('cleanup.select_all', { count: cleanupBatchSelectableList().length })}</button>
                              <button class="settings-action min-w-[52px] justify-center" type="button" onclick={cleanupClearSelection} disabled={cleanupSelectedList().length === 0}>{t('cleanup.clear_selection')}</button>
                          </div>
                      </section>
                      {#each ['both', 'index_only', 'local_only', 'unconfirmed'] as category}
                          {@const rows = cleanupVisibleList().filter(candidate => candidate.category === category)}
                          {#if rows.length}
                              <div class="flex flex-col gap-1.5">
                                  <div class="flex items-center gap-2 px-1">
                                      <span class="text-[11px] font-medium text-secondary-foreground">{t(cleanupCategoryLabel(category))}</span>
                                      <span class="text-[11px] tabular-nums text-secondary-foreground/70">{rows.length}</span>
                                  </div>
                                  <div class="settings-group overflow-hidden">
                                      {#each rows as candidate (candidate.id)}
                                          {@const selectable = cleanupCanSelect(candidate)}
                                          {@const selected = !!cleanupSelected[candidate.id]}
                                          {@const expanded = !!cleanupExpanded[candidate.id]}
                                          {@const incomplete = selected && candidate.dependencies.some(dep => !cleanupSelected[dep])}
                                          <div class="border-b border-border last:border-b-0">
                                              <div class={cn('flex items-start gap-3 px-4 py-2.5 transition-colors', selected && 'bg-muted/55')}>
                                                  <input class="mt-1 size-4 shrink-0 cursor-pointer disabled:cursor-not-allowed disabled:opacity-35" type="checkbox" checked={selected} disabled={!selectable} onchange={() => cleanupToggleSelection(candidate.id)} aria-label={candidate.title || candidate.sessionId} />
                                                  <span class="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-[5px] bg-muted">
                                                      <img class="size-4 object-contain" src={providerIconSrc(candidate.providerId)} alt="" />
                                                  </span>
                                                  <div class="min-w-0 flex-1">
                                                      <div class="flex min-w-0 items-center gap-1.5">
                                                          <span class="truncate text-[13px] font-medium leading-5 text-foreground">{candidate.title || candidate.sessionId}</span>
                                                          {#if candidate.archived}<span class="shrink-0 rounded-[4px] bg-muted px-1.5 py-0.5 text-[10px] leading-none text-secondary-foreground">{t('cleanup.archived')}</span>{/if}
                                                      </div>
                                                      <div class="mt-0.5 flex min-w-0 flex-wrap items-center gap-x-1 text-[11px] leading-[1.45] text-secondary-foreground">
                                                          <span>{providerDisplayName(candidate.providerId)}</span>
                                                          <span>·</span>
                                                          <span class="max-w-[160px] truncate" title={candidate.project}>{candidate.projectName || t('common.na')}</span>
                                                          <span>·</span>
                                                          <span class="tabular-nums">{cleanupTimeText(candidate.lastActiveAt)}</span>
                                                          {#if candidate.hasLocal && candidate.fileCount > 0}
                                                              <span>·</span>
                                                              <span>{t('cleanup.file_summary', { count: candidate.fileCount, size: formatBytes(candidate.fileSizeBytes) })}</span>
                                                          {/if}
                                                      </div>
                                                      {#if candidate.skipReason || incomplete}
                                                          <div class="mt-1 flex items-start gap-1 text-[11px] leading-[1.45] text-accent-red">
                                                              <CircleAlert size={12} class="mt-0.5 shrink-0" />
                                                              <span>{incomplete ? t('cleanup.dependency_warning') : candidate.skipReason}</span>
                                                          </div>
                                                      {/if}
                                                  </div>
                                                  <button class="flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-[6px] text-secondary-foreground transition-colors hover:bg-hover hover:text-foreground" type="button" aria-label={t('cleanup.details')} aria-expanded={expanded} onclick={() => cleanupToggleExpanded(candidate.id)}>
                                                      <ChevronDown size={15} class={cn('transition-transform duration-150', expanded && 'rotate-180')} />
                                                  </button>
                                              </div>
                                              {#if expanded}
                                                  <div class="ml-[46px] flex flex-col gap-1.5 border-t border-border px-4 py-3 text-[11px] leading-[1.5] text-secondary-foreground">
                                                      <span><span class="text-foreground">{t('common.project')}:</span> {candidate.project || t('common.na')}</span>
                                                      {#if candidate.dependencies.length}
                                                          <span><span class="text-foreground">{t('cleanup.dependencies')}:</span> {candidate.dependencies.join(', ')}</span>
                                                      {/if}
                                                      {#if candidate.files.length}
                                                          <div class="flex flex-col gap-1">
                                                              <span class="text-foreground">{t('cleanup.paths')}</span>
                                                              {#each candidate.files as file}
                                                                  <code class="block break-all rounded-[5px] bg-muted px-2 py-1 font-mono text-[10px] leading-[1.5]">{file.path}</code>
                                                              {/each}
                                                          </div>
                                                      {/if}
                                                      {#if !candidate.fileDeleteSupported && candidate.fileDeleteReason}
                                                          <span class="text-accent-red">{candidate.fileDeleteReason}</span>
                                                      {/if}
                                                  </div>
                                              {/if}
                                          </div>
                                      {/each}
                                  </div>
                              </div>
                          {/if}
                      {/each}
                      {#if !cleanupVisibleList().length}
                          <div class="settings-group flex items-center justify-center px-4 py-8 text-xs text-secondary-foreground">{t('cleanup.no_results')}</div>
                      {/if}
                      {@const totals = cleanupTotals()}
                      <div class="sticky -bottom-6 z-10 -mx-6 -mb-6 mt-auto flex min-h-[58px] items-center justify-between gap-3 border-t border-border bg-background/95 px-6 py-3 backdrop-blur max-sm:-bottom-4 max-sm:-mx-4 max-sm:-mb-4 max-sm:px-4">
                          <div class="min-w-0 flex-1 truncate text-xs text-secondary-foreground">
                              {#if totals.count === 0}
                                  {t('cleanup.none_selected')}
                              {:else if !cleanupDependencyReady()}
                                  <span class="font-medium text-foreground">{t('cleanup.selected_count', { selected: totals.count, total: cleanupSelectableList().length })}</span>
                                  <span class="text-accent-red"> · {t('cleanup.dependency_warning_short')}</span>
                              {:else}
                                  <span class="font-medium text-foreground">{t('cleanup.selected_count', { selected: totals.count, total: cleanupSelectableList().length })}</span>
                              {/if}
                          </div>
                          <button
                              class="inline-flex h-8 shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-[6px] bg-accent-red px-3 text-[12px] font-medium text-background transition-[filter] enabled:hover:brightness-95 disabled:cursor-not-allowed disabled:opacity-45"
                              type="button"
                              disabled={totals.count === 0 || cleanupExecuting || !cleanupDependencyReady() || (cleanupDeleteFiles && cleanupSelectedList().some(c => c.hasLocal && !c.fileDeleteSupported))}
                              onclick={() => { cleanupError = ''; cleanupConfirmOpen = true; }}
                          >
                              <Trash2 size={13} />
                              {t('cleanup.delete_selected')}
                          </button>
                      </div>
                  {/if}
                  {#if cleanupConfirmOpen && cleanupShowingResults}
                      {@const totals = cleanupTotals()}
                      {@const lastCopyCount = cleanupSelectedList().filter(candidate => !candidate.hasLocal).length}
                      <dialog
                          use:showModalDialog
                          class="chrome-scope settings-scope m-auto w-[min(440px,calc(100vw-24px))] max-h-[calc(100dvh-24px)] overflow-y-auto rounded-xl border border-border bg-background p-0 text-base text-foreground shadow-lg backdrop:bg-black/35 light:backdrop:bg-black/20"
                          aria-labelledby="cleanup-confirm-title"
                          oncancel={(event) => {
                              event.preventDefault();
                              if (!cleanupExecuting) cleanupConfirmOpen = false;
                          }}
                          onclick={(event) => {
                              if (event.target === event.currentTarget && !cleanupExecuting) cleanupConfirmOpen = false;
                          }}
                      >
                          <div class="p-4">
                              <div class="flex items-start gap-3">
                                  <span class="flex size-9 shrink-0 items-center justify-center rounded-full bg-accent-red/10 text-accent-red"><Trash2 size={17} /></span>
                                  <div class="min-w-0 flex-1">
                                      <h4 id="cleanup-confirm-title" class="text-[15px] font-semibold leading-6">{t('cleanup.confirm_title')}</h4>
                                      <p class="mt-1 text-xs leading-[1.55] text-secondary-foreground">{t(cleanupDeleteFiles ? 'cleanup.confirm_summary' : 'cleanup.confirm_summary_index', { count: totals.count, sessions: totals.sessions, files: totals.files, size: formatBytes(totals.size) })}</p>
                                  </div>
                              </div>
                              <div class="mt-3 divide-y divide-border rounded-[8px] border border-border bg-muted/35 text-[11px]">
                                  <div class="flex items-start justify-between gap-4 px-3 py-2">
                                      <span class="shrink-0 text-secondary-foreground">{t('cleanup.range_label')}</span>
                                      <span class="text-right text-foreground">{cleanupRangeText()} · {cleanupTimezoneText()}</span>
                                  </div>
                                  <div class="flex items-start justify-between gap-4 px-3 py-2">
                                      <span class="shrink-0 text-secondary-foreground">{t('cleanup.confirm_scope')}</span>
                                      <span class="line-clamp-2 break-words text-right text-foreground">{cleanupSelectedScopeText()}</span>
                                  </div>
                                  <div class="flex items-start justify-between gap-4 px-3 py-2">
                                      <span class="shrink-0 text-secondary-foreground">{t('cleanup.delete_location')}</span>
                                      <span class="text-right text-foreground">{cleanupDeleteFiles ? t('cleanup.index_and_files') : t('cleanup.index_only')}</span>
                                  </div>
                                  <div class="flex items-start justify-between gap-4 px-3 py-2">
                                      <span class="shrink-0 text-secondary-foreground">{t('cleanup.confirm_device')}</span>
                                      <span class="text-right text-foreground">{isWebMode ? t('cleanup.shared_mode') : t('cleanup.confirm_device_desktop')}</span>
                                  </div>
                              </div>
                              {#if cleanupDeleteFiles}
                                  <p class="mt-3 rounded-[8px] border border-accent-red/25 bg-accent-red/10 px-3 py-2 text-[11px] leading-[1.5] text-accent-red">{t('cleanup.confirm_warning')}</p>
                              {:else if lastCopyCount > 0}
                                  <p class="mt-3 rounded-[8px] border border-accent-red/25 bg-accent-red/10 px-3 py-2 text-[11px] leading-[1.5] text-accent-red">{t('cleanup.confirm_last_copy_warning', { count: lastCopyCount })}</p>
                              {/if}
                              <div class="mt-4 flex justify-end gap-2 border-t border-border bg-muted/20 -mx-4 -mb-4 px-4 py-3">
                                  <button class="settings-action h-8 justify-center" type="button" disabled={cleanupExecuting} onclick={() => cleanupConfirmOpen = false}>{t('cleanup.confirm_cancel')}</button>
                                  <button class="inline-flex h-8 cursor-pointer items-center justify-center gap-1.5 rounded-[6px] bg-accent-red px-3 text-[12px] font-medium text-background transition-[filter] enabled:hover:brightness-95 disabled:cursor-not-allowed disabled:opacity-55" type="button" disabled={cleanupExecuting} onclick={() => void cleanupRunExecute()}>
                                      {#if cleanupExecuting}<LoaderCircle size={13} class="animate-spin" />{:else}<Trash2 size={13} />{/if}
                                      {t(cleanupExecuting ? 'cleanup.executing' : 'cleanup.confirm_execute')}
                                  </button>
                              </div>
                          </div>
                      </dialog>
                  {/if}
              </div>
          {:else if indexModalTab === 'providers'}
              {#snippet pathRows(paths: api.ProviderPathInfo[])}
                  <div class="settings-group divide-y divide-border">
                      {#each paths as provider (provider.providerId)}
                          {@const id = provider.providerId}
                          {@const name = providerDisplayName(id)}
                          {@const readable = provider.exists && provider.readable}
                          <div class="px-3.5 py-2.5">
                              <div class="flex items-center gap-2.5">
                                  <img class="size-[18px] shrink-0 object-contain" src={providerIconSrc(id)} alt="" />
                                  <div class="min-w-0 flex-1">
                                      <div class="flex flex-wrap items-center gap-x-2 text-[14px] font-medium leading-5">
                                          {name}
                                          {#if !readable}<span class="inline-flex items-center gap-1 text-xs font-normal text-accent-red"><CircleAlert size={12} />{t('index.path_unavailable')}</span>{/if}
                                      </div>
                                      {#if editingPath?.id !== id}
                                          <div class="mt-0.5 truncate text-xs text-secondary-foreground" title={provider.path}>{provider.path}</div>
                                      {/if}
                                  </div>
                                  <span class="text-xs text-secondary-foreground">{providerPathSourceLabel(provider.source)}</span>
                                  <div class="relative shrink-0">
                                      <button id="path-actions-{id}" class={cn('flex size-7 cursor-pointer items-center justify-center rounded-[6px] text-secondary-foreground hover:bg-hover hover:text-foreground disabled:opacity-50', pathMenu?.id === id && 'bg-muted text-foreground')} type="button" aria-label={t('index.path_actions', { name })} title={t('index.path_actions', { name })} aria-expanded={pathMenu?.id === id} disabled={!!providerPathSaving || !!editingPath} onclick={(event) => void togglePathMenu(event, id)}>
                                          {#if providerPathSaving === id}<LoaderCircle class="animate-spin" size={15} />{:else}<Ellipsis size={17} />{/if}
                                      </button>
                                      {#if pathMenu?.id === id}
                                          <div id="path-actions" class={cn('absolute right-0 z-10 w-max max-w-[72vw] min-w-40 overflow-y-auto rounded-sm border border-border bg-card p-1 shadow-md', pathMenu.above ? 'bottom-[calc(100%+4px)]' : 'top-[calc(100%+4px)]')} style:max-height="{pathMenu.height}px" role="group" aria-label={t('index.path_actions', { name })}>
                                              <button type="button" onclick={() => copyText(provider.path, keyMessage('toast.provider_path_copied'))}><Copy size={14} />{t('actions.copy_path')}</button>
                                              {#if !isWebMode}
                                                  <button type="button" disabled={!provider.exists} onclick={() => void openProviderPath(provider.path)}><FolderOpen size={14} />{fileManagerOpenLabel()}</button>
                                              {/if}
                                              {#if provider.source !== 'env'}
                                                  <button type="button" onclick={() => void editProviderPath(provider)}><Pencil size={14} />{t('actions.edit_path')}</button>
                                                  {#if !isWebMode}
                                                      <button type="button" onclick={() => void chooseProviderDirectory(id)}><FolderSearch size={14} />{t('actions.choose_folder')}</button>
                                                  {/if}
                                              {/if}
                                              {#if provider.source === 'override'}
                                                  <button type="button" onclick={() => void resetProviderPath(id)}><RotateCcw size={14} />{t('actions.reset')}</button>
                                              {/if}
                                          </div>
                                      {/if}
                                  </div>
                              </div>
                              {#if editingPath?.id === id}
                                  <form class="mt-2 flex flex-wrap justify-end gap-2 sm:pl-7" onsubmit={(event) => { event.preventDefault(); void saveProviderPath(id); }}>
                                      <input id="edit-provider-path" class="h-8 min-w-0 flex-1 rounded-[6px] border border-border bg-muted px-2.5 text-[13px] max-sm:basis-full" aria-label={t('index.provider_path')} bind:value={editingPath.path} disabled={!!providerPathSaving} />
                                      <button class="settings-action" type="button" disabled={!!providerPathSaving} onclick={() => void closePathAction(id)}>{t('actions.cancel')}</button>
                                      <button class="settings-action" type="submit" disabled={!!providerPathSaving || !editingPath.path.trim() || editingPath.path.trim() === provider.path}>{t('actions.save')}</button>
                                  </form>
                              {/if}
                          </div>
                      {/each}
                  </div>
              {/snippet}
              <div class="settings-body" bind:this={pathList}>
                  {#if isProviderPathsLoading || !providerPaths.length}
                      <p class="py-8 text-center text-xs text-secondary-foreground">{t(isProviderPathsLoading ? 'index.loading_provider_paths' : 'index.no_provider_paths')}</p>
                  {:else}
                      {#if primaryPaths.length}{@render pathRows(primaryPaths)}{/if}
                      {#if otherPaths.length}
                          <section>
                              <button class="mb-2 flex h-7 cursor-pointer items-center gap-1.5 rounded-[6px] px-1 text-xs font-medium text-secondary-foreground hover:text-foreground" type="button" aria-expanded={isOtherProviderPathsExpanded} onclick={() => { isOtherProviderPathsExpanded = !isOtherProviderPathsExpanded; if (otherPaths.some(p => p.providerId === editingPath?.id)) editingPath = null; }}>
                                  <ChevronRight size={13} class={cn('transition-transform', isOtherProviderPathsExpanded && 'rotate-90')} />{t('common.other_count', { count: otherPaths.length })}
                              </button>
                              {#if isOtherProviderPathsExpanded}{@render pathRows(otherPaths)}{/if}
                          </section>
                      {/if}
                  {/if}
              </div>
          {:else if indexModalTab === 'about'}
              <div class="settings-body">
                  <section class="settings-group flex flex-col gap-4 p-4">
                      <div class="flex items-center gap-3">
                          <img src="./icon.png" alt="" class="size-12 object-contain drop-shadow-[0_1px_3px_rgba(0,0,0,0.22)]" />
                          <div>
                              <h5 class="text-[16px] font-semibold">ACLIV</h5>
                              <span class="text-xs text-secondary-foreground">{t('about.current_version')} · v{appVersionInfo?.version ?? APP_VERSION}</span>
                          </div>
                      </div>
                      <div class="grid grid-cols-3 gap-4 border-t border-border pt-3 max-sm:grid-cols-1">
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('about.runtime')}</span>
                              <strong class="truncate text-[13px] font-medium text-foreground">{appVersionInfo?.runtime ?? (isWebMode ? 'web' : 'desktop')}</strong>
                          </div>
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('about.platform')}</span>
                              <strong class="truncate text-[13px] font-medium text-foreground">{appVersionInfo?.platform ?? document.documentElement.dataset.platform ?? 'unknown'}</strong>
                          </div>
                          <div class="flex min-w-0 flex-col gap-0.5">
                              <span class="text-[11px] leading-[1.4] text-secondary-foreground">{t('about.channel')}</span>
                              <strong class="truncate text-[13px] font-medium text-foreground">{appVersionInfo?.updateChannel ?? (isWebMode ? 'docker-image' : 'desktop-release')}</strong>
                          </div>
                      </div>
                  </section>

                  <section class="settings-group flex flex-col gap-3 p-4">
                      <div class="flex flex-wrap items-center justify-between gap-3">
                          <div class="flex min-w-[180px] flex-1 flex-col gap-0.5">
                              <h4 class="text-[14px] font-medium leading-[1.45] text-foreground">{t('about.updates')}</h4>
                              {#if latestRelease}
                                  <p class="text-xs leading-[1.45] text-secondary-foreground">{t('about.latest_version')}: {latestRelease.tagName}</p>
                              {:else}
                                  <p class="text-xs leading-[1.45] text-secondary-foreground">{isWebMode ? t('about.web_update_hint') : t('about.update_hint')}</p>
                              {/if}
                          </div>
                          <button
                              class="settings-action"
                              type="button"
                              onclick={() => void checkForUpdates()}
                              disabled={updateStatus === 'checking' || updateStatus === 'updating' || updateStatus === 'restarting'}
                          >
                              <RotateCw size={12} class={updateStatus === 'checking' || updateStatus === 'updating' || updateStatus === 'restarting' ? 'animate-spin' : undefined} />
                              {getUpdateButtonLabel()}
                          </button>
                      </div>

                      {#if updateStatus === 'available' && latestRelease}
                          <div class="flex flex-col gap-1.5 rounded-[6px] border border-accent-blue/24 bg-accent-blue/10 p-3">
                              <strong class="text-[13px] font-medium text-foreground">{isWebMode ? t('about.web_update_ready') : t('about.update_available', { version: latestRelease.tagName })}</strong>
                              <p class="text-xs leading-[1.5] text-secondary-foreground">{isWebMode ? t('about.web_update_guidance') : t('about.desktop_update_guidance')}</p>
                              <div class="flex flex-wrap items-center gap-2">
                                  {#if isWebMode}
                                      <button class="settings-action" type="button" onclick={() => void copyWebUpdateCommand()}>
                                          {t('about.copy_update_command')}
                                      </button>
                                  {:else}
                                      <button
                                          class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-[6px] border border-primary bg-primary px-3 text-[12px] leading-none text-primary-foreground transition-colors hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
                                          type="button"
                                          onclick={() => void installDesktopUpdate()}
                                          disabled={!desktopUpdateHandle}
                                      >
                                          {t('about.update_to', { version: latestRelease.tagName })}
                                      </button>
                                  {/if}
                                  <a class="settings-action" href={latestRelease.url} target="_blank" rel="noreferrer">
                                      {t('about.open_release')}
                                  </a>
                              </div>
                          </div>
                      {:else if updateStatus === 'unknown' && webUpdateInfo}
                          <div class="flex flex-col gap-1.5 rounded-[6px] border border-accent-blue/24 bg-accent-blue/10 p-3">
                              <strong class="text-[13px] font-medium text-foreground">{t('about.web_latest_checked')}</strong>
                              <p class="text-xs leading-[1.5] text-secondary-foreground">{t('about.web_update_unknown_guidance')}</p>
                              <div class="flex flex-wrap items-center gap-2">
                                  <button class="settings-action" type="button" onclick={() => void copyWebUpdateCommand()}>
                                      {t('about.copy_update_command')}
                                  </button>
                                  <a class="settings-action" href={webUpdateInfo.releaseUrl} target="_blank" rel="noreferrer">
                                      {t('about.open_release')}
                                  </a>
                              </div>
                          </div>
                      {:else if updateStatus === 'updating' || updateStatus === 'restarting'}
                          <div class="flex flex-col gap-1.5 rounded-[6px] border border-accent-blue/24 bg-accent-blue/10 p-3">
                              <strong class="text-[13px] font-medium text-foreground">{updateStatus === 'restarting' ? t('about.restarting') : t('about.updating')}</strong>
                              {#if getUpdateProgressText()}
                                  <p class="text-xs leading-[1.5] text-secondary-foreground">{getUpdateProgressText()}</p>
                              {/if}
                              {#if updateStatus === 'updating' && updateTotalBytes > 0}
                                  <div class="h-1.5 w-full overflow-hidden rounded-full bg-foreground/10" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={getUpdateProgressPercent()}>
                                      <div class="h-full rounded-full bg-primary transition-[width] duration-200" style={`width: ${getUpdateProgressPercent()}%`}></div>
                                  </div>
                              {/if}
                          </div>
                      {:else if updateStatus === 'current'}
                          <div class="flex flex-col gap-1.5 rounded-[6px] border border-accent-green/26 bg-accent-green/10 p-3">
                              <strong class="text-[13px] font-medium text-foreground">{t('about.up_to_date')}</strong>
                          </div>
                      {:else if updateStatus === 'error'}
                          <div class="flex flex-col gap-1.5 rounded-[6px] border border-accent-red/28 bg-accent-red/10 p-3">
                              <strong class="text-[13px] font-medium text-foreground">{updateErrorStage === 'install' ? t('about.update_failed') : t('about.check_failed')}</strong>
                              {#if updateError}
                                  <p class="text-xs leading-[1.5] text-secondary-foreground">{resolveMessage(updateError)}</p>
                              {/if}
                              <div class="flex flex-wrap items-center gap-2">
                                  {#if updateErrorStage === 'install' && !isWebMode && desktopUpdateHandle}
                                      <button
                                          class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-[6px] border border-primary bg-primary px-3 text-[12px] leading-none text-primary-foreground transition-colors hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
                                          type="button"
                                          onclick={() => void installDesktopUpdate()}
                                      >
                                          {t('about.retry_update')}
                                      </button>
                                  {/if}
                                  <a class="settings-action" href={latestRelease?.url ?? 'https://github.com/occva/acliv/releases/latest'} target="_blank" rel="noreferrer">
                                      {t('about.open_release')}
                                  </a>
                              </div>
                          </div>
                      {/if}
                  </section>
              </div>
          {:else}
              <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden">
                  <div class="grid shrink-0 grid-cols-2 gap-3 px-6 pb-1 max-sm:grid-cols-1 max-sm:px-4">
                      <div class="flex flex-row items-center gap-2 whitespace-nowrap text-xs text-secondary-foreground max-sm:w-full">
                          <span class="shrink-0">{t('common.provider')}</span>
                          <div class="relative min-w-0 flex-1 max-sm:w-full max-sm:flex-none max-sm:basis-auto">
                              <button
                                  class={cn('flex h-8 w-full cursor-pointer items-center justify-between gap-2 rounded-[6px] border border-border bg-muted px-2.5 text-left text-[13px] text-foreground transition-colors duration-150 hover:bg-hover', isIndexProviderDropdownOpen && 'border-accent-blue ring-2 ring-accent-blue/15')}
                                  type="button"
                                  onclick={toggleIndexProviderDropdown}
                                  aria-expanded={isIndexProviderDropdownOpen}
                              >
                                  <span class="min-w-0 flex-1 truncate">{indexProviderFilterLabel()}</span>
                                  <span class={cn('shrink-0 transition-transform duration-200', isIndexProviderDropdownOpen && 'rotate-180')}><ChevronDown size={13} /></span>
                              </button>
                              <div class="absolute inset-x-0 top-[calc(100%+4px)] z-[140] max-h-[216px] overflow-y-auto overscroll-contain rounded-lg border border-border bg-card p-1 shadow-md" hidden={!isIndexProviderDropdownOpen}>
                                  <button
                                      class={cn('block h-8 w-full cursor-pointer truncate rounded-[6px] px-2.5 text-left text-[13px] transition-colors duration-150', indexLibraryProviderFilter === 'all' ? 'bg-selection font-medium text-foreground' : 'bg-transparent text-foreground hover:bg-muted')}
                                      type="button"
                                      onclick={(event) => void chooseIndexProviderFilter('all', event)}
                                  >
                                      {t('index.all_providers')}
                                  </button>
                                  {#each indexedProviderOptions() as source}
                                      <button
                                          class={cn('block h-8 w-full cursor-pointer truncate rounded-[6px] px-2.5 text-left text-[13px] transition-colors duration-150', indexLibraryProviderFilter === source ? 'bg-selection font-medium text-foreground' : 'bg-transparent text-foreground hover:bg-muted')}
                                          type="button"
                                          onclick={(event) => void chooseIndexProviderFilter(source, event)}
                                      >
                                          {providerDisplayName(source)}
                                      </button>
                                  {/each}
                              </div>
                          </div>
                      </div>
                      <div class="flex flex-row items-center gap-2 whitespace-nowrap text-xs text-secondary-foreground max-sm:w-full">
                          <span class="shrink-0">{t('common.project')}</span>
                          <div class="relative min-w-0 flex-1 max-sm:w-full max-sm:flex-none max-sm:basis-auto">
                              <button
                                  class={cn('flex h-8 w-full cursor-pointer items-center justify-between gap-2 rounded-[6px] border border-border bg-muted px-2.5 text-left text-[13px] text-foreground transition-colors duration-150 hover:bg-hover', isIndexProjectDropdownOpen && 'border-accent-blue ring-2 ring-accent-blue/15')}
                                  type="button"
                                  onclick={toggleIndexProjectDropdown}
                                  aria-expanded={isIndexProjectDropdownOpen}
                              >
                                  <span class="min-w-0 flex-1 truncate">{indexProjectFilterLabel()}</span>
                                  <span class={cn('shrink-0 transition-transform duration-200', isIndexProjectDropdownOpen && 'rotate-180')}><ChevronDown size={13} /></span>
                              </button>
                              <div class="absolute inset-x-0 top-[calc(100%+4px)] z-[140] max-h-[216px] overflow-y-auto overscroll-contain rounded-lg border border-border bg-card p-1 shadow-md" hidden={!isIndexProjectDropdownOpen}>
                                  <button
                                      class={cn('block h-8 w-full cursor-pointer truncate rounded-[6px] px-2.5 text-left text-[13px] transition-colors duration-150', indexLibraryProjectFilter === 'all' ? 'bg-selection font-medium text-foreground' : 'bg-transparent text-foreground hover:bg-muted')}
                                      type="button"
                                      onclick={(event) => void chooseIndexProjectFilter('all', event)}
                                  >
                                      {t('index.all_projects')}
                                  </button>
                                  {#each indexProjectOptions as project}
                                      <button
                                          class={cn('block h-8 w-full cursor-pointer truncate rounded-[6px] px-2.5 text-left text-[13px] transition-colors duration-150', indexLibraryProjectFilter === project.project ? 'bg-selection font-medium text-foreground' : 'bg-transparent text-foreground hover:bg-muted')}
                                          type="button"
                                          title={project.project}
                                          onclick={(event) => void chooseIndexProjectFilter(project.project, event)}
                                      >
                                          {indexProjectOptionLabel(project)}
                                      </button>
                                  {/each}
                              </div>
                          </div>
                      </div>
                  </div>

                  <div class="flex min-h-0 flex-1 flex-col divide-y divide-border overflow-y-auto overscroll-contain px-6 pb-1 max-sm:px-4">
                      {#if isIndexLibraryLoading}
                          <div class="col-span-full rounded-lg border border-dashed border-border bg-card px-4 py-8 text-center text-xs text-secondary-foreground">{t('index.loading_sessions')}</div>
                      {:else if indexLibraryItems.length === 0}
                          <div class="col-span-full rounded-lg border border-dashed border-border bg-card px-4 py-8 text-center text-xs text-secondary-foreground">{t('index.no_sessions')}</div>
                      {:else}
                          {#each indexLibraryItems as item}
                              <button class="flex w-full shrink-0 cursor-pointer flex-col gap-1.5 px-2 py-3 text-left text-inherit transition-colors hover:bg-hover" type="button" onclick={() => handleIndexSessionClick(item)}>
                                  <div class="flex items-center justify-between gap-2 max-sm:flex-col max-sm:items-start">
                                      <strong class="min-w-0 truncate text-[13px] font-medium leading-[1.4] text-foreground">{indexedSessionTitle(item)}</strong>
                                      <span class="inline-flex shrink-0 items-center gap-1.5 text-xs text-secondary-foreground"><img class="size-3.5 object-contain" src={providerIconSrc(item.providerId)} alt="" />{providerDisplayName(item.providerId)}</span>
                                  </div>
                                  <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-secondary-foreground">
                                      <span class="inline-flex min-w-0 max-w-full items-center gap-1.5" title={item.project}><Folder size={12} /><span class="truncate">{item.projectName || baseName(item.project) || item.project}</span></span>
                                      {#if item.providerId === 'hermes' && item.summary}<span class="max-w-full truncate" title={item.summary}>{item.summary}</span>{/if}
                                      <span class="inline-flex max-w-full items-center gap-1.5 whitespace-nowrap"><MessageSquare size={12} /> {t('common.count.messages', { count: item.messageCount })}</span>
                                      <span class="inline-flex max-w-full items-center gap-1.5 whitespace-nowrap"><Clock size={12} /> {formatTimestamp(item.lastActiveAt ?? item.createdAt)}</span>
                                  </div>
                                  {#if item.model}
                                      <div class="flex flex-wrap items-center gap-2 text-[11px] text-secondary-foreground">
                                          <span>{t('common.model')}: {item.model}</span>
                                      </div>
                                  {/if}
                              </button>
                          {/each}
                      {/if}
                  </div>

                  <div class="flex shrink-0 items-center justify-between gap-3 border-t border-border px-6 pt-2.5 pb-4 max-sm:px-4">
                      <span class="text-xs text-secondary-foreground">{indexPaginationText}</span>
                      <div class="flex items-center gap-1.5">
                          <button
                              class="inline-flex size-7 cursor-pointer items-center justify-center rounded-[6px] border border-border bg-muted p-0 text-foreground transition-colors duration-150 enabled:hover:bg-hover disabled:cursor-not-allowed disabled:opacity-40"
                              type="button"
                              title={t('actions.previous')}
                              aria-label={t('actions.previous')}
                              onclick={() => void changeIndexLibraryPage(indexLibraryPage - 1)}
                              disabled={isIndexLibraryLoading || indexLibraryPage <= 1}
                          >
                              <ChevronLeft size={14} />
                          </button>
                          <button
                              class="inline-flex size-7 cursor-pointer items-center justify-center rounded-[6px] border border-border bg-muted p-0 text-foreground transition-colors duration-150 enabled:hover:bg-hover disabled:cursor-not-allowed disabled:opacity-40"
                              type="button"
                              title={t('actions.next')}
                              aria-label={t('actions.next')}
                              onclick={() => void changeIndexLibraryPage(indexLibraryPage + 1)}
                              disabled={isIndexLibraryLoading || indexLibraryPage >= indexLibraryPageCount}
                          >
                              <ChevronRight size={14} />
                          </button>
                      </div>
                  </div>
              </div>
          {/if}
          </div>
      </div>
  </div>

  {#if deleteTarget}
      {@const title = sessionTitle(deleteTarget)}
      {@const provider = deleteTarget.providerId}
      {@const workspace = sessionWorkspaceDir(deleteTarget)}
      <dialog
          use:showModalDialog
          class="chrome-scope settings-scope m-auto max-h-[calc(100dvh-24px)] w-[min(420px,calc(100vw-24px))] animate-modal overflow-y-auto rounded-xl border border-border bg-background p-0 text-base text-foreground shadow-lg backdrop:bg-black/35 light:backdrop:bg-black/20"
          aria-labelledby="delete-heading"
          aria-describedby="delete-message delete-session"
          oncancel={(event) => { event.preventDefault(); closeDeleteDialog(); }}
          onclick={(event) => event.target === event.currentTarget && closeDeleteDialog()}
      >
          <div class="p-5">
              <h3 id="delete-heading" class="text-[16px] font-semibold leading-6">{t('detail.delete_confirm_title')}</h3>
              <p id="delete-message" class="mt-1.5 leading-5 text-secondary-foreground">{t('detail.delete_confirm_body')}</p>
              <div id="delete-session" class="mt-4 rounded-sm border border-border bg-sidebar px-3 py-2.5">
                  <div class="line-clamp-3 font-medium leading-5 [overflow-wrap:anywhere]" {title}>{title}</div>
                  <div class="mt-1.5 flex items-center gap-1.5 text-sm text-secondary-foreground">
                      <img class="size-3.5 shrink-0 object-contain" src={providerIconSrc(provider)} alt="" />
                      <span class="shrink-0">{providerDisplayName(provider)}</span>
                      {#if workspace}
                          <span class="text-muted-foreground" aria-hidden="true">/</span>
                          <span class="truncate" title={workspace}>{baseName(workspace) || workspace}</span>
                      {/if}
                  </div>
                  {#if showSessionIds}
                      <p class="mt-1 select-all font-mono text-xs text-secondary-foreground [overflow-wrap:anywhere]">{t('common.id')}: {displaySessionId(deleteTarget)}</p>
                  {/if}
              </div>
              <div class="mt-5 flex flex-wrap justify-end gap-2">
                  <button class="settings-action min-w-16 justify-center" onclick={closeDeleteDialog} type="button" disabled={isDeleting}>
                      {t('actions.cancel')}
                  </button>
                  <button class="inline-flex h-8 cursor-pointer items-center justify-center gap-1.5 rounded-[6px] bg-accent-red px-3 text-sm font-medium text-background transition-[filter] enabled:hover:brightness-95 enabled:active:brightness-90 disabled:cursor-not-allowed disabled:opacity-60" onclick={confirmDeleteSession} type="button" disabled={isDeleting}>
                      {#if isDeleting}
                          <LoaderCircle size={14} class="animate-spin" />{t('actions.deleting')}
                      {:else}
                          <Trash2 size={14} />{t('actions.delete_session')}
                      {/if}
                  </button>
              </div>
          </div>
      </dialog>
  {/if}
</div>
{/if}
