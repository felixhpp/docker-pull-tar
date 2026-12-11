<script setup lang="ts">
import type { LocalFile } from "../types";

defineProps<{
  files: LocalFile[];
  outputDir: string;
}>();

const emit = defineEmits<{
  refresh: [];
  delete: [path: string];
  reveal: [path: string];
}>();

function formatSize(value: number): string {
  if (value >= 1024 * 1024 * 1024) return `${(value / 1024 ** 3).toFixed(2)} GB`;
  if (value >= 1024 * 1024) return `${(value / 1024 ** 2).toFixed(1)} MB`;
  return `${(value / 1024).toFixed(0)} KB`;
}

function formatTime(seconds: string): string {
  const value = Number(seconds);
  if (!value) return "";
  return new Date(value * 1000).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}
</script>

<template>
  <section class="panel">
    <div class="panel-head">
      <div class="panel-title"><span class="index">04</span> 本地镜像包</div>
      <button class="btn btn-ghost btn-sm" @click="emit('refresh')">刷新</button>
    </div>

    <div class="panel-body">
      <div class="file-list">
        <div v-for="file in files" :key="file.path" class="file-item">
          <div style="min-width: 0">
            <div class="file-name" :title="file.path">{{ file.name }}</div>
            <div class="file-meta">{{ formatSize(file.size) }} · {{ formatTime(file.modified) }}</div>
          </div>
          <div class="file-actions">
            <button class="btn btn-ghost btn-sm" title="打开所在目录" @click="emit('reveal', file.path)">定位</button>
            <button class="btn btn-danger btn-sm" title="删除" @click="emit('delete', file.path)">删除</button>
          </div>
        </div>
        <div v-if="!files.length" class="empty">
          暂无镜像包<br />
          <span class="num" style="font-size: 10px">{{ outputDir }}</span>
        </div>
      </div>
    </div>
  </section>
</template>
