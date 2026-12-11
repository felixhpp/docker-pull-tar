<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { getVersion } from "@tauri-apps/api/app";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, listenProgress } from "./api";
import { checkForUpdate, type UpdateInfo } from "./update";
import {
  applyTheme,
  getStoredTheme,
  setTheme,
  watchSystemTheme,
  type ThemeMode,
} from "./theme";
import type {
  LocalFile,
  ProgressPayload,
  ProxyConfig,
  SearchResponse,
  SearchResult,
  SourcePreset,
  DownloadRequest,
  ImageInspectRequest,
} from "./types";
import SearchPanel from "./components/SearchPanel.vue";
import DownloadPanel from "./components/DownloadPanel.vue";
import ProgressPanel from "./components/ProgressPanel.vue";
import LocalFiles from "./components/LocalFiles.vue";
import PackageManager from "./components/PackageManager.vue";
import DownloadConfirmDialog from "./components/DownloadConfirmDialog.vue";
import { buildPackageDownloadRequest, type MirrorPackage } from "./packageDownload";

const sources = ref<SourcePreset[]>([]);
const keyword = ref("");
const page = ref(1);
const response = ref<SearchResponse | null>(null);
const searchLoading = ref(false);
const searchError = ref("");
const selected = ref<SearchResult | null>(null);

const source = ref("1ms");
const customRegistry = ref("");
const manualImage = ref("");
const username = ref("");
const password = ref("");
const tags = ref<string[]>([]);
const tag = ref("latest");
const arch = ref("amd64");
const manualTags = ref<string[]>([]);
const manualArches = ref<string[]>([]);
const inspecting = ref(false);
const tagsLoading = ref(false);

const proxy = ref<ProxyConfig>({
  mode: "none",
  host: "",
  user: "",
  pass: "",
  verifySsl: false,
});

const outputDir = ref("");
const localFiles = ref<LocalFile[]>([]);
const progress = ref<ProgressPayload | null>(null);
const taskId = ref<string | null>(null);
const startError = ref("");

const RELEASES_URL = "https://github.com/felixhpp/docker-pull-tar/releases";
const appVersion = ref("");
const update = ref<UpdateInfo | null>(null);

const activeTab = ref<"download" | "packages">("download");
const confirmItem = ref<MirrorPackage | null>(null);
const packageNotice = ref("");

const themeMode = ref<ThemeMode>(getStoredTheme());
const themeOptions: { value: ThemeMode; label: string; icon: string }[] = [
  { value: "system", label: "跟随系统", icon: "M2 5h20v12H2z M9 21h6 M12 17v4" },
  {
    value: "light",
    label: "亮色主题",
    icon: "M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14 M12 1v2 M12 21v2 M4.2 4.2l1.4 1.4 M18.4 18.4l1.4 1.4 M1 12h2 M21 12h2 M4.2 19.8l1.4-1.4 M18.4 5.6l1.4-1.4",
  },
  { value: "dark", label: "暗色主题", icon: "M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z" },
];

let unlisten: (() => void) | null = null;
let unwatchTheme: (() => void) | null = null;

const proxyArgs = computed(() => ({
  proxyMode: proxy.value.mode,
  proxyHost: proxy.value.mode === "custom" && proxy.value.host ? proxy.value.host : null,
  proxyUser: proxy.value.mode === "custom" && proxy.value.user ? proxy.value.user : null,
  proxyPass: proxy.value.mode === "custom" && proxy.value.pass ? proxy.value.pass : null,
  verifySsl: proxy.value.verifySsl,
}));

const downloading = computed(() => {
  if (!taskId.value) return false;
  const phase = progress.value?.phase;
  return phase !== "done" && phase !== "error";
});

watch(outputDir, () => {
  void refreshFiles();
});

watch(manualImage, (value) => {
  if (!value.trim()) {
    manualTags.value = [];
    manualArches.value = [];
  }
});

watch(tag, () => {
  if (manualImage.value.trim() && manualTags.value.length) {
    void inspectArchitectures();
  }
});

onMounted(async () => {
  unwatchTheme = watchSystemTheme(() => {
    if (themeMode.value === "system") applyTheme("system");
  });
  unlisten = await listenProgress((payload) => {
    if (taskId.value && payload.taskId !== taskId.value) return;
    progress.value = payload;
    if (payload.phase === "done" || payload.phase === "error") {
      taskId.value = null;
      void refreshFiles();
    }
  });
  try {
    sources.value = await api.sourcePresets();
    outputDir.value = await api.defaultOutputDir();
    await refreshFiles();
  } catch (error) {
    startError.value = `初始化失败: ${String(error)}`;
  }
  try {
    appVersion.value = await getVersion();
    void refreshUpdate();
  } catch {
    // 读取版本失败时保留空版本号，不影响主流程
  }
});

