export interface SearchResult {
  repository: string;
  stars: number;
  pulls: number;
  updated: string;
  description: string;
}

export interface SearchResponse {
  items: SearchResult[];
  page: number;
  totalPages: number;
  total: number;
}

export interface SourcePreset {
  id: string;
  label: string;
  registry: string;
  namespace?: string | null;
}

export type LayerStatus = "pending" | "downloading" | "verifying" | "done" | "error";

export interface LayerProgress {
  id: string;
  label: string;
  total: number;
  downloaded: number;
  status: LayerStatus;
  speed: number;
}

export interface ProgressPayload {
  taskId: string;
  phase: string;
  message: string;
  layers: LayerProgress[];
  overallPercent: number;
  speed: number;
  finalPath: string | null;
  error: string | null;
}

export interface LocalFile {
  name: string;
  path: string;
  size: number;
  modified: string;
}

export interface ProxyConfig {
  mode: "none" | "system" | "custom";
  host: string;
  user: string;
  pass: string;
  verifySsl: boolean;
}

export interface DownloadRequest {
  image: string;
  tag: string;
  arch: string;
  source: string;
  registry: string | null;
  username: string | null;
  password: string | null;
  proxyMode: string;
  proxyHost: string | null;
  proxyUser: string | null;
  proxyPass: string | null;
  verifySsl: boolean;
  outputDir: string;
}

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

export interface ImageInspectRequest {
  image: string;
  source: string;
  registry: string | null;
  username: string | null;
  password: string | null;
  proxyMode: string;
  proxyHost: string | null;
  proxyUser: string | null;
  proxyPass: string | null;
  verifySsl: boolean;
}
