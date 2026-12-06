export type Risk = "safe" | "review" | "protected";
export type CleanMode = "recycle" | "permanent";
export type ViewName = "dashboard" | "scan" | "large" | "history" | "settings" | "safety";

export interface DiskInfo {
  mount: string;
  totalBytes: number;
  freeBytes: number;
  usedBytes: number;
  freePercent: number;
}

export interface ScanItem {
  id: string;
  ruleId: string;
  name: string;
  category: string;
  risk: Risk;
  paths: string[];
  size: number;
  fileCount: number;
  lastModified: string | null;
  impact: string;
  defaultSelected: boolean;
  selectable: boolean;
  blockedReason: string | null;
  requiresAdmin: boolean;
  note: string | null;
}

export interface ScanResult {
  sessionId: string;
  startedAt: string;
  finishedAt: string;
  durationMs: number;
  filesScanned: number;
  skippedCount: number;
  bytesFound: number;
  items: ScanItem[];
  disk: DiskInfo;
  rulesVersion: number;
  platform: string;
}

export interface ScanProgress {
  phase: "scanning" | "done" | string;
  currentRule: string;
  filesScanned: number;
  bytesFound: number;
  ruleIndex: number;
  ruleTotal: number;
}

export interface CleanRequest {
  itemIds: string[];
  mode: CleanMode;
  confirmation: string;
}

export interface CleanAction {
  itemId: string;
  path: string;
  status: "deleted" | "skipped" | "failed" | string;
  error: string | null;
}

export interface CleanResult {
  processedBytes: number;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  actions: CleanAction[];
  disk: DiskInfo;
  mode: CleanMode;
  durationMs: number;
}

export interface HistoryEntry {
  id: string;
  kind: "scan" | "clean" | string;
  startedAt: string;
  finishedAt: string;
  bytes: number;
  itemCount: number;
  status: string;
  mode: string | null;
  platform: string;
  rulesVersion: number;
}

export interface Settings {
  exclusions: string[];
  useTrash: boolean;
  showReport: boolean;
  language: string;
  theme: string;
  allowAdmin: boolean;
}

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  isAdmin: boolean;
  rulesVersion: number;
  ruleCount: number;
  dataDir: string;
}

export interface ProtectedPath {
  path: string;
  reason: string;
}

export interface SecurityStatus {
  software: string[];
  note: string;
}
