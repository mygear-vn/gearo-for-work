// Trang cho thành viên. Mọi chữ từ máy chủ đều đi qua textContent, không bao giờ thành HTML.
"use strict";

const app = document.getElementById("app");
const live = document.getElementById("live");
let lang = "vi";
try {
  lang = localStorage.getItem("lang") || (navigator.language.startsWith("vi") ? "vi" : "en");
} catch { /* trình duyệt chặn lưu trữ thì dùng tiếng Việt */ }
const t = (vi, en) => (lang === "vi" ? vi : en);

const state = { me: null, space: null, chats: [], view: "chat", chat: null, data: null, tool: null, tasks: [], draft: "", error: "", menu: false };
let timer = 0;

// Tạo phần tử: el("button", { class: "main", onclick }, "Gửi")
function el(tag, attrs, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === false || v === null || v === undefined) continue;
    if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else if (k === "value" || k === "checked") node[k] = v;
    else node.setAttribute(k, v === true ? "" : v);
  }
  node.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return node;
}

async function api(method, path, body) {
  const join = path.includes("?") ? "&" : "?";
  let r;
  try {
    r = await fetch(`/api/${path}${join}lang=${lang}`, {
      method,
      headers: method === "GET" ? {} : { "Content-Type": "application/json" },
      body: method === "GET" ? undefined : JSON.stringify(body || {}),
    });
  } catch {
    throw new Error(t("Không tới được máy chủ. Có thể người mở nhóm đã tắt Gearo.", "The host cannot be reached. Gearo may have been closed there."));
  }
  const data = await r.json().catch(() => ({}));
  if (r.status === 401) {
    state.me = null;
    draw();
    throw new Error("");
  }
  if (!r.ok) throw new Error(data.error || t("Có lỗi. Hãy thử lại.", "Something went wrong. Try again."));
  return data;
}

const attempt = (work) => async (e) => {
  if (e && e.preventDefault) e.preventDefault();
  state.error = "";
  try {
    await work(e);
  } catch (x) {
    state.error = x.message;
    if (state.error) draw();
  }
};

// ---- Markdown gọn: tiêu đề, danh sách, bảng, mã, đậm, nghiêng ----

