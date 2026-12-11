import assert from "node:assert/strict";
import test from "node:test";
import { buildPackageDownloadRequest, stripTagFromImage, tagFromImage } from "../src/packageDownload.ts";
import type { MirrorPackage, ProxyArgs } from "../src/packageDownload.ts";

const proxy: ProxyArgs = {
  proxyMode: "none",
  proxyHost: null,
  proxyUser: null,
  proxyPass: null,
  verifySsl: false,
};

function item(overrides: Partial<MirrorPackage> = {}): MirrorPackage {
  return {
    id: "i-1",
    name: "业务网关",
    image: "harbor.example.com/library/gateway",
    source: "custom",
    registry: "harbor.example.com",
    username: "robot$ci",
    password: "secret",
    tag: "1.25.3",
    arch: "amd64",
    ...overrides,
  };
}

test("从完整镜像地址提取 tag：端口不误判、tag 在末段可提取", () => {
  assert.equal(tagFromImage("nginx:1.25.3"), "1.25.3");
  assert.equal(tagFromImage("harbor.example.com/team/app:v2.1"), "v2.1");
  assert.equal(tagFromImage("docker.cnb.cool/team/app"), null);
  assert.equal(tagFromImage("127.0.0.1:5000/team/app"), null);
  assert.equal(tagFromImage("http://127.0.0.1:5000/team/app:v1"), "v1");
  assert.equal(tagFromImage("  nginx:latest  "), "latest");
});

test("剥离镜像地址中的 tag，端口与 scheme 保留", () => {
  assert.equal(stripTagFromImage("nginx:1.25.3"), "nginx");
  assert.equal(stripTagFromImage("harbor.example.com/team/app:v2.1"), "harbor.example.com/team/app");
  assert.equal(stripTagFromImage("127.0.0.1:5000/team/app"), "127.0.0.1:5000/team/app");
  assert.equal(stripTagFromImage("http://127.0.0.1:5000/team/app:v1"), "http://127.0.0.1:5000/team/app");
  assert.equal(stripTagFromImage("docker.cnb.cool/team/app"), "docker.cnb.cool/team/app");
});

test("组装普通私库下载请求：条目参数 + 确认框覆盖 + 全局代理", () => {
  const result = buildPackageDownloadRequest(
    item(),
    { tag: "1.26.0", arch: "arm64", outputDir: "/tmp/out" },
    proxy,
  );

  assert.deepEqual(result, {
    ok: true,
    request: {
      image: "harbor.example.com/library/gateway",
      source: "custom",
      registry: "harbor.example.com",
      username: "robot$ci",
      password: "secret",
      tag: "1.26.0",
      arch: "arm64",
      outputDir: "/tmp/out",
      proxyMode: "none",
      proxyHost: null,
      proxyUser: null,
      proxyPass: null,
      verifySsl: false,
    },
  });
});

test("组装请求：镜像地址为空时拒绝并给出具体文案", () => {
  const result = buildPackageDownloadRequest(
    item({ image: "   " }),
    { tag: "latest", arch: "amd64", outputDir: "/tmp" },
    proxy,
  );
  assert.deepEqual(result, {
    ok: false,
    error: "该配置的镜像地址为空，请先编辑",
  });
});

test("组装请求：custom 来源但仓库地址为空时拒绝", () => {
  const result = buildPackageDownloadRequest(
    item({ source: "custom", registry: "" }),
    { tag: "latest", arch: "amd64", outputDir: "/tmp" },
    proxy,
  );
  assert.deepEqual(result, {
    ok: false,
    error: "自定义仓库需填写仓库地址",
  });
});

test("组装请求：CNB 来源缺省用户名自动填 cnb", () => {
  const result = buildPackageDownloadRequest(
    item({ source: "cnb", image: "docker.cnb.cool/team/app", username: "", password: "CNB_TOKEN" }),
    { tag: "latest", arch: "amd64", outputDir: "/tmp" },
    proxy,
  );
  assert.equal(result.ok, true);
  if (result.ok) assert.equal(result.request.username, "cnb");
});

test("组装请求：CNB 来源缺访问令牌时拒绝，文案与手动下载一致", () => {
  const result = buildPackageDownloadRequest(
    item({ source: "cnb", image: "docker.cnb.cool/team/app", username: "", password: "" }),
    { tag: "latest", arch: "amd64", outputDir: "/tmp" },
    proxy,
  );
  assert.deepEqual(result, {
    ok: false,
    error: "CNB 私库镜像需要访问令牌：请编辑配置补全仓库密码",
  });
});

test("组装请求：镜像地址以 docker.cnb.cool 开头也按 CNB 处理", () => {
  const result = buildPackageDownloadRequest(
    item({ source: "1ms", image: "docker.cnb.cool/team/app", username: "", password: "" }),
    { tag: "latest", arch: "amd64", outputDir: "/tmp" },
    proxy,
  );
  assert.equal(result.ok, false);
  if (!result.ok) assert.match(result.error, /CNB/);
});

test("组装请求：输出目录为空时拒绝，避免写入进程工作目录", () => {
  const result = buildPackageDownloadRequest(
    item(),
    { tag: "latest", arch: "amd64", outputDir: "   " },
    proxy,
  );
  assert.deepEqual(result, {
    ok: false,
    error: "输出目录不能为空",
  });
});

test("组装请求：tag / 架构空白时回退默认值", () => {
  const result = buildPackageDownloadRequest(
    item(),
    { tag: "   ", arch: "", outputDir: "/tmp" },
    proxy,
  );
  assert.equal(result.ok, true);
  if (result.ok) {
    assert.equal(result.request.tag, "latest");
    assert.equal(result.request.arch, "amd64");
  }
});
