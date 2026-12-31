// Mirrors of the Rust DTOs (serde camelCase). Keep in sync with `src-tauri/src`.

export type IsoDateTime = string;

export interface Vn {
  steamAppId: number | null;
  architecture: string;
  autoHook: boolean;
  launchMode: "steam" | "direct";
  id: number;
  vnUuid: string | null;
  title: string;
  originalTitle: string | null;
  readingStatus: string;
  exePath: string;
  launchArgs: string | null;
  winePrefix: string | null;
  wineBinary: string | null;
  coverLocalPath: string | null;
  coverRemoteUrl: string | null;
  notes: string | null;
  jitenDeckId: number | null;
  vndbId: string | null;
  totalCharsJiten: number | null;
  difficultyScore: number | null;
  coveragePct: number | null;
  uniqueCoveragePct: number | null;
  lastJitenSyncAt: IsoDateTime | null;
  lastPlayedAt: IsoDateTime | null;
  createdAt: IsoDateTime;
  updatedAt: IsoDateTime | null;
  deletedAt: IsoDateTime | null;
  totalActiveSeconds: number;
}

export interface VnInput {
  steamAppId?: number | null;
  autoHook?: boolean;
  title: string;
  originalTitle?: string | null;
  readingStatus?: string | null;
  exePath: string;
  launchArgs?: string | null;
  winePrefix?: string | null;
  wineBinary?: string | null;
  coverRemoteUrl?: string | null;
  notes?: string | null;
  jitenDeckId?: number | null;
  vndbId?: string | null;
}

export interface SaveVnResult {
  vn: Vn;
  warning: string | null;
}

export type VnSort =
  "coverageDesc" | "difficultyAsc" | "difficultyDesc" | "lastPlayed" | "title";

export interface VnFilter {
  search?: string | null;
  minDifficulty?: number | null;
  maxDifficulty?: number | null;
  minCoverage?: number | null;
  maxCoverage?: number | null;
  sort: VnSort;
}

export interface ReadingSession {
  id: number;
  vnId: number;
  startedAt: IsoDateTime;
  endedAt: IsoDateTime | null;
  activeSeconds: number;
  charsRead: number;
  linesRead: number;
}

export interface TextLine {
  id: number;
  sessionId: number;
  vnId: number;
  content: string;
  charCount: number;
  capturedAt: IsoDateTime;
}

export interface RunningGame {
  vnId: number;
  sessionId: number;
  pid: number | null;
  startedAt: IsoDateTime;
}

export interface JitenDeckPreview {
  deckId: number;
  title: string;
  originalTitle: string | null;
  romajiTitle: string | null;
  englishTitle: string | null;
  coverUrl: string | null;
  difficulty: number | null;
  characterCount: number | null;
  coverage: number | null;
  uniqueCoverage: number | null;
  vndbId: string | null;
  releaseYear: number | null;
}

export interface RefreshFailure {
  vnId: number;
  title: string;
  message: string;
}

export interface RefreshSummary {
  total: number;
  updated: number;
  failed: RefreshFailure[];
  aborted: string | null;
}

export interface AppSettings {
  defaultWineBinary: string | null;
  defaultWinePrefix: string | null;
  globalLaunchArgs: string | null;
  uiLanguage: string;

  // Phase 2: Texthooker, telemetry & reader preferences
  texthookWsUrl: string;
  texthookDedupMs: number;
  afkTimeoutSecs: number;
  autoOpenReader: boolean;
  readerFontSize: number;
  readerLineHeight: number;
  readerFontFamily: string;
  readerAlwaysOnTop: boolean;

  // v1.1.0: Onboarding, reading goals & multi-device sync
  onboardingCompleted: boolean;
  onboardingVersion: number;
  dailyCharGoal: number | null;
  syncMode: "local" | "folder" | "github" | string;
  syncFolderPath: string | null;
  syncAutoEnabled: boolean;
  syncLastAt: string | null;
  syncGithubUser: string | null;
  syncGithubGistId: string | null;
  syncGithubClientId: string | null;
}

export interface RunnerOption {
  label: string;
  command: string;
  available: boolean;
}

export interface PlatformInfo {
  os: string;
  usesCompatLayer: boolean;
  defaultRunner: string | null;
  runners: RunnerOption[];
}

export interface AppInfo {
  version: string;
  paths: { dataDir: string; dbPath: string; coversDir: string; backupsDir: string };
}

export interface JitenKeyStatus {
  configured: boolean;
  masked: string | null;
  valid: boolean | null;
  message: string | null;
}

// ---- Phase 2: Texthooker, Telemetry & Stats --------------------------------

export type TexthookStatus =
  "disconnected" | "connecting" | "connected" | "error";

export interface TexthookStatusEvent {
  status: TexthookStatus;
  url: string;
  message: string | null;
}

export interface ReaderLineEvent {
  id: number;
  vnId: number | null;
  sessionId: number | null;
  content: string;
  charCount: number;
  capturedAt: IsoDateTime;
}

export type TelemetrySource = "none" | "launcher" | "manual";

export interface TelemetrySnapshot {
  vnId: number | null;
  sessionId: number | null;
  source: TelemetrySource;
  charsRead: number;
  linesRead: number;
  activeSeconds: number;
  cpm: number;
  cph: number;
  pausedAfk: boolean;
  afkTimeoutSecs: number;
  lastActivityAt: IsoDateTime | null;
}

export interface StatsSummary {
  totalChars: number;
  totalActiveSeconds: number;
  totalLines: number;
  averageCph: number;
  currentStreakDays: number;
  longestStreakDays: number;
  activeDays: number;
}

