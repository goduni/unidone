<div align="center">

  <a href="https://github.com/goduni/unidone">
    <img src="assets/logo.svg" alt="Логотип Unidone" width="76" height="76" />
  </a>

  <h1>Unidone</h1>

  <p><strong>Self-hosted таск-трекер для личных дел, продуктовых команд и ИИ-ассистентов.</strong></p>

  <p>
    <a href="https://github.com/goduni/unidone/actions/workflows/check.yml"><img src="https://github.com/goduni/unidone/actions/workflows/check.yml/badge.svg" alt="CI" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-5b4acb?style=flat-square" alt="License: MIT" /></a>
    <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20React%2019-18181b?style=flat-square" alt="Rust + React 19" />
    <img src="https://img.shields.io/badge/MCP-Built--in-5b4acb?style=flat-square" alt="MCP Built-in" />
    <a href="https://github.com/goduni/unidone/pkgs/container/unidone-api"><img src="https://img.shields.io/badge/Docker-GHCR-0db7ed?style=flat-square&logo=docker&logoColor=white" alt="Docker GHCR" /></a>
  </p>

  <p>
    <a href="#быстрый-запуск">Быстрый запуск</a> &middot;
    <a href="#возможности">Возможности</a> &middot;
    <a href="#работа-с-ии-ассистентами-mcp">ИИ и MCP</a> &middot;
    <a href="#стек">Стек</a> &middot;
    <a href="CHANGELOG.md">Изменения</a> &middot;
    <a href="README.md">English</a> / <strong>Русский</strong>
  </p>

  <br />

  <a href="assets/board-preview-ru.webp">
    <img src="assets/board-preview-ru.webp" alt="Канбан-доска проекта «Сайт студии» с задачами по этапам работы" width="100%" />
  </a>

</div>

---

## Зачем Unidone

Обычно приходится выбирать между тяжёлыми self-hosted комбайнами на десяток контейнеров и облачными сервисами, которые хранят ваши задачи и переписку у себя. Unidone собирает личные дела, командные доски и работу ИИ-агентов в одном быстром приложении на вашем сервере.

| | Что даёт Unidone |
| --- | --- |
| **Честный MIT без платных ограничений** | Весь код открыт под лицензией [MIT](LICENSE): без Pro-тарифа, лимитов на участников и скрытых ограничений AGPL. |
| **Лёгкий стек из 3 контейнеров** | Готовые Docker-образы (`linux/amd64` и `linux/arm64`): PostgreSQL 19, сервер на Rust и веб-контейнер React 19 + Caddy с автоматическим HTTPS. Без Redis, RabbitMQ и Elasticsearch. |
| **Встроенный MCP для ИИ-агентов** | Claude, Codex, Cursor и ChatGPT подключаются к доскам напрямую по OAuth 2.1 или по именным Bearer-токенам: под вашим аккаунтом или под отдельными аккаунтами командных ИИ-агентов. |
| **Уведомления и два языка из коробки** | Входящие, личные напоминания, браузерный Web Push / PWA, Telegram-уведомления, русский и английский интерфейсы сразу после установки. |

## Возможности

| Раздел | Что внутри |
| --- | --- |
| **Виды и работа со списком** | Переключайтесь без задержек между **канбан-доской**, **списком с сортировкой** и **календарём сроков**. Перетаскивайте карточки и колонки, выделяйте сразу несколько задач и меняйте им статус, приоритет, срок или исполнителя. По `⌘K` / `Ctrl+K` легко найти задачу по ключу (`WEB-42`), названию или описанию. Правки коллег и агентов прилетают сразу по SSE. |
| **Карточка задачи** | Пишите в Markdown с горячими клавишами и кликабельными чек-листами. Ключи задач (`WEB-42`) сами превращаются в ссылки, к карточке крепятся подзадачи и файлы из вашего приватного S3-бакета, в комментариях есть ветки, реакции и `@упоминания`. Каждое изменение остаётся в истории. |
| **ИИ-ассистенты (MCP)** | Встроенный Streamable HTTP MCP-сервер (`/mcp`) принимает OAuth 2.1 и именные Bearer-токены, которые можно отозвать. Подключайте агента под своим аккаунтом или заводите отдельные **сервисные аккаунты ИИ-агентов** со своими аватарами, правами на нужные проекты и записью каждого шага в историю. |
| **Уведомления** | Назначения, ответы, упоминания и сроки собираются во входящих. Ставьте личные напоминания, включайте браузерный **Web Push / PWA** (VAPID-ключ создаётся сам в PostgreSQL, доставку можно проверить кнопкой) и подключайте **Telegram** для лички, групп, веток форумов и каналов. |
| **Права и пространства** | Внутри четыре роли (`владелец`, `администратор`, `участник`, `наблюдатель`), отдельные пространства и проекты. Вы выдаёте инвайты на конкретное пространство и стартовые проекты, а по умолчанию регистрация закрыта без приглашения (`REGISTRATION_MODE=invite`). |
| **Русский и английский** | Язык подхватывается из браузера, меняется на любом экране и сохраняется в профиле. На выбранном языке работают интерфейс, сводки во входящих, сообщения Telegram-бота, Web Push и экраны OAuth. |

