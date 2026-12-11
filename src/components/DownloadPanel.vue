<script setup lang="ts">
import { computed } from "vue";
import type { SearchResult } from "../types";

const props = defineProps<{
  selected: SearchResult | null;
  manualImage: string;
  manualTags: string[];
  manualArches: string[];
  inspecting: boolean;
  tags: string[];
  tag: string;
  arch: string;
  username: string;
  password: string;
  outputDir: string;
  downloading: boolean;
  error: string;
}>();

const emit = defineEmits<{
  "update:manualImage": [value: string];
  inspect: [];
  "update:tag": [value: string];
  "update:arch": [value: string];
  "update:username": [value: string];
  "update:password": [value: string];
  "update:outputDir": [value: string];
  browse: [];
  start: [];
  cancel: [];
}>();

const architectures = ["amd64", "arm64", "armv7", "ppc64le", "s390x", "386"];
const tagOptions = computed(() =>
  props.manualImage.trim() ? props.manualTags : props.tags,
);
const archOptions = computed(() =>
  props.manualImage.trim() && props.manualArches.length
    ? props.manualArches
    : architectures,
);
const tagDisabled = computed(
  () =>
    (!props.selected && !props.manualImage.trim()) ||
    (!!props.manualImage.trim() && !props.manualTags.length),
);
const archDisabled = computed(
  () => !!props.manualImage.trim() && !props.manualArches.length,
);
</script>

<template>
  <section class="panel">
    <div class="panel-head">
      <div class="panel-title"><span class="index">02</span> 下载配置</div>
      <span v-if="manualImage.trim()" class="tag tag-accent">{{ manualImage.trim() }}</span>
      <span v-else-if="selected" class="tag tag-accent">{{ selected.repository }}</span>
      <span v-else class="tag">未选择镜像</span>
    </div>

    <div class="panel-body">
      <div class="field">
        <label>镜像地址（私库可直接填写，例如 docker.cnb.cool/team/app:tag）</label>
        <div class="row">
          <input
            class="input"
            :value="manualImage"
            placeholder="留空则使用左侧搜索结果"
            @input="emit('update:manualImage', ($event.target as HTMLInputElement).value)"
          />
          <button
            class="btn btn-ghost"
            :disabled="!manualImage.trim() || inspecting"
            @click="emit('inspect')"
          >
            {{ inspecting ? "获取中…" : "获取" }}
          </button>
        </div>
      </div>

      <div class="grid-2" style="margin-top: 10px">
        <div class="field">
          <label>标签 Tag</label>
          <select
            class="select"
            :value="tag"
            :disabled="tagDisabled"
            @change="emit('update:tag', ($event.target as HTMLSelectElement).value)"
          >
            <option v-for="item in tagOptions" :key="item" :value="item">{{ item }}</option>
          </select>
        </div>
        <div class="field">
          <label>架构 Arch</label>
          <select
            class="select"
            :value="arch"
            :disabled="archDisabled"
            @change="emit('update:arch', ($event.target as HTMLSelectElement).value)"
          >
            <option v-for="item in archOptions" :key="item" :value="item">{{ item }}</option>
          </select>
        </div>
      </div>

      <div class="grid-2" style="margin-top: 10px">
        <div class="field">
          <label>仓库用户名（CNB 固定为 cnb）</label>
          <input
            class="input"
            :value="username"
            placeholder="私有仓库用户名；CNB 填 cnb"
            @input="emit('update:username', ($event.target as HTMLInputElement).value)"
          />
        </div>
        <div class="field">
          <label>仓库密码 / 访问令牌（私库必填）</label>
          <input
            class="input"
            type="password"
            :value="password"
            placeholder="CNB 填访问令牌 CNB_TOKEN"
            @input="emit('update:password', ($event.target as HTMLInputElement).value)"
          />
        </div>
      </div>

      <p class="hint" style="margin-top: 8px">
        CNB 私库：在上方“镜像地址”填写完整路径，用户名固定 <span class="num">cnb</span>，密码填访问令牌。
      </p>

      <div class="field" style="margin-top: 10px">
        <label>输出目录（默认系统 Downloads，可修改）</label>
        <div class="row">
          <input
            class="input num"
            :value="outputDir"
            placeholder="选择或直接输入目录"
            @change="emit('update:outputDir', ($event.target as HTMLInputElement).value)"
          />
          <button class="btn btn-ghost" @click="emit('browse')">浏览</button>
        </div>
      </div>

      <div v-if="error" class="notice error" style="margin-top: 10px">{{ error }}</div>

      <div class="row" style="margin-top: 14px">
        <button class="btn btn-primary" style="flex: 1; height: 38px" :disabled="(!selected && !manualImage.trim()) || downloading" @click="emit('start')">
          {{ downloading ? "下载进行中…" : "开始拉取并打包" }}
        </button>
        <button v-if="downloading" class="btn btn-danger" style="height: 38px" @click="emit('cancel')">取消</button>
      </div>

      <p class="hint" style="margin-top: 10px">
        生成 <span class="num">.tar</span> 文件，可在内网执行 <span class="num">docker load -i</span> 导入。
      </p>
    </div>
  </section>
</template>
