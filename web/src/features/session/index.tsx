import { accountProfile as account } from "../../shared/profile";
import { useEffect, useState, type ReactNode, type FormEvent } from "react";
import { bool, object, oneOf } from "../../shared/decode";
import { api, bindSession, ApiError, problem, write } from "../../shared/http";
import { LocaleSwitch, syncLocaleFromAccount, useTr } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import { Register, type RegistrationPolicy } from "./register";
import { ResetPassword } from "./reset-password";
import { Theme } from "../../shared/theme";
import { Brand, Button, Feedback } from "../../shared/ui";

type Account = ReturnType<typeof account>;

const registrationPolicy = object({
  mode: oneOf("open", "invite", "closed"),
  bootstrap: bool,
  smtp_configured: bool,
});

function currentPath() {
  return typeof location === "undefined" ? "/" : location.pathname;
}

function initialInviteFromUrl() {
  if (typeof location === "undefined") return "";
  return new URLSearchParams(location.search).get("invite")?.trim() ?? "";
}

function initialResetTokenFromUrl() {
  if (typeof location === "undefined") return "";
  return new URLSearchParams(location.search).get("token")?.trim() ?? "";
}

export function Session({
  children,
  landing,
}: {
  children: (user: Account, changed: () => void) => ReactNode;
  landing?: (openAuth: (mode: "login" | "register") => void) => ReactNode;
}) {
  const [guestRoute, setGuestRoute] = useState<
    "landing" | "login" | "register" | "reset"
  >(() => {
    const path = currentPath();
    if (path === "/reset-password") return "reset";
    if (landing && path === "/" && !initialInviteFromUrl()) return "landing";
    if (path === "/register" || initialInviteFromUrl()) return "register";
    return "login";
  });

  useEffect(() => {
    const syncRoute = () => {
      if (location.pathname === "/reset-password") {
        setGuestRoute("reset");
      } else if (
        landing &&
        location.pathname === "/" &&
        !initialInviteFromUrl()
      ) {
        setGuestRoute("landing");
      } else if (location.pathname === "/register" || initialInviteFromUrl()) {
        setGuestRoute("register");
      } else {
        setGuestRoute("login");
      }
    };
    window.addEventListener("popstate", syncRoute);
    return () => window.removeEventListener("popstate", syncRoute);
  }, [landing]);

  const data = useRead(
    "session",
    async (signal) => {
      try {
        const user = account(await api("/api/auth/session", { signal }));
        if (!signal.aborted) {
          bindSession(user.id);
          syncLocaleFromAccount(user.locale);
        }
        return user;
      } catch (e) {
        if (e instanceof ApiError && e.status === 401) return null;
        throw e;
      }
    },
    true,
  );
  const openAuth = (mode: "login" | "register") => {
    const target = mode === "register" ? "/register" : "/login";
    if (location.pathname !== target) history.pushState(null, "", target);
    setGuestRoute(mode);
  };
  const backToLanding = landing
    ? () => {
        if (location.pathname !== "/") history.pushState(null, "", "/");
        setGuestRoute("landing");
      }
    : undefined;
  const guest =
    guestRoute === "reset" ? (
      <ResetPassword
        token={initialResetTokenFromUrl()}
        onBackToLanding={backToLanding}
        onDone={() => location.replace("/login")}
      />
    ) : guestRoute === "landing" && landing ? (
      landing(openAuth)
    ) : (
      <Login
        key={guestRoute}
        initialRegister={guestRoute === "register"}
        onBackToLanding={backToLanding}
        onSuccess={(newAccount) => {
          const authPaths = [
            "/",
            "/login",
            "/register",
            "/home",
            "/spaces",
            "/spaces/",
          ];
          const inviteParam = initialInviteFromUrl();
          if (newAccount && inviteParam) {
            location.replace("/home");
          } else if (
            newAccount &&
            authPaths.includes(location.pathname) &&
            !location.search &&
            !location.hash
          )
            location.replace("/home?tour=1");
          else if (["/login", "/register"].includes(location.pathname))
            location.replace(
              inviteParam
                ? `/home?invite=${encodeURIComponent(inviteParam)}`
                : "/home",
            );
          else location.reload();
        }}
      />
    );
  if (guestRoute === "reset") return guest;
  return (
    <Result data={data}>
      {(user) => (user ? children(user, data.reload) : guest)}
    </Result>
  );
}