## Работа с ИИ-ассистентами (MCP)

Откройте **Подключить ИИ-ассистента** в обзоре или профиле и выберите клиент (**Claude**, **Codex**, **Cursor** или **ChatGPT**): Unidone соберёт готовый конфиг.

- **Личные дела вместе с агентом:** подключите ассистента под своим аккаунтом, спросите «какие у меня дела на сегодня?» и разберите список вместе. Агент читает задачи и сроки, создаёт карточки, меняет статусы, оставляет заметки и закрывает выполненное.
- **Командные ИИ-агенты с ограниченными правами:** заведите отдельные сервисные аккаунты для ботов и кодинг-агентов со своими аватарами и доступом только к выбранным проектам. Каждое их действие видно в истории задачи и во входящих наравне с действиями коллег.

### Адреса и пробы

| Адрес | Назначение |
| --- | --- |
| `https://<ваш-домен>/mcp` | Streamable HTTP MCP-сервер (OAuth 2.1 или именной Bearer-токен) |
| `https://<ваш-домен>/api` | REST API (по cookie сессии) |
| `GET /health` · `GET /ready` | Health-проба процесса и проверка подключения к PostgreSQL |

## Быстрый запуск

Понадобится сервер (`linux/amd64` или `linux/arm64`) с **Docker** и **Compose v2**, свободные порты `80` и `443` и приватный S3-бакет для файлов и аватаров (Cloudflare R2, AWS S3, MinIO или любой S3-совместимый сервис).

### 1. Скачайте конфиги и сгенерируйте пароли базы

```sh
mkdir -p unidone && cd unidone
curl -fsSLO https://raw.githubusercontent.com/goduni/unidone/main/compose.yaml
umask 077
curl -fsSL https://raw.githubusercontent.com/goduni/unidone/main/.env.compose.example \
  | sed "s/^POSTGRES_PASSWORD=$/POSTGRES_PASSWORD=$(openssl rand -hex 32)/; s/^UNIDONE_DB_PASSWORD=$/UNIDONE_DB_PASSWORD=$(openssl rand -hex 32)/" \
  > .env
```

### 2. Заполните домен и S3 в `.env`

| Переменная | Что указать |
| --- | --- |
| `UNIDONE_HOST` | Домен без `https://`, например `tasks.example.org` (для локального теста оставьте `localhost`) |
| `AWS_BUCKET`, `AWS_REGION` | Имя и регион приватного S3-бакета (обязательны при старте) |
| `AWS_ENDPOINT_URL_S3` | HTTPS-адрес S3 для Cloudflare R2, MinIO и аналогов; для AWS S3 оставьте строку закомментированной |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | Ключи доступа к бакету (если сервер ходит по IAM-роли, оставьте пустыми) |
| `TELEGRAM_BOT_TOKEN` | Опционально: токен бота из `@BotFather` для уведомлений в Telegram |
| `REGISTRATION_MODE` | `invite` (по умолчанию), `open` или `closed` |

В правилах CORS бакета разрешите origin вашего домена, методы `GET` и `PUT` и заголовки подписанных запросов.

### 3. Запустите Unidone

```sh
docker compose up -d --wait
```

Миграции базы накатываются сами при старте. Откройте свой домен (или `https://localhost`) и зарегистрируйтесь: первый аккаунт на пустой базе автоматически станет администратором сервера.

