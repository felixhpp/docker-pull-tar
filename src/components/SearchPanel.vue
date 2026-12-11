<script setup lang="ts">
import { computed, ref } from "vue";
import type { ProxyConfig, SearchResponse, SearchResult, SourcePreset } from "../types";

const props = defineProps<{
  sources: SourcePreset[];
  keyword: string;
  page: number;
  response: SearchResponse | null;
  loading: boolean;
  error: string;
  selected: SearchResult | null;
  source: string;
  customRegistry: string;
  proxy: ProxyConfig;
  tagsLoading: boolean;
}>();

const emit = defineEmits<{
  "update:keyword": [value: string];
  "update:page": [value: number];
  "update:source": [value: string];
  "update:customRegistry": [value: string];
  "update:proxy": [value: ProxyConfig];
  search: [page: number];
  select: [item: SearchResult];
}>();

const showProxy = ref(false);

function updateProxy<K extends keyof ProxyConfig>(key: K, value: ProxyConfig[K]) {
  emit("update:proxy", { ...props.proxy, [key]: value });
}

const proxyMode = computed({
  get: () => props.proxy.mode,
  set: (value: ProxyConfig["mode"]) => updateProxy("mode", value),
});
const proxyHost = computed({
  get: () => props.proxy.host,
  set: (value: string) => updateProxy("host", value),
});
const proxyUser = computed({
  get: () => props.proxy.user,
  set: (value: string) => updateProxy("user", value),
});
const proxyPass = computed({
  get: () => props.proxy.pass,
  set: (value: string) => updateProxy("pass", value),
});
const verifySsl = computed({
  get: () => props.proxy.verifySsl,
  set: (value: boolean) => updateProxy("verifySsl", value),
});

function formatCount(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}k`;
  return String(value);
}

function go(page: number) {
  if (page < 1 || (props.response && page > props.response.totalPages)) return;
  emit("update:page", page);
  emit("search", page);
}
</script>

<template>
  <section class="panel">
    <div class="panel-head">
      <div class="panel-title"><span class="index">01</span> 搜索镜像</div>
      <button class="collapse-trigger" @click="showProxy = !showProxy">
        <span class="chevron" :class="{ open: showProxy }">›</span>
        网络 / 代理
      </button>
    </div>

    <div class="panel-body">
      <div class="grid-2">
        <div class="field">
          <label>镜像源</label>
          <select
            class="select"
            :value="source"
            @change="emit('update:source', ($event.target as HTMLSelectElement).value)"
          >
            <option v-for="preset in sources" :key="preset.id" :value="preset.id">
              {{ preset.label }}
            </option>
          </select>
        </div>
        <div class="field">
          <label>关键词</label>
          <div class="row">
            <input
              class="input"
              :value="keyword"
              placeholder="例如 nginx"
              @input="emit('update:keyword', ($event.target as HTMLInputElement).value)"
              @keyup.enter="emit('search', 1)"
            />
            <button class="btn btn-primary" :disabled="loading || !keyword.trim()" @click="emit('search', 1)">
              {{ loading ? "搜索中" : "搜索" }}
            </button>
          </div>
        </div>
      </div>

      <div v-if="source === 'custom'" class="field" style="margin-top: 10px">
        <label>自定义仓库地址</label>
        <input
          class="input"
          :value="customRegistry"
          placeholder="harbor.example.com"
          @input="emit('update:customRegistry', ($event.target as HTMLInputElement).value)"
        />
      </div>

      <div v-if="showProxy" class="divider" />
      <div v-if="showProxy" class="grid-3">
        <div class="field">
          <label>代理模式</label>
          <select v-model="proxyMode" class="select">
            <option value="none">不使用</option>
            <option value="system">系统代理</option>
            <option value="custom">自定义</option>
          </select>
        </div>
        <div class="field" v-if="proxyMode === 'custom'">
          <label>代理地址</label>
          <input v-model="proxyHost" class="input" placeholder="http://127.0.0.1:7890" />
        </div>
        <template v-if="proxyMode === 'custom'">
          <div class="field">
            <label>用户名（可选）</label>
            <input v-model="proxyUser" class="input" placeholder="user" />
          </div>
          <div class="field">
            <label>密码（可选）</label>
            <input v-model="proxyPass" class="input" type="password" placeholder="••••" />
          </div>
        </template>
      </div>
      <div v-if="showProxy" style="margin-top: 10px">
        <label class="collapse-trigger">
          <input v-model="verifySsl" type="checkbox" />
          验证 SSL 证书（部分镜像站需关闭）
        </label>
      </div>

      <div v-if="error" class="notice error" style="margin-top: 10px">{{ error }}</div>

      <div class="table-wrap" style="margin-top: 12px">
        <table>
          <thead>
            <tr>
              <th>镜像仓库</th>
              <th>Star</th>
              <th>拉取量</th>
              <th>更新</th>
              <th>描述</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="item in response?.items ?? []"
              :key="item.repository"
              :class="{ selected: selected?.repository === item.repository }"
              @click="emit('select', item)"
            >
              <td>{{ item.repository }}</td>
              <td class="num muted">{{ formatCount(item.stars) }}</td>
              <td class="num muted">{{ formatCount(item.pulls) }}</td>
              <td class="num muted">{{ item.updated }}</td>
              <td class="muted ellipsis">{{ item.description }}</td>
            </tr>
            <tr v-if="!response?.items?.length">
              <td colspan="5" class="empty">{{ loading ? "正在搜索…" : "输入关键词开始搜索，点击结果选择镜像" }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <div class="pager">
        <span v-if="response">第 {{ response.page }} / {{ response.totalPages }} 页 · 共 {{ response.total }} 个结果</span>
        <span v-else>等待搜索</span>
        <div class="pager-group">
          <button class="btn btn-ghost btn-sm" :disabled="!response || page <= 1 || loading" @click="go(page - 1)">上一页</button>
          <button class="btn btn-ghost btn-sm" :disabled="!response || page >= response.totalPages || loading" @click="go(page + 1)">下一页</button>
        </div>
      </div>
    </div>
  </section>
</template>
