import { api } from "./http";
import { bool, nullable, object, str } from "./decode";
import { tr } from "./i18n";

const deviceKey = "unidone.push.device";
const config = object({ public_key: nullable(str) });
const testResult = object({ ok: bool, error: nullable(str) });
const binding = object({ account: str, endpoint: str, enabled: bool });
const session = object({ id: str });
type Device = ReturnType<typeof binding>;
function savedDevice(): Device | null {
  const stored = localStorage.getItem(deviceKey);
  return stored ? binding(JSON.parse(stored)) : null;
}
function remember(account: string, endpoint: string, enabled: boolean) {
  localStorage.setItem(
    deviceKey,
    JSON.stringify({ account, endpoint, enabled }),
  );
}
export function pushSupport() {
  if (!window.isSecureContext)
    return tr(
      "Для уведомлений откройте трекер по доверенному HTTPS-адресу.",
      "Open the tracker over a trusted HTTPS address to enable notifications.",
    );
  const appleMobile =
    /iPhone|iPad|iPod/.test(navigator.userAgent) ||
    (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
  if (appleMobile && !matchMedia("(display-mode: standalone)").matches)
    return tr(
      "На iOS и iPadOS 16.4 или новее добавьте Unidone на экран «Домой» и откройте его оттуда.",
      "On iOS and iPadOS 16.4 or later, add Unidone to your Home Screen and open it from there.",
    );
  return "serviceWorker" in navigator &&
    "PushManager" in window &&
    "Notification" in window
    ? ""
    : tr(
        "Этот браузер не поддерживает Web Push.",
        "This browser does not support Web Push.",
      );
}
export const registerWorker = () =>
  navigator.serviceWorker.register("/sw.js", { scope: "/" });
const request = (
  account: string,
  method: string,
  endpoint: string,
  previous_endpoint?: string,
  resume?: boolean,
) =>
  api("/api/push/subscription", {
    method,
    body: JSON.stringify({ endpoint, previous_endpoint, resume }),
    headers: {
      "Content-Type": "application/json",
      "X-Unidone-Account": account,
    },
  });
function locked<T>(operation: () => Promise<T>) {
  return navigator.locks
    ? navigator.locks.request("unidone-push", operation)
    : operation();
}
function keyBytes(key: string) {
  return Uint8Array.from(
    atob(key.replaceAll("-", "+").replaceAll("_", "/")),
    (char) => char.charCodeAt(0),
  );
}
function matchesKey(sub: PushSubscription, key: string) {
  const current = sub.options.applicationServerKey,
    expected = keyBytes(key);
  return (
    current !== null &&
    current.byteLength === expected.length &&
    new Uint8Array(current).every((v, i) => v === expected[i])
  );
}
async function activeWorker() {
  await registerWorker();
  return navigator.serviceWorker.ready;
}
async function verifyAccount(account: string) {
  if (session(await api("/api/auth/session")).id !== account)
    throw Error(
      tr(
        "Аккаунт изменился. Обновите страницу.",
        "Account changed. Reload the page.",
      ),
    );
}
export function pushState(account: string, signal: AbortSignal) {
  return locked(async () => {
    const { public_key: key } = config(await api("/api/push", { signal }));
    const worker = await activeWorker(),
      sub = await worker.pushManager.getSubscription(),
      saved = savedDevice();
    const previous = saved?.account === account ? saved.endpoint : null;
    const enabled =
      (sub !== null && bool(await request(account, "POST", sub.endpoint))) ||
      (previous !== null &&
        previous !== sub?.endpoint &&
        bool(await request(account, "POST", previous)));
    return { key, worker, enabled };
  });
}
type State = Awaited<ReturnType<typeof pushState>>;
export async function enablePush(account: string, state: State) {
  const key = state.key;
  if (!key)
    throw Error(
      tr(
        "На сервере не настроен Web Push.",
        "Web Push is not configured on the server.",
      ),
    );
  // Request permission directly from the button gesture on iOS.
  const permission = await Notification.requestPermission();
  if (permission !== "granted")
    throw Error(
      permission === "denied"
        ? tr(
            "Разрешите уведомления в настройках этого сайта.",
            "Allow notifications in this site's settings.",
          )
        : tr(
            "Разрешение на уведомления не получено.",
            "Notification permission was not granted.",
          ),
    );
  await locked(async () => {
    await verifyAccount(account);
    let sub = await state.worker.pushManager.getSubscription();
    if (
      sub &&
      (!matchesKey(sub, key) ||
        !bool(await request(account, "POST", sub.endpoint)))
    ) {
      if (!(await sub.unsubscribe()))
        throw Error(
          tr(
            "Не удалось обновить подписку устройства.",
            "Could not refresh this device's subscription.",
          ),
        );
      sub = null;
    }
    sub ??= await state.worker.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: keyBytes(key),
    });
    remember(account, sub.endpoint, true);
    await request(account, "PUT", sub.endpoint);
  });
}
async function retire(
  account: string,
  endpoint: string,
  sub: PushSubscription | null,
) {
  // Record the user's decision before either network operation can be interrupted.
  remember(account, endpoint, false);
  if (sub && sub.endpoint !== endpoint)
    await request(account, "DELETE", sub.endpoint);
  await request(account, "DELETE", endpoint);
  if (sub) await sub.unsubscribe();
  localStorage.removeItem(deviceKey);
}
export function disablePush(account: string, state: State) {
  return locked(async () => {
    await verifyAccount(account);
    const sub = await state.worker.pushManager.getSubscription(),
      saved = savedDevice();
    const endpoint =
      saved?.account === account ? saved.endpoint : sub?.endpoint;
    if (endpoint) await retire(account, endpoint, sub);
  });
}
export function testPush(account: string, state: State) {
  return locked(async () => {
    await verifyAccount(account);
    const sub = await state.worker.pushManager.getSubscription(),
      saved = savedDevice();
    const endpoint =
      sub?.endpoint ?? (saved?.account === account ? saved.endpoint : null);
    if (!endpoint)
      return {
        ok: false,
        error: tr(
          "Подписка этого браузера не найдена. Переподключите уведомления.",
          "Subscription for this browser was not found. Reconnect notifications.",
        ),
      };
    return testResult(
      await api("/api/push/test", {
        method: "POST",
        body: JSON.stringify({ endpoint }),
        headers: {
          "Content-Type": "application/json",
          "X-Unidone-Account": account,
        },
      }),
    );
  });
}
export async function syncPush(account: string) {
  if (pushSupport() || !localStorage.getItem(deviceKey)) return;
  await locked(async () => {
    const saved = savedDevice();
    if (!saved) return;
    await verifyAccount(account);
    const worker = await activeWorker();
    let sub = await worker.pushManager.getSubscription();
    if (saved.account !== account) {
      if (sub && !(await sub.unsubscribe()))
        throw Error(
          tr(
            "Не удалось отключить подписку предыдущего аккаунта.",
            "Could not unsubscribe the previous account.",
          ),
        );
      localStorage.removeItem(deviceKey);
      return;
    }
    if (!saved.enabled || Notification.permission !== "granted")
      return retire(account, saved.endpoint, sub);
    const { public_key: key } = config(await api("/api/push"));
    if (!key) return;
    if (
      sub &&
      matchesKey(sub, key) &&
      bool(await request(account, "POST", sub.endpoint))
    ) {
      remember(account, sub.endpoint, true);
      return;
    }
    if (sub && (!matchesKey(sub, key) || sub.endpoint === saved.endpoint)) {
      if (!(await sub.unsubscribe()))
        throw Error(
          tr(
            "Не удалось обновить подписку устройства.",
            "Could not refresh this device's subscription.",
          ),
        );
      sub = null;
    }
    sub ??= await worker.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: keyBytes(key),
    });
    await request(account, "PUT", sub.endpoint, saved.endpoint, true);
    remember(account, sub.endpoint, true);
  });
}

export function logout(account: string) {
  return locked(async () => {
    let device: Device | null = null;
    try {
      device = savedDevice();
    } catch {
      /* Sign-out also works when device storage is unavailable. */
    }
    const headers = new Headers({ "X-Unidone-Account": account });
    const worker = await navigator.serviceWorker
      ?.getRegistration()
      .catch(() => undefined);
    const live = await worker?.pushManager?.getSubscription().catch(() => null);
    if (live) headers.set("X-Unidone-Push-Endpoint", live.endpoint);
    if (device?.account === account)
      headers.set("X-Unidone-Previous-Push-Endpoint", device.endpoint);
    await api("/api/auth/session", { method: "DELETE", headers });
    if (device?.account === account) localStorage.removeItem(deviceKey);
  });
}
