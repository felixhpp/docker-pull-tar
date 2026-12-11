<script setup lang="ts">
import type { SearchResult } from "../types";

defineProps<{
  selected: SearchResult | null;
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
</script>

<template>
  <section class="panel">
    <div class="panel-head">
      <div class="panel-title"><span class="index">02</span> 下载配置</div>
      <span v-if="selected" class="tag tag-accent">{{ selected.repository }}</span>
      <span v-else class="tag">未选择镜像</span>
    </div>

    <div class="panel-body">
      <div class="grid-2">
        <div class="field">
          <label>标签 Tag</label>
          <select
            class="select"
            :value="tag"
            :disabled="!selected"
            @change="emit('update:tag', ($event.target as HTMLSelectElement).value)"
          >
            <option v-for="item in tags" :key="item" :value="item">{{ item }}</option>
          </select>
        </div>
        <div class="field">
          <label>架构 Arch</label>
          <input
            class="input"
            :value="arch"
            list="arch-list"
            placeholder="amd64"
            @input="emit('update:arch', ($event.target as HTMLInputElement).value)"
          />
          <datalist id="arch-list">
            <option v-for="item in architectures" :key="item" :value="item" />
          </datalist>
        </div>
      </div>

      <div class="grid-2" style="margin-top: 10px">
        <div class="field">
          <label>仓库用户名（可选）</label>
          <input
            class="input"
            :value="username"
            placeholder="私有仓库认证"
            @input="emit('update:username', ($event.target as HTMLInputElement).value)"
          />
        </div>
        <div class="field">
          <label>仓库密码（可选）</label>
          <input
            class="input"
            type="password"
            :value="password"
            @input="emit('update:password', ($event.target as HTMLInputElement).value)"
          />
        </div>
      </div>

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
        <button class="btn btn-primary" style="flex: 1; height: 38px" :disabled="!selected || downloading" @click="emit('start')">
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
