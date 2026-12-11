const LATEST_RELEASE_URL =
  "https://api.github.com/repos/felixhpp/docker-pull-tar/releases/latest";
const CACHE_KEY = "dockerpull.update-check";
const CACHE_TTL_MS = 24 * 60 * 60 * 1000;

export interface UpdateInfo {
  available: boolean;
  version: string;
  url: string;
}

interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

interface CheckOptions {
  fetchFn?: (url: string) => Promise<Response>;
  storage?: StorageLike;
  now?: number;
  force?: boolean;
}

interface CachedCheck {
  current: string;
  checkedAt: number;
  result: UpdateInfo;
}

function readCache(storage: StorageLike, current: string, now: number): UpdateInfo | null {
  try {
    const raw = storage.getItem(CACHE_KEY);
    if (!raw) return null;
    const entry = JSON.parse(raw) as CachedCheck;
    if (
      entry.current !== current ||
      !Number.isFinite(entry.checkedAt) ||
      now - entry.checkedAt >= CACHE_TTL_MS ||
      !entry.result?.version ||
      !entry.result?.url
    ) {
      return null;
    }
    return entry.result;
  } catch {
    return null;
  }
}

function writeCache(storage: StorageLike, entry: CachedCheck): void {
  try {
    storage.setItem(CACHE_KEY, JSON.stringify(entry));
  } catch {
    // 缓存不可用时静默跳过
  }
}

function parseVersion(value: string): number[] {
  return value
    .replace(/^v/i, "")
    .split(".")
    .slice(0, 3)
    .map((part) => Number.parseInt(part, 10) || 0);
}

export function isNewerVersion(current: string, latest: string): boolean {
  const a = parseVersion(current);
  const b = parseVersion(latest);
  for (let i = 0; i < 3; i += 1) {
    if (b[i] !== a[i]) return b[i] > a[i];
  }
  return false;
}

export async function checkForUpdate(
  current: string,
  options: CheckOptions = {},
): Promise<UpdateInfo> {
  const storage = options.storage ?? globalThis.localStorage;
  const now = options.now ?? Date.now();
  if (!options.force) {
    const cached = readCache(storage, current, now);
    if (cached) return cached;
  }

  const fetchFn = options.fetchFn ?? fetch;
  const response = await fetchFn(LATEST_RELEASE_URL);
  if (!response.ok) throw new Error(`检查更新失败: HTTP ${response.status}`);

  const data = (await response.json()) as { tag_name?: string; html_url?: string };
  if (!data.tag_name || !data.html_url) throw new Error("更新响应缺少版本或地址");

  const result: UpdateInfo = {
    available: isNewerVersion(current, data.tag_name),
    version: data.tag_name.replace(/^v/i, ""),
    url: data.html_url,
  };
  writeCache(storage, { current, checkedAt: now, result });
  return result;
}
