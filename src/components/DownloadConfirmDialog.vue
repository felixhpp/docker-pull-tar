<script setup lang="ts">
import { open } from "@tauri-apps/plugin-dialog";
import { ref, watch } from "vue";
import type { MirrorPackage } from "../types";

const props = defineProps<{
  item: MirrorPackage | null;
  outputDir: string;
}>();

const emit = defineEmits<{
  confirm: [payload: { tag: string; arch: string; outputDir: string }];
  cancel: [];
}>();

const tag = ref("latest");
const arch = ref("amd64");
const dir = ref("");

watch(
  () => props.item,
  (item) => {
    if (!item) return;
    tag.value = item.tag.trim() || "latest";
    arch.value = item.arch.trim() || "amd64";
    dir.value = props.outputDir;
  },
  { immediate: true },
);

async function browse() {
  const result = await open({ directory: true, multiple: false });
  if (typeof result === "string") dir.value = result;
}
</script>

<template>
  <div v-if="item" class="modal-backdrop" @click.self="emit('cancel')">
    <div class="modal">
      <div class="panel-head">
        <div class="panel-title">确认下载镜像包</div>
      </div>
      <div class="panel-body">
        <div class="field">
          <label>镜像</label>
          <div class="notice num">{{ item.image }}</div>
        </div>
        <div class="grid-2" style="margin-top: 10px">
          <div class="field">
            <label>Tag</label>
            <input class="input" v-model="tag" placeholder="latest" />
          </div>
          <div class="field">
            <label>架构</label>
            <input class="input" v-model="arch" placeholder="amd64" />
          </div>
        </div>
        <div class="field" style="margin-top: 10px">
          <label>输出目录</label>
          <div class="row">
            <input class="input num" v-model="dir" placeholder="选择输出目录" />
            <button class="btn btn-ghost" @click="browse">浏览</button>
          </div>
        </div>
        <div class="row" style="margin-top: 14px; justify-content: flex-end">
          <button class="btn btn-ghost" @click="emit('cancel')">取消</button>
          <button class="btn btn-primary" @click="emit('confirm', { tag, arch, outputDir: dir })">开始下载</button>
        </div>
      </div>
    </div>
  </div>
</template>
