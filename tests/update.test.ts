import assert from "node:assert/strict";
import test from "node:test";
import { checkForUpdate, isNewerVersion } from "../src/update.ts";

class MemoryStorage {
  private items = new Map<string, string>();

  getItem(key: string) {
    return this.items.get(key) ?? null;
  }

  setItem(key: string, value: string) {
    this.items.set(key, value);
  }
}

test("isNewerVersion 比较三段版本号并忽略 v 前缀", () => {
  assert.equal(isNewerVersion("1.0.0", "v1.0.1"), true);
  assert.equal(isNewerVersion("1.0.0", "1.1.0"), true);
  assert.equal(isNewerVersion("1.0.0", "2.0.0"), true);
  assert.equal(isNewerVersion("1.0.0", "v1.0.0"), false);
  assert.equal(isNewerVersion("1.1.0", "1.0.9"), false);
});

test("checkForUpdate 发现更新时返回版本与发布页地址", async () => {
  const urls: string[] = [];
  const fetchFn = async (url: string) => {
    urls.push(url);
    return Response.json({
      tag_name: "v1.2.0",
      html_url: "https://github.com/felixhpp/docker-pull-tar/releases/tag/v1.2.0",
    });
  };

  const result = await checkForUpdate("1.0.0", {
    fetchFn,
    storage: new MemoryStorage(),
    now: 1000,
  });

  assert.deepEqual(result, {
    available: true,
    version: "1.2.0",
    url: "https://github.com/felixhpp/docker-pull-tar/releases/tag/v1.2.0",
  });
  assert.equal(urls.length, 1);
  assert.match(urls[0], /api\.github\.com\/repos\/felixhpp\/docker-pull-tar\/releases\/latest/);
});

test("checkForUpdate 在 24 小时内复用缓存结果", async () => {
  const storage = new MemoryStorage();
  let calls = 0;
  const fetchFn = async () => {
    calls += 1;
    return Response.json({ tag_name: "v1.2.0", html_url: "https://example.com/release" });
  };

  const first = await checkForUpdate("1.0.0", { fetchFn, storage, now: 1000 });
  const second = await checkForUpdate("1.0.0", {
    fetchFn,
    storage,
    now: 1000 + 60 * 60 * 1000,
  });

  assert.deepEqual(second, first);
  assert.equal(calls, 1);
});

test("checkForUpdate 在远端返回错误时抛出异常", async () => {
  await assert.rejects(
    checkForUpdate("1.0.0", {
      fetchFn: async () => new Response("not found", { status: 404 }),
      storage: new MemoryStorage(),
      now: 1000,
    }),
    /HTTP 404/,
  );
});

test("checkForUpdate 在 force 为 true 时忽略缓存重新请求", async () => {
  const storage = new MemoryStorage();
  let calls = 0;
  const fetchFn = async () => {
    calls += 1;
    return Response.json({ tag_name: "v1.2.0", html_url: "https://example.com/release" });
  };

  await checkForUpdate("1.0.0", { fetchFn, storage, now: 1000 });
  await checkForUpdate("1.0.0", { fetchFn, storage, now: 2000, force: true });

  assert.equal(calls, 2);
});
