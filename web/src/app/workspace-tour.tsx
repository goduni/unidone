import { useLayoutEffect, useRef, useState } from "react";
import { useTr, type Locale } from "../shared/i18n";
import { Button, Icon } from "../shared/ui";
import { McpLogo } from "../shared/controls";
import "./workspace-tour.css";

interface TourStep {
  anchor: string;
  title: string;
  text: string;
  links?: { href: string; label: string }[];
}

const stepsByLocale: Record<Locale, TourStep[]> = {
  ru: [
    {
      anchor: "spaces",
      title: "Пространства и проекты",
      text: "Нажмите «+», чтобы создать пространство. В нём можно завести проект и собрать задачи на доске.",
      links: [{ href: "/welcome", label: "Создать первую задачу" }],
    },
    {
      anchor: "search",
      title: "Найдите задачу",
      text: "Введите часть названия или номер задачи. Поиск можно открыть из любого раздела сочетанием ⌘K или Ctrl+K.",
    },
    {
      anchor: "inbox",
      title: "Что требует внимания",
      text: "Здесь собраны упоминания, напоминания и обновления задач, на которые вы подписаны.",
    },
    {
      anchor: "guide",
      title: "Подключите свои инструменты",
      text: "Через MCP ассистент может работать с вашими задачами. Через REST API можно связать трекер со своим скриптом.",
      links: [{ href: "/welcome?step=api", label: "Попробовать REST API" }],
    },
  ],
  en: [
    {
      anchor: "spaces",
      title: "Spaces and projects",
      text: 'Click "+" to create a space. Inside it you can start a project and organize tasks on a board.',
      links: [{ href: "/welcome", label: "Create your first task" }],
    },
    {
      anchor: "search",
      title: "Find a task",
      text: "Type part of a title or a task key. You can open search from anywhere with ⌘K or Ctrl+K.",
    },
    {
      anchor: "inbox",
      title: "What needs attention",
      text: "Mentions, reminders, and updates from tasks you follow all land here.",
    },
    {
      anchor: "guide",
      title: "Connect your tools",
      text: "Let an AI assistant work with your tasks via MCP, or connect your own scripts through the REST API.",
      links: [{ href: "/welcome?step=api", label: "Try REST API" }],
    },
  ],
};

function findAnchor(name: string) {
  return document.querySelector<HTMLElement>(`[data-tour-anchor="${name}"]`);
}

function place(card: HTMLElement, target: HTMLElement) {
  const gap = 12;
  const viewport = window.visualViewport;
  const left = viewport?.offsetLeft ?? 0;
  const top = viewport?.offsetTop ?? 0;
  const width = viewport?.width ?? document.documentElement.clientWidth;
  const height = viewport?.height ?? document.documentElement.clientHeight;
  const rect = target.getBoundingClientRect();
  const box = card.getBoundingClientRect();
  const bound = (value: number, min: number, max: number) =>
    Math.max(min, Math.min(value, max));
  const cx = rect.left + rect.width / 2;
  const cy = rect.top + rect.height / 2;
  const beside = rect.right + gap + box.width <= left + width - 8;
  const above =
    !beside &&
    rect.bottom + gap + box.height > top + height - 8 &&
    rect.top - top > top + height - rect.bottom;
  const x = bound(
    beside ? rect.right + gap : cx - box.width / 2,
    left + 8,
    left + width - box.width - 8,
  );
  const y = bound(
    beside ? cy - 40 : above ? rect.top - box.height - gap : rect.bottom + gap,
    top + 8,
    top + height - box.height - 8,
  );

  card.style.left = x + "px";
  card.style.top = y + "px";
  card.style.setProperty(
    "--tip",
    (beside
      ? bound(cy - y, 14, box.height - 14)
      : bound(cx - x, 14, box.width - 14)) + "px",
  );
  card.dataset.edge = beside ? "left" : above ? "bottom" : "top";
}