function inline(text) {
  const out = [];
  const pattern = /\*\*(\S(?:.*?\S)?)\*\*|`([^`]+)`|\*(\S(?:[^*]*?\S)?)\*/g;
  let last = 0;
  for (const m of text.matchAll(pattern)) {
    out.push(text.slice(last, m.index));
    if (m[1] !== undefined) out.push(el("strong", null, m[1]));
    else if (m[2] !== undefined) out.push(el("code", null, m[2]));
    else out.push(el("em", null, m[3]));
    last = m.index + m[0].length;
  }
  out.push(text.slice(last));
  return out.flatMap((p) => (typeof p === "string" ? p.split(/<br\s*\/?>/).flatMap((s, i) => (i ? [el("br"), s] : [s])) : [p]));
}

const cells = (line) => line.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => c.trim().replaceAll("\\|", "|"));
const isRow = (line) => line !== undefined && line.trim().startsWith("|");

function markdown(text) {
  const out = [];
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (!line.trim()) continue;
    if (line.trim().startsWith("```")) {
      const code = [];
      while (++i < lines.length && !lines[i].trim().startsWith("```")) code.push(lines[i]);
      out.push(el("pre", null, el("code", null, code.join("\n"))));
    } else if (isRow(line)) {
      const rows = [];
      for (; isRow(lines[i]); i++) if (!/^[\s|:-]+$/.test(lines[i])) rows.push(cells(lines[i]));
      i--;
      const [head = [], ...rest] = rows;
      out.push(el("div", { class: "wide" }, el("table", null,
        el("thead", null, el("tr", null, head.map((c) => el("th", null, inline(c))))),
        el("tbody", null, rest.map((r) => el("tr", null, head.map((_, n) => el("td", null, inline(r[n] || "")))))))));
    } else if (/^#{1,6}\s/.test(line)) {
      const level = Math.min(4, line.match(/^#+/)[0].length + 1);
      out.push(el(`h${level}`, null, inline(line.replace(/^#+\s+/, ""))));
    } else if (/^\s*([-*•]|\d+[.)])\s/.test(line)) {
      const ordered = /^\s*\d/.test(line);
      const list = el(ordered ? "ol" : "ul", ordered ? { start: parseInt(line, 10) } : null);
      const same = ordered ? /^\s*\d+[.)]\s+/ : /^\s*[-*•]\s+/;
      for (; i < lines.length && same.test(lines[i]); i++) list.append(el("li", null, inline(lines[i].replace(same, ""))));
      i--;
      out.push(list);
    } else if (/^\s*(---+|\*\*\*+)\s*$/.test(line)) {
      out.push(el("hr"));
    } else {
      out.push(el("p", null, inline(line.replace(/^>\s?/, ""))));
    }
  }
  return out;
}

// ---- Vào nhóm ----

function enterPage() {
  const code = el("input", { id: "code", autocomplete: "off", autocapitalize: "off", spellcheck: "false", required: true });
  return el("main", { class: "enter" }, el("form", { onsubmit: attempt(async () => { await enter(code.value); }) },
    el("img", { src: "/icon.png", alt: "" }),
    el("h1", null, t("Nhập mã để vào nhóm", "Enter your code to join")),
    el("p", { class: "soft" }, t("Người mở nhóm đã gửi mã này cho bạn. Mỗi người một mã, đừng chuyển cho người khác.",
      "The person running this Gearo sent you a code. Each code is for one person, so keep it to yourself.")),
    el("label", { for: "code", class: "unseen" }, t("Mã vào nhóm", "Code")), code,
    state.error && el("p", { class: "bad", role: "alert" }, state.error),
    el("button", { class: "main" }, t("Vào nhóm", "Join")),
    langButton()));
}

async function enter(code) {
  await api("POST", "enter", { code });
  await load();
}

function langButton() {
  return el("button", { type: "button", class: "plain small", lang: lang === "vi" ? "en" : "vi", onclick: attempt(async () => {
    lang = lang === "vi" ? "en" : "vi";
    try { localStorage.setItem("lang", lang); } catch { /* không lưu được cũng không sao */ }
    if (state.me) await load(true); else draw();
  }) }, lang === "vi" ? "English" : "Tiếng Việt");
}

// ---- Dữ liệu ----

async function load(keep) {
  const me = await api("GET", "me");
  state.me = me;
  if (!me.workspaces.some((w) => w.id === state.space)) {
    [state.space, state.chat, state.data] = [me.workspaces[0]?.id || null, null, null];
  }
  if (!keep) state.view = "chat";
  if (state.tool) state.tool = me.tools.find((x) => x.id === state.tool.id) || null;
  await refresh();
  if (state.chat) await poll();
  draw();
}

async function refresh() {
  if (state.space) state.chats = (await api("GET", `chats?workspace=${state.space}`)).chats;
}

async function openChat(id) {
  Object.assign(state, { view: "chat", chat: id, data: null, menu: false, error: "" });
  if (id) await poll();
  draw(true);
}

const writing = () => state.data?.messages.at(-1)?.state === "streaming";

// Hỏi lại đều đặn khi đang có câu trả lời, vì đường hầm tạm của Cloudflare không cho giữ kết nối mở.
async function poll() {
  clearTimeout(timer);
  const id = state.chat;
  if (!id) return;
  const before = writing();
  const data = await api("GET", `chats/${id}`);
  if (state.chat !== id) return;
  state.data = data;
  if (writing()) {
    timer = setTimeout(follow, document.hidden ? 3000 : 700);
  } else if (before) {
    live.textContent = t("Đã trả lời xong", "Answer finished");
  }
}

async function follow() {
  try {
    await poll();
    if (state.view === "chat") drawTranscript();
    if (!writing()) draw();
  } catch (x) {
    if (!x.message) return;
    state.error = x.message;
    draw();
    // Mất mạng tạm thời thì thử lại, không bắt người dùng tải lại trang.
    if (state.chat) timer = setTimeout(follow, 5000);
  }
}

async function send(body) {
  const r = await api("POST", "ask", { workspace: state.space, ...body });
  Object.assign(state, { draft: "", tool: null, view: "chat", chat: r.conversation });
  await refresh();
  await poll();
  draw(true);
}

// ---- Các trang ----

function side() {
  const go = (view) => attempt(async () => {
    Object.assign(state, { view, menu: false, tool: null });
    if (view === "tasks") state.tasks = (await api("GET", `tasks?workspace=${state.space}`)).tasks;
    draw();
  });
  const spaces = state.me.workspaces;
  return el("aside", { class: "side" },
    spaces.length > 1
      ? el("select", { "aria-label": t("Không gian", "Workspace"), onchange: attempt(async (e) => {
        [state.space, state.chat, state.data, state.view] = [e.target.value, null, null, "chat"];
        await refresh();
        draw();
      }) }, spaces.map((w) => el("option", { value: w.id, selected: w.id === state.space }, w.name)))
      : el("strong", { class: "row" }, spaces[0]?.name || "Gearo"),
    el("button", { class: "main", onclick: attempt(() => openChat(null)) }, t("Cuộc trò chuyện mới", "New chat")),
    el("nav", null,
      el("button", { class: "plain row", "aria-current": state.view === "tools" && "page", onclick: go("tools") }, t("Công cụ", "Tools")),
      el("button", { class: "plain row", "aria-current": state.view === "tasks" && "page", onclick: go("tasks") }, t("Việc cần làm", "Tasks"))),
    el("h2", null, t("Trò chuyện của bạn", "Your chats")),
    el("div", { class: "chats" }, state.chats.map((c) => el("button", {
      class: "plain row", "aria-current": state.view === "chat" && state.chat === c.id && "page", onclick: attempt(() => openChat(c.id)),
    }, c.title))),
    el("div", { class: "who" }, el("span", null, state.me.name), langButton(),
      el("button", { class: "plain small", onclick: attempt(async () => {
        if (!confirm(t("Thoát khỏi nhóm trên máy này? Muốn vào lại cần nhập mã.", "Leave on this device? You will need your code to come back."))) return;
        await api("POST", "leave");
        location.reload();
      }) }, t("Thoát", "Leave"))));
}

function bar(title, ...extra) {
  return el("header", { class: "bar" },
    el("button", { class: "menu plain", "aria-label": t("Mở danh mục", "Open menu"), onclick: () => { state.menu = true; draw(); } }, "☰"),
    el("h1", null, title), extra);
}

const problem = () => state.error && el("p", { class: "bad", role: "alert" }, state.error);

function toolGrid(tools) {
  return el("div", { class: "tools" }, tools.map((x) => el("button", { onclick: () => { Object.assign(state, { tool: x, view: "tools", error: "" }); draw(); } },
    el("b", null, x.name), el("span", { class: "soft small" }, x.about))));
}

function welcome() {
  const space = state.me.workspaces.find((w) => w.id === state.space);
  const count = space.documents.length;
  return [
    el("div", null,
      el("h2", null, t("Bạn đang cần làm gì?", "What do you need to get done?")),
      el("p", { class: "soft" }, count
        ? t(`Hỏi về ${count} tài liệu trong ${space.name}, hoặc chọn một việc bên dưới.`, `Ask about the ${count} documents in ${space.name}, or pick a job below.`)
        : t("Nhập câu hỏi, hoặc chọn một việc bên dưới.", "Type a question, or pick a job below."))),
    toolGrid(state.me.tools.slice(0, 6)),
    count > 0 && el("details", null, el("summary", null, t("Tài liệu hỏi được", "Documents you can ask about")),
      el("ul", null, space.documents.map((d) => el("li", null, d)))),
    el("p", { class: "soft small" }, t("Câu hỏi được trả lời trên máy của người mở nhóm và lưu ở đó. Đồng nghiệp khác không thấy trò chuyện của bạn, nhưng người giữ máy có thể đọc được dữ liệu trên máy.",
      "Answers are written on the host's computer and stored there. Other members cannot see your chats, but the person who owns that computer can read what is stored on it.")),
  ];
}

function bubble(m, last) {
  if (m.role === "user") return el("div", { class: "ask" }, m.content);
  const going = m.state === "streaming";
  const notes = {
    stopped: t("Bạn đã dừng câu trả lời này.", "You stopped this answer."),
    truncated: t("Câu trả lời dài quá nên bị ngắt ở đây.", "The answer was too long and stops here."),
    interrupted: state.data.error || t("Câu trả lời bị ngắt giữa chừng. Hãy gửi lại.", "The answer was cut off. Send your question again."),
  };
  const waiting = state.data.waiting;
  const cited = (m.sources || []).filter((s) => s.cited);
  return el("div", { class: "answer" },
    going && !m.content && el("p", { class: "soft" }, waiting
      ? t(`Đang chờ, còn ${waiting} câu trước bạn.`, `Waiting. ${waiting} ahead of you.`) : t("Đang đọc câu hỏi…", "Reading your question…")),
    markdown(m.content),
    !going && m.sources && (cited.length
      ? el("details", null, el("summary", null, t(`${cited.length} đoạn được trích`, `${cited.length} passages quoted`)),
        cited.map((s) => el("div", { class: "source" }, el("strong", null, `[${s.number}] ${s.name}${s.place ? ", " + s.place : ""}`), el("p", { class: "small" }, s.text))))
      : el("p", { class: "soft small" }, t("Câu trả lời này không dẫn đoạn nào trong tài liệu, nên hãy kiểm tra lại.", "This answer quotes no document, so check it before relying on it."))),
    last && notes[m.state] && el("p", { class: "soft" }, notes[m.state]),
    !going && m.content && el("div", { class: "actions" }, el("button", { class: "plain small", onclick: async (e) => {
      const button = e.currentTarget;
      try { await navigator.clipboard.writeText(m.content); button.textContent = t("Đã sao chép", "Copied"); }
      catch { button.textContent = t("Hãy bôi đen rồi sao chép", "Select the text and copy it"); }
    } }, t("Sao chép", "Copy"))));
}

function transcript() {
  const list = state.data?.messages || [];
  return list.length ? list.map((m, i) => bubble(m, i === list.length - 1)) : welcome();
}

function drawTranscript() {
  const box = document.getElementById("transcript");
  if (!box) return;
  const scroll = box.parentElement;
  const atEnd = scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < 60;
  box.replaceChildren(...transcript().filter(Boolean));
  if (atEnd) scroll.scrollTop = scroll.scrollHeight;
}

function chatPage() {
  const title = state.chats.find((c) => c.id === state.chat)?.title || t("Cuộc trò chuyện mới", "New chat");
  const field = el("textarea", { rows: 1, value: state.draft, "aria-label": t("Câu hỏi", "Question"), placeholder: t("Nhập câu hỏi", "Type a question"),
    oninput: (e) => { state.draft = e.target.value; e.target.style.height = "auto"; e.target.style.height = `${e.target.scrollHeight + 2}px`; },
    onkeydown: (e) => {
      // Bộ gõ tiếng Việt đang ghép chữ thì Enter là của bộ gõ.
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); field.form.requestSubmit(); }
    } });
  const submit = attempt(async () => { if (state.draft.trim() && !writing()) await send({ conversation: state.chat, text: state.draft }); });
  return [
    bar(title, state.chat && el("button", { class: "plain small", onclick: attempt(async () => {
      if (!confirm(t("Xóa cuộc trò chuyện này? Không khôi phục được.", "Delete this chat? This cannot be undone."))) return;
      await api("DELETE", `chats/${state.chat}`);
      await refresh();
      await openChat(null);
    }) }, t("Xóa", "Delete"))),
    el("div", { class: "scroll" }, el("div", { class: "column", id: "transcript" }, transcript())),
    el("div", { class: "box" }, problem(), !state.me.ready && el("p", { class: "soft small" }, t("Máy chủ chưa có model để trả lời. Hãy báo cho người mở nhóm.", "The host has no model ready. Let the person who runs it know.")),
      el("form", { onsubmit: submit }, field, writing()
        ? el("button", { type: "button", onclick: attempt(async () => { await api("POST", `chats/${state.chat}/stop`); await follow(); }) }, t("Dừng", "Stop"))
        : el("button", { class: "main" }, t("Gửi", "Send")))),
  ];
}

