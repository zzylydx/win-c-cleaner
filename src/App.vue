<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import Icon from "./components/Icon.vue";
import { api } from "./api";
import type {
  AppInfo,
  CleanMode,
  CleanResult,
  DiskInfo,
  HistoryEntry,
  ProtectedPath,
  ScanItem,
  ScanProgress,
  ScanResult,
  SecurityStatus,
  Settings,
  ViewName,
} from "./types";

const view = ref<ViewName>("dashboard");
const appInfo = ref<AppInfo | null>(null);
const disk = ref<DiskInfo>({
  mount: "",
  totalBytes: 0,
  freeBytes: 0,
  usedBytes: 0,
  freePercent: 0,
});
const scanResult = ref<ScanResult | null>(null);
const history = ref<HistoryEntry[]>([]);
const settings = ref<Settings>({
  exclusions: [],
  useTrash: true,
  showReport: true,
  language: "zh-CN",
  theme: "system",
  allowAdmin: false,
});
const protectedPaths = ref<ProtectedPath[]>([]);
const security = ref<SecurityStatus | null>(null);
const loading = ref(true);
const scanning = ref(false);
const scanProgress = ref<ScanProgress | null>(null);
const reviewOpen = ref(false);
const reviewFilter = ref("all");
const selected = ref<Set<string>>(new Set());
const cleanMode = ref<CleanMode>("recycle");
const confirmation = ref("");
const cleaning = ref(false);
const success = ref<CleanResult | null>(null);
const toast = ref<{ text: string; error?: boolean } | null>(null);
let toastTimer: number | undefined;

const navItems: { key: ViewName; label: string; icon: string }[] = [
  { key: "dashboard", label: "仪表盘", icon: "grid" },
  { key: "scan", label: "扫描清理", icon: "scan" },
  { key: "large", label: "大文件", icon: "folder" },
  { key: "history", label: "历史记录", icon: "history" },
  { key: "settings", label: "设置", icon: "settings" },
  { key: "safety", label: "安全中心", icon: "shield" },
];

const categoryMeta = [
  { key: "system", name: "系统缓存", desc: "临时文件、崩溃转储、系统缓存", icon: "disk", tone: "blue-soft" },
  { key: "browser", name: "浏览器缓存", desc: "Chrome / Edge / Firefox 缓存", icon: "browser", tone: "violet-soft" },
  { key: "developer", name: "开发工具缓存", desc: "npm / pip / Gradle / JetBrains", icon: "code", tone: "teal-soft" },
  { key: "apps", name: "应用更新包", desc: "旧安装包与待更新缓存", icon: "box", tone: "amber-soft" },
] as const;

const pageTitle = computed(() => navItems.find((item) => item.key === view.value)?.label ?? "仪表盘");
const pageSubtitle = computed(() => {
  switch (view.value) {
    case "scan":
      return "只读扫描、逐项审核，确认后才执行清理";
    case "large":
      return "大文件扫描为 P1 能力，本版本暂不提供删除入口";
    case "history":
      return "所有扫描与清理记录都保存在本地";
    case "settings":
      return "排除项、清理偏好与本地隐私设置";
    case "safety":
      return "受保护路径、规则与安全软件冲突说明";
    default:
      return "安全、透明地释放磁盘空间";
  }
});
const platformLabel = computed(() => {
  const platform = appInfo.value?.platform;
  if (platform === "windows") return "Windows";
  if (platform === "macos") return "macOS";
  if (platform === "linux") return "Linux";
  return "本机";
});
const diskLabel = computed(() => disk.value.mount || (appInfo.value?.platform === "windows" ? "C:" : "/"));
const items = computed(() => scanResult.value?.items ?? []);
const safeItems = computed(() => items.value.filter((item) => item.risk === "safe"));
const reviewItems = computed(() => items.value.filter((item) => item.risk === "review"));
const selectedItems = computed(() => items.value.filter((item) => selected.value.has(item.id)));
const safeBytes = computed(() => sumBytes(safeItems.value));
const reviewBytes = computed(() => sumBytes(reviewItems.value));
const selectedBytes = computed(() => sumBytes(selectedItems.value));
const expectedFree = computed(() => disk.value.freeBytes + selectedBytes.value);
const freeParts = computed(() => bytesParts(disk.value.freeBytes));
const usedPercent = computed(() =>
  disk.value.totalBytes > 0 ? Math.min(100, (disk.value.usedBytes / disk.value.totalBytes) * 100) : 0,
);
const donutDash = computed(() => `${Math.max(0, Math.min(100, disk.value.freePercent)) * 4.5239} 452`);
const categories = computed(() =>
  categoryMeta.map((meta) => {
    const categoryItems = items.value.filter((item) => item.category === meta.key);
    return {
      ...meta,
      size: sumBytes(categoryItems),
      count: categoryItems.length,
      risk: categoryItems.some((item) => item.risk === "review") ? "review" : "safe",
    };
  }),
);
const suggestions = computed(() =>
  items.value.filter((item) => item.size > 0).sort((a, b) => b.size - a.size).slice(0, 8),
);
const lastScanLabel = computed(() => {
  const entry = history.value.find((item) => item.kind === "scan");
  return entry ? formatDate(entry.finishedAt) : "从未扫描";
});
const scanPercent = computed(() => {
  if (scanProgress.value?.phase === "done") return 100;
  const total = scanProgress.value?.ruleTotal ?? 0;
  const index = scanProgress.value?.ruleIndex ?? 0;
  if (total <= 0) return 0;
  return Math.min(99, Math.round((index / total) * 100));
});
const filteredSafe = computed(() => safeItems.value.filter(matchesFilter));
const filteredReview = computed(() => reviewItems.value.filter(matchesFilter));
const protectedPreview = computed(() => (reviewFilter.value === "all" ? protectedPaths.value.slice(0, 4) : []));
const filterLabel = computed(() => {
  if (reviewFilter.value === "all") return "全部项目";
  if (reviewFilter.value === "safe") return "推荐清理";
  if (reviewFilter.value === "review") return "需要确认";
  return categoryMeta.find((item) => item.key === reviewFilter.value)?.name ?? "筛选结果";
});
const canClean = computed(() => selected.value.size > 0 && !cleaning.value);
const permanentReady = computed(() => cleanMode.value === "recycle" || confirmation.value.trim() === "永久删除");
const exclusionsText = computed({
  get: () => settings.value.exclusions.join("\n"),
  set: (value: string) => {
    settings.value = {
      ...settings.value,
      exclusions: value
        .split("\n")
        .map((line) => line.trim())
        .filter(Boolean),
    };
  },
});