onUnmounted(() => {
  unwatchTheme?.();
  unlisten?.();
});

async function refreshFiles() {
  if (!outputDir.value) return;
  try {
    localFiles.value = await api.listLocalFiles(outputDir.value);
  } catch {
    localFiles.value = [];
  }
}

async function doSearch(targetPage: number) {
  if (!keyword.value.trim()) return;
  searchLoading.value = true;
  searchError.value = "";
  try {
    response.value = await api.searchImages({
      keyword: keyword.value.trim(),
      page: targetPage,
      ...proxyArgs.value,
    });
    page.value = response.value.page;
  } catch (error) {
    searchError.value = `搜索失败: ${String(error)}`;
  } finally {
    searchLoading.value = false;
  }
}

async function selectImage(item: SearchResult) {
  selected.value = item;
  tagsLoading.value = true;
  try {
    tags.value = await api.getTags({
      repository: item.repository,
      ...proxyArgs.value,
    });
    tag.value = tags.value.includes("latest") ? "latest" : (tags.value[0] ?? "latest");
  } catch {
    tags.value = ["latest"];
    tag.value = "latest";
  } finally {
    tagsLoading.value = false;
  }
}

function buildInspectRequest(): ImageInspectRequest {
  const image = manualImage.value.trim() || selected.value?.repository || "";
  if (!image) throw new Error("请先填写镜像地址或选择搜索结果");

  const isCnb = source.value === "cnb" || image.startsWith("docker.cnb.cool/");
  let finalUsername = username.value.trim();
  const finalPassword = password.value.trim();
  if (isCnb && !finalUsername) finalUsername = "cnb";
  if (isCnb && !finalPassword) {
    throw new Error("CNB 私库镜像需要访问令牌：请在“仓库密码”中填写 CNB_TOKEN");
  }

  return {
    image,
    source: source.value,
    registry: source.value === "custom" ? customRegistry.value : null,
    username: finalUsername || null,
    password: finalPassword || null,
    ...proxyArgs.value,
  };
}

async function inspectTags() {
  if (inspecting.value) return;
  startError.value = "";
  inspecting.value = true;
  try {
    const list = await api.listImageTags(buildInspectRequest());
    manualTags.value = list;
    manualArches.value = [];
    const previousTag = tag.value;
    if (!list.includes(tag.value)) tag.value = list[0] ?? "latest";
    if (tag.value === previousTag) await inspectArchitectures(true);
  } catch (error) {
    startError.value = `获取镜像版本失败: ${String(error)}`;
  } finally {
    inspecting.value = false;
  }
}

async function inspectArchitectures(keepLoading = false) {
  if (!manualImage.value.trim() || !tag.value) return;
  if (!keepLoading) inspecting.value = true;
  try {
    const list = await api.listTagArchitectures(buildInspectRequest(), tag.value);
    manualArches.value = list;
    if (!list.includes(arch.value)) arch.value = list[0] ?? "amd64";
  } catch (error) {
    manualArches.value = [];
    startError.value = `获取架构失败: ${String(error)}`;
  } finally {
    if (!keepLoading) inspecting.value = false;
  }
}

async function startDownload() {
  if (downloading.value) return;
  startError.value = "";
  let request: DownloadRequest;
  try {
    request = {
      ...buildInspectRequest(),
      tag: tag.value,
      arch: arch.value,
      outputDir: outputDir.value,
    };
  } catch (error) {
    startError.value = String(error);
    return;
  }
  try {
    taskId.value = await api.startDownload(request);
    progress.value = null;
  } catch (error) {
    startError.value = String(error);
  }
}

async function cancelDownload() {
  if (!taskId.value) return;
  try {
    await api.cancelDownload(taskId.value);
  } catch {
    // 取消失败时任务仍会因本地标志终止
  }
}

async function confirmPackageDownload(payload: { tag: string; arch: string; outputDir: string }) {
  if (downloading.value) return;
  const item = confirmItem.value;
  if (!item) return;
  const result = buildPackageDownloadRequest(item, payload, proxyArgs.value);
  if (!result.ok) {
    packageNotice.value = result.error;
    confirmItem.value = null;
    return;
  }
  packageNotice.value = "";
  if (payload.outputDir !== outputDir.value) {
    outputDir.value = payload.outputDir;
  }
  confirmItem.value = null;
  activeTab.value = "download";
  startError.value = "";
  try {
    taskId.value = await api.startDownload(result.request);
    progress.value = null;
  } catch (error) {
    startError.value = String(error);
  }
}

function showPackageNotice(message: string) {
  packageNotice.value = message;
}

async function refreshUpdate(force = false) {
  if (!appVersion.value) return;
  try {
    update.value = await checkForUpdate(appVersion.value, { force });
  } catch {
    // 检查失败静默处理，保留上次已知状态
  }
}

