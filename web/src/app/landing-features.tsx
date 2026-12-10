import { useState, type FormEvent } from "react";
import { useTr, type Locale } from "../shared/i18n";
import { Icon } from "../shared/ui";

interface OrderItem {
  key: string;
  title: string;
  tag: string;
  tone: "red" | "purple" | "blue";
}

const initialOrderByLocale: Record<Locale, OrderItem[]> = {
  ru: [
    {
      key: "WEB-41",
      title: "Утвердить главную страницу и тексты",
      tag: "Срочный",
      tone: "red",
    },
    {
      key: "WEB-42",
      title: "Собрать фото команды и три кейса",
      tag: "Контент",
      tone: "blue",
    },
    {
      key: "WEB-43",
      title: "Написать письмо для первых клиентов",
      tag: "Маркетинг",
      tone: "purple",
    },
  ],
  en: [
    {
      key: "WEB-41",
      title: "Approve homepage layout and copy",
      tag: "Urgent",
      tone: "red",
    },
    {
      key: "WEB-42",
      title: "Collect team photos and three case studies",
      tag: "Content",
      tone: "blue",
    },
    {
      key: "WEB-43",
      title: "Write launch email for early customers",
      tag: "Marketing",
      tone: "purple",
    },
  ],
};

interface ThreadReply {
  author: string;
  initials: string;
  tone: 0 | 1 | 2 | 3;
  mention?: string;
  text: string;
  time: string;
  custom?: boolean;
}

const initialThreadByLocale: Record<Locale, ThreadReply[]> = {
  ru: [
    {
      author: "Анна Ковалёва",
      initials: "АК",
      tone: 1,
      mention: "@dmitry",
      text: "загрузила финальные слайды. Посмотри перед отправкой.",
      time: "12 мин назад",
    },
  ],
  en: [
    {
      author: "Anna Kovaleva",
      initials: "AK",
      tone: 1,
      mention: "@dmitry",
      text: "uploaded the final slides. Take a look before we send them.",
      time: "12 min ago",
    },
  ],
};

const quickRepliesByLocale: Record<Locale, string[]> = {
  ru: ["Выглядит отлично, отправляем!", "Поправим заголовок на 3-м слайде"],
  en: ["Looks great, let's send it!", "Let's tweak the headline on slide 3"],
};

type RoleId = "owner" | "member" | "observer";

const roleDetailsByLocale: Record<
  Locale,
  Record<RoleId, { label: string; summary: string; permissions: string[] }>
> = {
  ru: {
    owner: {
      label: "Владелец и админ",
      summary: "Управляет проектами и составом команды.",
      permissions: [
        "Создаёт проекты, доски и колонки",
        "Приглашает людей и меняет роли",
        "Отправляет закрытые проекты в архив",
      ],
    },
    member: {
      label: "Участник",
      summary: "Ведёт повседневные задачи.",
      permissions: [
        "Создаёт, двигает и закрывает карточки",
        "Ставит приоритеты, метки и сроки",
        "Загружает файлы и отвечает в ветках",
      ],
    },
    observer: {
      label: "Наблюдатель",
      summary: "Подходит для клиентов и подрядчиков.",
      permissions: [
        "Видит доски и статусы в реальном времени",
        "Читает комментарии и скачивает файлы",
        "Ничего не изменит и не удалит случайно",
      ],
    },
  },
  en: {
    owner: {
      label: "Owner & admin",
      summary: "Manages projects and team membership.",
      permissions: [
        "Creates projects, boards, and columns",
        "Invites people and changes roles",
        "Archives completed projects",
      ],
    },
    member: {
      label: "Member",
      summary: "Handles day-to-day tasks.",
      permissions: [
        "Creates, moves, and completes task cards",
        "Sets priorities, labels, and due dates",
        "Uploads files and replies in threads",
      ],
    },
    observer: {
      label: "Observer",
      summary: "Ideal for clients and contractors.",
      permissions: [
        "Views boards and statuses in real time",
        "Reads comments and downloads files",
        "Cannot change or delete anything by accident",
      ],
    },
  },
};

const searchSamplesByLocale: Record<
  Locale,
  { query: string; hits: { key: string; title: string; tag: string }[] }[]