function sumBytes(list: ScanItem[]): number {
  return list.reduce((sum, item) => sum + item.size, 0);
}

function bytesParts(bytes: number): { value: string; unit: string } {
  if (!bytes) return { value: "0", unit: "B" };
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return {
    value: value >= 100 || index === 0 ? value.toFixed(0) : value.toFixed(1),
    unit: units[index],
  };
}

function formatBytes(bytes: number): string {
  if (!bytes) return "0 B";
  const parts = bytesParts(bytes);
  return `${parts.value} ${parts.unit}`;
}

function formatDate(value: string | null | undefined): string {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString("zh-CN", { hour12: false });
}

function showToast(text: string, error = false) {
  toast.value = { text, error };
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = null;
  }, 3600);
}

function riskLabel(risk: string): string {
  if (risk === "safe") return "安全";
  if (risk === "review") return "需确认";
  if (risk === "protected") return "受保护";
  return risk;
}

function riskPill(risk: string): string {
  if (risk === "safe") return "green";
  if (risk === "review") return "amber";
  return "gray";
}

function categoryIcon(category: string): string {
  return categoryMeta.find((item) => item.key === category)?.icon ?? "box";
}

function categoryTone(category: string): string {
  return categoryMeta.find((item) => item.key === category)?.tone ?? "gray-soft";
}

function itemPath(item: ScanItem): string {
  if (!item.paths.length) return "路径不可用";
  return item.paths.length > 1 ? `${item.paths[0]} 等 ${item.paths.length} 个位置` : item.paths[0];
}

function matchesFilter(item: ScanItem): boolean {
  if (reviewFilter.value === "all") return true;
  if (reviewFilter.value === "safe" || reviewFilter.value === "review") {
    return item.risk === reviewFilter.value;
  }
  return item.category === reviewFilter.value;
}

async function loadAll() {
  loading.value = true;
  try {
    const [info, diskInfo, loadedSettings, loadedHistory, loadedProtected, loadedSecurity] =
      await Promise.all([
        api.getAppInfo(),
        api.getDiskInfo(),
        api.getSettings(),
        api.getHistory(),
        api.getProtectedPaths(),
        api.getSecurityStatus(),
      ]);
    appInfo.value = info;
    disk.value = diskInfo;
    settings.value = loadedSettings;
    history.value = loadedHistory;
    protectedPaths.value = loadedProtected;
    security.value = loadedSecurity;
  } catch (error) {
    showToast(String(error), true);
  } finally {
    loading.value = false;
  }
}

async function refreshHistory() {
  try {
    history.value = await api.getHistory();
  } catch (error) {
    showToast(String(error), true);
  }
}

async function refreshDisk() {
  try {
    disk.value = await api.getDiskInfo();
  } catch (error) {
    showToast(String(error), true);
  }
}

function applyScan(result: ScanResult) {
  scanResult.value = result;
  disk.value = result.disk;
  selected.value = new Set(
    result.items.filter((item) => item.defaultSelected && item.selectable).map((item) => item.id),
  );
  reviewFilter.value = "all";
  view.value = "scan";
}

async function runScan() {
  if (scanning.value) return;
  scanning.value = true;
  scanProgress.value = {
    phase: "scanning",
    currentRule: "准备扫描…",
    filesScanned: 0,
    bytesFound: 0,
    ruleIndex: 0,
    ruleTotal: appInfo.value?.ruleCount ?? 0,
  };
  let unlisten: (() => void) | undefined;
  try {
    unlisten = await api.onScanProgress((progress) => {
      scanProgress.value = progress;
    });
    const result = await api.scan();
    applyScan(result);
    await refreshHistory();
    showToast(`扫描完成，发现 ${formatBytes(result.bytesFound)} 可清理数据`);
  } catch (error) {
    const message = String(error);
    if (message.includes("取消")) {
      showToast("扫描已取消");
    } else {
      showToast(message, true);
    }
  } finally {
    unlisten?.();
    scanning.value = false;
  }
}

async function cancelScan() {
  try {
    await api.cancelScan();
    if (scanProgress.value) {
      scanProgress.value = { ...scanProgress.value, currentRule: "正在取消…" };
    }
  } catch (error) {
    showToast(String(error), true);
  }
}

function selectView(next: ViewName) {
  view.value = next;
  if (next === "history") void refreshHistory();
  if (next === "dashboard") void refreshDisk();
}

function openReview(filter = "all") {
  reviewFilter.value = filter;
  reviewOpen.value = true;
}

function toggleItem(item: ScanItem) {
  if (!item.selectable) return;
  const next = new Set(selected.value);
  if (next.has(item.id)) {
    next.delete(item.id);
  } else {
    next.add(item.id);
  }
  selected.value = next;
}

function selectAllSafe() {
  selected.value = new Set(
    safeItems.value.filter((item) => item.selectable).map((item) => item.id),
  );
}

function clearSelection() {
  selected.value = new Set();
}

async function confirmClean() {
  if (!canClean.value) return;
  if (!permanentReady.value) {
    showToast("永久删除需要输入「永久删除」", true);
    return;
  }
  cleaning.value = true;
  try {
    const request = {
      itemIds: [...selected.value],
      mode: cleanMode.value,
      confirmation: cleanMode.value === "recycle" ? "清理" : confirmation.value.trim(),
    };
    const result = await api.clean(request);
    success.value = result;
    disk.value = result.disk;
    if (scanResult.value) {
      const cleaned = new Set(selected.value);
      const remaining = scanResult.value.items.filter((item) => !cleaned.has(item.id));
      scanResult.value = {
        ...scanResult.value,
        items: scanResult.value.items.map((item) =>
          cleaned.has(item.id)
            ? {
                ...item,
                size: 0,
                fileCount: 0,
                selectable: false,
                defaultSelected: false,
                blockedReason: "本次已处理",
              }
            : item,
        ),
        bytesFound: sumBytes(remaining),
      };
    }
    selected.value = new Set();
    reviewOpen.value = false;
    confirmation.value = "";
    await refreshHistory();
    showToast(`已处理 ${formatBytes(result.processedBytes)}`);
  } catch (error) {
    showToast(String(error), true);
  } finally {
    cleaning.value = false;
  }
}

function closeSuccess() {
  success.value = null;
  view.value = "dashboard";
  void refreshDisk();
}

async function saveSettings() {
  try {
    settings.value = await api.saveSettings(settings.value);
    showToast("设置已保存");
  } catch (error) {
    showToast(String(error), true);
  }
}