async function openReleasePage() {
  await refreshUpdate(true);
  await openUrl(update.value?.url ?? RELEASES_URL);
}

function changeTheme(mode: ThemeMode) {
  themeMode.value = mode;
  setTheme(mode);
}

async function pickOutputDir() {
  const result = await open({ directory: true, multiple: false });
  if (typeof result === "string") {
    outputDir.value = result;
    await refreshFiles();
  }
}

async function removeFile(path: string) {
  try {
    await api.deleteLocalFile(outputDir.value, path);
    await refreshFiles();
  } catch (error) {
    startError.value = String(error);
  }
}

async function reveal(path: string) {
  try {
    await api.revealPath(path);
  } catch {
    // 忽略无法打开的路径
  }
}
</script>

<template>
  <div class="app-shell">
    <header class="topbar">
      <div class="brand">
        <span class="brand-mark">◈</span>
        <div>
          <h1>DockerPull</h1>
          <p>Image Offline Packager</p>
        </div>
      </div>
      <div class="topbar-meta">
        <div class="theme-switch" role="group" aria-label="界面主题">
          <button
            v-for="option in themeOptions"
            :key="option.value"
            class="theme-option"
            :class="{ active: themeMode === option.value }"
            :title="option.label"
            :aria-label="option.label"
            @click="changeTheme(option.value)"
          >
            <svg
              viewBox="0 0 24 24"
              width="14"
              height="14"
              fill="none"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <path :d="option.icon" />
            </svg>
          </button>
        </div>
        <button
          class="version-button"
          :class="{ 'has-update': update?.available }"
          type="button"
          :title="update?.available ? `发现新版本 v${update.version}，点击查看` : '查看版本发布记录'"
          @click="openReleasePage"
        >
          v{{ appVersion || "--" }}
          <span v-if="update?.available" class="version-update">→ v{{ update.version }}</span>
        </button>
        <button class="btn btn-ghost btn-sm" @click="pickOutputDir">输出目录</button>
      </div>
    </header>

    <nav class="tabbar" role="tablist" aria-label="主功能切换">
      <button
        class="tab-button"
        :class="{ active: activeTab === 'download' }"
        role="tab"
        :aria-selected="activeTab === 'download'"
        @click="activeTab = 'download'"
      >
        镜像下载
      </button>
      <button
        class="tab-button"
        :class="{ active: activeTab === 'packages' }"
        role="tab"
        :aria-selected="activeTab === 'packages'"
        @click="activeTab = 'packages'"
      >
        我的镜像包
      </button>
    </nav>

    <main v-show="activeTab === 'download'" class="workspace">
      <div class="column">
        <SearchPanel
          :sources="sources"
          :keyword="keyword"
          :page="page"
          :response="response"
          :loading="searchLoading"
          :error="searchError"
          :selected="selected"
          :source="source"
          :custom-registry="customRegistry"
          :proxy="proxy"
          :tags-loading="tagsLoading"
          @update:keyword="keyword = $event"
          @update:page="page = $event"
          @update:source="source = $event"
          @update:custom-registry="customRegistry = $event"
          @update:proxy="proxy = $event"
          @search="doSearch"
          @select="selectImage"
        />

        <DownloadPanel
          :selected="selected"
          :manual-image="manualImage"
          :manual-tags="manualTags"
          :manual-arches="manualArches"
          :inspecting="inspecting"
          :tags="tags"
          :tag="tag"
          :arch="arch"
          :username="username"
          :password="password"
          :output-dir="outputDir"
          :downloading="downloading"
          :error="startError"
          @update:manualImage="manualImage = $event"
          @inspect="inspectTags"
          @update:tag="tag = $event"
          @update:arch="arch = $event"
          @update:username="username = $event"
          @update:password="password = $event"
          @update:output-dir="outputDir = $event"
          @browse="pickOutputDir"
          @start="startDownload"
          @cancel="cancelDownload"
        />
      </div>

      <div class="column">
        <ProgressPanel
          :progress="progress"
          :task-id="taskId"
          @cancel="cancelDownload"
          @reveal="reveal"
        />
        <LocalFiles
          :files="localFiles"
          :output-dir="outputDir"
          @refresh="refreshFiles"
          @delete="removeFile"
          @reveal="reveal"
        />
      </div>
    </main>

    <main v-show="activeTab === 'packages'" class="workspace packages-workspace">
      <PackageManager
        :sources="sources"
        :downloading="downloading"
        :proxy="proxyArgs"
        @download="confirmItem = $event"
        @notify="showPackageNotice"
      />
      <div v-if="packageNotice" class="notice" style="margin-top: 10px">{{ packageNotice }}</div>
    </main>

    <DownloadConfirmDialog
      :item="confirmItem"
      :output-dir="outputDir"
      @confirm="confirmPackageDownload"
      @cancel="confirmItem = null"
    />
  </div>
</template>
