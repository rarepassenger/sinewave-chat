// Sample data for opening the UI in a browser. The app never loads this file.
let inbox = location.search.includes("one") || location.search.includes("down") ? ["wss://old.example.com"] : ["wss://relay.eu.whitenoise.chat", "wss://relay.us.whitenoise.chat", "wss://nos.lol"];

const now = Math.floor(Date.now() / 1000);
const min = 60, hour = 3600;
const me = { id: "me-1", name: "Robin", npub: "npub1sampleonly0000000000000000000000000000000000000000000robin" };
const names = { "me-1": "Robin", ines: "Ines Duarte", tomek: "Tomek", priya: "Priya N.", claude: "Claude Code", scout: "Research agent", oskar: "Oskar" };
let n = 0, heard = () => {}, linked = false;

const msg = (sender, ago, text, more = {}) => ({
  id: `m${++n}`, sender, name: names[sender], mine: sender === me.id, text, at: now - ago, kind: 9, turn: null, system: null, agent: null,
  reply: null, reactions: [], files: [], edited: false, deleted: false, failed: false, sent: true, ...more,
});
const work = (sender, ago, type, state, title, fields = {}) =>
  msg(sender, ago, title, { kind: 1201, agent: { type, state, title, harness: "claude-code", turn: "t1", fields } });

const chats = [
  { id: "810b863d0875e6d4", title: "Claude Code", direct: true, people: ["me-1", "claude"], pinned: true, messages: [
    msg("me-1", 26 * min, "Morning. The export job failed again overnight. Can you see why and fix it?"),
    work("claude", 25 * min, "tool", "done", "Read the last 200 lines of the job log"),
    work("claude", 25 * min, "tool", "done", "Searched for where the file name is built"),
    work("claude", 24 * min, "tool", "failed", "Ran the export test"),
    work("claude", 22 * min, "tool", "done", "Edited export.py"),
    work("claude", 21 * min, "tool", "done", "Ran the export test again"),
    msg("claude", 20 * min, "Found it. The job builds its file name from the **local** date, so it wrote yesterday's name just after midnight and refused to overwrite the file.\n\nI switched it to UTC:\n\n```python\nname = f\"export-{now(UTC):%Y-%m-%d}.csv\"\n```\n\nThe test that failed before now passes."),
    msg("me-1", 6 * min, "Nice catch. Put it live."),
    work("claude", 5 * min, "approval", "waiting", "git push origin main", { choices: [{ id: "a", label: "Allow once", effect: "allow" }, { id: "s", label: "Allow for this session", effect: "allow" }, { id: "d", label: "Deny", effect: "deny" }] }),
  ] },
  { id: "8c390f72387bd7f3", title: "Hut weekend", direct: false, people: ["me-1", "ines", "tomek", "priya"], unread: 2, messages: [
    msg("tomek", 27 * hour, "Booked the hut for the 16th. Four bunks, one stove, no signal."),
    msg("priya", 26.8 * hour, "No signal is the best part"),
    msg("ines", 3 * hour, "Snow report says 40 cm of fresh by Friday", { reactions: [{ emoji: "❤️", count: 3, mine: true }] }),
    msg("me-1", 2.9 * hour, "I'll bring the big thermos and the cards."),
    msg("tomek", 40 * min, "Can someone take the snowshoes? My boot is full of firewood", {}),
    msg("ines", 38 * min, "I've got room for them. Leaving at 7 so we're over the pass before the wind picks up."),
  ] },
  { id: "242724b3b73bc9e2", title: "Ines Duarte", direct: true, people: ["me-1", "ines"], messages: [
    msg("ines", 5 * hour, "Did the desktop link work for you?"),
    msg("me-1", 4.9 * hour, "Yes, scanned it and the emoji matched first time. All our old messages came across."),
    msg("ines", 4.8 * hour, "🎉"),
    msg("ines", 4.7 * hour, "Typing on a real keyboard at last"),
  ] },
  { id: "811355ac8e890b69", title: "Research agent", direct: true, people: ["me-1", "scout"], messages: [
    msg("me-1", 50 * hour, "Compare the three train options to Innsbruck and pick one."),
    work("scout", 49.9 * hour, "tool", "done", "Checked timetables"),
    msg("scout", 49.8 * hour, "Take the 07:32:\n\n- One change instead of two\n- Arrives 25 minutes before the hut bus\n- A quiet coach is available"),
  ] },
  { id: "8280c75d73210944", title: "Oskar", direct: true, invite: true, people: ["me-1", "oskar"], messages: [msg("oskar", 70 * hour, "Hi, it's Oskar from the climbing gym")] },
];
const emoji = [["🐧", "Penguin"], ["🔑", "Key"], ["🍄", "Mushroom"], ["⚓", "Anchor"], ["🌙", "Moon"], ["🎸", "Guitar"], ["🚲", "Bicycle"]].map(([emoji, name]) => ({ emoji, name }));
const link = { self: { state: "idle" }, prompts: [], progress: null };

