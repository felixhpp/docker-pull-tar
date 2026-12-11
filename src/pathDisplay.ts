export function fileNameFromPath(path: string): string {
  const trimmed = path.trim();
  const normalized = trimmed.replace(/\\/g, "/");
  const parts = normalized.split("/");
  return parts[parts.length - 1] ?? "";
}
