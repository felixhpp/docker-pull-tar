import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  DownloadRequest,
  ImageInspectRequest,
  LocalFile,
  MirrorPackageConfig,
  ProgressPayload,
  SearchResponse,
  SourcePreset,
} from "./types";

export function listenProgress(callback: (payload: ProgressPayload) => void) {
  return listen<ProgressPayload>("download-progress", (event) => callback(event.payload));
}

export interface SearchOptions {
  keyword: string;
  page: number;
  proxyMode: string;
  proxyHost: string | null;
  proxyUser: string | null;
  proxyPass: string | null;
  verifySsl: boolean;
}

export interface TagOptions {
  repository: string;
  proxyMode: string;
  proxyHost: string | null;
  proxyUser: string | null;
  proxyPass: string | null;
  verifySsl: boolean;
}

export const api = {
  sourcePresets: () => invoke<SourcePreset[]>("source_presets"),

  searchImages: (options: SearchOptions) =>
    invoke<SearchResponse>("search_images", {
      keyword: options.keyword,
      page: options.page,
      proxyMode: options.proxyMode,
      proxyHost: options.proxyHost,
      proxyUser: options.proxyUser,
      proxyPass: options.proxyPass,
      verifySsl: options.verifySsl,
    }),

  getTags: (options: TagOptions) =>
    invoke<string[]>("get_tags", {
      repository: options.repository,
      proxyMode: options.proxyMode,
      proxyHost: options.proxyHost,
      proxyUser: options.proxyUser,
      proxyPass: options.proxyPass,
      verifySsl: options.verifySsl,
    }),

  listImageTags: (request: ImageInspectRequest) =>
    invoke<string[]>("list_image_tags", { request }),
  listTagArchitectures: (request: ImageInspectRequest, tag: string) =>
    invoke<string[]>("list_tag_architectures", { request, tag }),

  defaultOutputDir: () => invoke<string>("get_default_output_dir"),
  listLocalFiles: (dir: string) => invoke<LocalFile[]>("list_local_files", { dir }),
  deleteLocalFile: (dir: string, path: string) =>
    invoke<void>("delete_local_file", { dir, path }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  startDownload: (request: DownloadRequest) =>
    invoke<string>("start_download", { request }),
  cancelDownload: (taskId: string) => invoke<void>("cancel_download", { taskId }),

  loadPackagesConfig: () => invoke<MirrorPackageConfig>("load_packages_config"),
  savePackagesConfig: (config: MirrorPackageConfig) =>
    invoke<void>("save_packages_config", { config }),
  exportPackagesConfig: (path: string) => invoke<void>("export_packages_config", { path }),
  validateImportPackagesConfig: (path: string) =>
    invoke<MirrorPackageConfig>("validate_import_packages_config", { path }),
  importPackagesConfig: (path: string) =>
    invoke<MirrorPackageConfig>("import_packages_config", { path }),
};