function toolPage() {
  const tool = state.tool;
  if (!tool) {
    const groups = [["write", t("Soạn mới", "Write")], ["edit", t("Chỉnh sửa", "Edit")], ["extract", t("Rút thông tin", "Extract")]];
    return [bar(t("Công cụ", "Tools")), el("div", { class: "scroll" }, el("div", { class: "column" },
      groups.flatMap(([id, name]) => [el("h2", null, name), toolGrid(state.me.tools.filter((x) => x.group === id))])))];
  }
  const inputs = {};
  const fields = tool.fields.map((f) => {
    const input = f.kind === "choice" ? el("select", null, f.options.map((o) => el("option", null, o)))
      : el(f.kind === "long" ? "textarea" : "input", { placeholder: f.hint, required: f.required });
    inputs[f.id] = input;
    return el("label", null, el("b", null, f.label + (f.required ? "" : t(" (không bắt buộc)", " (optional)"))), input);
  });
  return [bar(tool.name), el("div", { class: "scroll" }, el("div", { class: "column" }, el("form", { class: "form", onsubmit: async (e) => {
    e.preventDefault();
    const box = e.target.querySelector("[role=alert]");
    const button = e.target.querySelector(".main");
    button.disabled = true;
    // Vẽ lại cả trang khi lỗi sẽ làm mất chữ đã điền, nên báo lỗi ngay trong biểu mẫu.
    try { await send({ tool: tool.id, values: Object.fromEntries(Object.entries(inputs).map(([k, v]) => [k, v.value])) }); }
    catch (x) { box.textContent = x.message; button.disabled = false; }
  } }, el("p", { class: "soft" }, tool.about), fields, el("p", { class: "bad", role: "alert" }),
  el("div", { class: "actions" }, el("button", { class: "main" }, tool.name),
    el("button", { type: "button", onclick: () => { state.tool = null; draw(); } }, t("Quay lại", "Back"))))))];
}