const find = (id) => chats.find((c) => c.id === id);
const tell = (what, group) => heard({ what, group, account: me.id });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const copyOf = (x) => structuredClone(x);
let scan = () => {};

export const listen = (fn) => (heard = fn);
export const scanned = () => scan();
export const reviewed = () => { link.self = { state: "comparing", code: emoji }; tell("link"); };

function claudeSays(chat, text, ms = 1400) {
  const step = work(chat.people[1], 0, "tool", "running", "Working on it");
  const turn = work(chat.people[1], 0, "turn", "running", "");
  step.at = turn.at = Math.floor(Date.now() / 1000);
  chat.messages.push(turn, step);
  tell("messages", chat.id);
  setTimeout(() => {
    if (turn.agent.state !== "running") return;
    step.agent.state = turn.agent.state = "done";
    step.agent.title = "Finished the task";
    chat.messages.push({ ...msg(chat.people[1], 0, text), at: Math.floor(Date.now() / 1000) });
    tell("messages", chat.id);
  }, ms);
}

export async function call(method, a) {
  const chat = find(a.group);
  switch (method) {
    case "accounts": return [];
    case "qr_start": {
      const svg = await (await fetch("demo-qr.svg")).text();
      return { uri: "nostrconnect://preview-only", svg };
    }
    case "qr_wait": return new Promise((resolve, reject) => { scan = () => resolve({ signer: true }); setTimeout(() => reject("This code expired."), 3e5); });
    case "signer_check": await wait(1500); return { brings_chats: !location.search.includes("small") };
    case "signer_finish": await wait(1200); return copyOf(me);
    case "sign_in": case "create": await wait(1500); if (a.name) me.name = names[me.id] = a.name; return copyOf(me);
    case "sign_out": await wait(1500); return null;
    case "inbox_count": return { have: inbox.length, want: 3 };
    case "inbox": await wait(900); return { now: inbox.map((url) => ({ url, up: !url.includes("old") })), add: inbox.length < 3 ? ["wss://relay.eu.whitenoise.chat", "wss://relay.us.whitenoise.chat", "wss://nos.lol"] : [] };
    case "inbox_set": await wait(600); inbox = a.relays; return null;
    case "relays_refresh": return { changed: location.search.includes("moved") };
    case "report": await wait(800); return "Sinewave connection report (sample)";
    case "link": return { ...copyOf(link), prompts: location.search.includes("busy") ? [{ id: "p1", link: { state: "preparing" } }] : link.prompts };
    case "link_start": await wait(1200); link.self = location.search.includes("down") ? { state: "down", relays: ["wss://relay.example.com"] } : { state: "waiting" }; return copyOf(link);
    case "link_match":
      link.self = { state: "confirming" };
      setTimeout(() => { link.self = { state: "joining" }; tell("link"); }, 1500);
      setTimeout(() => {
        linked = true; link.self = { state: "linked" }; link.progress = { total: 5, remaining: 5, closed: 0 }; tell("link");
        const timer = setInterval(() => { if (--link.progress.remaining <= 0) clearInterval(timer); tell("link"); tell("chats"); }, 500);
      }, 3000);
      return copyOf(link);
    case "link_cancel": link.self = { state: "ended", reason: "Linking was cancelled." }; return copyOf(link);
    case "devices": return [{ id: "d1", this: true, name: "This computer" }, ...(linked ? [{ id: "d2", this: false, name: "Robin's phone", platform: "Android", last_active: now }] : [])];
    case "chats":
      return chats.slice(0, link.progress ? chats.length - link.progress.remaining : chats.length).map((c) => {
        const last = c.messages.findLast((m) => m.agent?.type !== "turn");
        return { id: c.id, title: c.title, direct: c.direct, pinned: !!c.pinned, muted: false, agent: ["claude", "scout"].includes(c.people[1]), invite: !!c.invite, active: !c.invite, unread: c.unread ?? 0, mention: false, at: last?.at ?? now,
          last: last && { text: last.deleted ? "Message deleted" : last.text, at: last.at, mine: last.mine, sender: last.name } };
      });
    case "members": return chat.people.map((id, i) => ({ id, name: names[id], npub: `npub1sample${id}`, me: id === me.id, admin: i === 0, devices: id === me.id ? 2 : 1 }));
    case "messages": return { messages: a.before ? [] : copyOf(chat.messages), more: false };
    case "send": {
      const to = chat.messages.find((m) => m.id === a.reply_to);
      chat.messages.push({ ...msg(me.id, 0, a.text), at: Math.floor(Date.now() / 1000), reply: to ? { id: to.id, name: to.mine ? me.name : to.name, text: to.text } : null });
      tell("messages", a.group);
      if (["claude", "scout"].includes(chat.people[1])) setTimeout(() => claudeSays(chat, "Done. This is a sample reply. In the app, your own agent answers here.", 2600), 500);
      return null;
    }
    case "react": {
      const m = chat.messages.find((x) => x.id === a.message), r = m.reactions.find((x) => x.emoji === a.emoji);
      if (a.on && !r) m.reactions.push({ emoji: a.emoji, count: 1, mine: true });
      else if (r && r.mine !== a.on) { r.count += a.on ? 1 : -1; r.mine = a.on; }
      m.reactions = m.reactions.filter((x) => x.count);
      tell("messages", a.group);
      return null;
    }
    case "delete": Object.assign(chat.messages.find((m) => m.id === a.message), { deleted: true, reactions: [] }); tell("messages", a.group); return null;
    case "read": chat.unread = 0; tell("chats"); return null;
    case "pin": chat.pinned = a.on; return null;
    case "accept": chat.invite = false; return null;
    case "decline": case "leave": chats.splice(chats.indexOf(chat), 1); return null;
    case "new_chat": {
      if (!a.people.length) throw "Add at least one person or agent.";
      if (a.people.length > 1 && !a.name) throw "Give the group a name.";
      const id = `c${++n}`;
      a.people.forEach((p) => (names[p] ??= p.slice(0, 12)));
      chats.push({ id, title: a.name || names[a.people[0]], direct: !a.name, people: [me.id, ...a.people], messages: [] });
      return { group: id };
    }
    case "agent_answer": {
      const m = chat.messages.find((x) => x.id === a.message);
      m.agent.fields.answer = { choice: a.choice };
      m.agent.state = a.choice === "d" ? "declined" : "done";
      tell("messages", a.group);
      claudeSays(chat, a.choice === "d" ? "Understood, I left it unpushed." : "Pushed. Tonight's export will use the new name.");
      return null;
    }
    case "agent_stop": for (const m of chat.messages) if (m.agent?.state === "running") m.agent.state = "cancelled"; tell("messages", a.group); return null;
    default: return null;
  }
}