export interface DailyActivity {
  date: string;
  charsRead: number;
  activeSeconds: number;
  linesRead: number;
  cph: number;
}

export interface VnProgress {
  vnId: number;
  title: string;
  originalTitle: string | null;
  coverLocalPath: string | null;
  coverRemoteUrl: string | null;
  lastJitenSyncAt: IsoDateTime | null;
  charsRead: number;
  activeSeconds: number;
  linesRead: number;
  totalCharsJiten: number | null;
  averageCph: number;
  progressPct: number | null;
  estimatedRemainingHours: number | null;
}

export interface StatsOverview {
  summary: StatsSummary;
  daily: DailyActivity[];
  vnProgress: VnProgress[];
}

// ---- Events --------------------------------------------------------------

export interface SessionEvent {
  vnId: number;
  sessionId: number;
  status: "started" | "ended";
  startedAt: IsoDateTime;
  endedAt: IsoDateTime | null;
  activeSeconds: number;
  exitCode: number | null;
}

export interface RefreshProgress {
  current: number;
  total: number;
  vnId: number | null;
  title: string | null;
  error: string | null;
  done: boolean;
}

// ---- Errors ----------------------------------------------------------------

export type AppErrorKind =
  | "database"
  | "jitenNotFound"
  | "jitenUnauthorized"
  | "jitenRateLimited"
  | "jitenHttp"
  | "jitenNetwork"
  | "jitenDecode"
  | "secret"
  | "platform"
  | "io"
  | "notFound"
  | "validation"
  | "conflict"
  | "tauri";

export interface AppError {
  kind: AppErrorKind;
  message: string;
}

export type KnownState =
  "new" | "young" | "mature" | "mastered" | "blacklisted";
export interface DictionaryMatch {
  contextCue?: string | null;
  ruby: [string, string][];
  matchedText: string;
  matchLen: number;
  expression: string;
  reading: string;
  morphemes: string[];
  deinflectionChain: string[];
  posTags: string[];
  glosses: string[];
  jitenGlobalRank: number | null;
  jitenVnRank: number | null;
  knownState: KnownState;
  inAnki: boolean;
}
export interface DictionaryPreferences {
  url: string;
  decks: string[];
  expression: string;
  reading: string;
  skipSuspended: boolean;
  directHover: boolean;
}
export interface DictionaryStatus {
  jitenSynced: boolean;
  sources: [string, number, string][];
  ranks: [number, number];
  counts: Partial<Record<KnownState, number>>;
}

export interface MiningSettings {
  deck: string;
  model: string;
  tags: string[];
  fields: Record<
    | "word"
    | "reading"
    | "sentence"
    | "meaning"
    | "frequency"
    | "picture"
    | "audio",
    string
  >;
  allowDuplicates: boolean;
  highlight: boolean;
  image: boolean;
  imageMaxWidth: number;
  imageQuality: number;
  windowTitle: string;
  fallback: boolean;
  audio: boolean;
  channels: number;
  audioBufferSecs: number;
  prePadMs: number;
  postPadMs: number;
  maxDurationMs: number;
  monitor: boolean;
}
export interface RecordingStatus {
  enabled: boolean;
  active: boolean;
  bufferedMs: number;
  source: string;
  pinned: string | null;
}
export interface MediaPreview {
  probeSource: string;
  thumbnail: string | null;
  warning: string | null;
  durationMs: number;
  status: RecordingStatus;
}
export interface MineResult {
  noteId: number;
  attachedImage: boolean;
  attachedAudio: boolean;
  warnings: string[];
  knownState: KnownState;
}
export interface CapturableWindow {
  id: string;
  pid: number;
  title: string;
}

// ---- v1.1.0: Onboarding, WebSocket Probe & Multi-Device Sync ----------------

export interface TexthookProbeResult {
  status: "connected" | "refused" | "timeout" | "invalidUrl" | "error";
  url: string;
  detail: string | null;
}

export interface OpenOnboardingEvent {
  step: number;
}

export interface SyncStatus {
  mode: "local" | "folder" | "github" | string;
  deviceId: string;
  lastSyncAt: IsoDateTime | null;
  autoEnabled: boolean;
  folderPath: string | null;
  githubUser: string | null;
  githubConnected: boolean;
  githubClientIdConfigured: boolean;
  hasCompileTimeClientId: boolean;
  customGithubClientId: string | null;
  backupsDir: string;
}

export interface MergeStats {
  vnsTotal: number;
  vnsAddedFromRemote: number;
  vnsUpdatedFromRemote: number;
  sessionsTotal: number;
  sessionsAddedFromRemote: number;
  knownWordsTotal: number;
  knownWordsChangedFromRemote: number;
  preferencesFromRemote: boolean;
}

export interface SyncOutcome {
  provider: string;
  syncedAt: IsoDateTime;
  revision: number;
  pushed: boolean;
  stats: MergeStats;
}

export type ImportMode = "merge" | "replace";

export interface SnapshotApplyStats {
  vnsApplied: number;
  sessionsApplied: number;
  knownWordsApplied: number;
}

export interface ImportOutcome {
  mode: ImportMode;
  backupPath: string;
  applied: SnapshotApplyStats;
  mergeStats: MergeStats | null;
}

export interface PortableExportSummary {
  path: string;
  vnCount: number;
  sessionCount: number;
  knownWordCount: number;
  schemaVersion: number;
}

export interface DeviceFlowStart {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
}

export interface GitHubAuthPollResult {
  status: "pending" | "slowDown" | "authorized" | "expired" | "denied";
  username: string | null;
  interval: number | null;
}