function tasksPage() {
  const add = { title: el("input", { required: true, placeholder: t("Việc cần làm", "Task"), "aria-label": t("Việc cần làm", "Task") }),
    assignee: el("input", { placeholder: t("Ai làm", "Owner"), "aria-label": t("Ai làm", "Owner") }),
    due: el("input", { placeholder: t("Hạn", "Due"), "aria-label": t("Hạn", "Due") }) };
  return [bar(t("Việc cần làm", "Tasks")), el("div", { class: "scroll" }, el("div", { class: "column" }, problem(),
    el("form", { class: "add", onsubmit: attempt(async () => {
      const body = Object.fromEntries(Object.entries(add).map(([k, v]) => [k, v.value]));
      state.tasks = (await api("POST", "tasks", { workspace: state.space, ...body })).tasks;
      draw();
    }) }, add.title, add.assignee, add.due, el("button", { class: "main" }, t("Thêm", "Add"))),
    state.tasks.length ? el("ul", { class: "tasks" }, state.tasks.map((x) => {
      const facts = [x.assignee, x.due, x.author && t(`${x.author} thêm`, `added by ${x.author}`)].filter(Boolean).join(", ");
      const box = el("input", { type: "checkbox", id: `task${x.id}`, checked: x.done, onchange: attempt(async (e) => {
        state.tasks = (await api("POST", `tasks/${x.id}`, { workspace: state.space, done: e.target.checked })).tasks;
        draw();
      }) });
      return el("li", null, box, el("div", null, el("label", { for: `task${x.id}`, class: x.done ? "done" : "" }, x.title), facts && el("div", { class: "soft small" }, facts)));
    })) : el("p", { class: "soft" }, t("Chưa có việc nào. Mọi người trong không gian này đều thấy và đánh dấu được danh sách này.", "No tasks yet. Everyone in this workspace can see and tick off this list."))))];
}

