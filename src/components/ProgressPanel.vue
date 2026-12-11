<script setup lang="ts">
import { computed } from "vue";
import { fileNameFromPath } from "../pathDisplay";
import type { LayerStatus, ProgressPayload } from "../types";

const props = defineProps<{
  progress: ProgressPayload | null;
  taskId: string | null;
}>();

const emit = defineEmits<{
  cancel: [];
  reveal: [path: string];
}>();

const phaseLabels: Record<string, string> = {
  auth: "认证",
  manifest: "清单",
  download: "下载",
  packaging: "打包",
  done: "完成",
  error: "失败",
};

const active = computed(() => {
  const phase = props.progress?.phase;
  return !!props.taskId && phase !== "done" && phase !== "error";
});

function formatBytes(value: number): string {
  if (value >= 1024 * 1024 * 1024) return `${(value / 1024 ** 3).toFixed(2)} GB`;
  if (value >= 1024 * 1024) return `${(value / 1024 ** 2).toFixed(1)} MB`;
  if (value >= 1024) return `${(value / 1024).toFixed(0)} KB`;
  return `${value} B`;
}

function statusClass(status: LayerStatus): string {
  if (status === "done") return "done";
  if (status === "error") return "error";
  return "";
}

function layerPercent(downloaded: number, total: number): number {
  return total > 0 ? Math.min(100, (downloaded / total) * 100) : 0;
}
</script>

<template>
  <section class="panel">
    <div class="panel-head">
      <div class="panel-title"><span class="index">03</span> 下载进度</div>
      <div class="status-line">
        <span class="dot" :class="{ live: active }" />
        {{ progress ? (phaseLabels[progress.phase] ?? progress.phase) : "空闲" }}
      </div>
    </div>

    <div class="panel-body">
      <template v-if="progress">
        <div class="row" style="justify-content: space-between; align-items: baseline">
          <span class="muted">{{ progress.message }}</span>
          <span class="num" style="font-size: 15px; color: var(--accent)">
            {{ progress.overallPercent.toFixed(1) }}%
          </span>
        </div>
        <div class="progress-overall">
          <div :style="{ width: `${progress.overallPercent}%` }" />
        </div>
        <div class="row muted" style="justify-content: space-between; font-size: 11px">
          <span class="num">{{ formatBytes(progress.speed) }}/s</span>
          <span>{{ progress.layers.length }} 个传输任务</span>
        </div>

        <div class="divider" />

        <div class="layer-list">
          <div v-for="layer in progress.layers" :key="layer.id" class="layer">
            <span class="layer-name" :title="layer.id">{{ layer.label }}</span>
            <div class="layer-bar">
              <div
                :class="statusClass(layer.status)"
                :style="{ width: `${layerPercent(layer.downloaded, layer.total)}%` }"
              />
            </div>
            <span class="layer-value">
              {{ layer.status === "done" ? "完成" : formatBytes(layer.downloaded) }}
            </span>
          </div>
          <div v-if="!progress.layers.length" class="empty">正在准备传输任务…</div>
        </div>

        <div v-if="progress.error" class="notice error" style="margin-top: 12px">
          {{ progress.error }}
        </div>
        <div v-if="progress.phase === 'done' && progress.finalPath" class="completion">
          <div class="completion-head">
            <span class="completion-title num" :title="progress.finalPath">
              {{ fileNameFromPath(progress.finalPath) }}
            </span>
            <button class="btn btn-ghost btn-sm" @click="emit('reveal', progress!.finalPath!)">打开所在目录</button>
          </div>
          <div class="completion-path num" :title="progress.finalPath">{{ progress.finalPath }}</div>
        </div>
      </template>

      <div v-else class="empty">选择镜像并开始下载后，这里会显示实时进度</div>
    </div>
  </section>
</template>