> = {
  ru: [
    {
      query: "срочно",
      hits: [
        {
          key: "WEB-41",
          title: "Утвердить главную страницу и тексты",
          tag: "Срочный",
        },
      ],
    },
    {
      query: "презентация",
      hits: [
        { key: "WEB-46", title: "Обновить презентацию студии", tag: "Дизайн" },
        { key: "WEB-41", title: "launch-presentation-v3.pdf", tag: "Файл" },
      ],
    },
    {
      query: "маркетинг",
      hits: [
        {
          key: "WEB-43",
          title: "Письмо для первых клиентов",
          tag: "Маркетинг",
        },
        { key: "WEB-45", title: "План публикаций на декабрь", tag: "Готово" },
      ],
    },
  ],
  en: [
    {
      query: "urgent",
      hits: [
        {
          key: "WEB-41",
          title: "Approve homepage layout and copy",
          tag: "Urgent",
        },
      ],
    },
    {
      query: "presentation",
      hits: [
        { key: "WEB-46", title: "Update studio presentation", tag: "Design" },
        { key: "WEB-41", title: "launch-presentation-v3.pdf", tag: "File" },
      ],
    },
    {
      query: "marketing",
      hits: [
        {
          key: "WEB-43",
          title: "Launch email for early customers",
          tag: "Marketing",
        },
        { key: "WEB-45", title: "December publishing plan", tag: "Done" },
      ],
    },
  ],
};

