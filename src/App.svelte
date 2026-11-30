<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import * as api from './lib/api';
  import type { UpdateHandle, UpdateInfo } from './lib/updater';
  import { checkForUpdate, relaunchApp } from './lib/updater';
  import {
    getInitialLocale,
    setLocale as persistLocale,
    translate,
    type Locale,
    type TranslationKey,
    type TranslationParams,
  } from './lib/i18n';

  // --- Icons from Legacy app.js ---
  const ICONS = {
    project: `<path d="M1.75 1A1.75 1.75 0 0 0 0 2.75v10.5C0 14.216.784 15 1.75 15h12.5A1.75 1.75 0 0 0 16 13.25v-8.5A1.75 1.75 0 0 0 14.25 3H7.5a.25.25 0 0 1-.2-.1l-.9-1.2C6.07 1.22 5.55 1 5 1H1.75Z"/>`,
    conversation: `<path fill-rule="evenodd" d="M1.75 2.5a.75.75 0 0 0 0 1.5h10.5a.75.75 0 0 0 0-1.5H1.75Zm0 5a.75.75 0 0 0 0 1.5h6a.75.75 0 0 0 0-1.5h-6ZM.5 15.5l3-3h10.75a1.75 1.75 0 0 0 1.75-1.75v-9A1.75 1.75 0 0 0 14.25 0H1.75A1.75 1.75 0 0 0 0 1.75v13.75Z"/>`,
    message: `<path fill-rule="evenodd" d="M0 3.75C0 2.784.784 2 1.75 2h12.5c.966 0 1.75.784 1.75 1.75v8.5A1.75 1.75 0 0 1 14.25 14H1.75A1.75 1.75 0 0 1 0 12.25v-8.5Zm1.75-.25a.25.25 0 0 0-.25.25v8.5c0 .138.112.25.25.25h12.5a.25.25 0 0 0 .25-.25v-8.5a.25.25 0 0 0-.25-.25H1.75ZM3.5 6.25a.75.75 0 0 1 .75-.75h7a.75.75 0 0 1 0 1.5h-7a.75.75 0 0 1-.75-.75Zm.75 2.25a.75.75 0 0 0 0 1.5h4a.75.75 0 0 0 0-1.5h-4Z"/>`,
    error: `<path fill-rule="evenodd" d="M8.22 1.754a.25.25 0 0 0-.44 0L1.698 13.132a.25.25 0 0 0 .22.368h12.164a.25.25 0 0 0 .22-.368L7.78 1.754ZM10.5 1.5a1.75 1.75 0 0 0-3 0L1.418 12.875A1.75 1.75 0 0 0 2.918 15h10.164a1.75 1.75 0 0 0 1.5-2.125L8.78 1.754ZM9 10.25a.75.75 0 0 1-1.5 0v-2.5a.75.75 0 0 1 1.5 0v2.5Zm-.75 3.25a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z"/>`,
    clock: `<path fill-rule="evenodd" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1ZM2.5 8a5.5 5.5 0 1 1 11 0A5.5 5.5 0 0 1 2.5 8Zm6.25-2.75a.75.75 0 0 0-1.5 0V8c0 .2.08.39.22.53l1.75 1.75a.75.75 0 1 0 1.06-1.06L8.75 7.69V5.25Z"/>`,
    copy: `<path d="M6 5.75A1.75 1.75 0 0 1 7.75 4h6.5A1.75 1.75 0 0 1 16 5.75v7.5A1.75 1.75 0 0 1 14.25 15h-6.5A1.75 1.75 0 0 1 6 13.25z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/><path d="M3.75 12H3.5A1.5 1.5 0 0 1 2 10.5v-7A1.5 1.5 0 0 1 3.5 2h6A1.5 1.5 0 0 1 11 3.5v.25" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>`,
    terminal: `<path fill-rule="evenodd" d="M1.75 2A1.75 1.75 0 0 0 0 3.75v8.5C0 13.216.784 14 1.75 14h12.5A1.75 1.75 0 0 0 16 12.25v-8.5A1.75 1.75 0 0 0 14.25 2H1.75Zm0 1.5a.25.25 0 0 0-.25.25v8.5c0 .138.112.25.25.25h12.5a.25.25 0 0 0 .25-.25v-8.5a.25.25 0 0 0-.25-.25H1.75Zm2.72 2.22a.75.75 0 0 1 1.06 0l1.75 1.75a.75.75 0 0 1 0 1.06L5.53 10.28a.75.75 0 1 1-1.06-1.06L5.69 8 4.47 6.78a.75.75 0 0 1 0-1.06ZM8 9.25a.75.75 0 0 1 .75-.75h2.75a.75.75 0 0 1 0 1.5H8.75A.75.75 0 0 1 8 9.25Z"/>`,
    folderOutline: `<g transform="scale(0.015625)"><path d="M919.68 949.12H103.68a96 96 0 0 1-96-96V167.04a96 96 0 0 1 96-96H384a95.36 95.36 0 0 1 72.96 33.92l56.32 64a33.28 33.28 0 0 0 24.32 10.88h378.88a96 96 0 0 1 96.64 96v576a96 96 0 0 1-93.44 97.28zM103.68 135.04a32 32 0 0 0-32 32v686.08a32 32 0 0 0 32 32h816a32.64 32.64 0 0 0 32-32v-576a32 32 0 0 0-32-32H540.8a99.2 99.2 0 0 1-74.24-33.28l-56.32-64a33.92 33.92 0 0 0-26.24-12.8z" fill="currentColor"></path><path d="M945.28 374.4H78.08a32 32 0 1 1 0-64h867.2a32 32 0 0 1 0 64z" fill="currentColor"></path></g>`,
    folderOpen: `<path d="M1.75 1A1.75 1.75 0 0 0 0 2.75v8.5C0 12.216.784 13 1.75 13h8.518a1.75 1.75 0 0 0 1.626-1.102l1.757-4.393A1.75 1.75 0 0 0 12.026 5H7.5a.25.25 0 0 1-.2-.1l-.9-1.2A1.75 1.75 0 0 0 5 3H1.75a.25.25 0 0 1-.25-.25v0A.25.25 0 0 1 1.75 2.5H5a.25.25 0 0 1 .2.1l.9 1.2A1.75 1.75 0 0 0 7.5 4h4.526a3.25 3.25 0 0 1 3.019 4.458l-1.757 4.394A3.25 3.25 0 0 1 10.268 15H1.75A1.75 1.75 0 0 1 0 13.25v-10.5A1.75 1.75 0 0 1 1.75 1Z"/>`,
    trash: `<path d="M10.3094 2.25002H13.6908C13.9072 2.24988 14.0957 2.24976 14.2737 2.27819C14.977 2.39049 15.5856 2.82915 15.9146 3.46084C15.9978 3.62073 16.0573 3.79961 16.1256 4.00494L16.2373 4.33984C16.2562 4.39653 16.2616 4.41258 16.2661 4.42522C16.4413 4.90933 16.8953 5.23659 17.4099 5.24964C17.4235 5.24998 17.44 5.25004 17.5001 5.25004H20.5001C20.9143 5.25004 21.2501 5.58582 21.2501 6.00004C21.2501 6.41425 20.9143 6.75004 20.5001 6.75004H3.5C3.08579 6.75004 2.75 6.41425 2.75 6.00004C2.75 5.58582 3.08579 5.25004 3.5 5.25004H6.50008C6.56013 5.25004 6.5767 5.24998 6.59023 5.24964C7.10488 5.23659 7.55891 4.90936 7.73402 4.42524C7.73863 4.41251 7.74392 4.39681 7.76291 4.33984L7.87452 4.00496C7.94281 3.79964 8.00233 3.62073 8.08559 3.46084C8.41453 2.82915 9.02313 2.39049 9.72643 2.27819C9.90445 2.24976 10.093 2.24988 10.3094 2.25002ZM9.00815 5.25004C9.05966 5.14902 9.10531 5.04404 9.14458 4.93548C9.1565 4.90251 9.1682 4.86742 9.18322 4.82234L9.28302 4.52292C9.37419 4.24941 9.39519 4.19363 9.41601 4.15364C9.52566 3.94307 9.72853 3.79686 9.96296 3.75942C10.0075 3.75231 10.067 3.75004 10.3553 3.75004H13.6448C13.9331 3.75004 13.9927 3.75231 14.0372 3.75942C14.2716 3.79686 14.4745 3.94307 14.5842 4.15364C14.605 4.19363 14.626 4.2494 14.7171 4.52292L14.8169 4.82216L14.8556 4.9355C14.8949 5.04405 14.9405 5.14902 14.992 5.25004H9.00815Z" fill-rule="evenodd"/><path d="M5.91509 8.45015C5.88754 8.03685 5.53016 7.72415 5.11686 7.7517C4.70357 7.77925 4.39086 8.13663 4.41841 8.54993L4.88186 15.5017C4.96736 16.7844 5.03642 17.8205 5.19839 18.6336C5.36679 19.4789 5.65321 20.185 6.2448 20.7385C6.8364 21.2919 7.55995 21.5308 8.4146 21.6425C9.23662 21.7501 10.275 21.7501 11.5606 21.75H12.4395C13.7251 21.7501 14.7635 21.7501 15.5856 21.6425C16.4402 21.5308 17.1638 21.2919 17.7554 20.7385C18.347 20.185 18.6334 19.4789 18.8018 18.6336C18.9638 17.8206 19.0328 16.7844 19.1183 15.5017L19.5818 8.54993C19.6093 8.13663 19.2966 7.77925 18.8833 7.7517C18.47 7.72415 18.1126 8.03685 18.0851 8.45015L17.6251 15.3493C17.5353 16.6971 17.4713 17.6349 17.3307 18.3406C17.1943 19.025 17.004 19.3873 16.7306 19.6431C16.4572 19.8989 16.083 20.0647 15.391 20.1552C14.6776 20.2485 13.7376 20.25 12.3868 20.25H11.6134C10.2626 20.25 9.32255 20.2485 8.60915 20.1552C7.91715 20.0647 7.54299 19.8989 7.26958 19.6431C6.99617 19.3873 6.80583 19.025 6.66948 18.3406C6.52892 17.6349 6.46489 16.6971 6.37503 15.3493L5.91509 8.45015Z"/><path d="M9.42546 10.2538C9.83762 10.2125 10.2052 10.5133 10.2464 10.9254L10.7464 15.9254C10.7876 16.3376 10.4869 16.7051 10.0747 16.7463C9.66256 16.7875 9.29503 16.4868 9.25381 16.0747L8.75381 11.0747C8.7126 10.6625 9.01331 10.295 9.42546 10.2538Z"/><path d="M14.5747 10.2538C14.9869 10.295 15.2876 10.6625 15.2464 11.0747L14.7464 16.0747C14.7052 16.4868 14.3376 16.7875 13.9255 16.7463C13.5133 16.7051 13.2126 16.3376 13.2538 15.9254L13.7538 10.9254C13.795 10.5133 14.1626 10.2125 14.5747 10.2538Z"/>`,
    back: `<path fill-rule="evenodd" d="M11.9426 1.25h.1148c2.3084 0 4.1174 0 5.5289.18975 1.4447.19424 2.5848.59958 3.4796 1.49439.8948.89481 1.3001 2.03483 1.4944 3.47957C22.75 7.82519 22.75 9.63423 22.75 11.9426v.1148c0 2.3084 0 4.1174-.1897 5.5289-.1943 1.4447-.5996 2.5848-1.4944 3.4796-.8948.8948-2.0349 1.3001-3.4796 1.4944C16.1748 22.75 14.3658 22.75 12.0574 22.75h-.1148c-2.30837 0-4.11741 0-5.52889-.1897-1.44474-.1943-2.58476-.5996-3.47957-1.4944-.89481-.8948-1.30015-2.0349-1.49439-3.4796C1.24998 16.1748 1.25 14.3658 1.25 12.0574v-.1148c-.00001-2.30837-.00002-4.11741.18975-5.52889.19424-1.44474.59958-2.58476 1.49439-3.47957.89481-.89481 2.03483-1.30015 3.47957-1.49439C7.82519 1.24998 9.63423 1.25 11.9426 1.25ZM6.61358 2.92637c-1.27841.17188-2.04913.49877-2.61878 1.06843-.56966.56965-.89655 1.34037-1.06843 2.61878C2.75159 7.91356 2.75 9.62177 2.75 12c0 2.3782.00159 4.0864.17637 5.3864.17188 1.2784.49877 2.0491 1.06843 2.6188.56965.5697 1.34037.8966 2.61878 1.0684C7.91356 21.2484 9.62177 21.25 12 21.25c2.3782 0 4.0864-.0016 5.3864-.1764 1.2784-.1718 2.0491-.4987 2.6188-1.0684.5697-.5697.8966-1.3404 1.0684-2.6188.1748-1.3.1764-3.0082.1764-5.3864 0-2.37823-.0016-4.08644-.1764-5.38642-.1718-1.27841-.4987-2.04913-1.0684-2.61878-.5697-.56966-1.3404-.89655-2.6188-1.06843C16.0864 2.75159 14.3782 2.75 12 2.75c-2.37823 0-4.08644.00159-5.38642.17637ZM11.5303 8.46967c.2929.29289.2929.76777 0 1.06066L9.81066 11.25H16c.4142 0 .75.3358.75.75s-.3358.75-.75.75H9.81066l1.71964 1.7197c.2929.2929.2929.7677 0 1.0606-.2929.2929-.7677.2929-1.06063 0l-3-3c-.29289-.2929-.29289-.7677 0-1.0606l3-3c.29293-.29289.76773-.29289 1.06063 0Z"/>`,
    close: `<path d="M18.4765 4.46976c.2929-.29283.7677-.29287 1.0606 0 .2927.29289.2927.7677 0 1.06055L13.0634 12.003l6.4668 6.4668c.2927.2928.2928.7677 0 1.0605-.2928.2929-.7676.2928-1.0605 0l-6.4668-6.4668-6.46585 6.4668c-.29285.2928-.76766.2927-1.06054 0-.29288-.2929-.29284-.7676 0-1.0605L10.9423 12.003 4.46967 5.53031c-.29289-.29289-.29289-.76765 0-1.06055.2929-.29283.76767-.29287 1.06055 0L12.0029 10.9424l6.4736-6.47264Z"/>`,
    search: `<circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="m10.5 10.5 4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/>`,
    empty_box: `<path d="M1.75 1h12.5c.966 0 1.75.784 1.75 1.75v10.5A1.75 1.75 0 0 1 14.25 15H1.75A1.75 1.75 0 0 1 0 13.25V2.75C0 1.784.784 1 1.75 1ZM1.5 2.75v10.5c0 .138.112.25.25.25h12.5a.25.25 0 0 0 .25-.25V2.75a.25.25 0 0 0-.25-.25H1.75a.25.25 0 0 0-.25.25ZM8 4a.75.75 0 0 1 .75.75v3.5a.75.75 0 0 1-1.5 0v-3.5A.75.75 0 0 1 8 4Zm0 8a1 1 0 1 1 0-2 1 1 0 0 1 0 2Z"/>`,
    database: `<path d="M9.7 1.5h-3.4l-.5 2.1a6.8 6.8 0 0 0-1.4.8l-2-.7-1.7 3 1.6 1.5a7 7 0 0 0 0 1.6L.7 11.3l1.7 3 2-.7c.4.3.9.6 1.4.8l.5 2.1h3.4l.5-2.1c.5-.2 1-.5 1.4-.8l2 .7 1.7-3-1.6-1.5a7 7 0 0 0 0-1.6l1.6-1.5-1.7-3-2 .7c-.4-.3-.9-.6-1.4-.8L9.7 1.5ZM8 11.2a2.4 2.4 0 1 1 0-4.8 2.4 2.4 0 0 1 0 4.8Z"/>`,
    refresh: `<path fill-rule="evenodd" d="M8 2.25a5.75 5.75 0 1 0 5.527 7.344.75.75 0 0 1 1.444.402A7.25 7.25 0 1 1 13.11 3.57v-1.32a.75.75 0 0 1 1.5 0v3.5a.75.75 0 0 1-.75.75h-3.5a.75.75 0 0 1 0-1.5h1.717A5.715 5.715 0 0 0 8 2.25Z"/>`,
    info: `<path fill-rule="evenodd" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1ZM2.5 8a5.5 5.5 0 1 1 11 0A5.5 5.5 0 0 1 2.5 8ZM8 6.75a.75.75 0 0 1 .75.75v3a.75.75 0 0 1-1.5 0v-3A.75.75 0 0 1 8 6.75ZM8 5.5a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z"/>`,
    dropdown_arrow: `<svg viewBox="0 0 16 16" width="16" height="16" fill="currentColor"><path d="M12.78 6.22a.75.75 0 0 1 0 1.06l-4.25 4.25a.75.75 0 0 1-1.06 0L3.22 7.28a.75.75 0 0 1 1.06-1.06L8 9.94l3.72-3.72a.75.75 0 0 1 1.06 0Z"></path></svg>`
  };

  function getIcon(name: keyof typeof ICONS, size = 14) {
    const viewBox = name === 'trash' || name === 'back' || name === 'close' ? '0 0 24 24' : '0 0 16 16';
    return `<svg width="${size}" height="${size}" viewBox="${viewBox}" fill="currentColor" shape-rendering="geometricPrecision">${ICONS[name]}</svg>`;
  }

  // ---- 本地类型（与旧 api.ts 同构，模板字段名不变）----
  interface SessionMeta {
    providerId: string; sessionId: string; title?: string; summary?: string;
    projectDir?: string | null; cwd?: string | null; model?: string | null;
    createdAt?: number; lastActiveAt?: number; sourcePath?: string; resumeCommand?: string;
  }
  interface ProjectInfo { name: string; conversation_count: number; latest_date: string; }
  interface ConvSummary {
    session_id: string; project_path: string; source_type: string;
    title: string; timestamp: string; message_count: number; date: string;
  }
  interface Stats { projects_count: number; conversations_count: number; messages_count: number; }
  interface SearchResultLocal {
    project: string;
    source_type: string;
    session_id: string;
    title: string;
    date: string;
    snippet?: string;
    match_role?: string;
    match_seq?: number;
    search_query?: string;
    sort_ts?: number;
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
  interface MessageBlock {
      role: string;
      kind: string;
      name?: string;
      callId?: string;
      content: string;
      timestamp?: string;
      seqStart: number;
      seqEnd: number;
      blocks?: MessageBlock[];
      runCount?: number;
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
      count?: number;
      total?: number;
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
  type SearchTimeRange = 'all' | '7d' | '30d' | '90d';
  type SearchSort = 'relevance' | 'recent';
  type IndexModalTab = 'overview' | 'sessions' | 'providers' | 'about';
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
  const PROJECT_LIST_PATH_MODE_STORAGE_KEY = 'acliv:project-list-path-mode';
  const SESSION_ID_VISIBILITY_STORAGE_KEY = 'acliv:show-session-ids';
  const PROCESS_DETAILS_STORAGE_KEY = 'acliv:show-process-details';
  const SIDEBAR_WIDTH_STORAGE_KEY = 'acliv:sidebar-width';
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
  const GEMINI_GROUP = 'Gemini Sessions';
  const isWebMode = api.isWebMode();
  const isMacDesktop = !isWebMode
      && typeof document !== 'undefined'
      && document.documentElement.dataset.platform === 'macos';
  const PROVIDER_GROUPS: Record<string, string> = {
    gemini: GEMINI_GROUP,
    codex: 'Codex Sessions',
    openclaw: 'OpenClaw Sessions',
    opencode: 'OpenCode Sessions',
    claude: 'Claude Sessions',
    pi: 'Pi Sessions',
    omp: 'OMP Sessions',
    dsh: 'DSH Sessions',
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
      projectDir: indexed.project,
      cwd: indexed.cwd ?? indexed.project,
      model: indexed.model,
      createdAt: indexed.createdAt,
      lastActiveAt: indexed.lastActiveAt,
      sourcePath: indexed.sourcePath,
      resumeCommand: indexed.resumeCommand,
    };
  }

  // SessionMeta[] → ConvSummary[]（按 source + projectDir 过滤）
  function buildConversations(sessions: SessionMeta[], source: string, project: string): ConvSummary[] {
    return sessions
      .filter(s => s.providerId === source && sessionDir(s) === project)
      .map(s => ({
        session_id: s.sessionId, project_path: s.projectDir ?? '',
        source_type: s.providerId, title: sessionTitle(s),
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
          source_type: session.providerId,
          title: sessionTitle(session),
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
  const sources = ['claude', 'codex', 'gemini', 'openclaw', 'opencode', 'pi', 'omp', 'dsh'];
  let currentSource = $state(getStoredSource() ?? sources[0]);

  // UI State
  let currentView = $state('list');
  let isSearchModalOpen = $state(false);
  let isIndexModalOpen = $state(false);
  let indexModalTab = $state<IndexModalTab>('overview');
  let searchQuery = $state('');
  let searchResults = $state<SearchResultLocal[]>([]);
  let searchIndexReady = $state(false);
  let searchIndexBootstrapping = $state(false);
  let searchIndexStatus = $state<api.SearchIndexStatus | null>(null);
  let providerPaths = $state<api.ProviderPathInfo[]>([]);
  let providerPathDrafts = $state<Record<string, string>>({});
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
  let hideFunctionCalls = $state(false);
  const initialShowProcessDetails = localStorage.getItem(PROCESS_DETAILS_STORAGE_KEY) !== 'hidden';
  let showProcessDetails = $state(initialShowProcessDetails);
  let renderedProcessDetails = $state(initialShowProcessDetails);
  let hasMountedProcessDetails = $state(initialShowProcessDetails);
  let compactProjectPaths = $state(localStorage.getItem(PROJECT_LIST_PATH_MODE_STORAGE_KEY) !== 'full');
  let showSessionIds = $state(localStorage.getItem(SESSION_ID_VISIBILITY_STORAGE_KEY) !== 'hidden');
  let isSourceDropdownOpen = $state(false);
  let theme = $state(localStorage.getItem('theme') || 'dark');
  let sidebarWidth = $state(getStoredSidebarWidth());
  let isSidebarResizing = $state(false);
  let sidebarResizeStartX = 0;
  let sidebarResizeStartWidth = SIDEBAR_DEFAULT_WIDTH;
  let isLoading = $state(false);
  let isRefreshing = $state(false);
  let isDeleting = $state(false);
  let isIndexActionRunning = $state(false);
  let searchIndexSyncInfo = $state<{
      phase: string;
      message?: UiMessage;
      count: number;
      total: number;
  } | null>(null);
  let showToast = $state(false);
  let toastType = $state<'syncing' | 'success' | 'error'>('syncing');
  let toastMessage = $state<UiMessage>(keyMessage('toast.history_updated'));
  let MarkdownComponent = $state<MarkdownComponentType | null>(null);
  let deleteTarget = $state<SessionMeta | null>(null);
  let isProjectMenuOpen = $state(false);
  let isTerminalMenuOpen = $state(false);
  let isConversationRefreshing = $state(false);
  let appVersionInfo = $state<api.AppVersionInfo | null>(null);
  let latestRelease = $state<api.LatestReleaseInfo | null>(null);
  let webUpdateInfo = $state<api.AppUpdateCheckInfo | null>(null);
  let desktopUpdateInfo = $state<UpdateInfo | null>(null);
  let desktopUpdateHandle = $state<UpdateHandle | null>(null);
  let updateDownloadedBytes = $state(0);
  let updateTotalBytes = $state(0);
  let updateStatus = $state<UpdateStatus>('idle');
  let updateError = $state<UiMessage | null>(null);
  let authInitialized = $state(!isWebMode);
  let isAuthenticated = $state(!isWebMode);
  let showAuthCheckingCard = $state(false);
  let loginUsername = $state('admin');
  let loginPassword = $state('');
  let loginError = $state<UiMessage | null>(null);
  let isLoggingIn = $state(false);

  // Timers
  let autoRefreshInterval: any;
  let searchTimer: any;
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

    const pathname = decodeURIComponent(window.location.pathname || '/');
    const segments = pathname.split('/').filter(Boolean);
    if (segments.length !== 1) return null;

    return segments[0]?.trim() || null;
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
      if (payload.phase === 'refreshing') {
        searchIndexSyncInfo = {
          phase: 'refreshing',
          message: keyMessage('index.sync_message.refreshing'),
          count: payload.count ?? 0,
          total: payload.total ?? 0,
        };
        return;
      }

      if (payload.phase === 'error') {
        searchIndexSyncInfo = null;
        toastType = 'error';
        toastMessage = payload.message ? textMessage(payload.message) : keyMessage('toast.index_refresh_failed');
        showToast = true;
        setTimeout(() => {
          showToast = false;
        }, 3000);
        return;
      }

      if (payload.phase === 'scanning' || payload.phase === 'syncing') {
        searchIndexSyncInfo = {
          phase: payload.phase,
          message: syncPhaseMessage(payload.phase) ?? (payload.message ? textMessage(payload.message) : undefined),
          count: payload.count ?? 0,
          total: payload.total ?? 0,
        };
        return;
      }

      if (payload.phase !== 'updated') return;

      searchIndexSyncInfo = {
        phase: 'done',
        message: keyMessage('toast.index_current'),
        count: payload.count ?? 0,
        total: payload.total ?? 0,
      };
      if (payload.status) {
        searchIndexStatus = payload.status;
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
      providerPathDrafts = Object.fromEntries(
        paths.map(item => [item.providerId, item.path]),
      );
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

  function matchesSearchFilters(session: SessionMeta, query: string, source = currentSource): boolean {
    if (session.providerId !== source) return false;
    if (searchProjectOnly && currentProject && sessionDir(session) !== currentProject) return false;

    const sinceTs = getSearchSinceTs(searchTimeRange);
    const activeTs = session.lastActiveAt ?? session.createdAt ?? 0;
    if (sinceTs !== null && activeTs < sinceTs) return false;

    const needle = query.toLowerCase();
    return [session.sessionId, session.title, session.summary, session.projectDir]
      .some(field => field?.toLowerCase().includes(needle));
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
    if (uniqueSources.some(source => !source.sourcePath.toLowerCase().endsWith('.jsonl'))) {
      const sessions = await loadSessionInventory(searchIndexReady);
      applyLoadedSessions(sessions);
      return true;
    }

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

  async function runSearchIndexAction(kind: 'refresh' | 'rebuild') {
    if (isIndexActionRunning) return;

    isIndexActionRunning = true;
    searchIndexSyncInfo = {
      phase: kind === 'refresh' ? 'syncing' : 'scanning',
      message: kind === 'refresh' ? keyMessage('toast.refreshing_index') : keyMessage('toast.rebuilding_index'),
      count: 0,
      total: 0,
    };
    toastType = 'syncing';
    toastMessage = kind === 'refresh' ? keyMessage('toast.refreshing_index') : keyMessage('toast.rebuilding_index');
    showToast = true;

    try {
      if (kind === 'refresh') {
        const result = await api.refreshSearchIndex();
        searchIndexReady = result.indexedSessions > 0;
      } else {
        const result = await api.rebuildSearchIndex();
        searchIndexReady = result.indexedSessions > 0;
      }

        await refreshSearchIndexStatus();
        const sessions = await loadSessionInventory(searchIndexReady);
        applyLoadedSessions(sessions);
        if (isIndexModalOpen && indexModalTab === 'sessions') {
          await refreshIndexLibrary(false, true);
        }
        if (currentProject) scheduleMessageCountWarmup(currentProject);

      toastType = 'success';
      toastMessage = kind === 'refresh' ? keyMessage('toast.index_refreshed') : keyMessage('toast.index_rebuilt');
      searchIndexSyncInfo = {
        phase: 'done',
        message: kind === 'refresh' ? keyMessage('toast.index_refreshed') : keyMessage('toast.index_rebuilt'),
        count: searchIndexStatus?.sessionsCount ?? 0,
        total: searchIndexStatus?.sessionsCount ?? 0,
      };
    } catch (e) {
      console.error(`Failed to ${kind} search index:`, e);
      searchIndexSyncInfo = null;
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

  function updateProviderPathDraft(providerId: string, path: string) {
    providerPathDrafts = {
      ...providerPathDrafts,
      [providerId]: path,
    };
  }

  async function saveProviderPath(providerId: string) {
    if (providerPathSaving) return;
    const path = providerPathDrafts[providerId]?.trim() ?? '';
    if (!path) {
      showFeedback(keyMessage('toast.provider_path_required'), 'error');
      return;
    }

    providerPathSaving = providerId;
    try {
      await api.setProviderPath(providerId, path);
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
      updateProviderPathDraft(providerId, selected);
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
    if (watcherReloadTimer) clearTimeout(watcherReloadTimer);
    watcherReloadTimer = setTimeout(() => {
      void flushWatcherReload();
    }, 1800);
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

  function currentIndexProviderFilter(): string | null {
    return indexLibraryProviderFilter === 'all' ? null : indexLibraryProviderFilter;
  }

  function currentIndexProjectFilter(): string | null {
    return indexLibraryProjectFilter === 'all' ? null : indexLibraryProjectFilter;
  }

  async function refreshIndexProjects() {
    try {
      indexProjectOptions = await api.listIndexedProjects(currentIndexProviderFilter());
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
                  const result = await api.refreshSearchIndex();
                  searchIndexReady = result.indexedSessions > 0;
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
      if (!session?.sourcePath) return false;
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
    currentProject = name;
    conversations = buildConversations(allSessions, currentSource, name);
    if (clearRoute) {
      goToConversationList('replace');
    } else {
      currentView = 'list';
      activeSearchMatch = null;
    }
    scheduleMessageCountWarmup(name);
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

  function terminalOpenedMessage(kind: api.TerminalKind): UiMessage {
      if (kind === 'cmd') return keyMessage('toast.opened_in_cmd');
      if (kind === 'powershell') return keyMessage('toast.opened_in_powershell');
      if (kind === 'iterm') return keyMessage('toast.opened_in_iterm');
      if (kind === 'ghostty') return keyMessage('toast.opened_in_ghostty');
      return keyMessage('toast.opened_in_terminal');
  }

  async function openResumeTerminal(kind: api.TerminalKind, event?: MouseEvent) {
      event?.stopPropagation();
      const target = currentConversation
          ? getSessionById(currentConversation.session_id, currentConversation.source_type)
          : null;
      if (!target?.resumeCommand) return;

      if (isWebMode) {
          await copyText(target.resumeCommand, keyMessage('toast.resume_command_copied'));
          return;
      }

      try {
          if (kind === 'powershell') {
              try {
                  await navigator.clipboard.writeText(target.resumeCommand);
              } catch (copyError) {
                  console.error('Copy failed before launching PowerShell:', copyError);
              }
          }
          await api.launchTerminal(target.resumeCommand, target.cwd ?? target.projectDir, kind);
          isTerminalMenuOpen = false;
          showFeedback(terminalOpenedMessage(kind), 'success');
      } catch (e) {
          console.error('Launch terminal failed:', e);
          showFeedback(keyMessage('toast.launch_terminal_failed'), 'error');
      }
  }

  function toggleTerminalMenu(event: MouseEvent) {
      event.stopPropagation();
      isTerminalMenuOpen = !isTerminalMenuOpen;
  }

  function toggleProjectMenu(event: MouseEvent) {
      event.stopPropagation();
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
          && current.role.toLowerCase() === (next.role || '').toLowerCase();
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

  function buildToolGroupBlock(toolBlocks: MessageBlock[]): MessageBlock {
      const runBlocks = toolBlocks.filter(block => block.kind === 'function_call' || block.kind === 'tool_use');

      return {
          role: 'assistant',
          kind: 'tool_group',
          content: '',
          timestamp: toolBlocks[toolBlocks.length - 1]?.timestamp || toolBlocks[0]?.timestamp,
          seqStart: toolBlocks[0]?.seqStart ?? 0,
          seqEnd: toolBlocks[toolBlocks.length - 1]?.seqEnd ?? toolBlocks[0]?.seqStart ?? 0,
          blocks: toolBlocks,
          runCount: runBlocks.length || toolBlocks.length,
          model: toolBlocks.find(block => block.model)?.model,
          isError: toolBlocks.some(block => block.isError),
          truncated: toolBlocks.some(block => block.truncated),
      };
  }

  function groupToolCallBlocks(blocks: MessageBlock[]): MessageBlock[] {
      const grouped: MessageBlock[] = [];

      for (let index = 0; index < blocks.length; index += 1) {
          const current = blocks[index];
          if (!isFunctionCallLikeBlock(current)) {
              grouped.push(current);
              continue;
          }

          const toolBlocks = [current];
          while (index + 1 < blocks.length && isFunctionCallLikeBlock(blocks[index + 1])) {
              toolBlocks.push(blocks[index + 1]);
              index += 1;
          }

          grouped.push(buildToolGroupBlock(toolBlocks));
      }

      return grouped;
  }

  function transformConversation(conv: ConversationLike | null) {
      if (!conv) return null;
      const messages = conv.messages || [];
      return { ...conv, blocks: buildMessageBlocks(messages) };
  }
  function isFunctionCallLikeBlock(block: MessageBlock): boolean {
      const kind = (block.kind || '').trim().toLowerCase();
      return kind === 'function_call'
          || kind === 'function_call_output'
          || kind === 'tool_use'
          || kind === 'tool_result';
  }
  function isFinalAnswerBlock(block: MessageBlock): boolean {
      if (block.kind !== 'message' || isInstructionContextBlock(block)) return false;
      const role = block.role.toLowerCase();
      return role === 'user' || role === 'human' || role === 'assistant';
  }

  function getMountedConversationBlocks(blocks: MessageBlock[]): MessageBlock[] {
      if (!hasMountedProcessDetails) {
          return blocks.filter(isFinalAnswerBlock);
      }

      if (hideFunctionCalls) {
          return blocks.filter(block => !isFunctionCallLikeBlock(block));
      }

      return groupToolCallBlocks(blocks);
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


  function getMessageBlockClass(block: MessageBlock): string {
      let base: string;
      if (isInstructionContextBlock(block)) base = 'instruction-message';
      else if (block.kind === 'tool_group') base = 'tool-group-message';
      else if (block.kind === 'function_call' || block.kind === 'tool_use') base = 'tool-call-message';
      else if (block.kind === 'function_call_output' || block.kind === 'tool_result') base = 'tool-result-message';
      else {
          const role = block.role.toLowerCase();
          if (role === 'assistant') base = 'assistant-message';
          else if (role === 'developer') base = 'developer-message';
          else if (role === 'human' || role === 'user') base = 'user-message';
          else base = 'tool-result-message';
      }
      return block.isError ? `${base} tool-error-message` : base;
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

  function isToolGroupBlock(block: MessageBlock): boolean {
      return block.kind === 'tool_group';
  }

  function isRawTextBlock(block: MessageBlock): boolean {
      const kind = (block.kind || '').trim().toLowerCase();
      return kind === 'function_call'
          || kind === 'function_call_output'
          || kind === 'tool_use'
          || kind === 'tool_result';
  }

  function getToolGroupSummary(block: MessageBlock): string {
      const runCount = block.runCount ?? block.blocks?.length ?? 0;
      return t('detail.command_runs', { count: runCount });
  }

  function getToolGroupChildren(block: MessageBlock): MessageBlock[] {
      return block.blocks ?? [];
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
      const matchRole = searchMatch?.match_role?.toLowerCase();
      const canHighlight = (matchRole === 'assistant' || matchRole === 'user' || matchRole === 'human')
          && searchMatch?.match_seq !== undefined;
      activeSearchMatch = canHighlight
          ? {
              session_id: target.sessionId,
              source_type: target.providerId,
              role: matchRole === 'assistant' ? 'assistant' : 'user',
              seq: searchMatch!.match_seq!,
              query: searchMatch.search_query ?? searchQuery,
          }
          : null;
      isProjectMenuOpen = false;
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
          const raw = await api.getSessionMessages(currentTarget.providerId, currentTarget.sourcePath);
          const latestMessages: ConversationMessage[] = raw.map((msg, index) => ({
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
  function buildMetadataSearchResults(query: string, source = currentSource): SearchResultLocal[] {
      const results = allSessions
        .filter(s => matchesSearchFilters(s, query, source))
        .map(s => ({
          project: sessionDir(s),
          source_type: s.providerId,
          session_id: s.sessionId,
          title: sessionTitle(s),
          date: formatTimestamp(s.lastActiveAt ?? s.createdAt),
          sort_ts: s.lastActiveAt ?? s.createdAt ?? 0,
        }))
        .sort((a, b) => searchSort === 'recent'
          ? (b.sort_ts ?? 0) - (a.sort_ts ?? 0)
          : 0);

      searchTotalCount = results.length;
      return results.slice(0, 50) as any;
  }

  async function bootstrapSearchIndex() {
      if (searchIndexBootstrapping) return;
      searchIndexBootstrapping = true;
      try {
          const status = await api.getSearchIndexStatus();
          searchIndexReady = status.ready && status.sessionsCount > 0;
          if (searchIndexReady) {
              const changes = await api.hasSearchIndexChanges();
              if (changes.changed) {
                  const result = await api.refreshSearchIndex();
                  searchIndexReady = result.indexedSessions > 0;
              }
          } else {
              const result = await api.rebuildSearchIndex();
              searchIndexReady = result.indexedSessions > 0;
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
                  title: hit.sessionTitle,
                  date: formatTimestamp(hit.messageTimestamp ?? hit.lastActiveAt),
                  snippet: hit.snippet,
                  match_role: hit.messageRole === 'assistant' ? 'assistant' : 'user',
                  match_seq: hit.seq,
                  search_query: query,
                  sort_ts: hit.messageTimestamp ?? hit.lastActiveAt ?? 0,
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

  async function handleSearchInput() {
      const query = searchQuery.trim();
      if (!query) {
          searchRequestToken++;
          if (searchTimer) clearTimeout(searchTimer);
          searchResults = [];
          searchTotalCount = 0;
          return;
      }
      if (searchTimer) clearTimeout(searchTimer);
      const token = ++searchRequestToken;
      const source = currentSource;
      searchTimer = setTimeout(() => {
          void performSearch(query, source, token);
      }, 180);
  }

  function openSearch() {
      isIndexModalOpen = false;
      isSearchModalOpen = true;
      setTimeout(() => document.getElementById('searchInput')?.focus(), 50);
  }

  function closeSearch() {
      isSearchModalOpen = false;
      searchQuery = '';
      searchResults = [];
      searchTimeRange = 'all';
      searchSort = 'relevance';
      searchProjectOnly = false;
      searchTotalCount = 0;
  }

  async function openIndexModal() {
      closeSearch();
      indexModalTab = 'overview';
      isIndexModalOpen = true;
      isOtherIndexSourcesExpanded = false;
      isOtherProviderPathsExpanded = false;
      await Promise.all([refreshSearchIndexStatus(), refreshProviderPaths()]);
  }

  function closeIndexModal() {
      isIndexModalOpen = false;
      isIndexProviderDropdownOpen = false;
      isIndexProjectDropdownOpen = false;
  }

  function getUpdateButtonLabel(): string {
      if (updateStatus === 'checking') return t('about.checking');
      if (updateStatus === 'updating') return t('about.updating');
      if (updateStatus === 'restarting') return t('about.restarting');
      if (!isWebMode && updateStatus === 'available' && desktopUpdateInfo) {
          return t('about.update_to', { version: `v${desktopUpdateInfo.availableVersion}` });
      }
      return t('about.check_updates');
  }

  function getUpdateProgressText(): string {
      if (updateTotalBytes <= 0 || updateStatus !== 'updating') return '';
      const percent = Math.min(100, Math.round((updateDownloadedBytes / updateTotalBytes) * 100));
      return t('about.update_progress', { percent });
  }

  async function checkForUpdates() {
      if (updateStatus === 'checking' || updateStatus === 'updating' || updateStatus === 'restarting') return;
      if (!isWebMode && updateStatus === 'available' && desktopUpdateHandle) {
          await installDesktopUpdate();
          return;
      }

      updateStatus = 'checking';
      updateError = null;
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
              desktopUpdateInfo = result.info;
              desktopUpdateHandle = result.update;
              latestRelease = {
                  version: result.info.availableVersion,
                  tagName: `v${result.info.availableVersion}`,
                  url: `https://github.com/occva/acliv/releases/tag/v${result.info.availableVersion}`,
                  publishedAt: result.info.pubDate,
              };
              updateStatus = 'available';
          } else {
              desktopUpdateInfo = null;
              desktopUpdateHandle = null;
              updateStatus = 'current';
              showFeedback(keyMessage('about.up_to_date'), 'success');
          }
      } catch (e) {
          console.error('Check update failed:', e);
          updateStatus = 'error';
          updateError = uiMessageFromError(e);
          showFeedback(keyMessage('about.check_failed'), 'error');
      }
  }

  async function installDesktopUpdate() {
      if (!desktopUpdateHandle) return;

      updateStatus = 'updating';
      updateError = null;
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
          showFeedback(keyMessage('about.update_failed'), 'error');
      }
  }

  async function copyWebUpdateCommand() {
      await copyText(
          webUpdateInfo?.updateCommand ?? 'docker pull ghcr.io/occva/acliv:latest && docker compose up -d',
          keyMessage('toast.update_command_copied'),
      );
  }

  async function setIndexModalTab(tab: IndexModalTab) {
      indexModalTab = tab;
      if (tab === 'sessions') {
          await refreshIndexLibrary(false, true);
      } else if (tab === 'providers') {
          isOtherProviderPathsExpanded = false;
          await refreshProviderPaths();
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

  function setSearchTimeRange(range: SearchTimeRange) {
      searchTimeRange = range;
      if (searchQuery.trim()) void handleSearchInput();
  }

  function setSearchSort(sort: SearchSort) {
      searchSort = sort;
      if (searchQuery.trim()) void handleSearchInput();
  }

  function setSearchProjectOnly(projectOnly: boolean) {
      searchProjectOnly = projectOnly;
      if (searchQuery.trim()) void handleSearchInput();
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

  function closeEscapeTarget(options: { allowNavigation?: boolean } = {}): boolean {
      const allowNavigation = options.allowNavigation ?? true;
      if (isSearchModalOpen) {
          closeSearch();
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
          closeIndexModal();
          return true;
      }
      if (allowNavigation && currentView === 'detail') {
          goToConversationList();
          return true;
      }

      return false;
  }

  function handleGlobalKeydown(e: KeyboardEvent) {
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

  function formatRelativeTime(iso?: string): string {
      if (!iso) return t('common.never');

      const date = parseIndexDate(iso);
      if (!date) return iso;
      const diff = Date.now() - date.getTime();
      if (Number.isNaN(diff)) return iso;
      if (diff < 0) return t('common.just_now');

      const minutes = Math.floor(diff / 60000);
      if (minutes < 1) return t('common.just_now');
      const formatter = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
      if (minutes < 60) return formatter.format(-minutes, 'minute');
      const hours = Math.floor(minutes / 60);
      if (hours < 24) return formatter.format(-hours, 'hour');
      return formatter.format(-Math.floor(hours / 24), 'day');
  }

  function formatIndexDateTime(iso?: string): string {
      const date = parseIndexDate(iso);
      if (!date) return iso ?? t('common.na');
      return new Intl.DateTimeFormat(locale, {
          year: 'numeric',
          month: 'numeric',
          day: 'numeric',
          hour: 'numeric',
          minute: '2-digit',
          second: '2-digit',
      }).format(date);
  }

  function providerDisplayName(providerId: string): string {
      return ({
          claude: 'Claude CLI',
          codex: 'Codex',
          gemini: 'Gemini CLI',
          openclaw: 'OpenClaw',
          opencode: 'OpenCode',
          pi: 'Pi',
          omp: 'OMP',
          dsh: 'DSH',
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

  function primaryProviderPaths(): api.ProviderPathInfo[] {
      return providerPaths.filter(provider => provider.exists && provider.readable);
  }

  function otherProviderPaths(): api.ProviderPathInfo[] {
      return providerPaths.filter(provider => !provider.exists || !provider.readable);
  }

  function groupedIndexSourceStats() {
      return [...primaryIndexSourceStats(), ...otherIndexSourceStats()];
  }

  function groupedProviderPaths(): api.ProviderPathInfo[] {
      return [...primaryProviderPaths(), ...otherProviderPaths()];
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

  function syncPhaseLabel(phase?: string): string {
      if (phase === 'refreshing') return t('index.sync_phase.refreshing');
      if (phase === 'scanning') return t('index.sync_phase.scanning');
      if (phase === 'syncing') return t('index.sync_phase.syncing');
      if (phase === 'done') return t('index.sync_phase.done');
      return t('index.sync_phase.idle');
  }

  function syncPhaseMessage(phase?: string): UiMessage | null {
      if (phase === 'refreshing') return keyMessage('index.sync_message.refreshing');
      if (phase === 'scanning') return keyMessage('index.sync_message.scanning');
      if (phase === 'syncing') return keyMessage('index.sync_message.syncing');
      return null;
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
      };
      return `./brands/${filenames[source] ?? 'claude-code.png'}`;
  }

  const sourceLabel = $derived(({
      'claude': 'Claude CLI',
      'codex': 'Codex',
      'gemini': 'Gemini CLI',
      'openclaw': 'OpenClaw',
      'opencode': 'OpenCode',
      'pi': 'Pi',
      'omp': 'OMP',
      'dsh': 'DSH'
  } as Record<string, string>)[currentSource] || t('common.history'));
  const selectedSession = $derived(
      currentConversation
          ? getSessionById(currentConversation.session_id, currentConversation.source_type)
          : null,
  );
  const indexStatusText = $derived(
      searchIndexStatus?.ready
          ? t('index.status.indexed', { relative: formatRelativeTime(searchIndexStatus.lastIndexedAt) })
          : t('index.status.unavailable'),
  );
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
  const indexSyncText = $derived(
      searchIndexSyncInfo
          ? `${syncPhaseLabel(searchIndexSyncInfo.phase)}${
              searchIndexSyncInfo.total > 0 ? ` ${searchIndexSyncInfo.count}/${searchIndexSyncInfo.total}` : ''
            }`
          : t('index.sync_phase.idle'),
  );

</script>

{#if isWebMode && !authInitialized && showAuthCheckingCard}
<div class="auth-shell">
  <div class="auth-card auth-card-loading">
    <div class="auth-badge">ACLIV Web</div>
    <h1>{t('auth.checking_status_title')}</h1>
    <p>{t('auth.checking_status_body')}</p>
  </div>
</div>
{:else if isWebMode && !authInitialized}
<div class="auth-shell auth-shell-quiet" aria-hidden="true"></div>
{:else if isWebMode && !isAuthenticated}
<div class="auth-shell">
  <button class="action-btn auth-theme-toggle" onclick={toggleTheme} type="button" title={t('common.theme.toggle')}>
      {#if theme === 'light'}
        <svg viewBox="0 0 16 16" width="16" height="16" fill="currentColor"><path d="M9.598 1.591a.75.75 0 01.785-.175 7 7 0 11-8.967 8.967.75.75 0 01.961-.96 5.5 5.5 0 007.046-7.046.75.75 0 01.175-.786zm1.616 1.945a7 7 0 01-7.678 7.678 5.5 5.5 0 107.678-7.678z"></path></svg>
      {:else}
        <svg viewBox="0 0 16 16" width="16" height="16" fill="currentColor"><path d="M8 12a4 4 0 100-8 4 4 0 000 8zM8 0a.5.5 0 01.5.5v2a.5.5 0 01-1 0v-2A.5.5 0 018 0zm0 13a.5.5 0 01.5.5v2a.5.5 0 01-1 0v-2A.5.5 0 018 13zM2.343 2.343a.5.5 0 01.707 0l1.414 1.414a.5.5 0 01-.707.707L2.343 3.05a.5.5 0 010-.707zm11.314 8.486a.5.5 0 010 .707l-1.414 1.414a.5.5 0 01-.707-.707l1.414-1.414a.5.5 0 01.707 0zM12.914 2.343a.5.5 0 010 .707l-1.414 1.414a.5.5 0 01-.707-.707l1.414-1.414a.5.5 0 01.707 0zM3.05 12.207a.5.5 0 01.707 0l1.414 1.414a.5.5 0 01-.707.707L3.05 12.914a.5.5 0 010-.707zM13 8a.5.5 0 01.5.5h2a.5.5 0 010-1h-2A.5.5 0 0113 8zM0 8a.5.5 0 01.5-.5h2a.5.5 0 010 1h-2A.5.5 0 010 8z"></path></svg>
      {/if}
  </button>
  <div class="auth-card">
    <div class="auth-badge">ACLIV Web</div>
    <h1>{t('auth.login_title')}</h1>
    <form class="auth-form" onsubmit={(event) => { event.preventDefault(); void handleLoginSubmit(); }}>
      <label class="auth-field">
        <span>{t('auth.username')}</span>
        <input bind:value={loginUsername} type="text" autocomplete="username" placeholder="admin" />
      </label>
      <label class="auth-field">
        <span>{t('auth.password')}</span>
        <input bind:value={loginPassword} type="password" autocomplete="current-password" placeholder={t('auth.password_placeholder')} />
      </label>
      {#if loginError}
        <div class="auth-error">{resolveMessage(loginError)}</div>
      {/if}
      <button class="auth-submit" type="submit" disabled={isLoggingIn}>
        {isLoggingIn ? t('auth.submitting') : t('auth.submit')}
      </button>
    </form>
  </div>
</div>
{:else}
<div class="app-container" style={`--sidebar-current-width: ${sidebarWidth}px`}>
  <div
      class="window-drag-region"
      data-tauri-drag-region
      aria-hidden="true"
  ></div>
  <aside class="sidebar" style={`width: ${sidebarWidth}px`}>
    <div class="sidebar-project-toolbar">
        <button class="sidebar-search-trigger" id="openSearchBtn" onclick={openSearch} type="button">
            <span class="icon-inline" aria-hidden="true">{@html getIcon('search', 16)}</span>
            <span>{t('search.placeholder')}</span>
        </button>
    </div>
    <div class="sidebar-content" id="projectsList">
        <div class="projects-list">
            {#each projects as project}
                <button class="project-item" 
                     class:active={currentProject === project.name}
                     data-project={project.name}
                     title={compactProjectPaths ? project.name : undefined}
                     onclick={() => selectProject(project.name)}
                     type="button">
                    <span class="project-item-main">
                        <span class="project-item-icon" aria-hidden="true">
                            {@html getIcon('folderOutline', 15)}
                        </span>
                        <span class="project-name">{getProjectListLabel(project.name)}</span>
                    </span>
                    <span class="project-count">{project.conversation_count}</span>
                </button>
            {/each}
        </div>
    </div>

    <div class="sidebar-header">
      <div class="source-selector provider-menu">
        <div class="source-dropdown provider-menu-popover" class:show={isSourceDropdownOpen} role="menu" aria-label={t('common.provider')}>
            <div class="provider-menu-header">
                <span class="provider-avatar provider-avatar-large" aria-hidden="true"><img src={providerIconSrc(currentSource)} alt="" /></span>
                <span class="provider-menu-heading">
                    <strong>{sourceLabel}</strong>
                    <small>{t('common.provider')}</small>
                </span>
            </div>

            <div class="provider-menu-stats" aria-label={t('common.provider')}>
                <span class="provider-menu-stat">
                    <strong>{stats.projects_count}</strong>
                    <small>{t('index.projects')}</small>
                </span>
                <span class="provider-menu-stat">
                    <strong>{stats.conversations_count}</strong>
                    <small>{t('index.sessions')}</small>
                </span>
                <span class="provider-menu-stat">
                    <strong>{stats.messages_count}</strong>
                    <small>{t('index.messages')}</small>
                </span>
            </div>

            <div class="provider-menu-label">{t('common.provider')}</div>
            <div class="provider-menu-options">
                {#each primarySourceOptions() as src}
                    <button
                        class="source-item provider-option"
                        class:selected={currentSource === src}
                        onclick={() => selectSource(src)}
                        type="button"
                        role="menuitemradio"
                        aria-checked={currentSource === src}
                    >
                        <span class="provider-option-avatar" aria-hidden="true"><img src={providerIconSrc(src)} alt="" /></span>
                        <span class="provider-option-copy">{providerDisplayName(src)}</span>
                        {#if currentSource === src}
                            <span class="provider-option-check" aria-hidden="true">✓</span>
                        {/if}
                    </button>
                {/each}
                {#if otherSourceOptions().length > 0}
                    <button
                        class="provider-other-toggle"
                        class:expanded={isOtherSourceOptionsExpanded}
                        type="button"
                        aria-expanded={isOtherSourceOptionsExpanded}
                        onclick={(event) => {
                            event.stopPropagation();
                            isOtherSourceOptionsExpanded = !isOtherSourceOptionsExpanded;
                        }}
                    >
                        <span>{t('common.other_count', { count: otherSourceOptions().length })}</span>
                        <span class="dropdown-arrow" aria-hidden="true">{@html ICONS.dropdown_arrow}</span>
                    </button>
                    {#if isOtherSourceOptionsExpanded}
                        <div class="provider-other-options">
                            {#each otherSourceOptions() as src}
                                <button
                                    class="source-item provider-option"
                                    onclick={() => selectSource(src)}
                                    type="button"
                                    role="menuitemradio"
                                    aria-checked="false"
                                >
                                    <span class="provider-option-avatar" aria-hidden="true"><img src={providerIconSrc(src)} alt="" /></span>
                                    <span class="provider-option-copy">{providerDisplayName(src)}</span>
                                </button>
                            {/each}
                        </div>
                    {/if}
                {/if}
            </div>
            <div class="provider-menu-tools">
                <button
                    class="provider-menu-tool"
                    onclick={() => {
                        closeSourceDropdown();
                        void openIndexModal();
                    }}
                    type="button"
                    role="menuitem"
                >
                    <span class="icon-inline" aria-hidden="true">{@html getIcon('database', 16)}</span>
                    <span>{t('index.title')}</span>
                </button>
                <button class="provider-menu-tool" onclick={toggleTheme} type="button" role="menuitem">
                    <span class="icon-inline" aria-hidden="true">
                        {#if theme === 'light'}
                            <svg viewBox="0 0 24 24" width="24" height="24" fill="currentColor" aria-hidden="true"><path d="M12 1.25a1 1 0 0 1 1 1V4a1 1 0 1 1-2 0V2.25a1 1 0 0 1 1-1ZM12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10ZM12 19a1 1 0 0 1 1 1v1.75a1 1 0 1 1-2 0V20a1 1 0 0 1 1-1ZM4.22 3.66a1 1 0 0 1 1.42 0l1.24 1.23a1 1 0 0 1-1.42 1.42L4.22 5.07a1 1 0 0 1 0-1.41ZM17.12 16.56a1 1 0 0 1 1.41 0l1.25 1.24a1 1 0 0 1-1.42 1.42l-1.24-1.25a1 1 0 0 1 0-1.41ZM1.25 12a1 1 0 0 1 1-1H4a1 1 0 1 1 0 2H2.25a1 1 0 0 1-1-1Zm18 0a1 1 0 0 1 1-1H22a1 1 0 1 1 0 2h-1.75a1 1 0 0 1-1-1ZM4.22 20.34a1 1 0 0 1 0-1.42l1.24-1.24a1 1 0 0 1 1.42 1.42l-1.24 1.24a1 1 0 0 1-1.42 0ZM17.12 7.44a1 1 0 0 1 0-1.41l1.24-1.25a1 1 0 0 1 1.42 1.42l-1.25 1.24a1 1 0 0 1-1.41 0Z"/></svg>
                        {:else}
                            <svg viewBox="0 0 24 24" width="24" height="24" fill="currentColor" aria-hidden="true"><path d="M11.02 2.8A9.5 9.5 0 1 0 21.2 13a7.8 7.8 0 0 1-10.18-10.2Z"/></svg>
                        {/if}
                    </span>
                    <span>{t('common.theme.toggle')}</span>
                </button>
            </div>
        </div>

        <button
            class="source-toggle provider-menu-trigger"
            class:active={isSourceDropdownOpen}
            aria-expanded={isSourceDropdownOpen}
            aria-haspopup="menu"
            onclick={toggleSourceDropdown}
            type="button"
        >
            <span class="provider-avatar" aria-hidden="true"><img src={providerIconSrc(currentSource)} alt="" /></span>
            <span class="provider-trigger-copy">
                <strong>{sourceLabel}</strong>
                <small>{t('common.count.sessions', { count: stats.conversations_count })} · {t('common.count.messages', { count: stats.messages_count })}</small>
            </span>
            <span class="dropdown-arrow">{@html ICONS.dropdown_arrow}</span>
        </button>
      </div>
    </div>
  </aside>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
      class="sidebar-resizer"
      class:active={isSidebarResizing}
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
  ></div>

  <main class="main-content">
     <div class="view" class:active={currentView === 'list'} id="listView">
         <div class="conversations-list" id="conversationsList">
            {#if conversations.length === 0}
               <div class="empty-state">
                   {@html ICONS.empty_box}
                   <h3>{t('detail.no_conversations')}</h3>
               </div>
            {:else}
                {#each conversations as conv}
                    <button class="conversation-item" onclick={() => selectConversation(conv.session_id, conv.source_type)} type="button">
                        <div class="conversation-title">
                            <span>{conv.title}</span>
                            {#if showSessionIds}
                                <span class="conversation-session-id">{formatConversationSessionId(conv.session_id)}</span>
                            {/if}
                        </div>
                        <div class="conversation-meta">
                            <span class="meta-item">{@html getIcon('conversation', 12)} {t('common.count.messages', { count: conv.message_count })}</span>
                            <span class="meta-item">{@html getIcon('clock', 12)} {conv.date}</span>
                        </div>
                    </button>
               {/each}
            {/if}
         </div>
     </div>

     <div class="view" class:active={currentView === 'detail'} id="detailView">
     <div class="view-header">
            <button class="action-btn back-btn" id="backBtn" onclick={() => goToConversationList()} type="button" aria-label={t('actions.back')} title={t('actions.back')}>
                {@html getIcon('back', 24)}
            </button>
              <h2>{selectedSession ? sessionTitle(selectedSession) : currentConversation?.title || t('common.conversation')}</h2>
             {#if currentConversation}
                 <div class="view-header-actions">
                     <button
                        class="action-btn process-toggle-btn"
                        class:collapsed={!showProcessDetails}
                        onclick={toggleProcessDetails}
                        type="button"
                        aria-pressed={!showProcessDetails}
                        aria-label={showProcessDetails ? t('detail.hide_process') : t('detail.show_process')}
                        title={showProcessDetails ? t('detail.hide_process') : t('detail.show_process')}
                     >
                        <span class="process-toggle-icon" class:expanded={showProcessDetails} aria-hidden="true">
                            {@html ICONS.dropdown_arrow}
                        </span>
                     </button>
                     <button class="action-btn" onclick={openSearch} type="button">
                        {@html getIcon('search', 16)}
                     </button>
                    <button class="btn-danger" onclick={openDeleteDialog} type="button" disabled={isDeleting || !canDeleteSession(selectedSession)}>
                        <span class="icon-inline" aria-hidden="true">
                            {@html getIcon('trash', 15)}
                        </span>
                        <span>{isDeleting ? t('actions.deleting') : t('actions.delete')}</span>
                    </button>
                </div>
            {/if}
        </div>
        <div
            class="conversation-detail"
            id="conversationDetail"
            bind:this={conversationDetailElement}
            onscroll={handleConversationDetailScroll}
        >
            {#if currentConversation}
                <div class="conversation-header" bind:this={conversationHeaderElement}>
                    <h3>{selectedSession ? sessionTitle(selectedSession) : currentConversation.title}</h3>
                    <div class="conversation-info">
                        {#if showSessionIds}
                            <span>{@html getIcon('message', 12)} {t('common.id')}: {currentConversation.session_id}</span>
                        {/if}
                        <span>{@html getIcon('clock', 12)} {currentConversation.timestamp || t('common.na')}</span>
                        {#if sessionWorkspaceDir(selectedSession)}
                            <div class="menu-anchor project-menu-anchor">
                                <button
                                    class="conversation-info-btn"
                                    type="button"
                                    aria-expanded={isProjectMenuOpen}
                                    onclick={toggleProjectMenu}
                                >
                                    <span class="icon-inline folder-info-icon" aria-hidden="true">
                                        {@html getIcon('folderOpen', 13)}
                                    </span>
                                    <span>{baseName(sessionWorkspaceDir(selectedSession))}</span>
                                </button>
                                <div class="hover-menu" class:show-menu={isProjectMenuOpen}>
                                    <button type="button" onclick={handleProjectPathCopy}>
                                        {t('actions.copy_path')}
                                    </button>
                                    {#if !isWebMode}
                                        <button type="button" onclick={openProjectInExplorer}>
                                            {fileManagerOpenLabel()}
                                        </button>
                                    {/if}
                                </div>
                            </div>
                        {/if}
                    </div>
                    {#if selectedSession?.resumeCommand}
                        <div class="detail-card">
                            <div class="detail-card-header">
                                <span class="detail-card-label">{t('detail.resume_command')}</span>
                                <div class="detail-card-actions">
                                    <button
                                        class="inline-icon-btn"
                                        onclick={() => copyText(selectedSession.resumeCommand!, keyMessage('toast.resume_command_copied'))}
                                        type="button"
                                        title={t('detail.copy_resume_command')}
                                    >
                                        {@html getIcon('copy', 14)}
                                    </button>
                                    {#if !isWebMode}
                                        <div class="menu-anchor">
                                            <button
                                                class="inline-icon-btn"
                                                type="button"
                                                title={t('detail.open_terminal')}
                                                aria-expanded={isTerminalMenuOpen}
                                                onclick={toggleTerminalMenu}
                                            >
                                                {@html getIcon('terminal', 14)}
                                            </button>
                                            <div class="hover-menu" class:show-menu={isTerminalMenuOpen}>
                                                {#if isMacDesktop}
                                                    <button type="button" onclick={(event) => openResumeTerminal('terminal', event)}>
                                                        {t('detail.open_in_terminal_app')}
                                                    </button>
                                                    <button type="button" onclick={(event) => openResumeTerminal('iterm', event)}>
                                                        {t('detail.open_in_iterm')}
                                                    </button>
                                                    <button type="button" onclick={(event) => openResumeTerminal('ghostty', event)}>
                                                        {t('detail.open_in_ghostty')}
                                                    </button>
                                                {:else}
                                                    <button type="button" onclick={(event) => openResumeTerminal('cmd', event)}>
                                                        {t('detail.open_in_cmd')}
                                                    </button>
                                                    <button type="button" onclick={(event) => openResumeTerminal('powershell', event)}>
                                                        {t('detail.open_in_powershell')}
                                                    </button>
                                                {/if}
                                            </div>
                                        </div>
                                    {/if}
                                </div>
                            </div>
                            <div class="detail-card-value detail-card-code">{selectedSession.resumeCommand}</div>
                        </div>
                    {/if}
                </div>
                <div
                    class="messages-container"
                    class:process-details-hidden={!renderedProcessDetails}
                    bind:this={messagesContainerElement}
                >
                    {#each getMountedConversationBlocks(currentConversation.blocks) as block}
                        {#if isToolGroupBlock(block)}
                            <details
                                class={`message message-collapsible ${getMessageBlockClass(block)}`}
                                class:process-detail={!isFinalAnswerBlock(block)}
                            >
                                <summary class="tool-group-summary" onclick={() => toggleMessageTimestamp(block.seqStart)}>
                                    <div class="tool-group-summary-main">
                                        <div class="tool-group-summary-copy">
                                            <span class="tool-group-title">{getToolGroupSummary(block)}</span>
                                        </div>
                                    </div>
                                </summary>
                                <div class="tool-group-body">
                                    {#each getToolGroupChildren(block) as toolBlock}
                                        <details class={`message message-collapsible message-in-tool-group ${getMessageBlockClass(toolBlock)}`}>
                                            <summary class="message-header" onclick={() => toggleMessageTimestamp(toolBlock.seqStart)}>
                                                <div class="message-header-main">
                                                    {#if toolBlock.name}
                                                        <span class="tool-call-name">{toolBlock.name}</span>
                                                    {/if}
                                                </div>
                                            </summary>
                                            <div class="message-collapsible-body">
                                                {#if toolBlock.callId}
                                                    <div class="tool-call-meta">{t('detail.call_id')}: {toolBlock.callId}</div>
                                                {/if}
                                                {#if isRawTextBlock(toolBlock)}
                                                    <pre class="message-content message-raw-content">{toolBlock.content}</pre>
                                                {:else if MarkdownComponent}
                                                    <MarkdownComponent content={toolBlock.content} />
                                                {:else}
                                                    <pre class="message-content message-raw-content">{toolBlock.content}</pre>
                                                {/if}
                                                {#if isMessageTimestampVisible(toolBlock.seqStart) && toolBlock.timestamp}
                                                    <div class="message-footer"><span class="message-ts">{toolBlock.timestamp}</span></div>
                                                {/if}
                                            </div>
                                        </details>
                                    {/each}
                                </div>
                            </details>
                                {#if isMessageTimestampVisible(block.seqStart) && block.timestamp}
                                    <div class="message-footer"><span class="message-ts">{block.timestamp}</span></div>
                                {/if}
                        {:else if isCollapsibleBlock(block)}
                            <details
                                class={`message message-collapsible ${getMessageBlockClass(block)}`}
                                class:process-detail={!isFinalAnswerBlock(block)}
                            >
                                <summary class="message-header" onclick={() => toggleMessageTimestamp(block.seqStart)}>
                                    <div class="message-header-main">
                                        {#if block.name}
                                            <span class="tool-call-name">{block.name}</span>
                                        {/if}
                                    </div>
                                </summary>
                                <div class="message-collapsible-body">
                                    {#if block.kind !== 'thinking' && block.callId}
                                        <div class="tool-call-meta">{t('detail.call_id')}: {block.callId}</div>
                                    {/if}
                                    {#if isRawTextBlock(block)}
                                        <pre class="message-content message-raw-content">{block.content}</pre>
                                    {:else if MarkdownComponent}
                                        <MarkdownComponent content={block.content} />
                                    {:else}
                                        <pre class="message-content message-raw-content">{block.content}</pre>
                                    {/if}
                                    {#if isMessageTimestampVisible(block.seqStart) && block.timestamp}
                                        <div class="message-footer"><span class="message-ts">{block.timestamp}</span></div>
                                    {/if}
                                </div>
                            </details>
                        {:else}
                            <div
                                class={`message ${getMessageBlockClass(block)}`}
                                class:process-detail={!isFinalAnswerBlock(block)}
                                class:search-hit={isBlockSearchMatch(block)}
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
                                {#if block.name}<div class="tool-call-name">{block.name}</div>{/if}
                                {#if MarkdownComponent}
                                    <MarkdownComponent content={block.content} />
                                {:else}
                                    <pre class="message-content message-raw-content">{block.content}</pre>
                                {/if}
                                {#if isMessageTimestampVisible(block.seqStart) && block.timestamp}
                                    <div class="message-footer"><span class="message-ts">{block.timestamp}</span></div>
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
                class="detail-progress-nav"
                style={`height: ${getConversationProgressNavHeight(conversationProgressAnchors.length)}`}
                role="group"
                aria-label={t('detail.conversation_progress')}
                onmouseleave={closeConversationProgressPreview}
            >
                <div class="detail-progress-marks">
                    {#each conversationProgressAnchors as anchor}
                        <button
                            class="detail-progress-anchor detail-progress-mark"
                            class:active={anchor.key === activeConversationProgressKey}
                            type="button"
                            data-progress-key={anchor.key}
                            aria-current={anchor.key === activeConversationProgressKey ? 'location' : undefined}
                            aria-label={anchor.label}
                            onmouseenter={() => openConversationProgressPreview(anchor.key)}
                            onfocus={() => focusConversationProgressPreview(anchor.key)}
                            onblur={closeConversationProgressPreview}
                            onclick={() => jumpToConversationProgressAnchor(anchor)}
                        >
                            {#if hoveredConversationProgressKey === anchor.key}
                                <span class="detail-progress-preview" aria-hidden="true">
                                    <span class="detail-progress-preview-label">{anchor.preview}</span>
                                    <svg class="detail-progress-preview-icon" viewBox="0 0 16 16" fill="none">
                                        <path d="M4 2.75A1.75 1.75 0 0 1 5.75 1h4.5A1.75 1.75 0 0 1 12 2.75v11l-4-2.4-4 2.4v-11Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
                                    </svg>
                                </span>
                            {/if}
                        </button>
                    {/each}
                </div>
            </div>
        {/if}
        <button
            class="detail-refresh-fab"
            type="button"
            onclick={() => void refreshCurrentConversation()}
            disabled={isConversationRefreshing}
            title={t('detail.refresh_current')}
        >
            <span class="icon-inline" class:fab-icon-spinning={isConversationRefreshing} aria-hidden="true">
                {@html getIcon('refresh', 16)}
            </span>
        </button>
     {/if}

  <div class="refresh-toast" class:show={showToast}>
      <div class="refresh-content" class:syncing={toastType === 'syncing'} class:success={toastType === 'success'} class:error={toastType === 'error'}>
          {#if toastType === 'syncing'}
              <svg class="spinner-small" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M21 12a9 9 0 1 1-6.219-8.56"></path>
              </svg>
              <span>{resolveMessage(toastMessage)}</span>
          {:else}
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M20 6 9 17 4 12"></path>
              </svg>
              <span>{resolveMessage(toastMessage)}</span>
          {/if}
      </div>
  </div>
</main>

  <div class="search-modal" id="searchModal" 
       class:active={isSearchModalOpen} 
       role="button" 
       tabindex="0"
       onclick={handleModalBackdropClick}
       onkeydown={(e) => e.key === 'Escape' && closeSearch()}>
      <div class="search-container">
           <!-- svelte-ignore a11y_no_noninteractive_element_interactions a11y_no_static_element_interactions -->
          <div class="search-input-wrapper" role="button" tabindex="0" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
              {@html getIcon('search', 16)}
              <input type="text" id="searchInput" placeholder={t('search.placeholder')}
                     bind:value={searchQuery} 
                     oninput={handleSearchInput} />
              <button class="btn-close-search" onclick={closeSearch} type="button" aria-label={t('actions.cancel')} title={t('actions.cancel')}>{@html getIcon('close', 18)}</button>
          </div>
          <div class="search-filter-bar">
              <div class="search-filter-group">
                  <button class:active={searchTimeRange === 'all'} class="filter-chip" type="button" onclick={() => setSearchTimeRange('all')}>{t('search.all')}</button>
                  <button class:active={searchTimeRange === '7d'} class="filter-chip" type="button" onclick={() => setSearchTimeRange('7d')}>7d</button>
                  <button class:active={searchTimeRange === '30d'} class="filter-chip" type="button" onclick={() => setSearchTimeRange('30d')}>30d</button>
                  <button class:active={searchTimeRange === '90d'} class="filter-chip" type="button" onclick={() => setSearchTimeRange('90d')}>90d</button>
              </div>
              <div class="search-filter-group search-filter-group-right">
                  <span class="search-results-count">
                      {#if searchQuery.trim()}
                          {t('common.count.results', { count: searchTotalCount })}
                      {:else}
                          {t('search.type_to_search')}
                      {/if}
                  </span>
                  <label class="search-filter-select">
                      <select
                          aria-label={t('search.sort_by')}
                          value={searchSort}
                          onchange={(event) => setSearchSort(event.currentTarget.value as SearchSort)}
                      >
                          <option value="relevance">{t('search.relevance')}</option>
                          <option value="recent">{t('search.recent')}</option>
                      </select>
                      <span class="search-filter-select-arrow" aria-hidden="true">{@html ICONS.dropdown_arrow}</span>
                  </label>
                  {#if currentProject}
                      <label class="search-filter-select">
                          <select
                              aria-label={t('search.scope')}
                              value={searchProjectOnly ? 'current' : 'all'}
                              onchange={(event) => setSearchProjectOnly(event.currentTarget.value === 'current')}
                          >
                              <option value="all">{t('search.all_projects')}</option>
                              <option value="current">{t('search.current_project')}</option>
                          </select>
                          <span class="search-filter-select-arrow" aria-hidden="true">{@html ICONS.dropdown_arrow}</span>
                      </label>
                  {/if}
              </div>
          </div>
          <div class="search-modal-results" id="searchModalResults">
              {#if searchQuery.trim() && searchResults.length === 0}
                  <div class="index-library-empty search-empty-state">{t('search.no_results')}</div>
              {:else}
                  {#each searchResults as result}
                      <button class="conversation-item" onclick={() => handleSearchResultClick(result)} type="button">
                          <div class="conversation-title">
                              <span>{result.title}</span>
                              {#if showSessionIds}
                                  <span class="conversation-session-id">{formatConversationSessionId(result.session_id)}</span>
                              {/if}
                          </div>
                          {#if result.snippet}
                              <div class="conversation-snippet search-snippet">{@html result.snippet}</div>
                          {/if}
                           <div class="conversation-meta">
                                <span class="meta-item">{@html getIcon('project', 12)} {result.project}</span>
                                <span class="meta-item">{@html getIcon('clock', 12)} {result.date}</span>
                           </div>
                      </button>
                  {/each}
              {/if}
          </div>
      </div>
  </div>

  <div
      class="index-modal"
      class:active={isIndexModalOpen}
      role="button"
      tabindex="0"
      onclick={handleIndexModalBackdropClick}
      onkeydown={(e) => e.key === 'Escape' && closeIndexModal()}
  >
      <div class="index-modal-card">
          <div class="index-modal-header">
              <div class="index-modal-title">
                  <div class="index-modal-title-row">
                      <span class="index-status-text">{indexStatusText}</span>
                  </div>
              </div>
              <button class="btn-close-search" onclick={closeIndexModal} type="button" aria-label={t('actions.cancel')} title={t('actions.cancel')}>{@html getIcon('close', 18)}</button>
          </div>

          <div class="index-tab-bar">
              <button
                  class="index-tab-btn"
                  class:active={indexModalTab === 'overview'}
                  type="button"
                  onclick={() => void setIndexModalTab('overview')}
              >
                  {t('index.overview')}
              </button>
              <button
                  class="index-tab-btn"
                  class:active={indexModalTab === 'sessions'}
                  type="button"
                  onclick={() => void setIndexModalTab('sessions')}
              >
                  {t('index.indexed_sessions')}
              </button>
              <button
                  class="index-tab-btn"
                  class:active={indexModalTab === 'providers'}
                  type="button"
                  onclick={() => void setIndexModalTab('providers')}
              >
                  {t('index.provider_paths')}
              </button>
              <button
                  class="index-tab-btn"
                  class:active={indexModalTab === 'about'}
                  type="button"
                  onclick={() => void setIndexModalTab('about')}
              >
                  {t('about.title')}
              </button>
          </div>

          {#if indexModalTab === 'overview'}
              <div class="index-modal-summary">
                  <div class="index-summary-card">
                      <span class="index-summary-label">{t('index.database')}</span>
                      <span class="index-summary-value">{searchIndexStatus?.dbPath || t('common.unavailable')}</span>
                  </div>
                  <div class="index-summary-grid">
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.sync_status')}</span>
                          <strong>{indexSyncText}</strong>
                          {#if searchIndexSyncInfo?.message}
                              <span class="index-summary-subtle">{resolveMessage(searchIndexSyncInfo.message)}</span>
                          {/if}
                      </div>
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.projects')}</span>
                          <strong>{searchIndexStatus?.projectsCount ?? 0}</strong>
                      </div>
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.sessions')}</span>
                          <strong>{searchIndexStatus?.sessionsCount ?? 0}</strong>
                      </div>
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.messages')}</span>
                          <strong>{searchIndexStatus?.messagesCount ?? 0}</strong>
                      </div>
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.database_size')}</span>
                          <strong>{formatBytes(searchIndexStatus?.dbSizeBytes)}</strong>
                      </div>
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.last_indexed')}</span>
                          <div class="index-summary-hover">
                              <span class="index-summary-hover-chip">{t('index.status')}</span>
                              <div class="index-summary-tooltip">
                                  <div class="index-summary-tooltip-row">
                                      <span>{t('index.last_success')}</span>
                                      <strong>{formatIndexDateTime(searchIndexStatus?.lastSuccessfulSyncAt)}</strong>
                                  </div>
                                  <div class="index-summary-tooltip-row">
                                      <span>{t('index.last_error')}</span>
                                      <strong>{formatIndexDateTime(searchIndexStatus?.lastErrorAt)}</strong>
                                  </div>
                              </div>
                          </div>
                          <strong>{formatIndexDateTime(searchIndexStatus?.lastIndexedAt)}</strong>
                      </div>
                      <div class="index-summary-card">
                          <span class="index-summary-label">{t('index.errors')}</span>
                          <strong>{searchIndexStatus?.errorCount ?? 0}</strong>
                      </div>
                  </div>
                  {#if searchIndexStatus?.sources?.length}
                      <div class="index-source-grid">
                          {#each groupedIndexSourceStats() as source, index}
                              {#if index === primaryIndexSourceStats().length && otherIndexSourceStats().length > 0}
                                  <button
                                      class="provider-group-toggle"
                                      class:expanded={isOtherIndexSourcesExpanded}
                                      type="button"
                                      aria-expanded={isOtherIndexSourcesExpanded}
                                      onclick={() => isOtherIndexSourcesExpanded = !isOtherIndexSourcesExpanded}
                                  >
                                      <span>{t('common.other_count', { count: otherIndexSourceStats().length })}</span>
                                      <span class="dropdown-arrow" aria-hidden="true">{@html ICONS.dropdown_arrow}</span>
                                  </button>
                              {/if}
                              {#if index < primaryIndexSourceStats().length || isOtherIndexSourcesExpanded}
                                  <div class="index-source-card">
                                      <div class="index-source-head">
                                          <strong>{providerDisplayName(source.providerId)}</strong>
                                          <span>{t('common.count.sessions', { count: source.sessionsCount })}</span>
                                      </div>
                                      <div class="index-source-metrics">
                                          <span>{t('common.count.projects', { count: source.projectsCount })}</span>
                                          <span>{t('common.count.messages', { count: source.messagesCount })}</span>
                                      </div>
                                  </div>
                              {/if}
                          {/each}
                      </div>
                  {/if}
                  <div class="index-status-actions">
                      <button class="index-action-btn" type="button" onclick={() => runSearchIndexAction('refresh')} disabled={isIndexActionRunning}>
                          {t('actions.sync')}
                      </button>
                      <button class="index-action-btn" type="button" onclick={() => runSearchIndexAction('rebuild')} disabled={isIndexActionRunning}>
                          {t('actions.rebuild')}
                      </button>
                      <div class="index-locale-switch" role="group" aria-label={t('index.language')}>
                          <span class="index-locale-label">{t('index.language')}</span>
                          <div class="index-locale-segments">
                              <button
                                  class="index-locale-btn"
                                  class:active={locale === 'zh'}
                                  type="button"
                                  onclick={() => updateLocale('zh')}
                              >
                                  {t('index.locale.zh')}
                              </button>
                              <button
                                  class="index-locale-btn"
                                  class:active={locale === 'en'}
                                  type="button"
                                  onclick={() => updateLocale('en')}
                              >
                                  {t('index.locale.en')}
                              </button>
                          </div>
                      </div>
                      <button
                          class="index-switch-btn"
                          class:active={compactProjectPaths}
                          type="button"
                          role="switch"
                          aria-checked={compactProjectPaths}
                          onclick={toggleCompactProjectPaths}
                      >
                          <span class="index-switch-label">{t('index.compact_paths')}</span>
                          <span class="index-switch-track" aria-hidden="true">
                              <span class="index-switch-thumb"></span>
                          </span>
                      </button>
                      <button
                          class="index-switch-btn"
                          class:active={hideFunctionCalls}
                          type="button"
                          role="switch"
                          aria-checked={hideFunctionCalls}
                          onclick={toggleHideFunctionCalls}
                      >
                          <span class="index-switch-label">{t('index.hide_tool_calls')}</span>
                          <span class="index-switch-track" aria-hidden="true">
                              <span class="index-switch-thumb"></span>
                          </span>
                      </button>
                      <button
                          class="index-switch-btn"
                          class:active={showSessionIds}
                          type="button"
                          role="switch"
                          aria-checked={showSessionIds}
                          onclick={toggleShowSessionIds}
                      >
                          <span class="index-switch-label">{t('index.show_session_ids')}</span>
                          <span class="index-switch-track" aria-hidden="true">
                              <span class="index-switch-thumb"></span>
                          </span>
                      </button>
                  </div>
              </div>
          {:else if indexModalTab === 'providers'}
              <div class="provider-path-section">
                  <div class="provider-path-list">
                      {#if isProviderPathsLoading}
                          <div class="index-library-empty">{t('index.loading_provider_paths')}</div>
                      {:else if providerPaths.length === 0}
                          <div class="index-library-empty">{t('index.no_provider_paths')}</div>
                      {:else}
                          {#each groupedProviderPaths() as provider, index}
                              {#if index === primaryProviderPaths().length && otherProviderPaths().length > 0}
                                  <button
                                      class="provider-group-toggle provider-path-group-toggle"
                                      class:expanded={isOtherProviderPathsExpanded}
                                      type="button"
                                      aria-expanded={isOtherProviderPathsExpanded}
                                      onclick={() => isOtherProviderPathsExpanded = !isOtherProviderPathsExpanded}
                                  >
                                      <span>{t('common.other_count', { count: otherProviderPaths().length })}</span>
                                      <span class="dropdown-arrow" aria-hidden="true">{@html ICONS.dropdown_arrow}</span>
                                  </button>
                              {/if}
                              <div
                                  class="provider-path-card"
                                  class:provider-path-card-other-hidden={(!provider.exists || !provider.readable) && !isOtherProviderPathsExpanded}
                              >
                                  <div class="provider-path-head">
                                      <div class="provider-path-title">
                                          <strong>{providerDisplayName(provider.providerId)}</strong>
                                      </div>
                                      <div class="provider-path-badges">
                                          <span class="provider-path-badge">{providerPathSourceLabel(provider.source)}</span>
                                          <span
                                              class="provider-path-badge"
                                              class:ok={provider.exists && provider.readable}
                                              class:warn={!provider.exists || !provider.readable}
                                          >
                                              {provider.exists && provider.readable ? t('index.path_readable') : t('index.path_unavailable')}
                                          </span>
                                      </div>
                                  </div>
                                  <div class="provider-path-control-row">
                                      <input
                                          class="provider-path-input"
                                          aria-label={t('index.provider_path')}
                                          value={providerPathDrafts[provider.providerId] ?? provider.path}
                                          disabled={provider.source === 'env' || providerPathSaving === provider.providerId}
                                          oninput={(event) => updateProviderPathDraft(provider.providerId, (event.currentTarget as HTMLInputElement).value)}
                                      />
                                      <div class="provider-path-actions">
                                          <button
                                              class="index-action-btn"
                                              type="button"
                                              onclick={() => copyText(provider.path, keyMessage('toast.provider_path_copied'))}
                                          >
                                              {t('actions.copy_path')}
                                          </button>
                                          {#if !isWebMode}
                                              <button
                                                  class="index-action-btn"
                                                  type="button"
                                                  onclick={() => void openProviderPath(provider.path)}
                                                  disabled={!provider.exists}
                                              >
                                                  {fileManagerOpenLabel()}
                                              </button>
                                              <button
                                                  class="index-action-btn"
                                                  type="button"
                                                  onclick={() => void chooseProviderDirectory(provider.providerId)}
                                                  disabled={provider.source === 'env' || providerPathSaving === provider.providerId}
                                              >
                                                  {providerPathSaving === provider.providerId ? t('actions.saving') : t('actions.choose_folder')}
                                              </button>
                                          {/if}
                                          <button
                                              class="index-action-btn"
                                              type="button"
                                              onclick={() => void saveProviderPath(provider.providerId)}
                                              disabled={provider.source === 'env' || providerPathSaving === provider.providerId}
                                          >
                                              {providerPathSaving === provider.providerId ? t('actions.saving') : t('actions.save')}
                                          </button>
                                          <button
                                              class="index-action-btn"
                                              type="button"
                                              onclick={() => void resetProviderPath(provider.providerId)}
                                              disabled={provider.source !== 'override' || providerPathSaving === provider.providerId}
                                          >
                                              {t('actions.reset')}
                                          </button>
                                      </div>
                                  </div>
                              </div>
                          {/each}
                      {/if}
                  </div>
              </div>
          {:else if indexModalTab === 'about'}
              <div class="about-tab-section">
                  <div class="about-section">
                      <div class="about-version-row">
                          <span>{t('about.current_version')}</span>
                          <strong>v{appVersionInfo?.version ?? APP_VERSION}</strong>
                      </div>
                      <div class="about-meta-grid">
                          <div>
                              <span>{t('about.runtime')}</span>
                              <strong>{appVersionInfo?.runtime ?? (isWebMode ? 'web' : 'desktop')}</strong>
                          </div>
                          <div>
                              <span>{t('about.platform')}</span>
                              <strong>{appVersionInfo?.platform ?? document.documentElement.dataset.platform ?? 'unknown'}</strong>
                          </div>
                          <div>
                              <span>{t('about.channel')}</span>
                              <strong>{appVersionInfo?.updateChannel ?? (isWebMode ? 'docker-image' : 'desktop-release')}</strong>
                          </div>
                      </div>
                  </div>

                  <div class="about-section">
                      <div class="about-update-head">
                          <div>
                              <h4>{t('about.updates')}</h4>
                              {#if latestRelease}
                                  <p>{t('about.latest_version')}: {latestRelease.tagName}</p>
                              {:else}
                                  <p>{isWebMode ? t('about.web_update_hint') : t('about.update_hint')}</p>
                              {/if}
                          </div>
                          <button
                              class="index-action-btn"
                              type="button"
                              onclick={() => void checkForUpdates()}
                              disabled={updateStatus === 'checking' || updateStatus === 'updating' || updateStatus === 'restarting'}
                          >
                              {getUpdateButtonLabel()}
                          </button>
                      </div>

                      {#if updateStatus === 'available' && latestRelease}
                          <div class="about-update-callout">
                              <strong>{isWebMode ? t('about.web_update_ready') : t('about.update_available', { version: latestRelease.tagName })}</strong>
                              <p>{isWebMode ? t('about.web_update_guidance') : t('about.desktop_update_guidance')}</p>
                              <div class="about-update-actions">
                                  {#if isWebMode}
                                      <button class="index-action-btn" type="button" onclick={() => void copyWebUpdateCommand()}>
                                          {t('about.copy_update_command')}
                                      </button>
                                  {/if}
                                  <a class="index-action-btn about-link-btn" href={latestRelease.url} target="_blank" rel="noreferrer">
                                      {t('about.open_release')}
                                  </a>
                              </div>
                          </div>
                      {:else if updateStatus === 'unknown' && webUpdateInfo}
                          <div class="about-update-callout">
                              <strong>{t('about.web_latest_checked')}</strong>
                              <p>{t('about.web_update_unknown_guidance')}</p>
                              <div class="about-update-actions">
                                  <button class="index-action-btn" type="button" onclick={() => void copyWebUpdateCommand()}>
                                      {t('about.copy_update_command')}
                                  </button>
                                  <a class="index-action-btn about-link-btn" href={webUpdateInfo.releaseUrl} target="_blank" rel="noreferrer">
                                      {t('about.open_release')}
                                  </a>
                              </div>
                          </div>
                      {:else if updateStatus === 'updating' || updateStatus === 'restarting'}
                          <div class="about-update-callout">
                              <strong>{updateStatus === 'restarting' ? t('about.restarting') : t('about.updating')}</strong>
                              {#if getUpdateProgressText()}
                                  <p>{getUpdateProgressText()}</p>
                              {/if}
                          </div>
                      {:else if updateStatus === 'current'}
                          <div class="about-update-callout ok">
                              <strong>{t('about.up_to_date')}</strong>
                          </div>
                      {:else if updateStatus === 'error'}
                          <div class="about-update-callout warn">
                              <strong>{t('about.check_failed')}</strong>
                              {#if updateError}
                                  <p>{resolveMessage(updateError)}</p>
                              {/if}
                              <div class="about-update-actions">
                                  <a class="index-action-btn about-link-btn" href="https://github.com/occva/acliv/releases/latest" target="_blank" rel="noreferrer">
                                      {t('about.open_release')}
                                  </a>
                              </div>
                          </div>
                      {/if}
                  </div>
              </div>
          {:else}
              <div class="index-library-section">
                  <div class="index-library-filters">
                      <div class="index-filter-field">
                          <span>{t('common.provider')}</span>
                          <div class="filter-dropdown">
                              <button
                                  class="source-toggle filter-dropdown-toggle"
                                  class:active={isIndexProviderDropdownOpen}
                                  type="button"
                                  onclick={toggleIndexProviderDropdown}
                                  aria-expanded={isIndexProviderDropdownOpen}
                              >
                                  <span class="source-title filter-dropdown-title">{indexProviderFilterLabel()}</span>
                                  <span class="dropdown-arrow">{@html ICONS.dropdown_arrow}</span>
                              </button>
                              <div class="source-dropdown filter-dropdown-menu" class:show={isIndexProviderDropdownOpen}>
                                  <button
                                      class="source-item"
                                      class:selected={indexLibraryProviderFilter === 'all'}
                                      type="button"
                                      onclick={(event) => void chooseIndexProviderFilter('all', event)}
                                  >
                                      {t('index.all_providers')}
                                  </button>
                                  {#each indexedProviderOptions() as source}
                                      <button
                                          class="source-item"
                                          class:selected={indexLibraryProviderFilter === source}
                                          type="button"
                                          onclick={(event) => void chooseIndexProviderFilter(source, event)}
                                      >
                                          {providerDisplayName(source)}
                                      </button>
                                  {/each}
                              </div>
                          </div>
                      </div>
                      <div class="index-filter-field">
                          <span>{t('common.project')}</span>
                          <div class="filter-dropdown">
                              <button
                                  class="source-toggle filter-dropdown-toggle"
                                  class:active={isIndexProjectDropdownOpen}
                                  type="button"
                                  onclick={toggleIndexProjectDropdown}
                                  aria-expanded={isIndexProjectDropdownOpen}
                              >
                                  <span class="source-title filter-dropdown-title">{indexProjectFilterLabel()}</span>
                                  <span class="dropdown-arrow">{@html ICONS.dropdown_arrow}</span>
                              </button>
                              <div class="source-dropdown filter-dropdown-menu" class:show={isIndexProjectDropdownOpen}>
                                  <button
                                      class="source-item"
                                      class:selected={indexLibraryProjectFilter === 'all'}
                                      type="button"
                                      onclick={(event) => void chooseIndexProjectFilter('all', event)}
                                  >
                                      {t('index.all_projects')}
                                  </button>
                                  {#each indexProjectOptions as project}
                                      <button
                                          class="source-item"
                                          class:selected={indexLibraryProjectFilter === project.project}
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

                  <div class="index-library-list">
                      {#if isIndexLibraryLoading}
                          <div class="index-library-empty">{t('index.loading_sessions')}</div>
                      {:else if indexLibraryItems.length === 0}
                          <div class="index-library-empty">{t('index.no_sessions')}</div>
                      {:else}
                          {#each indexLibraryItems as item}
                              <button class="index-library-item" type="button" onclick={() => handleIndexSessionClick(item)}>
                                  <div class="index-library-item-top">
                                      <strong>{indexedSessionTitle(item)}</strong>
                                      <span class="index-provider-pill">{providerDisplayName(item.providerId)}</span>
                                  </div>
                                  <div class="index-library-meta">
                                      <span class="meta-item">{@html getIcon('project', 12)} {item.projectName || baseName(item.project) || item.project}</span>
                                      <span class="meta-item">{@html getIcon('message', 12)} {t('common.count.messages', { count: item.messageCount })}</span>
                                      <span class="meta-item">{@html getIcon('clock', 12)} {formatTimestamp(item.lastActiveAt ?? item.createdAt)}</span>
                                  </div>
                                  {#if item.model}
                                      <div class="index-library-extra">
                                          <span>{t('common.model')}: {item.model}</span>
                                      </div>
                                  {/if}
                              </button>
                          {/each}
                      {/if}
                  </div>

                  <div class="index-library-pagination">
                      <span class="index-pagination-info">{indexPaginationText}</span>
                      <div class="index-pagination-actions">
                          <button
                              class="index-page-btn"
                              type="button"
                              onclick={() => void changeIndexLibraryPage(indexLibraryPage - 1)}
                              disabled={isIndexLibraryLoading || indexLibraryPage <= 1}
                          >
                              {t('actions.previous')}
                          </button>
                          <button
                              class="index-page-btn"
                              type="button"
                              onclick={() => void changeIndexLibraryPage(indexLibraryPage + 1)}
                              disabled={isIndexLibraryLoading || indexLibraryPage >= indexLibraryPageCount}
                          >
                              {t('actions.next')}
                          </button>
                      </div>
                  </div>
              </div>
          {/if}
      </div>
  </div>

  <div
      class="confirm-modal"
      class:active={!!deleteTarget}
      role="button"
      tabindex="0"
      onclick={(e) => e.target === e.currentTarget && closeDeleteDialog()}
      onkeydown={(e) => e.key === 'Escape' && closeDeleteDialog()}
  >
      <div class="confirm-card">
          <div class="confirm-badge">{@html getIcon('trash', 16)}</div>
          <h3>{t('detail.delete_confirm_title')}</h3>
          <p>
              {#if deleteTarget}
                  {t('detail.delete_confirm_body', { title: sessionTitle(deleteTarget) })}
              {/if}
          </p>
          {#if deleteTarget}
              <div class="confirm-meta">
                  {#if showSessionIds}
                      <span>{t('common.id')}: {deleteTarget.sessionId}</span>
                  {/if}
                  <span>{t('common.provider')}: {deleteTarget.providerId}</span>
              </div>
          {/if}
          <div class="confirm-actions">
              <button class="btn-secondary" onclick={closeDeleteDialog} type="button" disabled={isDeleting}>
                  {t('actions.cancel')}
              </button>
              <button class="btn-danger" onclick={confirmDeleteSession} type="button" disabled={isDeleting}>
                  {@html getIcon('trash', 14)} {isDeleting ? t('actions.deleting') : t('actions.delete_session')}
              </button>
          </div>
      </div>
  </div>
</div>
{/if}

<style>
  /* All styles come from public/css/style.css */
</style>
