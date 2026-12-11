<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { stripTagFromImage, tagFromImage, type ProxyArgs } from "../packageDownload";
import type {
  ImageInspectRequest,
  MirrorPackage,
  MirrorPackageConfig,
  PackageGroup,
} from "../types";

const emit = defineEmits<{
  download: [item: MirrorPackage];
  notify: [message: string];
}>();

const props = defineProps<{
  sources: { id: string; label: string }[];
  downloading: boolean;
  proxy: ProxyArgs;
}>();

const config = ref<MirrorPackageConfig>({ version: 1, groups: [] });
const loadError = ref("");
const busy = ref(false);
const collapsed = ref<Set<string>>(new Set());
const itemForm = ref<{ groupId: string; item: MirrorPackage; isNew: boolean } | null>(null);
const groupNameInput = ref("");
const showGroupInput = ref(false);

const totalItems = computed(() =>
  config.value.groups.reduce((sum, group) => sum + group.items.length, 0),
);

function newId(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
}

async function persist() {
  try {
    await api.savePackagesConfig(config.value);
  } catch (error) {
    emit("notify", `保存配置失败：${String(error)}`);
  }
}

async function reload() {
  loadError.value = "";
  try {
    config.value = await api.loadPackagesConfig();
  } catch (error) {
    loadError.value = `配置文件格式错误，无法加载。可重置为空配置后重新导入（${String(error)}）`;
  }
}

onMounted(reload);

async function resetConfig() {
  config.value = { version: 1, groups: [] };
  await persist();
  loadError.value = "";
}

