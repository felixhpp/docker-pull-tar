import assert from "node:assert/strict";
import test from "node:test";
import { fileNameFromPath } from "../src/pathDisplay.ts";

test("提取 Unix 绝对路径的文件名", () => {
  assert.equal(
    fileNameFromPath("/Users/houpengpeng/Downloads/felix.abc_dev_ohif-viewer_v1.0.1_amd64.tar"),
    "felix.abc_dev_ohif-viewer_v1.0.1_amd64.tar",
  );
});

test("提取 Windows 路径的文件名（反斜杠与正斜杠）", () => {
  assert.equal(fileNameFromPath("C:\\Users\\me\\Downloads\\app_v1.tar"), "app_v1.tar");
  assert.equal(fileNameFromPath("C:/Users/me/Downloads/app_v1.tar"), "app_v1.tar");
});

test("无目录的纯文件名原样返回", () => {
  assert.equal(fileNameFromPath("nginx_latest_amd64.tar"), "nginx_latest_amd64.tar");
});

test("首尾空白被忽略", () => {
  assert.equal(fileNameFromPath("  /tmp/out/app.tar  "), "app.tar");
});
