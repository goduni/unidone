import {
  logout,
  disablePush,
  enablePush,
  pushState,
  syncPush,
} from "../../src/shared/browser-push";

const original = window.fetch.bind(window);
const browser: Window = window;
async function check() {
  const endpoint = "https://web.push.apple.com/test-device";
  const key = "AQID";
  let configured = true,
    registered = false,
    attached = false,
    interrupted = false;
  let writes = 0;
  const sub = {
    endpoint,
    options: { applicationServerKey: new Uint8Array([1, 2, 3]).buffer },
    unsubscribe: async () => {
      attached = false;
      return true;
    },
  };
  const pushManager = {
    getSubscription: async () => (attached ? sub : null),
    subscribe: async () => {
      attached = true;
      return sub;
    },
  };
  Object.defineProperty(navigator, "serviceWorker", {
    value: {
      getRegistration: async () => ({ pushManager }),
      register: async () => ({ pushManager }),
      ready: Promise.resolve({ pushManager }),
    },
    configurable: true,
  });
  if (!("PushManager" in window))
    Object.defineProperty(window, "PushManager", { value: class {} });
  Object.defineProperty(window, "Notification", {
    value: { permission: "granted", requestPermission: async () => "granted" },
    configurable: true,
  });
  browser.fetch = async (input, init) => {
    if (input === "/api/auth/session") return Response.json({ id: "owner" });
    if (input === "/api/push")
      return Response.json({ public_key: configured ? key : null });
    if (input !== "/api/push/subscription") return original(input, init);
    if (init?.method === "POST") return Response.json(registered);
    if (init?.method === "PUT") {
      registered = true;
      writes++;
    }
    if (init?.method === "DELETE") {
      registered = false;
      if (interrupted) {
        interrupted = false;
        throw Error("Lost response");
      }
    }
    return new Response(null, { status: 204 });
  };
  const state = () => pushState("owner", new AbortController().signal);
  await enablePush("owner", await state());
  configured = false;
  const duringOutage = await state();
  if (!duringOutage.enabled || duringOutage.key !== null)
    throw Error("Cannot opt out without VAPID configuration");
  interrupted = true;
  await disablePush("owner", duringOutage).then(
    () => {
      throw Error("Expected interrupted DELETE");
    },
    () => {},
  );
  configured = true;
  await syncPush("owner");
  if (registered || attached || writes !== 1)
    throw Error("Opt-out reversed after reload");
  await enablePush("owner", await state());
  sub.endpoint += "-rotated";
  browser.fetch = async (input, init) => {
    if (input === "/api/push") return Response.json({ public_key: null });
    if (input === "/api/auth/session") return Response.json({ id: "owner" });
    if (input !== "/api/push/subscription") return original(input, init);
    const target = JSON.parse(String(init?.body)).endpoint;
    if (init?.method === "POST")
      return Response.json(registered && target === endpoint);
    if (init?.method === "DELETE" && target === endpoint) registered = false;
    return new Response(null, { status: 204 });
  };
  const rotated = await state();
  if (!rotated.enabled) throw Error("Cannot disable pending endpoint rotation");
  await disablePush("owner", rotated);
  if (registered || attached) throw Error("Previous endpoint stayed enabled");
  let current = "owner",
    lostEnable = true;
  const owners = new Map<string, string>();
  browser.fetch = async (input, init) => {
    if (input === "/api/auth/session") return Response.json({ id: current });
    if (input === "/api/push") return Response.json({ public_key: key });
    if (input !== "/api/push/subscription") return original(input, init);
    const expected = new Headers(init?.headers).get("X-Unidone-Account");
    if (expected !== current) return new Response(null, { status: 401 });
    const {
      endpoint: target,
      previous_endpoint,
      resume,
    } = JSON.parse(String(init?.body));
    if (init?.method === "POST")
      return Response.json(owners.get(target) === current);
    if (init?.method === "PUT") {
      if (previous_endpoint && !owners.has(previous_endpoint) && !resume)
        return new Response(null, { status: 409 });
      owners.set(target, current);
      if (lostEnable) {
        lostEnable = false;
        throw Error("Lost registration response");
      }
    }
    if (init?.method === "DELETE") owners.delete(target);
    return new Response(null, { status: 204 });
  };
  const forUser = (account: string) =>
    pushState(account, new AbortController().signal);
  const stale = await forUser("owner");
  await enablePush("owner", stale).catch(() => {});
  current = "second";
  await syncPush(current);
  if (attached)
    throw Error("New account inherited subscription after lost PUT");
  sub.endpoint += "-second";
  await enablePush(current, await forUser(current));
  await disablePush("owner", stale).catch(() => {});
  await syncPush("owner").catch(() => {});
  if (!attached || !(await forUser(current)).enabled)
    throw Error("Stale tab disabled another account");
  owners.clear();
  sub.endpoint += "-recovered";
  await syncPush(current);
  if (!(await forUser(current)).enabled)
    throw Error("Expired registration did not recover");
  const previous = sub.endpoint;
  sub.endpoint += "-during-background";
  let signedOut = false;
  browser.fetch = async (url, init) => {
    if (url !== "/api/auth/session" || init?.method !== "DELETE")
      return original(url, init);
    const headers = new Headers(init.headers);
    signedOut =
      headers.get("X-Unidone-Push-Endpoint") === sub.endpoint &&
      headers.get("X-Unidone-Previous-Push-Endpoint") === previous;
    return new Response(null, { status: 204 });
  };
  await logout(current);
  if (!signedOut || localStorage.getItem("unidone.push.device"))
    throw Error("Sign-out missed a rotated endpoint");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
