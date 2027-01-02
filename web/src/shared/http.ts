import { tr } from "./i18n";

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}
// A document keeps the identity under which its forms and asynchronous work were opened.
let expectedAccount: string | undefined;
export function bindSession(id: string) {
  expectedAccount ??= id;
}
export async function api(
  path: string,
  options: RequestInit = {},
): Promise<unknown> {
  if (!path.startsWith("/api/"))
    throw new Error(tr("Некорректный путь API", "Invalid API path"));
  const headers = new Headers(options.headers);
  if (expectedAccount && !headers.has("X-Unidone-Account"))
    headers.set("X-Unidone-Account", expectedAccount);
  const response = await fetch(path, {
    ...options,
    headers,
    credentials: "same-origin",
    redirect: "error",
  });
  if (!response.ok) {
    const data: unknown = await response.json().catch(() => null);
    const issue = data && typeof data === "object" ? data : {};
    const code =
      "code" in issue && typeof issue.code === "string" ? issue.code : "";
    const message =
      "message" in issue && typeof issue.message === "string"
        ? issue.message
        : tr("Ошибка запроса HTTP {status}", "HTTP request error {status}", {
            status: response.status,
          });
    if (code === "session_required" && expectedAccount) location.reload();
    throw new ApiError(response.status, code, message);
  }
  if (response.status === 204) return undefined;
  const text = await response.text();
  return text ? JSON.parse(text) : undefined;
}
export function write(
  path: string,
  method: string,
  body?: unknown,
  signal?: AbortSignal,
) {
  return api(
    path,
    body === undefined
      ? signal
        ? { method, signal }
        : { method }
      : {
          method,
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
          ...(signal ? { signal } : {}),
        },
  );
}
function problemByCode(code: string): string | null {
  switch (code) {
    case "invalid_reset_token":
      return tr(
        "Ссылка сброса пароля недействительна или устарела.",
        "This password reset link is invalid or has expired.",
      );
    case "last_admin_required":
      return tr(
        "На сервере должен остаться хотя бы один активный администратор.",
        "The server must keep at least one active administrator.",
      );
    case "cannot_deactivate_self":
      return tr(
        "Нельзя деактивировать собственный аккаунт администратора.",
        "You cannot deactivate your own administrator account.",
      );
    case "cannot_demote_self":
      return tr(
        "Нельзя снять права администратора с самого себя.",
        "You cannot remove your own server administrator role.",
      );
    case "bot_cannot_be_admin":
      return tr(
        "ИИ-агенту нельзя выдать права администратора сервера.",
        "AI agents cannot be granted server administrator privileges.",
      );
    case "reset_unavailable":
      return tr(
        "Сброс пароля доступен только для активных аккаунтов пользователей.",
        "Password reset is only available for active user accounts.",
      );
    case "smtp_not_configured":
      return tr(
        "Отправка почты (SMTP) не настроена на этом сервере.",
        "SMTP email delivery is not configured on this server.",
      );
    case "channel_conflict":
      return tr(
        "Канал для этого адреса уже подключён в данной области.",
        "A notification channel for this destination is already connected in this scope.",
      );
    case "storage_quota_exceeded":
      return tr(
        "Превышена квота хранилища S3. Удалите старые вложения или обратитесь к администратору.",
        "Your S3 storage quota has been reached. Remove old attachments or contact an administrator.",
      );
    case "account_conflict":
      return tr(
        "Аккаунт с таким логином или email уже существует.",
        "An account with this login or email already exists.",
      );
    case "email_taken":
      return tr(
        "Этот email уже используется другим аккаунтом.",
        "This email address is already in use by another account.",
      );
    case "invalid_email":
      return tr(
        "Введите корректный адрес электронной почты.",
        "Enter a valid email address.",
      );
    case "invalid_admin_input":
      return tr(
        "Проверьте корректность введённых значений.",
        "Check that all entered values are valid.",
      );
    case "column_template_name_taken":
      return tr(
        "Шаблон с таким названием уже есть в этом пространстве.",
        "A column template with this name already exists in this space.",
      );
    case "invalid_column_template_name":
      return tr(
        "Название шаблона должно содержать от 1 до 80 символов.",
        "Template name must be between 1 and 80 characters.",
      );
    case "invalid_column_batch":
      return tr(
        "Укажите от 1 до 20 непустых названий колонок.",
        "Provide between 1 and 20 non-blank column names.",
      );
    case "insufficient_template_role":
      return tr(
        "Для управления шаблонами колонок нужны права администратора пространства или активного проекта.",
        "Managing column templates requires a space administrator or active project administrator role.",
      );
    default:
      return null;
  }
}

export function problem(error: unknown) {
  if (error instanceof ApiError) {
    const localized = problemByCode(error.code);
    if (localized) return localized;
    if (error.status === 429)
      return tr(
        "Слишком много попыток. Подождите немного и повторите.",
        "Too many attempts. Wait a moment and try again.",
      );
    if (error.status === 403 || error.status === 404)
      return tr(
        "Нет доступа или объект больше недоступен.",
        "Access denied or this item is no longer available.",
      );
    if (error.status === 401)
      return tr("Проверьте логин и пароль.", "Check your login and password.");
    return error.message;
  }
  if (error instanceof TypeError)
    return tr(
      "Не удалось связаться с сервером. Проверьте подключение.",
      "Could not reach the server. Check your connection.",
    );
  return error instanceof Error
    ? error.message
    : tr("Не удалось выполнить запрос.", "Request failed.");
}