function toggleGroup(id: string) {
  const next = new Set(collapsed.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  collapsed.value = next;
}

async function addGroup() {
  const name = groupNameInput.value.trim();
  if (!name || name.length > 40) return;
  config.value.groups.push({ id: newId("g"), name, items: [] });
  groupNameInput.value = "";
  showGroupInput.value = false;
  await persist();
}

async function removeGroup(group: PackageGroup) {
  if (!window.confirm(`确认删除分组「${group.name}」及其下 ${group.items.length} 个镜像？`)) return;
  config.value.groups = config.value.groups.filter((g) => g.id !== group.id);
  await persist();
}

function editGroup(group: PackageGroup) {
  const name = window.prompt("修改分组名称（1–40 个字符）", group.name)?.trim();
  if (!name || name.length > 40 || name === group.name) return;
  group.name = name;
  void persist();
}

function blankItem(): MirrorPackage {
  return {
    id: newId("i"),
    name: "",
    image: "",
    source: "1ms",
    registry: null,
    username: null,
    password: null,
    tag: "latest",
    arch: "amd64",
  };
}

function openNewItem(groupId: string) {
  resetCandidates();
  itemForm.value = { groupId, item: blankItem(), isNew: true };
}

function openEditItem(groupId: string, item: MirrorPackage) {
  resetCandidates();
  itemForm.value = { groupId, item: { ...item }, isNew: false };
}

const itemFormError = ref("");
const tagCandidates = ref<string[]>([]);
const archCandidates = ref<string[]>([]);
const inspecting = ref(false);

function resetCandidates() {
  tagCandidates.value = [];
  archCandidates.value = [];
  inspecting.value = false;
  itemFormError.value = "";
}

function buildInspectRequest(item: MirrorPackage): ImageInspectRequest {
  return {
    image: item.image.trim(),
    source: item.source,
    registry: item.registry?.trim() || null,
    username: item.username?.trim() || null,
    password: item.password || null,
    ...props.proxy,
  };
}

async function inspectItem() {
  const form = itemForm.value;
  if (!form || inspecting.value) return;
  if (!form.item.image.trim()) {
    itemFormError.value = "请先填写镜像地址再获取";
    return;
  }
  inspecting.value = true;
  itemFormError.value = "";
  tagCandidates.value = [];
  archCandidates.value = [];
  try {
    const request = buildInspectRequest(form.item);
    const tags = await api.listImageTags(request);
    tagCandidates.value = tags;
    const embedded = tagFromImage(form.item.image);
    if (embedded && tags.includes(embedded)) form.item.tag = embedded;
    else if (!form.item.tag.trim() || !tags.includes(form.item.tag)) {
      form.item.tag = tags.includes("latest") ? "latest" : (tags[0] ?? "latest");
    }
    const arches = await api.listTagArchitectures(request, form.item.tag);
    archCandidates.value = arches;
    if (!arches.includes(form.item.arch)) form.item.arch = arches[0] ?? "amd64";
  } catch (error) {
    itemFormError.value = `获取镜像信息失败：${String(error)}`;
  } finally {
    inspecting.value = false;
  }
}

async function onCandidateTagChange() {
  const form = itemForm.value;
  if (!form || !form.item.image.trim()) return;
  try {
    const arches = await api.listTagArchitectures(buildInspectRequest(form.item), form.item.tag);
    archCandidates.value = arches;
    if (arches.length && !arches.includes(form.item.arch)) form.item.arch = arches[0] ?? "amd64";
  } catch (error) {
    itemFormError.value = `获取架构失败：${String(error)}`;
  }
}

async function submitItem() {
  const form = itemForm.value;
  if (!form) return;
  const item = form.item;
  if (!item.image.trim()) {
    itemFormError.value = "镜像地址不能为空";
    return;
  }
  if (item.source === "custom" && !item.registry?.trim()) {
    itemFormError.value = "自定义仓库需填写仓库地址";
    return;
  }
  const embeddedTag = tagFromImage(item.image);
  item.image = stripTagFromImage(item.image);
  if (embeddedTag) item.tag = embeddedTag;
  item.tag = item.tag.trim() || "latest";
  item.arch = item.arch.trim() || "amd64";
  item.registry = item.registry?.trim() || null;
  item.username = item.username?.trim() || null;
  item.password = item.password || null;

  const group = config.value.groups.find((g) => g.id === form.groupId);
  if (!group) return;
  if (form.isNew) group.items.push(item);
  else {
    const index = group.items.findIndex((i) => i.id === item.id);
    if (index >= 0) group.items[index] = item;
  }
  itemForm.value = null;
  itemFormError.value = "";
  await persist();
}

async function removeItem(groupId: string, itemId: string) {
  const group = config.value.groups.find((g) => g.id === groupId);
  if (!group) return;
  group.items = group.items.filter((i) => i.id !== itemId);
  await persist();
}

async function importConfig() {
  if (busy.value) return;
  const selected = await open({ multiple: false, filters: [{ name: "JSON 配置", extensions: ["json"] }] });
  if (typeof selected !== "string") return;
  busy.value = true;
  try {
    const preview = await api.validateImportPackagesConfig(selected);
    const previewItems = preview.groups.reduce((sum, group) => sum + group.items.length, 0);
    const hasCredentials = preview.groups.some((group) =>
      group.items.some((item) => !!item.username || !!item.password),
    );
    const message =
      `导入预览：${preview.groups.length} 个分组 / ${previewItems} 个镜像，` +
      `${hasCredentials ? "含私库凭据" : "不含私库凭据"}。\n` +
      `将覆盖当前 ${config.value.groups.length} 个分组，是否继续？`;
    if (!window.confirm(message)) return;
    const imported = await api.importPackagesConfig(selected);
    config.value = imported;
    loadError.value = "";
    emit("notify", "配置已导入");
  } catch (error) {
    emit("notify", `配置文件格式错误：${String(error)}`);
  } finally {
    busy.value = false;
  }
}

async function exportConfig() {
  if (busy.value) return;
  if (!window.confirm("导出的配置包含明文私库密码，请妥善保管。是否继续？")) return;
  const target = await save({
    defaultPath: "mirror-packages.json",
    filters: [{ name: "JSON 配置", extensions: ["json"] }],
  });
  if (!target) return;
  busy.value = true;
  try {
    await api.exportPackagesConfig(target);
    emit("notify", `配置已导出到 ${target}`);
  } catch (error) {
    emit("notify", `导出失败：${String(error)}`);
  } finally {
    busy.value = false;
  }
}

function requestDownload(item: MirrorPackage) {
  if (!item.image.trim()) {
    emit("notify", "该配置的镜像地址为空，请先编辑");
    return;
  }
  emit("download", item);
}

function sourceLabel(source: string): string {
  return props.sources.find((s) => s.id === source)?.label ?? source;
}
</script>

<template>
  <section class="panel package-panel">
    <div class="panel-head">
      <div class="panel-title"><span class="index">CFG</span> 我的镜像包</div>
      <span class="tag">{{ config.groups.length }} 分组 / {{ totalItems }} 镜像</span>
    </div>

    <div class="panel-body">
      <div v-if="loadError" class="notice error">
        {{ loadError }}
        <button class="btn btn-danger btn-sm" style="margin-top: 8px" @click="resetConfig">重置为空配置</button>
      </div>

      <div class="row" style="margin-bottom: 12px; flex-wrap: wrap">
        <button class="btn btn-primary btn-sm" :disabled="busy" @click="importConfig">导入配置</button>
        <button class="btn btn-ghost btn-sm" :disabled="busy" @click="exportConfig">导出配置</button>
        <button v-if="!showGroupInput" class="btn btn-ghost btn-sm" @click="showGroupInput = true">新增分组</button>
        <div v-else class="row" style="flex: 1">
          <input
            class="input"
            v-model="groupNameInput"
            placeholder="分组名称（1–40 字符）"
            maxlength="40"
            @keyup.enter="addGroup"
          />
          <button class="btn btn-primary btn-sm" :disabled="!groupNameInput.trim()" @click="addGroup">确定</button>
          <button class="btn btn-ghost btn-sm" @click="showGroupInput = false; groupNameInput = ''">取消</button>
        </div>
      </div>

      <div v-if="!config.groups.length && !loadError" class="empty">
        还没有任何镜像包配置，点击「新增分组」开始，或「导入配置」恢复备份
      </div>

      <div class="group-list">
        <div v-for="group in config.groups" :key="group.id" class="group-card">
          <div class="group-head">
            <div class="collapse-trigger" @click="toggleGroup(group.id)">
              <span class="chevron" :class="{ open: !collapsed.has(group.id) }">▸</span>
              <strong>{{ group.name }}</strong>
              <span class="tag">{{ group.items.length }}</span>
            </div>
            <div class="row" style="gap: 6px">
              <button class="btn btn-ghost btn-sm" @click="openNewItem(group.id)">+ 镜像</button>
              <button class="btn btn-ghost btn-sm" @click="editGroup(group)">改名</button>
              <button class="btn btn-danger btn-sm" @click="removeGroup(group)">删除</button>
            </div>
          </div>

          <div v-if="!collapsed.has(group.id)" class="group-items">
            <div v-if="group.items.length === 0" class="empty">该分组还没有镜像</div>
            <div v-for="item in group.items" :key="item.id" class="package-item">
              <div class="package-main">
                <div class="package-title">{{ item.name || item.image }}</div>
                <div class="package-meta num">{{ item.image }}</div>
                <div class="row" style="gap: 6px; margin-top: 4px">
                  <span class="tag tag-accent">{{ item.tag || 'latest' }}</span>
                  <span class="tag">{{ item.arch || 'amd64' }}</span>
                  <span class="tag">{{ sourceLabel(item.source) }}</span>
                  <span v-if="item.username" class="tag">私库</span>
                </div>
              </div>
              <div class="file-actions">
                <button class="btn btn-primary btn-sm" :disabled="downloading" @click="requestDownload(item)">下载</button>
                <button class="btn btn-ghost btn-sm" @click="openEditItem(group.id, item)">编辑</button>
                <button class="btn btn-danger btn-sm" @click="removeItem(group.id, item.id)">删除</button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div v-if="itemForm" class="modal-backdrop">
      <div class="modal">
        <div class="panel-head">
          <div class="panel-title">{{ itemForm.isNew ? '新增镜像' : '编辑镜像' }}</div>
        </div>
        <div class="panel-body">
          <div class="field">
            <label>显示名（可选）</label>
            <input class="input" v-model="itemForm.item.name" placeholder="便于识别的名称" />
          </div>
          <div class="field" style="margin-top: 10px">
            <label>镜像地址（必填，可带完整 tag，例如 harbor.example.com/team/app:v1）</label>
            <div class="row">
              <input class="input num" v-model="itemForm.item.image" placeholder="例如 nginx:1.25.3" />
              <button class="btn btn-ghost" :disabled="inspecting || !itemForm.item.image.trim()" @click="inspectItem">
                {{ inspecting ? "获取中…" : "获取" }}
              </button>
            </div>
          </div>
          <div class="grid-2" style="margin-top: 10px">
            <div class="field">
              <label>来源</label>
              <select class="select" v-model="itemForm.item.source">
                <option v-for="s in sources" :key="s.id" :value="s.id">{{ s.label }}</option>
              </select>
            </div>
            <div class="field">
              <label>仓库地址（custom 必填）</label>
              <input class="input num" v-model="itemForm.item.registry" placeholder="自定义仓库地址" />
            </div>
          </div>
          <div class="grid-2" style="margin-top: 10px">
            <div class="field">
              <label>仓库用户名</label>
              <input class="input" v-model="itemForm.item.username" placeholder="CNB 固定为 cnb" />
            </div>
            <div class="field">
              <label>仓库密码 / 访问令牌</label>
              <input class="input" type="password" v-model="itemForm.item.password" placeholder="私库凭据" />
            </div>
          </div>
          <div class="grid-2" style="margin-top: 10px">
            <div class="field">
              <label>默认 Tag</label>
              <input
                class="input"
                v-model="itemForm.item.tag"
                list="package-tag-candidates"
                placeholder="latest"
                @change="onCandidateTagChange"
              />
              <datalist id="package-tag-candidates">
                <option v-for="t in tagCandidates" :key="t" :value="t" />
              </datalist>
            </div>
            <div class="field">
              <label>默认架构</label>
              <input
                class="input"
                v-model="itemForm.item.arch"
                list="package-arch-candidates"
                placeholder="amd64"
              />
              <datalist id="package-arch-candidates">
                <option v-for="a in archCandidates" :key="a" :value="a" />
              </datalist>
            </div>
          </div>
          <p v-if="tagCandidates.length || archCandidates.length" class="hint" style="margin-top: 8px">
            已获取 {{ tagCandidates.length }} 个 Tag、{{ archCandidates.length }} 个架构，可从下拉候选选择。
          </p>
          <p class="hint" style="margin-top: 8px">密码将以明文保存在本地配置中，请注意文件安全。</p>
          <div v-if="itemFormError" class="notice error" style="margin-top: 8px">{{ itemFormError }}</div>
          <div class="row" style="margin-top: 14px; justify-content: flex-end">
            <button class="btn btn-ghost" @click="itemForm = null; resetCandidates()">取消</button>
            <button class="btn btn-primary" @click="submitItem">保存</button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