export function LandingFeatures() {
  const { locale, pick, tr } = useTr();
  const [orderKeys, setOrderKeys] = useState<string[]>(() =>
    initialOrderByLocale.ru.map((item) => item.key),
  );
  const [lastMoved, setLastMoved] = useState<string | null>(null);
  const [customReplies, setCustomReplies] = useState<ThreadReply[]>([]);
  const [replyDraft, setReplyDraft] = useState("");
  const [activeRole, setActiveRole] = useState<RoleId>("member");
  const [sampleIdx, setSampleIdx] = useState(0);

  const baseOrder = pick(initialOrderByLocale);
  const order = orderKeys
    .map((key) => baseOrder.find((item) => item.key === key))
    .filter((item): item is OrderItem => Boolean(item));

  const thread: ThreadReply[] = [
    ...pick(initialThreadByLocale),
    ...customReplies.map((reply) => ({
      ...reply,
      author: tr("Вы", "You"),
      initials: tr("ВЫ", "YOU"),
      time: tr("только что", "just now"),
    })),
  ];

  const quickReplies = pick(quickRepliesByLocale);
  const roleDetails = pick(roleDetailsByLocale);
  const searchSamples = pick(searchSamplesByLocale);

  const shift = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= orderKeys.length) return;
    const next = [...orderKeys];
    const [moved] = next.splice(index, 1);
    if (!moved) return;
    next.splice(target, 0, moved);
    setOrderKeys(next);
    setLastMoved(moved);
  };

  const sendReply = (text: string) => {
    const clean = text.trim();
    if (!clean || thread.some((item) => item.text === clean)) return;
    setCustomReplies((prev) => [
      ...prev,
      {
        author: tr("Вы", "You"),
        initials: tr("ВЫ", "YOU"),
        tone: 2,
        mention: "@anna",
        text: clean,
        time: tr("только что", "just now"),
        custom: true,
      },
    ]);
    setReplyDraft("");
  };

  const submitReply = (e: FormEvent) => {
    e.preventDefault();
    sendReply(replyDraft);
  };

  const role = roleDetails[activeRole];
  const sample = searchSamples[sampleIdx] ?? searchSamples[0]!;

  return (
    <section id="features" className="lp-section">
      <div className="lp-container">
        <div className="lp-section-intro">
          <span className="lp-kicker">{tr("Возможности", "Features")}</span>
          <h2>
            {tr("Всё нужное под рукой", "Everything you need within reach")}
          </h2>
        </div>

        <div className="lp-story-stack">
          <div className="lp-story-band">
            <div className="lp-story-copy">
              <span className="lp-cell-tag">
                {tr("01 · Доска и список", "01 · Board and list")}
              </span>
              <h3>
                {tr(
                  "Порядок задач, который сразу видят все",
                  "Task order everyone sees right away",
                )}
              </h3>
              <p>
                {tr(
                  "Поднимайте важные карточки вверх мышью, пальцем или с клавиатуры. Переключайтесь между доской и списком в один клик.",
                  "Move important cards to the top with a mouse, touch, or keyboard. Switch between board and list views in one click.",
                )}
              </p>
              <ul className="lp-story-points">
                <li>
                  <Icon name="check" size={14} />
                  <span>
                    {tr(
                      "Ручной порядок внутри колонок",
                      "Manual ordering inside columns",
                    )}
                  </span>
                </li>
                <li>
                  <Icon name="check" size={14} />
                  <span>
                    {tr(
                      "Доска обновляется сама, без F5",
                      "Board updates live, no refresh needed",
                    )}
                  </span>
                </li>
                <li>
                  <Icon name="check" size={14} />
                  <span>
                    {tr(
                      "Фильтры по приоритету, меткам и исполнителю",
                      "Filters by priority, labels, and assignee",
                    )}
                  </span>
                </li>
              </ul>
            </div>

            <div className="lp-story-visual">
              <div className="lp-visual-head">
                <span>
                  {tr("Попробуйте поменять порядок", "Try changing the order")}
                </span>
                <span className="lp-badge-ok">
                  {lastMoved
                    ? tr("{key} обновлена", "{key} updated", { key: lastMoved })
                    : tr("Колонка «В работе»", 'Column "In progress"')}
                </span>
              </div>
              <div className="lp-order-list">
                {order.map((item, idx) => (
                  <div
                    key={item.key}
                    className="lp-order-row"
                    data-highlight={lastMoved === item.key || undefined}
                  >
                    <span className="lp-slot-pos">0{idx + 1}</span>
                    <div className="lp-order-body">
                      <div className="lp-order-meta">
                        <span className="lp-key">{item.key}</span>
                        <span className="lp-label" data-tone={item.tone}>
                          <i aria-hidden="true" />
                          {item.tag}
                        </span>
                      </div>
                      <span className="lp-slot-name">{item.title}</span>
                    </div>
                    <div className="lp-order-arrows">
                      <button
                        type="button"
                        disabled={idx === 0}
                        aria-label={tr("Поднять {key} выше", "Move {key} up", {
                          key: item.key,
                        })}
                        onClick={() => shift(idx, -1)}
                      >
                        <Icon name="sortUp" size={13} />
                      </button>
                      <button
                        type="button"
                        disabled={idx === order.length - 1}
                        aria-label={tr(
                          "Опустить {key} ниже",
                          "Move {key} down",
                          { key: item.key },
                        )}
                        onClick={() => shift(idx, 1)}
                      >
                        <Icon name="sortDown" size={13} />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>

          <div className="lp-story-band is-reversed">
            <div className="lp-story-visual">
              <div className="lp-visual-head">
                <span>
                  {tr(
                    "WEB-41 · Переписка и файлы",
                    "WEB-41 · Discussion and files",
                  )}
                </span>
                <span className="lp-due">
                  {tr("Уведомления включены", "Notifications on")}
                </span>
              </div>

              <div className="lp-thread-live">
                {thread.map((msg, idx) => (
                  <div className="lp-thread-item" key={`${msg.author}-${idx}`}>
                    <span className="lp-avatar" data-tone={msg.tone}>
                      {msg.initials}
                    </span>
                    <div>
                      <strong>
                        {msg.author} <small>{msg.time}</small>
                      </strong>
                      <p>
                        {msg.mention ? <em>{msg.mention}</em> : null} {msg.text}
                      </p>
                    </div>
                  </div>
                ))}

                <div className="lp-thread-file">
                  <Icon name="clip" size={13} />
                  <span>launch-presentation-v3.pdf</span>
                  <small>{locale === "en" ? "2.4 MB" : "2,4 МБ"}</small>
                </div>

                <div className="lp-quick-replies">
                  {quickReplies.map((reply) => {
                    const sent = thread.some((item) => item.text === reply);
                    return (
                      <button
                        key={reply}
                        type="button"
                        className="lp-filter-chip"
                        disabled={sent}
                        onClick={() => sendReply(reply)}
                      >
                        {sent
                          ? tr("Отправлено ✓", "Sent ✓")
                          : locale === "en"
                            ? `"${reply}"`
                            : `«${reply}»`}
                      </button>
                    );
                  })}
                </div>

                <form className="lp-drawer-reply" onSubmit={submitReply}>
                  <input
                    type="text"
                    value={replyDraft}
                    onChange={(e) => setReplyDraft(e.target.value)}
                    placeholder={tr(
                      "Напишите свой ответ…",
                      "Write your reply…",
                    )}
                    aria-label={tr(
                      "Свой ответ в примере обсуждения",
                      "Your reply in the sample thread",
                    )}
                  />
                  <button type="submit" aria-label={tr("Отправить", "Send")}>
                    <Icon name="send" size={13} />
                  </button>
                </form>
              </div>
            </div>

            <div className="lp-story-copy">
              <span className="lp-cell-tag">
                {tr("02 · Переписка и файлы", "02 · Discussion and files")}
              </span>
              <h3>
                {tr(
                  "Правки и макеты не теряются в мессенджерах",
                  "Feedback and mockups never get buried in chat",
                )}
              </h3>
              <p>
                {tr(
                  "Прикрепляйте документы к карточке, зовите коллег через ",
                  "Attach documents directly to the card, mention teammates with ",
                )}
                <code>{tr("@имя", "@name")}</code>
                {tr(
                  " и ставьте личные напоминания на нужный день.",
                  ", and set personal reminders for the exact day you need.",
                )}
              </p>
              <ul className="lp-story-points">
                <li>
                  <Icon name="check" size={14} />
                  <span>
                    {tr(
                      "Ветки ответов, просмотр картинок и PDF на месте",
                      "Reply threads plus inline image and PDF previews",
                    )}
                  </span>
                </li>
                <li>
                  <Icon name="check" size={14} />
                  <span>
                    {tr(
                      "«Входящие» только по вашим задачам",
                      "Inbox focused only on your tasks",
                    )}
                  </span>
                </li>
                <li>
                  <Icon name="check" size={14} />
                  <span>
                    {tr(
                      "Пуши в браузере и на телефоне",
                      "Push notifications on desktop and mobile",
                    )}
                  </span>
                </li>
              </ul>
            </div>
          </div>
        </div>

        <div className="lp-duo-interactive">
          <article className="lp-duo-card">
            <div className="lp-duo-head">
              <span className="lp-trio-icon" aria-hidden="true">
                <Icon name="search" size={16} />
              </span>
              <div>
                <h3>
                  {tr(
                    "Поиск ⌘K и цветные метки",
                    "⌘K search and colored labels",
                  )}
                </h3>
                <p>
                  {tr(
                    "Находит задачу по номеру, названию или заметке.",
                    "Finds any task by key, title, or description.",
                  )}
                </p>
              </div>
            </div>
            <div className="lp-search-demo">
              <div
                className="lp-search-chips"
                role="tablist"
                aria-label={tr("Примеры поиска", "Search examples")}
              >
                {searchSamples.map((item, idx) => (
                  <button
                    key={item.query}
                    type="button"
                    role="tab"
                    aria-selected={idx === sampleIdx}
                    className="lp-filter-chip"
                    onClick={() => setSampleIdx(idx)}
                  >
                    {item.query}
                  </button>
                ))}
              </div>
              <div className="lp-search-box" role="tabpanel">
                <div className="lp-search-bar">
                  <Icon name="search" size={14} />
                  <span>{sample.query}</span>
                  <kbd>⌘K</kbd>
                </div>
                <ul className="lp-search-hits">
                  {sample.hits.map((hit) => (
                    <li key={`${hit.key}-${hit.title}`}>
                      <span className="lp-key">{hit.key}</span>
                      <b>{hit.title}</b>
                      <small>{hit.tag}</small>
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          </article>

          <article className="lp-duo-card">
            <div className="lp-duo-head">
              <span className="lp-trio-icon" aria-hidden="true">
                <Icon name="people" size={16} />
              </span>
              <div>
                <h3>
                  {tr("Пространства и роли доступа", "Spaces and access roles")}
                </h3>
                <p>
                  {tr(
                    "Разделяйте личное, команду и клиентов.",
                    "Keep personal work, teams, and clients cleanly separated.",
                  )}
                </p>
              </div>
            </div>
            <div className="lp-roles-demo">
              <div
                className="lp-search-chips"
                role="tablist"
                aria-label={tr("Роли в проекте", "Project roles")}
              >
                {(["owner", "member", "observer"] as const).map((id) => (
                  <button
                    key={id}
                    type="button"
                    role="tab"
                    aria-selected={activeRole === id}
                    className="lp-filter-chip"
                    onClick={() => setActiveRole(id)}
                  >
                    {roleDetails[id].label}
                  </button>
                ))}
              </div>
              <div className="lp-role-panel" role="tabpanel">
                <p className="lp-role-summary">{role.summary}</p>
                <ul>
                  {role.permissions.map((perm) => (
                    <li key={perm}>
                      <Icon name="check" size={13} />
                      <span>{perm}</span>
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          </article>
        </div>
      </div>
    </section>
  );
}