function Login({
  onSuccess,
  initialRegister,
  onBackToLanding,
}: {
  onSuccess: (newAccount: boolean) => void;
  initialRegister: boolean;
  onBackToLanding?: (() => void) | undefined;
}) {
  const { locale, tr } = useTr();
  const initialInvite = initialInviteFromUrl();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [register, setRegister] = useState(
    initialRegister ||
      Boolean(initialInvite) ||
      location.pathname === "/register",
  );
  const [forgot, setForgot] = useState(false);
  const [resetSent, setResetSent] = useState(false);
  const [registered, setRegistered] = useState("");
  const [policy, setPolicy] = useState<RegistrationPolicy>({
    mode: "open",
    bootstrap: false,
    smtp_configured: false,
  });

  useEffect(() => {
    const controller = new AbortController();
    api("/api/auth/registration", { signal: controller.signal })
      .then(registrationPolicy)
      .then(setPolicy)
      .catch(() => {});
    return () => controller.abort();
  }, []);

  const registrationAllowed = policy.mode !== "closed" || policy.bootstrap;

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    setBusy(true);
    setError("");
    try {
      const user = account(
        await write("/api/auth/login", "POST", {
          login: f.get("login"),
          password: f.get("password"),
        }),
      );
      onSuccess(Boolean(registered) && user.login === registered);
    } catch (e) {
      setError(problem(e));
    } finally {
      setBusy(false);
    }
  }

  async function submitResetRequest(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    setBusy(true);
    setError("");
    try {
      await write("/api/auth/password-reset/request", "POST", {
        email: String(f.get("email") ?? "").trim(),
        locale,
      });
      setResetSent(true);
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="entry">
      <div className="entry-brand">
        {onBackToLanding ? (
          <a
            href="/"
            onClick={(e) => {
              if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
              e.preventDefault();
              onBackToLanding();
            }}
          >
            <Brand />
          </a>
        ) : (
          <Brand />
        )}
        <div className="entry-actions actions">
          <LocaleSwitch />
          <Theme />
        </div>
      </div>
      <div className="entry-form">
        <h1>
          {forgot
            ? tr("Сброс пароля", "Reset password")
            : register
              ? tr("Регистрация", "Sign up")
              : tr("Вход", "Sign in")}
        </h1>
        {registered && !register && !forgot && (
          <p>
            {tr(
              "Аккаунт создан. Войдите с выбранным паролем.",
              "Account created. Sign in with the password you chose.",
            )}
          </p>
        )}
        {forgot ? (
          resetSent ? (
            <>
              <output className="admin-notice">
                {tr(
                  "Если аккаунт с этим email существует, мы отправили одноразовую ссылку для сброса пароля. Проверьте почту.",
                  "If an account with that email exists, we sent a one-time password reset link. Check your inbox.",
                )}
              </output>
              <button
                type="button"
                className="text-button"
                onClick={() => {
                  setForgot(false);
                  setResetSent(false);
                  setError("");
                }}
              >
                {tr("Ко входу", "Back to sign in")}
              </button>
            </>
          ) : (
            <>
              <p>
                {tr(
                  "Введите email, указанный в вашем аккаунте. Мы отправим одноразовую ссылку для смены пароля.",
                  "Enter the email on your account. We will send a one-time link to set a new password.",
                )}
              </p>
              <form onSubmit={(e) => void submitResetRequest(e)}>
                <label>
                  Email
                  <input
                    name="email"
                    type="email"
                    autoComplete="email"
                    required
                  />
                </label>
                {error && <Feedback kind="error">{error}</Feedback>}
                <Button
                  type="submit"
                  variant="primary"
                  disabled={busy}
                  aria-busy={busy}
                >
                  {tr("Отправить ссылку", "Send reset link")}
                </Button>
              </form>
              <button
                type="button"
                className="text-button"
                disabled={busy}
                onClick={() => {
                  setForgot(false);
                  setError("");
                }}
              >
                {tr("Ко входу", "Back to sign in")}
              </button>
            </>
          )
        ) : register ? (
          registrationAllowed ? (
            <Register
              policy={policy}
              initialInvite={initialInvite}
              onBusy={setBusy}
              done={(login) => {
                setRegistered(login);
                setRegister(false);
              }}
            />
          ) : (
            <Feedback kind="empty">
              {tr(
                "Регистрация на этом сервере закрыта. Обратитесь к администратору.",
                "Registration on this server is closed. Contact an administrator.",
              )}
            </Feedback>
          )
        ) : (
          <form onSubmit={submit}>
            <label>
              {tr("Логин", "Login")}
              <input
                name="login"
                defaultValue={registered}
                autoComplete="username"
                required
              />
            </label>
            <label>
              {tr("Пароль", "Password")}
              <input
                name="password"
                type="password"
                autoComplete="current-password"
                required
              />
            </label>
            {error && <Feedback kind="error">{error}</Feedback>}
            <Button
              type="submit"
              variant="primary"
              disabled={busy}
              aria-busy={busy}
            >
              {tr("Войти", "Sign in")}
            </Button>
          </form>
        )}
        {!forgot && (
          <div className="actions">
            {(register || registrationAllowed) && (
              <button
                type="button"
                className="text-button"
                disabled={busy}
                onClick={() => {
                  setRegister(!register);
                  setError("");
                }}
              >
                {register
                  ? tr("Ко входу", "Back to sign in")
                  : tr("Зарегистрироваться", "Sign up")}
              </button>
            )}
            {!register && policy.smtp_configured && (
              <button
                type="button"
                className="text-button"
                disabled={busy}
                onClick={() => {
                  setForgot(true);
                  setResetSent(false);
                  setError("");
                }}
              >
                {tr("Забыли пароль?", "Forgot password?")}
              </button>
            )}
          </div>
        )}
      </div>
      <div className="entry-art" aria-hidden="true" />
    </main>
  );
}
