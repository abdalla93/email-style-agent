// Minimal Chrome DevTools Protocol driver for the real Tauri WebView2 app UI.
// Usage:
//   node ui.mjs eval "<expression>"     (async function body; helpers in scope via __ui)
//   node ui.mjs run <file.js>           (async function body from file)
//   node ui.mjs shot <file.png>         (screenshot current page)
// Environment: CDP_PORT (default 9223)
import fs from "node:fs";

const port = process.env.CDP_PORT || "9223";

async function listTargets() {
  const res = await fetch(`http://127.0.0.1:${port}/json/list`);
  if (!res.ok) throw new Error(`CDP list failed: ${res.status}`);
  return await res.json();
}

function connect(wsUrl) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(wsUrl);
    let id = 0;
    const pending = new Map();
    ws.addEventListener("open", () => {
      resolve({
        send(method, params = {}) {
          return new Promise((res, rej) => {
            const msgId = ++id;
            pending.set(msgId, { res, rej });
            ws.send(JSON.stringify({ id: msgId, method, params }));
          });
        },
        close() {
          ws.close();
        },
      });
    });
    ws.addEventListener("error", (err) => reject(new Error("WebSocket error")));
    ws.addEventListener("message", (event) => {
      const msg = JSON.parse(event.data);
      if (msg.id && pending.has(msg.id)) {
        const { res, rej } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) rej(new Error(JSON.stringify(msg.error)));
        else res(msg.result);
      }
    });
  });
}

const HELPERS = `
window.__ui = (() => {
  const q = (s) => document.querySelector(s);
  const qa = (s) => Array.from(document.querySelectorAll(s));
  const byTest = (t) => document.querySelector('[data-testid="' + t + '"]');
  const allTest = (t) => qa('[data-testid="' + t + '"]');
  const fail = (m) => { throw new Error(m); };
  const clickTest = (t) => { const el = byTest(t); if (!el) fail('missing testid ' + t); el.click(); return true; };
  const clickText = (text, tag = 'button') => {
    const el = qa(tag).find((b) => (b.innerText || b.textContent || '').trim().includes(text));
    if (!el) fail('missing ' + tag + ' with text ' + text);
    el.click();
    return true;
  };
  const setValue = (el, value) => {
    if (!el) fail('missing input');
    el.focus();
    const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : el.tagName === 'SELECT' ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, 'value').set;
    setter.call(el, value);
    el.dispatchEvent(new Event(el.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true }));
    return true;
  };
  const setSel = (sel, value) => setValue(q(sel), value);
  const setTest = (t, value) => setValue(byTest(t), value);
  const getSel = (sel) => { const el = q(sel); return el ? el.value : null; };
  const getTest = (t) => { const el = byTest(t); return el ? (el.value !== undefined && el.tagName && ['INPUT','TEXTAREA','SELECT'].includes(el.tagName) ? (el.type === 'checkbox' ? el.checked : el.value) : el.innerText) : null; };
  const text = (sel) => { let el = null; try { el = q(sel); } catch (e) {} if (!el) { try { el = byTest(sel); } catch (e) {} } return el ? el.innerText : null; };
  const clickSel = (sel) => { const el = q(sel); if (!el) fail('missing selector ' + sel); el.click(); return true; };
  const check = (sel) => { const el = q(sel); if (!el) fail('missing checkbox ' + sel); if (!el.checked) el.click(); return el.checked; };
  const nav = (label) => { const el = qa('nav button').find((b) => (b.innerText || '').trim() === label); if (!el) fail('missing nav ' + label); el.click(); return true; };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const waitFor = async (fn, timeoutMs = 60000, label = 'condition') => {
    const start = Date.now();
    while (Date.now() - start < timeoutMs) {
      try { const v = fn(); if (v) return v; } catch (e) {}
      await sleep(250);
    }
    fail('timeout waiting for ' + label + '; body=' + (document.body.innerText || '').slice(0, 800));
  };
  const waitTest = (t, timeoutMs = 60000) => waitFor(() => byTest(t), timeoutMs, 'testid ' + t);
  const waitText = (s, timeoutMs = 60000) => waitFor(() => (document.body.innerText || '').includes(s), timeoutMs, 'text ' + s);
  const waitGone = (t, timeoutMs = 60000) => waitFor(() => !byTest(t), timeoutMs, 'gone ' + t);
  const snapshot = () => ({
    title: document.title,
    url: location.href,
    nav: qa('nav button').map((b) => b.innerText.trim()),
    testids: qa('[data-testid]').map((el) => el.getAttribute('data-testid')).slice(0, 120),
    text: (document.body.innerText || '').slice(0, 4000),
  });
  return { q, qa, byTest, allTest, clickTest, clickText, setValue, setSel, setTest, getSel, getTest, text, clickSel, check, nav, sleep, waitFor, waitTest, waitText, waitGone, snapshot };
})();
`;

async function main() {
  const [mode, arg] = process.argv.slice(2);
  const targets = await listTargets();
  const page = targets.find((t) => t.type === "page");
  if (!page) throw new Error("No page target: " + JSON.stringify(targets));
  const client = await connect(page.webSocketDebuggerUrl);
  try {
    if (mode === "targets") {
      console.log(JSON.stringify(targets, null, 2));
      return;
    }
    if (mode === "shot") {
      const result = await client.send("Page.captureScreenshot", { format: "png" });
      fs.writeFileSync(arg, Buffer.from(result.data, "base64"));
      console.log("wrote " + arg);
      return;
    }
    // Ensure helpers exist.
    await client.send("Runtime.evaluate", { expression: HELPERS, returnByValue: true });
    let body;
    if (mode === "eval") body = arg;
    else if (mode === "run") body = fs.readFileSync(arg, "utf8");
    else throw new Error("unknown mode " + mode);
    const expr = `(async () => { const __ui = window.__ui; ${body} })()`;
    const result = await client.send("Runtime.evaluate", {
      expression: expr,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (result.exceptionDetails) {
      console.error("EXCEPTION:", JSON.stringify(result.exceptionDetails, null, 2));
      process.exitCode = 1;
      return;
    }
    const value = result.result?.value;
    console.log(typeof value === "string" ? value : JSON.stringify(value, null, 2));
  } finally {
    client.close();
  }
}

main().catch((err) => {
  console.error("ERROR:", err.message || err);
  process.exitCode = 1;
});