// ---- Vẽ ----

function draw(toEnd) {
  document.documentElement.lang = lang;
  document.title = "Gearo";
  if (!state.me) return app.replaceChildren(enterPage());
  if (!state.space) {
    return app.replaceChildren(el("main", { class: "enter" }, el("div", { class: "form" }, el("h1", null, t(`Chào ${state.me.name}`, `Hello ${state.me.name}`)),
      el("p", null, t("Chưa có không gian nào được chia sẻ. Nhờ người mở nhóm bật chia sẻ rồi tải lại trang.", "Nothing is shared yet. Ask the person who runs this Gearo to share a workspace, then reload.")))));
  }
  const old = document.querySelector(".scroll");
  const at = old ? [old.scrollTop, old.scrollHeight - old.scrollTop - old.clientHeight < 60] : [0, true];
  const typing = document.activeElement?.closest?.(".box textarea");
  const page = { chat: chatPage, tools: toolPage, tasks: tasksPage }[state.view]();
  app.replaceChildren(el("div", { class: state.menu ? "frame open" : "frame" }, side(),
    el("main", { class: "page", onclick: (e) => { if (state.menu && !e.target.closest(".menu")) { state.menu = false; draw(); } } }, page)));
  const scroll = document.querySelector(".scroll");
  if (scroll && state.view === "chat" && state.chat) scroll.scrollTop = toEnd === true || at[1] ? scroll.scrollHeight : at[0];
  if (typing || toEnd === true) document.querySelector(".box textarea")?.focus({ preventScroll: true });
}

// Mã nằm sau dấu # nên trình duyệt không gửi nó trong địa chỉ; đọc xong thì xóa khỏi thanh địa chỉ và lịch sử.
(async () => {
  const code = location.hash.slice(1);
  if (code) history.replaceState(null, "", "/");
  try {
    if (code) await enter(code); else await load();
  } catch (x) {
    state.error = x.message;
    draw();
  }
})();
addEventListener("keydown", (e) => { if (e.key === "Escape" && state.menu) { state.menu = false; draw(); } });