async function clearHistory() {
  if (!window.confirm("确定清空本地历史记录？")) return;
  try {
    await api.clearHistory();
    history.value = [];
    showToast("历史记录已清空");
  } catch (error) {
    showToast(String(error), true);
  }
}

async function openPath(path: string) {
  try {
    await api.openPath(path);
  } catch (error) {
    showToast(String(error), true);
  }
}

function toggleUseTrash() {
  settings.value = { ...settings.value, useTrash: !settings.value.useTrash };
}

function toggleShowReport() {
  settings.value = { ...settings.value, showReport: !settings.value.showReport };
}

function toggleAllowAdmin() {
  settings.value = { ...settings.value, allowAdmin: !settings.value.allowAdmin };
}

function handleKey(event: KeyboardEvent) {
  if (event.key !== "Escape") return;
  if (success.value) {
    closeSuccess();
  } else if (reviewOpen.value) {
    reviewOpen.value = false;
  }
}

onMounted(() => {
  void loadAll();
  window.addEventListener("keydown", handleKey);
});

onUnmounted(() => {
  window.removeEventListener("keydown", handleKey);
  if (toastTimer) window.clearTimeout(toastTimer);
});
</script>

<template>
  <svg class="svg-sprite" aria-hidden="true">
    <symbol id="i-grid" viewBox="0 0 24 24"><rect x="3" y="3" width="7" height="7" rx="2" /><rect x="14" y="3" width="7" height="7" rx="2" /><rect x="3" y="14" width="7" height="7" rx="2" /><rect x="14" y="14" width="7" height="7" rx="2" /></symbol>
    <symbol id="i-scan" viewBox="0 0 24 24"><path d="M4 8V5a1 1 0 0 1 1-1h3" /><path d="M16 4h3a1 1 0 0 1 1 1v3" /><path d="M20 16v3a1 1 0 0 1-1 1h-3" /><path d="M8 20H5a1 1 0 0 1-1-1v-3" /><circle cx="12" cy="12" r="3.2" /><path d="M12 6.5v2M12 15.5v2M6.5 12h2M15.5 12h2" /></symbol>
    <symbol id="i-folder" viewBox="0 0 24 24"><path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z" /><path d="M3.5 10h17" /></symbol>
    <symbol id="i-history" viewBox="0 0 24 24"><path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1" /><path d="M3.5 4.5V9H8" /><path d="M12 7.5V12l3 2" /></symbol>
    <symbol id="i-settings" viewBox="0 0 24 24"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2 2-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V20h-2.8v-.1a1.7 1.7 0 0 0-1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1-2-2 .1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H4v-2.8h.1a1.7 1.7 0 0 0 1.5-1 1.7 1.7 0 0 0-.3-1.9l-.1-.1 2-2 .1.1a1.7 1.7 0 0 0 1.9.3 1.7 1.7 0 0 0 1-1.5V4h2.8v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1 2 2-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.5 1h.1v2.8h-.1a1.7 1.7 0 0 0-1.5 1Z" /></symbol>
    <symbol id="i-shield" viewBox="0 0 24 24"><path d="M12 3 5 6v5.5c0 4.4 2.8 7.7 7 9.5 4.2-1.8 7-5.1 7-9.5V6l-7-3Z" /><path d="m9 12 2 2 4-4" /></symbol>
    <symbol id="i-disk" viewBox="0 0 24 24"><ellipse cx="12" cy="6" rx="7" ry="3" /><path d="M5 6v6c0 1.7 3.1 3 7 3s7-1.3 7-3V6" /><path d="M5 12v6c0 1.7 3.1 3 7 3s7-1.3 7-3v-6" /></symbol>
    <symbol id="i-code" viewBox="0 0 24 24"><path d="m8 8-4 4 4 4" /><path d="m16 8 4 4-4 4" /><path d="m13.5 5-3 14" /></symbol>
    <symbol id="i-browser" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5" /><path d="M3.5 12h17" /><path d="M12 3.5c2.2 2.3 3.4 5.3 3.4 8.5s-1.2 6.2-3.4 8.5c-2.2-2.3-3.4-5.3-3.4-8.5S9.8 5.8 12 3.5Z" /></symbol>
    <symbol id="i-box" viewBox="0 0 24 24"><path d="m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Z" /><path d="m4 7.5 8 4.5 8-4.5" /><path d="M12 12v9" /></symbol>
    <symbol id="i-search" viewBox="0 0 24 24"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.5 4.5" /></symbol>
    <symbol id="i-close" viewBox="0 0 24 24"><path d="m6 6 12 12M18 6 6 18" /></symbol>
    <symbol id="i-check" viewBox="0 0 24 24"><path d="m5 12.5 4.5 4.5L19 7" /></symbol>
    <symbol id="i-alert" viewBox="0 0 24 24"><path d="M12 4 3.5 19h17L12 4Z" /><path d="M12 9v4.5" /><circle cx="12" cy="16.5" r=".8" fill="currentColor" stroke="none" /></symbol>
    <symbol id="i-trash" viewBox="0 0 24 24"><path d="M4 7h16" /><path d="M9 7V5h6v2" /><path d="m6.5 7 .8 12h9.4l.8-12" /><path d="M10 11v4M14 11v4" /></symbol>
    <symbol id="i-info" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5" /><path d="M12 11v5" /><circle cx="12" cy="8" r=".8" fill="currentColor" stroke="none" /></symbol>
    <symbol id="i-clock" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5" /><path d="M12 7.5V12l3 2" /></symbol>
    <symbol id="i-arrow" viewBox="0 0 24 24"><path d="M5 12h14" /><path d="m14 7 5 5-5 5" /></symbol>
    <symbol id="i-spark" viewBox="0 0 24 24"><path d="m12 3 1.7 5.3L19 10l-5.3 1.7L12 17l-1.7-5.3L5 10l5.3-1.7L12 3Z" /><path d="m19 16 .7 2.3L22 19l-2.3.7L19 22l-.7-2.3L16 19l2.3-.7L19 16Z" /></symbol>
    <symbol id="i-admin" viewBox="0 0 24 24"><circle cx="12" cy="8" r="3.5" /><path d="M5 20c.7-3.5 3.5-5.5 7-5.5s6.3 2 7 5.5" /></symbol>
    <symbol id="i-chart" viewBox="0 0 24 24"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2" /></symbol>
    <symbol id="i-external" viewBox="0 0 24 24"><path d="M14 4h6v6" /><path d="m20 4-9 9" /><path d="M19 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h5" /></symbol>
    <symbol id="i-file" viewBox="0 0 24 24"><path d="M6 3h7l5 5v13H6V3Z" /><path d="M13 3v5h5" /><path d="M9 13h6M9 17h4" /></symbol>
    <symbol id="i-app" viewBox="0 0 24 24"><rect x="4" y="4" width="6" height="6" rx="1.5" /><rect x="14" y="4" width="6" height="6" rx="1.5" /><rect x="4" y="14" width="6" height="6" rx="1.5" /><rect x="14" y="14" width="6" height="6" rx="1.5" /></symbol>
    <symbol id="i-chevron" viewBox="0 0 24 24"><path d="m9 6 6 6-6 6" /></symbol>
    <symbol id="i-refresh" viewBox="0 0 24 24"><path d="M20 11a8 8 0 1 0-2.3 6.7" /><path d="M20 4v7h-7" /></symbol>
  </svg>

  <div class="app">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark"><span>C</span></div>
        <div class="brand-text">
          <strong>C 盘清理助手</strong>
          <span>WIN CLEANER</span>
        </div>
      </div>

      <nav class="nav" aria-label="主导航">
        <button
          v-for="item in navItems"
          :key="item.key"
          class="nav-item"
          :class="{ active: view === item.key }"
          @click="selectView(item.key)"
        >
          <Icon :name="item.icon" />
          <span>{{ item.label }}</span>
        </button>
      </nav>

      <div class="sidebar-foot">
        <div class="safety-mini">
          <div class="safety-mini-icon"><Icon name="shield" /></div>
          <div>
            <strong>安全模式</strong>
            <span>只清理可再生成数据</span>
          </div>
        </div>
        <div class="version">v{{ appInfo?.version ?? "0.1.0" }} · Apache-2.0</div>
      </div>
    </aside>

    <main class="main">
      <header class="topbar">
        <div class="title-block">
          <div class="eyebrow">{{ platformLabel }} / {{ diskLabel }}</div>
          <h1>{{ pageTitle }}</h1>
          <p>{{ pageSubtitle }}</p>
        </div>
        <div class="top-actions">
          <span class="demo-chip"><span class="dot"></span>只读扫描 · 确认后清理</span>
          <span class="pill" :class="appInfo?.isAdmin ? 'blue' : 'gray'">
            {{ appInfo?.isAdmin ? "管理员" : "普通用户" }}
          </span>
          <button class="btn btn-primary" :disabled="scanning" @click="runScan">
            <Icon name="scan" />
            {{ scanning ? "扫描中…" : "立即扫描" }}
          </button>
          <div class="avatar">C</div>
        </div>
      </header>

      <!-- 仪表盘 -->
      <section v-if="view === 'dashboard'" class="view active">
        <div class="grid hero-grid">
          <article class="card hero">
            <div class="hero-copy">
              <div v-if="scanResult" class="status-pill green">
                <span class="dot"></span>扫描完成 · {{ lastScanLabel }}
              </div>
              <div v-else class="status-pill blue">
                <span class="dot blue"></span>尚未扫描
              </div>
              <div class="hero-label">{{ diskLabel }} 可用空间</div>
              <div class="hero-number">
                <strong>{{ freeParts.value }}</strong><span>{{ freeParts.unit }}</span>
              </div>
              <div class="hero-meta">
                共 {{ formatBytes(disk.totalBytes) }} · 已用 <b>{{ formatBytes(disk.usedBytes) }}</b>
              </div>
              <div class="meter"><span :style="{ width: usedPercent + '%' }"></span></div>
              <div class="hero-stats">
                <div><span>安全可清理</span><strong class="green-text">{{ formatBytes(safeBytes) }}</strong></div>
                <div><span>需要确认</span><strong class="amber-text">{{ formatBytes(reviewBytes) }}</strong></div>
                <div>
                  <span>上次耗时</span>
                  <strong>{{ scanResult ? `${(scanResult.durationMs / 1000).toFixed(1)} 秒` : "—" }}</strong>
                </div>
              </div>
            </div>
            <div class="hero-visual" aria-hidden="true">
              <div class="blob blob-a"></div>
              <div class="blob blob-b"></div>
              <div class="donut">
                <svg viewBox="0 0 180 180" class="donut-svg">
                  <defs>
                    <linearGradient id="donutGrad" x1="0" y1="0" x2="1" y2="1">
                      <stop offset="0" stop-color="#ffffff" />
                      <stop offset="1" stop-color="#dcecff" />
                    </linearGradient>
                  </defs>
                  <circle cx="90" cy="90" r="72" fill="none" stroke="rgba(255,255,255,.28)" stroke-width="16" />
                  <circle
                    cx="90"
                    cy="90"
                    r="72"
                    fill="none"
                    stroke="url(#donutGrad)"
                    stroke-width="16"
                    stroke-linecap="round"
                    :stroke-dasharray="donutDash"
                    transform="rotate(-90 90 90)"
                  />
                </svg>
                <div class="donut-center">
                  <strong>{{ Math.round(disk.freePercent) }}%</strong><span>可用</span>
                </div>
              </div>
              <div class="floating-chip">
                <span class="dot green"></span>可安全释放 <b>{{ formatBytes(safeBytes) }}</b>
              </div>
            </div>
          </article>

          <aside class="card system-card">
            <div class="card-head">
              <h3>系统状态</h3>
              <span class="pill blue">实时</span>
            </div>
            <div class="status-list">
              <div class="status-row">
                <div class="status-icon blue-soft"><Icon name="admin" /></div>
                <div class="status-copy">
                  <strong>管理员模式</strong>
                  <span>{{ appInfo?.isAdmin ? "已以管理员运行" : "普通用户 · 系统级清理为 P1" }}</span>
                </div>
                <span class="pill" :class="appInfo?.isAdmin ? 'blue' : 'gray'">
                  {{ appInfo?.isAdmin ? "开启" : "关闭" }}
                </span>
              </div>
              <div class="status-row">
                <div class="status-icon green-soft"><Icon name="trash" /></div>
                <div class="status-copy">
                  <strong>清理到回收站</strong>
                  <span>{{ settings.useTrash ? "默认移入回收站，仍可恢复" : "已关闭回收站偏好" }}</span>
                </div>
                <span class="pill" :class="settings.useTrash ? 'green' : 'gray'">{{ settings.useTrash ? "开启" : "关闭" }}</span>
              </div>
              <div class="status-row">
                <div class="status-icon amber-soft"><Icon name="disk" /></div>
                <div class="status-copy">
                  <strong>扫描范围</strong>
                  <span>{{ appInfo?.ruleCount ?? 0 }} 条内置规则 · {{ platformLabel }}</span>
                </div>
                <span class="pill amber">只读</span>
              </div>
            </div>
            <div class="divider"></div>
            <div class="mini-note">
              <div class="mini-note-icon"><Icon name="shield" /></div>
              <div>
                <strong>安全软件检测</strong>
                <span>{{ security?.software.length ? security.software.join(" + ") : "未检测到已知安全软件" }}</span>
              </div>
              <span class="pill green">正常</span>
            </div>
            <p class="tiny-note">扫描只读取文件元数据；执行清理前会再次要求你确认。</p>
          </aside>
        </div>

        <div class="grid summary-grid">
          <article class="card stat-card">
            <div class="stat-top"><div class="stat-icon green-soft"><Icon name="check" /></div><span class="pill green">推荐</span></div>
            <div class="stat-label">安全可清理</div>
            <div class="stat-value">{{ formatBytes(safeBytes) }}</div>
            <div class="stat-foot">{{ safeItems.length }} 个项目 · 可重新生成</div>
          </article>
          <article class="card stat-card">
            <div class="stat-top"><div class="stat-icon amber-soft"><Icon name="alert" /></div><span class="pill amber">需审核</span></div>
            <div class="stat-label">需要你确认</div>
            <div class="stat-value">{{ formatBytes(reviewBytes) }}</div>
            <div class="stat-foot">{{ reviewItems.length }} 个项目 · 默认不勾选</div>
          </article>
          <article class="card stat-card">
            <div class="stat-top"><div class="stat-icon gray-soft"><Icon name="shield" /></div><span class="pill gray">保护</span></div>
            <div class="stat-label">受保护路径</div>
            <div class="stat-value">{{ protectedPaths.length }} <small>类</small></div>
            <div class="stat-foot">系统与个人数据 · 永不自动清理</div>
          </article>
          <article class="card stat-card accent-card">
            <div class="stat-top"><div class="stat-icon blue-soft"><Icon name="spark" /></div><span class="pill blue">预计</span></div>
            <div class="stat-label">本次已选</div>
            <div class="stat-value">{{ formatBytes(selectedBytes) }}</div>
            <div class="stat-foot">清理后可用约 {{ formatBytes(expectedFree) }}</div>
          </article>
        </div>

        <div class="grid category-grid">
          <article
            v-for="category in categories"
            :key="category.key"
            class="card category-card"
            @click="openReview(category.key)"
          >
            <div class="cat-top">
              <div class="stat-icon" :class="category.tone"><Icon :name="category.icon" /></div>
              <span class="pill" :class="riskPill(category.risk)">{{ riskLabel(category.risk) }}</span>
            </div>
            <h3>{{ category.name }}</h3>
            <p>{{ category.desc }}</p>
            <div class="cat-size">{{ formatBytes(category.size) }}</div>
            <div class="cat-foot">
              <span>{{ category.count }} 项</span>
              <button class="link-btn" @click.stop="openReview(category.key)">
                查看 <Icon name="chevron" />
              </button>
            </div>
          </article>
        </div>

        <div class="grid main-grid">
          <article class="card table-card">
            <div class="card-head">
              <div>
                <h3>清理建议</h3>
                <p>默认只勾选安全项，其余需要你审核</p>
              </div>
              <button class="btn btn-ghost" @click="openReview('all')">审核全部</button>
            </div>
            <div v-if="!suggestions.length" class="big-empty">
              <Icon name="search" />
              <span>先扫描，再决定。扫描不会修改任何文件。</span>
              <button class="btn btn-primary" @click="runScan">开始扫描</button>
            </div>
            <div v-else class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr><th>项目</th><th>类型</th><th>风险</th><th class="num">大小</th><th>说明</th><th></th></tr>
                </thead>
                <tbody>
                  <tr v-for="item in suggestions" :key="item.id">
                    <td>
                      <div class="cell-item">
                        <span class="row-icon" :class="categoryTone(item.category)"><Icon :name="categoryIcon(item.category)" /></span>
                        <div><strong>{{ item.name }}</strong><span>{{ itemPath(item) }}</span></div>
                      </div>
                    </td>
                    <td>{{ categoryMeta.find((meta) => meta.key === item.category)?.name ?? item.category }}</td>
                    <td><span class="pill" :class="riskPill(item.risk)">{{ riskLabel(item.risk) }}</span></td>
                    <td class="num">{{ formatBytes(item.size) }}</td>
                    <td>{{ item.blockedReason ?? item.impact }}</td>
                    <td><button class="link-btn" @click="openReview(item.category)">查看</button></td>
                  </tr>
                </tbody>
              </table>
            </div>
          </article>

          <aside class="card scope-card">
            <div class="card-head">
              <h3>扫描范围</h3>
              <span class="pill gray">{{ appInfo?.ruleCount ?? 0 }} 条规则</span>
            </div>
            <div class="chips">
              <span class="chip active">用户缓存</span>
              <span class="chip">开发者缓存</span>
              <span class="chip">浏览器</span>
              <span class="chip">应用更新</span>
            </div>
            <div class="divider"></div>
            <div class="scope-row"><span>本次扫描文件</span><strong>{{ scanResult?.filesScanned ?? 0 }}</strong></div>
            <div class="scope-row"><span>跳过项</span><strong>{{ scanResult?.skippedCount ?? 0 }}</strong></div>
            <div class="scope-row"><span>规则版本</span><strong>v{{ appInfo?.rulesVersion ?? 1 }}</strong></div>
            <div class="scope-row"><span>数据目录</span><strong class="ellipsis">{{ appInfo?.dataDir ?? "—" }}</strong></div>
            <div class="divider"></div>
            <div class="mini-history-head"><strong>最近扫描</strong><span>{{ lastScanLabel }}</span></div>
            <div v-for="entry in history.slice(0, 3)" :key="entry.id" class="mini-history-row">
              <span class="dot" :class="entry.kind === 'scan' ? 'blue' : 'green'"></span>
              <div>
                <strong>{{ entry.kind === "scan" ? "扫描" : "清理" }} · {{ entry.status === "completed" ? "完成" : entry.status }}</strong>
                <span>{{ formatDate(entry.finishedAt) }}</span>
              </div>
              <b>{{ entry.kind === "clean" ? formatBytes(entry.bytes) : `${entry.itemCount} 项` }}</b>
            </div>
            <button class="btn btn-ghost wide" style="margin-top: 14px" @click="selectView('history')">查看全部历史</button>
          </aside>
        </div>

        <div class="grid bottom-grid">
          <article class="card table-card">
            <div class="card-head">
              <h3>清理历史</h3>
              <button class="link-btn" @click="selectView('history')">查看全部 <Icon name="chevron" /></button>
            </div>
            <div v-if="!history.length" class="big-empty">
              <Icon name="history" />
              <span>还没有扫描或清理记录</span>
            </div>
            <div v-else class="table-wrap">
              <table class="data-table compact">
                <thead><tr><th>时间</th><th>类型</th><th class="num">数据量</th><th>项目</th><th>状态</th></tr></thead>
                <tbody>
                  <tr v-for="entry in history.slice(0, 5)" :key="entry.id">
                    <td>{{ formatDate(entry.finishedAt) }}</td>
                    <td>{{ entry.kind === "scan" ? "扫描" : "清理" }}</td>
                    <td class="num">{{ formatBytes(entry.bytes) }}</td>
                    <td>{{ entry.itemCount }} 项</td>
                    <td><span class="pill" :class="entry.status === 'completed' ? 'green' : 'amber'">{{ entry.status === "completed" ? "完成" : entry.status }}</span></td>
                  </tr>
                </tbody>
              </table>
            </div>
          </article>

          <article class="card tips-card">
            <div class="tips-icon"><Icon name="shield" /></div>
            <h3>为什么默认不清理“需要确认”的项目？</h3>
            <p>Android 模拟器、Maven 仓库、Xcode DerivedData 等可能包含你仍然需要的数据。助手只负责找出它们并解释影响，是否删除由你决定。</p>
            <button class="link-btn" @click="selectView('safety')">了解安全策略 <Icon name="chevron" /></button>
          </article>
        </div>

        <div class="page-foot">
          <span>{{ appInfo?.name ?? "Win C Cleaner" }} v{{ appInfo?.version ?? "0.1.0" }} · Apache-2.0</span>
          <span>扫描只读 · 默认回收站 · 不联网</span>
        </div>
      </section>

      <!-- 扫描清理 -->
      <section v-else-if="view === 'scan'" class="view active">
        <article class="card scan-hero">
          <span class="status-pill blue"><span class="dot blue"></span>只读扫描</span>
          <h2>先扫描，再决定</h2>
          <p>扫描只读取文件元数据，不会修改或删除任何文件。完成后按风险分组展示，安全项默认勾选，需确认项默认不勾选。</p>
          <div class="scan-actions">
            <button class="btn btn-primary" :disabled="scanning" @click="runScan">
              <Icon name="scan" />{{ scanning ? "扫描中…" : "开始扫描" }}
            </button>
            <button v-if="scanResult" class="btn btn-ghost" @click="openReview('all')">
              <Icon name="check" />审核并清理（{{ formatBytes(selectedBytes) }}）
            </button>
          </div>
          <div class="scan-facts">
            <span><Icon name="shield" />受保护路径硬编码</span>
            <span><Icon name="shield" />不跟随符号链接/junction</span>
            <span><Icon name="trash" />默认回收站</span>
            <span><Icon name="clock" />扫描可取消</span>
          </div>
        </article>

        <article class="card table-card" style="margin-top: 18px">
          <div class="card-head">
            <div>
              <h3>扫描结果</h3>
              <p v-if="scanResult">
                {{ scanResult.filesScanned }} 个文件 · {{ formatBytes(scanResult.bytesFound) }} · 用时
                {{ (scanResult.durationMs / 1000).toFixed(1) }} 秒
              </p>
              <p v-else>尚未扫描</p>
            </div>
            <span v-if="scanResult" class="pill gray">规则 v{{ scanResult.rulesVersion }}</span>
          </div>
          <div v-if="!scanResult" class="big-empty">
            <Icon name="scan" />
            <span>点击“开始扫描”生成只读报告</span>
          </div>
          <div v-else class="table-wrap">
            <table class="data-table">
              <thead><tr><th>项目</th><th>风险</th><th class="num">大小</th><th class="num">文件</th><th>状态</th><th></th></tr></thead>
              <tbody>
                <tr v-for="item in items" :key="item.id">
                  <td>
                    <div class="cell-item">
                      <span class="row-icon" :class="categoryTone(item.category)"><Icon :name="categoryIcon(item.category)" /></span>
                      <div><strong>{{ item.name }}</strong><span>{{ itemPath(item) }}</span></div>
                    </div>
                  </td>
                  <td><span class="pill" :class="riskPill(item.risk)">{{ riskLabel(item.risk) }}</span></td>
                  <td class="num">{{ formatBytes(item.size) }}</td>
                  <td class="num">{{ item.fileCount }}</td>
                  <td>
                    <span v-if="item.blockedReason" class="muted">{{ item.blockedReason }}</span>
                    <span v-else class="green-text">可清理</span>
                  </td>
                  <td>
                    <button class="link-btn" :disabled="!item.paths.length" @click="openPath(item.paths[0])">打开位置</button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </article>
      </section>

      <!-- 大文件 -->
      <section v-else-if="view === 'large'" class="view active">
        <article class="card scan-hero">
          <span class="status-pill amber"><span class="dot"></span>P1 规划</span>
          <h2>大文件扫描</h2>
          <p>大文件（&gt; 200MB、6 个月未访问）会在 P1 版本提供。它默认只展示、不勾选，云盘同步目录会标记为“需确认”，不会提供“全选删除”。</p>
          <div class="notice amber" style="margin-top: 20px; margin-bottom: 0">
            <Icon name="alert" />
            <div>
              <strong>当前版本不提供大文件删除入口</strong>
              <span>避免在缺少完整审核与排除机制时误删个人文件。你仍可在扫描结果中审查缓存类项目。</span>
            </div>
          </div>
        </article>
      </section>

      <!-- 历史记录 -->
      <section v-else-if="view === 'history'" class="view active">
        <article class="card table-card">
          <div class="card-head">
            <div><h3>本地历史</h3><p>只保存在本机，默认不上传</p></div>
            <button class="btn btn-ghost" :disabled="!history.length" @click="clearHistory">清空历史</button>
          </div>
          <div v-if="!history.length" class="big-empty">
            <Icon name="history" />
            <span>还没有扫描或清理记录</span>
          </div>
          <div v-else class="table-wrap">
            <table class="data-table">
              <thead><tr><th>时间</th><th>类型</th><th class="num">数据量</th><th>项目</th><th>方式</th><th>状态</th></tr></thead>
              <tbody>
                <tr v-for="entry in history" :key="entry.id">
                  <td>{{ formatDate(entry.finishedAt) }}</td>
                  <td>{{ entry.kind === "scan" ? "扫描" : "清理" }}</td>
                  <td class="num">{{ formatBytes(entry.bytes) }}</td>
                  <td>{{ entry.itemCount }} 项</td>
                  <td>{{ entry.mode === "permanent" ? "永久删除" : entry.mode === "recycle" ? "回收站" : "—" }}</td>
                  <td>
                    <span class="pill" :class="entry.status === 'completed' ? 'green' : 'amber'">
                      {{ entry.status === "completed" ? "完成" : entry.status }}
                    </span>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </article>
      </section>

      <!-- 设置 -->
      <section v-else-if="view === 'settings'" class="view active">
        <div class="grid settings-grid">
          <article class="card settings-card">
            <div class="card-head"><div><h3>清理偏好</h3><p>影响审核弹窗与执行方式</p></div></div>
            <div class="setting-row">
              <div><strong>默认移入回收站</strong><span>关闭后仍可在审核弹窗选择永久删除</span></div>
              <button class="switch" :class="{ on: settings.useTrash }" aria-label="默认移入回收站" @click="toggleUseTrash"></button>
            </div>
            <div class="setting-row">
              <div><strong>完成后显示报告</strong><span>展示成功、跳过与失败项</span></div>
              <button class="switch" :class="{ on: settings.showReport }" aria-label="完成后显示报告" @click="toggleShowReport"></button>
            </div>
            <div class="setting-row">
              <div><strong>允许管理员清理</strong><span>P1 功能；当前版本不执行系统级删除</span></div>
              <button class="switch" :class="{ on: settings.allowAdmin }" aria-label="允许管理员清理" @click="toggleAllowAdmin"></button>
            </div>
            <button class="btn btn-primary wide" style="margin-top: 18px" @click="saveSettings">保存设置</button>
          </article>

          <article class="card settings-card">
            <div class="card-head"><div><h3>排除项</h3><p>每行一个目录；排除目录不扫描、不删除</p></div></div>
            <textarea
              v-model="exclusionsText"
              class="settings-textarea"
              spellcheck="false"
              placeholder="例如：C:\Users\demo\CloudDrive"
            ></textarea>
            <p class="tiny-note">支持绝对路径、`~` 与 `${HOME}`。受保护路径优先级高于排除项。</p>
            <button class="btn btn-primary wide" style="margin-top: 14px" @click="saveSettings">保存排除项</button>
          </article>

          <article class="card settings-card">
            <div class="card-head"><div><h3>隐私与更新</h3><p>默认离线、无遥测</p></div></div>
            <div class="setting-row"><div><strong>匿名统计</strong><span>本版本不采集任何使用数据</span></div><span class="pill gray">关闭</span></div>
            <div class="setting-row"><div><strong>自动更新</strong><span>通过 GitHub Releases 手动下载</span></div><span class="pill gray">手动</span></div>
            <div class="setting-row"><div><strong>网络请求</strong><span>扫描与清理均在本机完成</span></div><span class="pill green">无</span></div>
          </article>

          <article class="card settings-card">
            <div class="card-head"><div><h3>关于</h3><p>版本与本地数据目录</p></div></div>
            <div class="about-box">
              <div class="brand-mark small"><span>C</span></div>
              <div>
                <strong>{{ appInfo?.name ?? "Win C Cleaner" }} v{{ appInfo?.version ?? "0.1.0" }}</strong>
                <span>{{ platformLabel }} · 规则 v{{ appInfo?.rulesVersion ?? 1 }} · {{ appInfo?.ruleCount ?? 0 }} 条</span>
              </div>
            </div>
            <div class="divider"></div>
            <div class="scope-row"><span>数据目录</span><strong class="ellipsis">{{ appInfo?.dataDir ?? "—" }}</strong></div>
            <div class="scope-row"><span>许可</span><strong>Apache-2.0</strong></div>
            <div class="scope-row"><span>仓库</span><strong>github.com/zzylydx/win-c-cleaner</strong></div>
          </article>
        </div>
      </section>

      <!-- 安全中心 -->
      <section v-else-if="view === 'safety'" class="view active">
        <article class="card safety-hero">
          <span class="status-pill green"><span class="dot"></span>安全优先</span>
          <h2>宁可少清 5GB，也不误删 1 个文件</h2>
          <p>扫描只读；执行前必须审核；默认回收站；受保护路径硬编码在代码中，规则不可覆盖；不跟随符号链接/junction；不执行任意 shell 命令。</p>
          <div class="principle-grid">
            <div class="principle"><Icon name="search" /><strong>只读扫描</strong><span>只读取元数据，不改文件属性，不调用删除 API。</span></div>
            <div class="principle"><Icon name="check" /><strong>审核优先</strong><span>安全项默认勾选，需确认项默认不勾选，受保护项禁用。</span></div>
            <div class="principle"><Icon name="trash" /><strong>默认可逆</strong><span>默认移入回收站；永久删除需要二次输入。</span></div>
          </div>
        </article>

        <div class="grid safety-grid">
          <article class="card settings-card">
            <div class="card-head"><div><h3>受保护路径</h3><p>任何规则与用户操作都无法删除</p></div><span class="pill gray">{{ protectedPaths.length }} 类</span></div>
            <div class="protected-list">
              <div v-for="item in protectedPaths" :key="item.path" class="protected-item">
                <Icon name="shield" />
                <div><strong>{{ item.path }}</strong><span>{{ item.reason }}</span></div>
              </div>
            </div>
          </article>

          <article class="card settings-card">
            <div class="card-head"><div><h3>安全软件与规则</h3><p>系统级清理可能被自保护拦截</p></div></div>
            <div class="rule-stat">
              <strong>{{ appInfo?.ruleCount ?? 0 }}</strong><span>条内置规则</span><em>规则 v{{ appInfo?.rulesVersion ?? 1 }}</em>
            </div>
            <div class="divider"></div>
            <div class="conflict-box">
              <Icon name="alert" />
              <div>
                <strong>{{ security?.software.length ? security.software.join(" + ") : "未检测到已知安全软件" }}</strong>
                <span>{{ security?.note ?? "系统级操作不在当前版本执行。" }}</span>
              </div>
            </div>
            <div class="divider"></div>
            <p class="tiny-note">本版本只清理用户级缓存，不执行 DISM、不停止 Windows Update 服务、不修改安全软件设置。管理员级能力在 P1 版本单独评审。</p>
          </article>
        </div>
      </section>

      <div v-if="loading" class="loading-line">正在读取本机信息…</div>
    </main>
  </div>

  <!-- 审核弹窗 -->
  <div v-if="reviewOpen" class="modal-backdrop" @click.self="reviewOpen = false">
    <div class="modal" role="dialog" aria-modal="true" aria-label="审核清理项">
      <div class="modal-head">
        <div>
          <div class="eyebrow">CLEANUP REVIEW</div>
          <h2>审核清理项</h2>
          <p>只有你勾选的项目会被处理。默认移入回收站。</p>
        </div>
        <button class="icon-btn" aria-label="关闭" @click="reviewOpen = false"><Icon name="close" /></button>
      </div>

      <div class="review-summary">
        <div><span>已选</span><strong>{{ formatBytes(selectedBytes) }}</strong></div>
        <div><span>项目</span><strong>{{ selected.size }}</strong></div>
        <div><span>清理后可用</span><strong>{{ formatBytes(expectedFree) }}</strong></div>
      </div>

      <div class="review-body">
        <section v-if="filteredSafe.length" class="review-group">
          <div class="review-group-head">
            <div><span class="dot green"></span><strong>推荐清理</strong><span>可重新生成或下载，不影响账号与设置</span></div>
            <div>
              <span>{{ formatBytes(sumBytes(filteredSafe)) }} · {{ filteredSafe.length }} 项</span>
              <button class="link-btn" @click="selectAllSafe">全选安全项</button>
              <button class="link-btn" @click="clearSelection">清空</button>
            </div>
          </div>
          <label v-for="item in filteredSafe" :key="item.id" class="review-row">
            <input
              type="checkbox"
              :checked="selected.has(item.id)"
              :disabled="!item.selectable"
              @change="toggleItem(item)"
            />
            <span class="row-icon" :class="categoryTone(item.category)"><Icon :name="categoryIcon(item.category)" /></span>
            <span class="review-copy">
              <strong>{{ item.name }}</strong>
              <span>{{ itemPath(item) }}</span>
              <span v-if="item.blockedReason" class="blocked">{{ item.blockedReason }}</span>
            </span>
            <span class="review-size">{{ formatBytes(item.size) }}</span>
          </label>
        </section>

        <section v-if="filteredReview.length" class="review-group">
          <div class="review-group-head">
            <div><span class="dot" style="background: var(--amber)"></span><strong>需要你确认</strong><span>可能包含你仍然需要的数据，默认不勾选</span></div>
            <span>{{ formatBytes(sumBytes(filteredReview)) }} · {{ filteredReview.length }} 项</span>
          </div>
          <label v-for="item in filteredReview" :key="item.id" class="review-row">
            <input
              type="checkbox"
              :checked="selected.has(item.id)"
              :disabled="!item.selectable"
              @change="toggleItem(item)"
            />
            <span class="row-icon" :class="categoryTone(item.category)"><Icon :name="categoryIcon(item.category)" /></span>
            <span class="review-copy">
              <strong>{{ item.name }}</strong>
              <span>{{ itemPath(item) }}</span>
              <span>{{ item.impact }}</span>
              <span v-if="item.blockedReason" class="blocked">{{ item.blockedReason }}</span>
            </span>
            <span class="review-size">{{ formatBytes(item.size) }}</span>
          </label>
        </section>

        <section v-if="protectedPreview.length" class="review-group">
          <div class="review-group-head">
            <div><span class="dot gray"></span><strong>受保护</strong><span>系统与个人数据，不进入清理计划</span></div>
            <span>{{ protectedPaths.length }} 类</span>
          </div>
          <div v-for="item in protectedPreview" :key="item.path" class="review-row protected">
            <input type="checkbox" disabled />
            <span class="row-icon gray-soft"><Icon name="shield" /></span>
            <span class="review-copy"><strong>{{ item.path }}</strong><span>{{ item.reason }}</span></span>
            <span class="review-size">受保护</span>
          </div>
        </section>

        <div v-if="!filteredSafe.length && !filteredReview.length" class="big-empty">
          <Icon name="search" />
          <span>{{ filterLabel }} 没有匹配的清理项</span>
        </div>
      </div>

      <div class="modal-foot review-foot">
        <div class="mode-row">
          <div class="segmented">
            <button :class="{ active: cleanMode === 'recycle' }" @click="cleanMode = 'recycle'">移入回收站</button>
            <button :class="{ active: cleanMode === 'permanent' }" @click="cleanMode = 'permanent'">永久删除</button>
          </div>
          <input
            v-if="cleanMode === 'permanent'"
            v-model="confirmation"
            class="confirm-input"
            placeholder="输入「永久删除」"
            aria-label="永久删除确认"
          />
          <span v-else class="tiny-note">可在回收站中恢复</span>
        </div>
        <div class="foot-actions">
          <button class="btn btn-ghost" @click="reviewOpen = false">取消</button>
          <button class="btn btn-primary" :disabled="!canClean || !permanentReady" @click="confirmClean">
            {{ cleaning ? "清理中…" : `开始清理（${formatBytes(selectedBytes)}）` }}
          </button>
        </div>
      </div>
    </div>
  </div>

  <!-- 扫描中 -->
  <div v-if="scanning" class="modal-backdrop">
    <div class="modal scan-modal">
      <div class="scan-orbit"><div class="scan-core"><Icon name="scan" /></div></div>
      <h2>正在扫描 {{ diskLabel }}</h2>
      <p>{{ scanProgress?.currentRule ?? "准备扫描…" }}</p>
      <div class="progress"><span :style="{ width: scanPercent + '%' }"></span></div>
      <div class="scan-meta">
        <span>{{ scanPercent }}%</span>
        <span>已读取 {{ scanProgress?.filesScanned ?? 0 }} 个文件</span>
      </div>
      <button class="btn btn-ghost" @click="cancelScan">取消扫描</button>
    </div>
  </div>

  <!-- 成功 -->
  <div v-if="success" class="modal-backdrop">
    <div class="modal scan-modal">
      <div class="success-mark"><Icon name="check" /></div>
      <h2>{{ success.mode === "recycle" ? "已移入回收站" : "已永久删除" }}</h2>
      <p>
        处理 {{ formatBytes(success.processedBytes) }} · {{ success.deletedCount }} 项成功
        <template v-if="success.failedCount"> · {{ success.failedCount }} 项失败</template>
      </p>
      <div class="success-stats">
        <div><span>已处理</span><strong>{{ formatBytes(success.processedBytes) }}</strong></div>
        <div><span>跳过</span><strong>{{ success.skippedCount }}</strong></div>
        <div><span>当前可用</span><strong>{{ formatBytes(success.disk.freeBytes) }}</strong></div>
      </div>
      <p v-if="success.mode === 'recycle'" class="tiny-note">文件已移入回收站；清空回收站后才会真正释放磁盘空间。</p>
      <button class="btn btn-primary" @click="closeSuccess">完成</button>
    </div>
  </div>

  <div v-if="toast" class="toast show" :style="{ background: toast.error ? '#b42318' : '#121826' }">
    {{ toast.text }}
  </div>
</template>