export function WorkspaceTour({
  close,
  openAssistant,
}: {
  close: () => void;
  openAssistant: () => void;
}) {
  const { pick, tr } = useTr();
  const steps = pick(stepsByLocale);
  const [index, setIndex] = useState(0);
  const card = useRef<HTMLElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const step = steps[index]!;
  const last = index === steps.length - 1;
  const finish = () => {
    close();
    findAnchor("guide")?.focus({ preventScroll: true });
  };
  useLayoutEffect(() => {
    const panel = card.current;
    const target = findAnchor(step.anchor);
    if (!target || !panel) {
      close();
      return;
    }
    target.dataset.tourCurrent = "";
    target.scrollIntoView({ block: "nearest", inline: "nearest" });
    const position = () => place(panel, target);
    position();
    heading.current?.focus({ preventScroll: true });
    const observer = new ResizeObserver(position);
    observer.observe(panel);
    observer.observe(target);
    const visibility = new IntersectionObserver(([entry]) => {
      if (entry && !entry.isIntersecting) close();
    });
    visibility.observe(target);
    window.addEventListener("scroll", position, true);
    window.addEventListener("resize", position);
    const viewport = window.visualViewport;
    viewport?.addEventListener("resize", position);
    viewport?.addEventListener("scroll", position);
    return () => {
      delete target.dataset.tourCurrent;
      observer.disconnect();
      visibility.disconnect();
      window.removeEventListener("scroll", position, true);
      window.removeEventListener("resize", position);
      viewport?.removeEventListener("resize", position);
      viewport?.removeEventListener("scroll", position);
    };
  }, [step.anchor, close]);

  useLayoutEffect(() => {
    const outside = (event: MouseEvent) => {
      if (event.target instanceof Node && !card.current?.contains(event.target))
        close();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      close();
      if (card.current?.contains(document.activeElement))
        findAnchor("guide")?.focus({ preventScroll: true });
    };
    document.addEventListener("click", outside, true);
    window.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("click", outside, true);
      window.removeEventListener("keydown", escape);
    };
  }, [close]);

  return (
    <section
      id="workspace-tour"
      className="workspace-tour"
      aria-label={tr("Знакомство с Unidone", "Unidone workspace tour")}
      ref={card}
    >
      <div className="tour-body">
        <h2
          key={step.anchor}
          tabIndex={-1}
          ref={heading}
          aria-describedby="tour-progress tour-description"
        >
          {step.title}
        </h2>
        <div className="tour-meta">
          <span id="tour-progress">
            {tr("Шаг {current} из {total}", "Step {current} of {total}", {
              current: index + 1,
              total: steps.length,
            })}
          </span>
          {!last && (
            <button type="button" className="tour-skip" onClick={finish}>
              {tr("Пропустить тур", "Skip tour")}
            </button>
          )}
        </div>
        <p id="tour-description">{step.text}</p>
        {step.links && (
          <div className="tour-links">
            {last && (
              <button
                type="button"
                aria-haspopup="dialog"
                onClick={() => {
                  findAnchor("guide")?.focus({ preventScroll: true });
                  openAssistant();
                }}
              >
                <McpLogo />
                {tr("Подключить MCP", "Connect MCP")}
              </button>
            )}
            {step.links.map((link) => (
              <a key={link.href} href={link.href}>
                {link.label}
                <Icon name="arrow" size={13} />
              </a>
            ))}
          </div>
        )}
        <div className="tour-actions">
          {index > 0 && (
            <Button variant="quiet" onClick={() => setIndex(index - 1)}>
              {tr("Назад", "Back")}
            </Button>
          )}
          <Button
            variant="primary"
            onClick={last ? finish : () => setIndex(index + 1)}
          >
            {last ? tr("Готово", "Done") : tr("Дальше", "Next")}
            <Icon name={last ? "check" : "arrow"} size={14} />
          </Button>
        </div>
      </div>
    </section>
  );
}
