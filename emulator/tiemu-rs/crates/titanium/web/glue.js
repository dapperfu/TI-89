// Browser services the Rust side cannot reach directly. SPDX-License-Identifier: GPL-2.0-or-later
let db;
let ready; // The open database, so that a save on page close needs no waiting.
function open() {
  db ??= new Promise((ok, fail) => {
    const req = indexedDB.open("titanium", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("kv");
    req.onsuccess = () => ok((ready = req.result));
    req.onerror = () => fail(req.error);
  });
  return db;
}

/** Write every pair in one transaction, so RAM and flash never disagree. */
export async function idbPut(keys, values) {
  const tx = (ready ?? (await open())).transaction("kv", "readwrite");
  const kv = tx.objectStore("kv");
  keys.forEach((key, i) => kv.put(values[i], key));
  // A closing page aborts transactions that are not already committing.
  tx.commit?.();
  await new Promise((ok, fail) => {
    tx.oncomplete = ok;
    tx.onerror = tx.onabort = () => fail(tx.error);
  });
}

export async function idbGet(keys) {
  const kv = (await open()).transaction("kv").objectStore("kv");
  return Promise.all(keys.map((key) => new Promise((ok, fail) => {
    const req = kv.get(key);
    req.onsuccess = () => ok(req.result);
    req.onerror = () => fail(req.error);
  })));
}

/** Ask the browser not to evict the calculator's memory under storage pressure. */
export function keepStorage() {
  navigator.storage?.persist?.().catch(() => {});
}

export function download(name, mime, bytes) {
  const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
  const a = Object.assign(document.createElement("a"), { href: url, download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

export function pickFiles(accept) {
  return new Promise((ok) => {
    const input = Object.assign(document.createElement("input"), { type: "file", accept, multiple: true });
    input.oncancel = () => ok([]);
    input.onchange = async () => {
      const files = [];
      for (const f of input.files) files.push([f.name, new Uint8Array(await f.arrayBuffer())]);
      ok(files);
    };
    input.click();
  });
}

export async function copyPng(bytes) {
  await navigator.clipboard.write([new ClipboardItem({ "image/png": new Blob([bytes], { type: "image/png" }) })]);
}

export function localMs() {
  const now = new Date();
  return now.getTime() - now.getTimezoneOffset() * 60_000;
}

export function monotonicMs() {
  return performance.now();
}

/** Run `save` when the page is hidden or closed, the last moment a browser guarantees. */
export function onHide(save) {
  addEventListener("pagehide", save);
  document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && save());
}

/** Take the one lock that allows saving. False when another tab holds it. */
export async function claim() {
  if (!navigator.locks) return true;
  // A reloading page can still hold the lock for a moment, so try for a second.
  for (let tries = 0; tries < 10; tries++) {
    const got = await new Promise((ok) => {
      navigator.locks.request("titanium", { ifAvailable: true }, (lock) => {
        ok(!!lock);
        return lock ? new Promise(() => {}) : undefined;
      }).catch(() => ok(true));
    });
    if (got) return true;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  return false;
}

/**
 * Fetch the file named by `?load=` in the page's address, if any: [name, bytes, sameSite].
 * The parameter is then dropped, so that reloading keeps the calculator as it is.
 */
export async function linkedFile() {
  const here = new URL(location.href);
  const link = here.searchParams.get("load");
  if (!link) return undefined;
  const url = new URL(link, here);
  if (url.protocol !== "https:" && url.protocol !== "http:") throw new Error("only web addresses can be loaded");
  here.searchParams.delete("load");
  history.replaceState(history.state, "", here);
  const answer = await fetch(url, { credentials: "omit" });
  if (!answer.ok) throw new Error(`${url.pathname}: ${answer.status} ${answer.statusText}`);
  const name = decodeURIComponent(url.pathname.split("/").pop());
  return [name, new Uint8Array(await answer.arrayBuffer()), url.origin === here.origin];
}