> [!TIP]
> **Если перед Unidone уже стоит свой прокси:** встроенный [deploy/Caddyfile](deploy/Caddyfile) сам получает TLS-сертификаты на портах `80` и `443`. Если трафик уже принимает внешний Nginx, Traefik или другой Caddy, смонтируйте свой HTTP-конфиг в `/etc/caddy/Caddyfile` и проксируйте `/api/events` и `/mcp` без буферизации (`flush_interval -1`).

### Обновление

```sh
docker compose exec -T db pg_dump -U postgres -d unidone -Fc > unidone.dump
docker compose pull && docker compose up -d --wait
```

<details>
<summary>Дополнительно: локальный HTTPS и сборка из исходников</summary>

- **Локальный HTTPS.** На `UNIDONE_HOST=localhost` Caddy выпускает локальный сертификат. Скопируйте корневой сертификат командой `docker compose cp web:/data/caddy/pki/authorities/local/root.crt ./unidone-local-ca.crt` и добавьте его в доверенные на устройстве.
- **Сборка из исходников.** В корне репозитория выполните `docker compose -f compose.yaml -f compose.build.yaml up -d --build --wait`.

</details>

## Стек

<p>
  <img src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Axum-18181b?style=flat-square" alt="Axum" />
  <img src="https://img.shields.io/badge/PostgreSQL%2019-4169E1?style=flat-square&logo=postgresql&logoColor=white" alt="PostgreSQL 19" />
  <img src="https://img.shields.io/badge/React%2019-20232a?style=flat-square&logo=react&logoColor=61dafb" alt="React 19" />
  <img src="https://img.shields.io/badge/TypeScript-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="TypeScript" />
  <img src="https://img.shields.io/badge/Caddy-1F88C0?style=flat-square&logo=caddy&logoColor=white" alt="Caddy" />
  <img src="https://img.shields.io/badge/MCP-5b4acb?style=flat-square" alt="Model Context Protocol" />
</p>

Вся прикладная логика написана на Rust (`Axum` + `SQLx`), в PostgreSQL лежат только таблицы, индексы и ограничения целостности. Доменные термины описаны в [GLOSSARY.md](GLOSSARY.md).

<details>
<summary>Локальная разработка без Docker и тесты</summary>

Понадобятся **rustup** (Rust 1.100.1), CMake, **just**, **Bun 1.4.5**, **Node.js 26.14.0**, **OpenSSL**, **PostgreSQL 19** и приватный S3-бакет. Подробнее читайте в [CONTRIBUTING.md](CONTRIBUTING.md).

```sh
cargo install --locked sqlx-cli@0.9.1 --no-default-features --features postgres,rustls
cp -n .env.example .env
# Заполните DATABASE_URL, AWS_* и MCP_PUBLIC_HOST=localhost:5173
createdb unidone
sqlx migrate run
cargo run --locked
# Во втором терминале: just web-dev (откроется на https://localhost:5173)
```

Локальные проверки и интеграционные тесты:

```sh
just tools        # закреплённые Cargo-утилиты (для just check нужен Graphviz)
just check        # Rust: форматирование, Clippy, юнит-тесты, docs, граф модулей, audit + licenses
just web-check    # Web: форматирование, TypeScript, Oxlint, границы модулей, тесты, сборка

# Интеграционные тесты (нужна отдельная БД AUTH_TEST_DATABASE_URL и тестовый бакет)
sqlx migrate run --database-url "$AUTH_TEST_DATABASE_URL"
cargo nextest run --locked --workspace --all-features --run-ignored ignored-only --test-threads 2
```

Релизные архивы (`unidone-linux-x86_64.tar.gz`, `unidone-linux-arm64.tar.gz`, `unidone-web.tar.gz`, `SHA256SUMS`) собираются по тегам `v*` и проксируются с одного HTTPS-домена (`/health`, `/ready`, `/api`, `/mcp`, `/oauth`, `/.well-known` уходят в Rust, остальное на `index.html`).

</details>

## Безопасность, вклад и лицензия

- Уязвимости отправляйте приватно по инструкции в [SECURITY.md](SECURITY.md).
- Баги и предложения заводите в [GitHub Issues](https://github.com/goduni/unidone/issues); правила разработки и общения описаны в [CONTRIBUTING.md](CONTRIBUTING.md) и [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- Код открыт под лицензией [MIT](LICENSE).
