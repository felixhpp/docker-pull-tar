import type { DownloadRequest } from "./types";

export interface MirrorPackage {
  id: string;
  name: string;
  image: string;
  source: string;
  registry: string | null;
  username: string | null;
  password: string | null;
  tag: string;
  arch: string;
}

export interface PackageGroup {
  id: string;
  name: string;
  items: MirrorPackage[];
}

export interface MirrorPackageConfig {
  version: number;
  groups: PackageGroup[];
}

export interface ProxyArgs {
  proxyMode: string;
  proxyHost: string | null;
  proxyUser: string | null;
  proxyPass: string | null;
  verifySsl: boolean;
}

export interface DownloadOverrides {
  tag: string;
  arch: string;
  outputDir: string;
}

export type BuildResult =
  | { ok: true; request: DownloadRequest }
  | { ok: false; error: string };

export function tagFromImage(image: string): string | null {
  const trimmed = image.trim();
  const index = trimmed.lastIndexOf(":");
  const tag = index === -1 ? null : trimmed.slice(index + 1);
  if (!tag || tag.includes("/")) return null;
  return tag;
}

export function stripTagFromImage(image: string): string {
  const trimmed = image.trim();
  const index = trimmed.lastIndexOf(":");
  if (index === -1) return trimmed;
  const tag = trimmed.slice(index + 1);
  if (!tag || tag.includes("/")) return trimmed;
  return trimmed.slice(0, index);
}

export function buildPackageDownloadRequest(
  item: MirrorPackage,
  overrides: DownloadOverrides,
  proxy: ProxyArgs,
): BuildResult {
  if (!item.image.trim()) {
    return { ok: false, error: "该配置的镜像地址为空，请先编辑" };
  }
  if (item.source === "custom" && !item.registry?.trim()) {
    return { ok: false, error: "自定义仓库需填写仓库地址" };
  }
  if (!overrides.outputDir.trim()) {
    return { ok: false, error: "输出目录不能为空" };
  }

  const isCnb = item.source === "cnb" || item.image.startsWith("docker.cnb.cool/");
  let username = item.username?.trim() ?? "";
  const password = item.password?.trim() ?? "";
  if (isCnb && !username) username = "cnb";
  if (isCnb && !password) {
    return {
      ok: false,
      error: "CNB 私库镜像需要访问令牌：请编辑配置补全仓库密码",
    };
  }

  return {
    ok: true,
    request: {
      image: item.image.trim(),
      source: item.source,
      registry: item.registry?.trim() || null,
      username: username || null,
      password: password || null,
      tag: overrides.tag.trim() || "latest",
      arch: overrides.arch.trim() || "amd64",
      outputDir: overrides.outputDir,
      ...proxy,
    },
  };
}
